//! Batch generation for the native 126-bit v4 format.
//!
//! Each batch samples the UTC day once and uses one entropy source for every
//! ID. The encoded output is contiguous: `count` segments of exactly
//! [`ENCODED_LEN`] ASCII Base64URL bytes with no separators.
//!
//! Large OS-only batches (at least 64K IDs) are split across scoped worker
//! threads, using up to one worker per 16K IDs and bounded by the available
//! parallelism. Smaller OS-only batches stay sequential, and the TPM profile
//! always stays serialized because the TPM is a single device and must remain
//! fail-closed.
//!
//! TPM batches read up to [`TPM_CHUNK_BYTES`] (four 13-byte random fields) per
//! `TPM2_GetRandom` call and stage the response before consuming any OS bytes,
//! so a failed chunk returns the mapped error without an OS-only fallback.
//!
//! A worker panic is contained and reported as [`Error::WorkerFailure`]; it
//! never unwinds across the public batch API. Builds with `panic = "abort"`
//! cannot catch a panic and terminate instead.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::v4::error::Error;
use crate::v4::generate::{current_days, source_error};
use crate::v4::id::{Id126, ENCODED_LEN, RANDOM_BYTES};
use crate::{Profile, RandomSource, SystemRandomSource};

// v4-specific: avoid thread-startup regressions on medium batches.
const V4_PARALLEL_MIN_IDS: usize = 64 * 1024;
const V4_MIN_IDS_PER_WORKER: usize = 16 * 1024;

/// TPM bytes acquired per `TPM2_GetRandom` call in a v4 batch: four 13-byte
/// random fields. This is under the 64-byte TPM response limit and wastes no
/// bytes for a full chunk.
const TPM_CHUNK_BYTES: usize = 4 * RANDOM_BYTES;
/// IDs serviced by one full [`TPM_CHUNK_BYTES`] read.
const TPM_CHUNK_IDS: usize = TPM_CHUNK_BYTES / RANDOM_BYTES;

/// Worker policy for an explicit CPU count. Pure so the boundaries can be
/// tested on any host, including a 1-vCPU machine.
fn os_worker_count_with_cpus(count: usize, cpus: usize) -> usize {
    if count < V4_PARALLEL_MIN_IDS {
        return 1;
    }
    let by_work = count / V4_MIN_IDS_PER_WORKER;
    cpus.max(1).min(by_work).max(1)
}

fn os_worker_count(count: usize) -> usize {
    #[cfg(test)]
    if let Some(cpus) = test_hooks::worker_cpus() {
        return os_worker_count_with_cpus(count, cpus);
    }

    os_worker_count_with_cpus(count, crate::workers::effective_cpus())
}

/// Generate `count` encoded RailID v4 values into a caller-provided buffer.
///
/// `output` must be exactly `count * 21` bytes. The day is sampled once from
/// the cached 100 ms wall-clock tick, so every ID in a batch carries the same
/// UTC day. The TPM profile remains fail-closed and never falls back to the OS
/// CSPRNG; TPM batches are serialized.
///
/// `count == 0` is a no-op and requires an empty `output`.
///
/// If a worker fails or panics, `output` may be only partially written. Fully
/// written 21-byte segments are well-formed; bytes in an unfinished segment
/// are not meaningful. Use [`generate_many_encoded`] when a failed batch must
/// not leave partial data behind: the allocating variant drops its buffer
/// instead of returning it. A worker panic is returned as
/// [`Error::WorkerFailure`] and is not rethrown.
///
/// # Errors
///
/// Returns [`Error::CapacityOverflow`] if `count * 21` overflows `usize`,
/// [`Error::InvalidLength`] when `output` is not exactly `count * 21` bytes,
/// [`Error::WorkerFailure`] when a worker panicked, and propagates timestamp
/// or entropy failures.
pub fn generate_many_encoded_into(
    count: usize,
    profile: Profile,
    output: &mut [u8],
) -> Result<(), Error> {
    let expected = encoded_length(count)?;
    if output.len() != expected {
        return Err(Error::InvalidLength);
    }
    if count == 0 {
        return Ok(());
    }

    let days = current_days()?;
    let mut source = SystemRandomSource;
    fill_encoded(count, profile, days, &mut source, output)
}

/// Generate `count` encoded RailID v4 values as one contiguous buffer.
///
/// This is the allocating counterpart of [`generate_many_encoded_into`].
/// The returned vector holds `count * 21` ASCII Base64URL bytes with no
/// separators. Unlike the `_into` form, a failure never exposes a partially
/// written buffer.
///
/// # Errors
///
/// See [`generate_many_encoded_into`]. Returns [`Error::CapacityOverflow`]
/// when the output buffer cannot be allocated.
pub fn generate_many_encoded(count: usize, profile: Profile) -> Result<Vec<u8>, Error> {
    let total = encoded_length(count)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(total)
        .map_err(|_| Error::CapacityOverflow)?;
    output.resize(total, 0);
    generate_many_encoded_into(count, profile, &mut output)?;
    Ok(output)
}

fn encoded_length(count: usize) -> Result<usize, Error> {
    count
        .checked_mul(ENCODED_LEN)
        .ok_or(Error::CapacityOverflow)
}

fn fill_encoded<S: RandomSource + ?Sized>(
    count: usize,
    profile: Profile,
    days: u32,
    source: &mut S,
    output: &mut [u8],
) -> Result<(), Error> {
    match profile {
        Profile::OsOnlyDegraded => fill_os_encoded(count, days, source, output),
        Profile::TpmHybrid => fill_tpm_encoded(count, days, source, output),
    }
}

/// Generate an OS-only batch, splitting it across scoped workers for large
/// batches (at least 64K IDs, up to one worker per 16K IDs). Small batches keep
/// the serial per-ID path.
fn fill_os_encoded<S: RandomSource + ?Sized>(
    count: usize,
    days: u32,
    source: &mut S,
    output: &mut [u8],
) -> Result<(), Error> {
    fill_os_encoded_split(count, os_worker_count(count), days, source, output)
}

/// Generate an OS-only batch with an explicit worker count.
///
/// `workers` is clamped to `1..=count`. Tests use this to exercise the
/// parallel path deterministically, independent of the host CPU count.
fn fill_os_encoded_split<S: RandomSource + ?Sized>(
    count: usize,
    workers: usize,
    days: u32,
    source: &mut S,
    output: &mut [u8],
) -> Result<(), Error> {
    // Checked so a count near `usize::MAX` cannot wrap in a debug build. The
    // public entry points reject that case before reaching this helper.
    debug_assert_eq!(count.checked_mul(ENCODED_LEN), Some(output.len()));

    let workers = workers.clamp(1, count.max(1));
    if workers <= 1 {
        return fill_serial(count, Profile::OsOnlyDegraded, days, source, output);
    }

    let chunk_ids = count.div_ceil(workers);
    let chunk_bytes = chunk_ids
        .checked_mul(ENCODED_LEN)
        .ok_or(Error::CapacityOverflow)?;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for (index, segment) in output.chunks_mut(chunk_bytes).enumerate() {
                handles.push(scope.spawn(move || fill_os_segment(index, days, segment)));
            }

            // Join every worker so an error in one segment does not leave the
            // others unjoined. Preserve the first error; a panic only becomes
            // `WorkerFailure` when no worker returned an error.
            let mut first_error = None;
            let mut panicked = false;
            for handle in handles {
                match handle.join() {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        if first_error.is_none() {
                            first_error = Some(error);
                        }
                    }
                    Err(_) => panicked = true,
                }
            }

            if let Some(error) = first_error {
                Err(error)
            } else if panicked {
                Err(Error::WorkerFailure)
            } else {
                Ok(())
            }
        })
    }));

    match outcome {
        Ok(result) => result,
        // `scope.spawn` panics when the OS refuses a thread (EAGAIN), and an
        // unexpected panic can surface while the scope unwinds. Contain both.
        Err(_) => Err(Error::WorkerFailure),
    }
}

/// Fill one contiguous worker segment. Each worker owns its OS source and never
/// samples the clock, so all segments share the batch day.
fn fill_os_segment(_index: usize, days: u32, segment: &mut [u8]) -> Result<(), Error> {
    #[cfg(test)]
    if test_hooks::panic_in_segment(_index) {
        panic!("injected v4 worker panic");
    }
    fill_os_segment_from(days, segment, &mut SystemRandomSource)
}

/// Fill one segment from an explicit source. Kept separate so tests can inject
/// a source that fails partway through a segment.
fn fill_os_segment_from<S: RandomSource + ?Sized>(
    days: u32,
    segment: &mut [u8],
    source: &mut S,
) -> Result<(), Error> {
    let mut random = [0u8; RANDOM_BYTES];
    for out in segment.chunks_exact_mut(ENCODED_LEN) {
        source.fill_os(&mut random).map_err(source_error)?;
        let id = Id126::from_parts(days, random)?;
        out.copy_from_slice(id.encode_array().as_bytes());
    }
    Ok(())
}

/// Fill a TPM-hybrid batch on the calling thread, reading up to
/// [`TPM_CHUNK_BYTES`] (four IDs) per TPM command.
///
/// The TPM read for a chunk completes before any OS bytes for that chunk are
/// acquired. A TPM failure therefore returns the mapped error with no OS-only
/// fallback and without consuming OS entropy for the failed chunk; only fully
/// written 21-byte segments precede the failure.
fn fill_tpm_encoded<S: RandomSource + ?Sized>(
    count: usize,
    days: u32,
    source: &mut S,
    output: &mut [u8],
) -> Result<(), Error> {
    // Checked so a count near `usize::MAX` cannot wrap in a debug build. The
    // public entry points reject that case before reaching this helper.
    debug_assert_eq!(count.checked_mul(ENCODED_LEN), Some(output.len()));

    let mut tpm = [0u8; TPM_CHUNK_BYTES];
    // Chunk boundaries follow the output, so the buffer stays contiguous and
    // 21-byte strided. The final chunk is short: `remaining * 13` bytes.
    for chunk in output.chunks_mut(TPM_CHUNK_IDS * ENCODED_LEN) {
        let chunk_ids = chunk.len() / ENCODED_LEN;
        let tpm_bytes = chunk_ids * RANDOM_BYTES;
        source
            .fill_tpm(&mut tpm[..tpm_bytes])
            .map_err(source_error)?;

        for (index, segment) in chunk.chunks_exact_mut(ENCODED_LEN).enumerate() {
            let start = index * RANDOM_BYTES;
            let mut random = [0u8; RANDOM_BYTES];
            random.copy_from_slice(&tpm[start..start + RANDOM_BYTES]);

            let mut os = [0u8; RANDOM_BYTES];
            source.fill_os(&mut os).map_err(source_error)?;
            for (value, mask) in random.iter_mut().zip(os) {
                *value ^= mask;
            }

            let id = Id126::from_parts(days, random)?;
            segment.copy_from_slice(id.encode_array().as_bytes());
        }
    }
    Ok(())
}

/// Fill a batch on the calling thread. Used for OS-only batches too small to
/// justify workers.
fn fill_serial<S: RandomSource + ?Sized>(
    count: usize,
    profile: Profile,
    days: u32,
    source: &mut S,
    output: &mut [u8],
) -> Result<(), Error> {
    // Checked so a count near `usize::MAX` cannot wrap in a debug build. The
    // public entry points reject that case before reaching this helper.
    debug_assert_eq!(count.checked_mul(ENCODED_LEN), Some(output.len()));

    for segment in output.chunks_exact_mut(ENCODED_LEN) {
        let id = Id126::generate_with_source(profile, days, source)?;
        segment.copy_from_slice(id.encode_array().as_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod test_hooks {
    //! Test-only injection points for panic and CPU policy coverage.

    use std::sync::atomic::{AtomicUsize, Ordering};

    const NO_PANIC: usize = usize::MAX;
    const HOST_CPUS: usize = 0;

    static PANIC_SEGMENT: AtomicUsize = AtomicUsize::new(NO_PANIC);
    static WORKER_CPUS: AtomicUsize = AtomicUsize::new(HOST_CPUS);

    pub(super) fn panic_in_segment(index: usize) -> bool {
        PANIC_SEGMENT.load(Ordering::Relaxed) == index
    }

    pub(super) fn set_panic_segment(index: Option<usize>) {
        PANIC_SEGMENT.store(index.unwrap_or(NO_PANIC), Ordering::Relaxed);
    }

    pub(super) fn worker_cpus() -> Option<usize> {
        match WORKER_CPUS.load(Ordering::Relaxed) {
            HOST_CPUS => None,
            cpus => Some(cpus),
        }
    }

    pub(super) fn set_worker_cpus(cpus: Option<usize>) {
        WORKER_CPUS.store(cpus.unwrap_or(HOST_CPUS), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4::generate::current_days;
    use crate::v4::id::TIMESTAMP_MAX;
    use crate::RailIdError;
    use std::collections::HashSet;
    use std::sync::Mutex;

    /// Serializes tests that deliberately spawn injected/forced workers. The
    /// panic hook is process-wide, so those tests must not overlap.
    static WORKER_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn worker_test_lock() -> std::sync::MutexGuard<'static, ()> {
        WORKER_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    struct UnavailableTpm;

    impl RandomSource for UnavailableTpm {
        fn fill_tpm(&mut self, _out: &mut [u8]) -> Result<(), RailIdError> {
            Err(RailIdError::TpmUnavailable)
        }

        fn fill_os(&mut self, _out: &mut [u8]) -> Result<(), RailIdError> {
            panic!("the OS CSPRNG must not be used after a TPM failure");
        }
    }

    #[test]
    fn zero_count_is_a_noop() {
        let mut empty = [];
        assert_eq!(
            generate_many_encoded_into(0, Profile::OsOnlyDegraded, &mut empty),
            Ok(())
        );
        assert_eq!(
            generate_many_encoded(0, Profile::OsOnlyDegraded).unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn zero_count_rejects_non_empty_output() {
        let mut output = [0u8; ENCODED_LEN];
        assert_eq!(
            generate_many_encoded_into(0, Profile::OsOnlyDegraded, &mut output),
            Err(Error::InvalidLength)
        );
    }

    #[test]
    fn output_length_must_be_exact() {
        let mut exact = [0u8; ENCODED_LEN];
        assert!(generate_many_encoded_into(1, Profile::OsOnlyDegraded, &mut exact).is_ok());

        let mut short = [0u8; ENCODED_LEN - 1];
        assert_eq!(
            generate_many_encoded_into(1, Profile::OsOnlyDegraded, &mut short),
            Err(Error::InvalidLength)
        );

        let mut long = [0u8; ENCODED_LEN + 1];
        assert_eq!(
            generate_many_encoded_into(1, Profile::OsOnlyDegraded, &mut long),
            Err(Error::InvalidLength)
        );
    }

    #[test]
    fn count_multiplication_overflow_is_rejected() {
        let mut empty = [];
        assert_eq!(
            generate_many_encoded_into(usize::MAX, Profile::OsOnlyDegraded, &mut empty),
            Err(Error::CapacityOverflow)
        );
        assert_eq!(
            generate_many_encoded(usize::MAX, Profile::OsOnlyDegraded),
            Err(Error::CapacityOverflow)
        );
    }

    #[test]
    fn batch_uses_a_twenty_one_byte_stride_and_round_trips() {
        const COUNT: usize = 16;
        let batch = generate_many_encoded(COUNT, Profile::OsOnlyDegraded).unwrap();
        assert_eq!(batch.len(), COUNT * ENCODED_LEN);

        let first_days =
            Id126::decode(std::str::from_utf8(&batch[..ENCODED_LEN]).expect("ASCII batch"))
                .unwrap()
                .timestamp_days();
        assert!(first_days <= TIMESTAMP_MAX);

        for (index, segment) in batch.chunks_exact(ENCODED_LEN).enumerate() {
            assert_eq!(segment.len(), ENCODED_LEN);
            let encoded = std::str::from_utf8(segment).expect("ASCII segment");
            let id = Id126::decode(encoded).unwrap();
            assert_eq!(id.encode_array().as_bytes(), segment);
            assert_eq!(id.timestamp_days(), first_days, "segment {index}");
        }
    }

    #[test]
    fn batch_is_unique() {
        const COUNT: usize = 256;
        let batch = generate_many_encoded(COUNT, Profile::OsOnlyDegraded).unwrap();
        let unique: HashSet<&[u8]> = batch.chunks_exact(ENCODED_LEN).collect();
        assert_eq!(unique.len(), COUNT);
    }

    fn assert_well_formed(batch: &[u8], count: usize) -> u32 {
        assert_eq!(batch.len(), count * ENCODED_LEN);
        let first_days =
            Id126::decode(std::str::from_utf8(&batch[..ENCODED_LEN]).expect("ASCII batch"))
                .unwrap()
                .timestamp_days();
        assert!(first_days <= TIMESTAMP_MAX);

        let mut unique = HashSet::with_capacity(count);
        for (index, segment) in batch.chunks_exact(ENCODED_LEN).enumerate() {
            assert_eq!(segment.len(), ENCODED_LEN, "segment {index}");
            let encoded = std::str::from_utf8(segment).expect("ASCII segment");
            let id = Id126::decode(encoded).unwrap();
            assert_eq!(id.encode_array().as_bytes(), segment, "segment {index}");
            assert_eq!(id.timestamp_days(), first_days, "segment {index}");
            assert!(unique.insert(segment), "duplicate segment {index}");
        }
        assert_eq!(unique.len(), count);
        first_days
    }

    #[test]
    fn os_worker_count_boundaries_are_host_independent() {
        // 64K gate, then min(cpus, count / 16K) with a floor of one worker.
        for &(count, cpus, expected) in &[
            (0, 12, 1),
            (65_535, 1, 1),
            (65_535, 2, 1),
            (65_535, 12, 1),
            (65_536, 0, 1),
            (65_536, 1, 1),
            (65_536, 2, 2),
            (65_536, 12, 4),
            (65_537, 1, 1),
            (65_537, 2, 2),
            (65_537, 12, 4),
            (70_001, 1, 1),
            (70_001, 2, 2),
            (70_001, 12, 4),
            (128_000, 1, 1),
            (128_000, 2, 2),
            (128_000, 12, 7),
            (1_000_000, 1, 1),
            (1_000_000, 2, 2),
            (1_000_000, 12, 12),
        ] {
            assert_eq!(
                os_worker_count_with_cpus(count, cpus),
                expected,
                "count={count} cpus={cpus}"
            );
        }
    }

    #[test]
    fn large_parallel_batch_is_well_formed_and_unique() {
        let _guard = worker_test_lock();
        // Crosses the 64K-ID parallel threshold. Force four workers so the
        // parallel path also runs on a 1-vCPU host.
        const COUNT: usize = 70_000;
        let workers = os_worker_count_with_cpus(COUNT, 4);
        assert!(workers > 1);

        let days = current_days().unwrap();
        let mut batch = vec![0u8; COUNT * ENCODED_LEN];
        fill_os_encoded_split(COUNT, workers, days, &mut SystemRandomSource, &mut batch).unwrap();

        assert_eq!(assert_well_formed(&batch, COUNT), days);
    }

    #[test]
    fn uneven_worker_chunks_keep_output_contiguous() {
        let _guard = worker_test_lock();
        let days = current_days().unwrap();
        for &(count, workers) in &[(65_537usize, 3usize), (70_001, 4), (200_003, 7)] {
            let chunk_ids = count.div_ceil(workers);
            let mut batch = vec![0u8; count * ENCODED_LEN];
            fill_os_encoded_split(count, workers, days, &mut SystemRandomSource, &mut batch)
                .unwrap();
            assert_eq!(assert_well_formed(&batch, count), days);

            // The whole request is consumed, with the remainder in a shorter
            // final chunk (no padding segments are written).
            let last = count - (workers - 1) * chunk_ids;
            assert!(last < chunk_ids, "count={count} last={last}");
        }
    }

    #[test]
    fn worker_panic_is_contained_and_reported() {
        let _guard = worker_test_lock();
        // Force the parallel path regardless of host CPUs.
        test_hooks::set_worker_cpus(Some(4));
        test_hooks::set_panic_segment(Some(1));
        const COUNT: usize = 65_536;
        let mut output = vec![0u8; COUNT * ENCODED_LEN];
        let result = generate_many_encoded_into(COUNT, Profile::OsOnlyDegraded, &mut output);
        test_hooks::set_panic_segment(None);
        test_hooks::set_worker_cpus(None);

        assert_eq!(result, Err(Error::WorkerFailure));
    }

    struct FailAfterSource {
        remaining: usize,
    }

    impl RandomSource for FailAfterSource {
        fn fill_tpm(&mut self, _out: &mut [u8]) -> Result<(), RailIdError> {
            Err(RailIdError::TpmUnavailable)
        }

        fn fill_os(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
            if self.remaining == 0 {
                return Err(RailIdError::OsRandomFailure);
            }
            self.remaining -= 1;
            out.fill(0x5A);
            Ok(())
        }
    }

    #[test]
    fn segment_source_failure_leaves_only_a_written_prefix() {
        const IDS: usize = 4;
        let mut segment = vec![0u8; IDS * ENCODED_LEN];
        let mut source = FailAfterSource { remaining: 2 };

        assert_eq!(
            fill_os_segment_from(0, &mut segment, &mut source),
            Err(Error::OsRandomFailure)
        );

        // The two completed IDs are well-formed; nothing after the failure
        // point is fabricated.
        for written in segment[..2 * ENCODED_LEN].chunks_exact(ENCODED_LEN) {
            let encoded = std::str::from_utf8(written).expect("ASCII segment");
            assert!(Id126::decode(encoded).is_ok());
        }
        assert!(segment[2 * ENCODED_LEN..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn large_public_batch_keeps_the_parallel_contract() {
        let _guard = worker_test_lock();
        if std::thread::available_parallelism().map_or(1, |cpus| cpus.get()) <= 1 {
            // The public policy correctly stays serial on a 1-vCPU host; the
            // forced-worker tests above cover the parallel path there.
            return;
        }

        const COUNT: usize = 70_000;
        let batch = generate_many_encoded(COUNT, Profile::OsOnlyDegraded).unwrap();
        assert_well_formed(&batch, COUNT);
    }

    #[test]
    fn tpm_profile_is_fail_closed() {
        let segments = [0u8; 2 * ENCODED_LEN];
        let mut source = UnavailableTpm;
        let mut output = segments;
        assert_eq!(
            fill_encoded(2, Profile::TpmHybrid, 0, &mut source, &mut output),
            Err(Error::TpmUnavailable)
        );
        assert_eq!(output, segments);
    }

    #[test]
    fn tpm_batch_is_fail_closed_across_multiple_worker_chunks() {
        // 70_000 would span several OS-only workers, but TPM work stays serial
        // and leaves the buffer untouched after the first failure.
        const COUNT: usize = 70_000;
        assert!(os_worker_count_with_cpus(COUNT, 4) > 1);

        let mut output = vec![0u8; COUNT * ENCODED_LEN];
        let mut source = UnavailableTpm;
        assert_eq!(
            fill_encoded(COUNT, Profile::TpmHybrid, 0, &mut source, &mut output),
            Err(Error::TpmUnavailable)
        );
        assert!(output.iter().all(|&byte| byte == 0));
    }

    /// Deterministic entropy source for the TPM batch tests.
    ///
    /// The TPM and OS halves use independent xorshift64* states, so neither
    /// stream repeats with a short period. Call counts and TPM read lengths are
    /// recorded so the batching contract can be asserted exactly.
    struct CounterSource {
        tpm_state: u64,
        os_state: u64,
        tpm_calls: usize,
        os_calls: usize,
        tpm_reads: Vec<usize>,
        fail_on_tpm_call: Option<usize>,
    }

    impl CounterSource {
        fn new() -> Self {
            Self {
                tpm_state: 0x9E37_79B9_7F4A_7C15,
                os_state: 0xD1B5_4A32_D192_ED03,
                tpm_calls: 0,
                os_calls: 0,
                tpm_reads: Vec::new(),
                fail_on_tpm_call: None,
            }
        }

        fn fill_stream(state: &mut u64, out: &mut [u8]) {
            for byte in out {
                *state ^= *state >> 12;
                *state ^= *state << 25;
                *state ^= *state >> 27;
                *byte = (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8;
            }
        }
    }

    impl RandomSource for CounterSource {
        fn fill_tpm(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
            self.tpm_calls += 1;
            self.tpm_reads.push(out.len());
            if self.fail_on_tpm_call == Some(self.tpm_calls) {
                return Err(RailIdError::TpmRandomFailure);
            }
            Self::fill_stream(&mut self.tpm_state, out);
            Ok(())
        }

        fn fill_os(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
            self.os_calls += 1;
            Self::fill_stream(&mut self.os_state, out);
            Ok(())
        }
    }

    #[test]
    fn tpm_batch_reads_four_ids_per_command() {
        for &count in &[1usize, 2, 3, 4, 5, 10, 1024] {
            const DAYS: u32 = 777;
            let mut source = CounterSource::new();
            let mut output = vec![0u8; count * ENCODED_LEN];
            fill_encoded(count, Profile::TpmHybrid, DAYS, &mut source, &mut output).unwrap();

            assert_eq!(
                source.tpm_calls,
                count.div_ceil(TPM_CHUNK_IDS),
                "count={count}"
            );
            assert_eq!(source.os_calls, count, "count={count}");
            assert_eq!(source.tpm_reads.len(), source.tpm_calls);
            for (index, &len) in source.tpm_reads.iter().enumerate() {
                let ids = if index + 1 == source.tpm_reads.len() {
                    count - index * TPM_CHUNK_IDS
                } else {
                    TPM_CHUNK_IDS
                };
                assert_eq!(len, ids * RANDOM_BYTES, "count={count} read={index}");
            }

            assert_eq!(assert_well_formed(&output, count), DAYS);
        }
    }

    #[test]
    fn tpm_batch_random_field_is_tpm_xor_os_masked() {
        const COUNT: usize = 10;
        const DAYS: u32 = 42;
        let mut source = CounterSource::new();
        let mut output = vec![0u8; COUNT * ENCODED_LEN];
        fill_tpm_encoded(COUNT, DAYS, &mut source, &mut output).unwrap();

        // Replay the same deterministic streams in the same call order and
        // check the per-ID XOR and the 102-bit mask.
        let mut replay = CounterSource::new();
        let mut tpm = [0u8; TPM_CHUNK_BYTES];
        let mut seen = 0;
        for chunk in output.chunks(TPM_CHUNK_IDS * ENCODED_LEN) {
            let ids = chunk.len() / ENCODED_LEN;
            replay.fill_tpm(&mut tpm[..ids * RANDOM_BYTES]).unwrap();
            for (index, segment) in chunk.chunks_exact(ENCODED_LEN).enumerate() {
                let mut os = [0u8; RANDOM_BYTES];
                replay.fill_os(&mut os).unwrap();

                let mut expected = [0u8; RANDOM_BYTES];
                for (offset, value) in expected.iter_mut().enumerate() {
                    let start = index * RANDOM_BYTES;
                    *value = tpm[start + offset] ^ os[offset];
                }
                expected[0] &= 0x3f;

                let id = Id126::decode(std::str::from_utf8(segment).unwrap()).unwrap();
                assert_eq!(id.timestamp_days(), DAYS);
                assert_eq!(id.random(), expected, "id {seen}");
                seen += 1;
            }
        }
        assert_eq!(seen, COUNT);
    }

    #[test]
    fn tpm_failure_skips_the_failed_chunk_os_bytes() {
        const COUNT: usize = 5;
        const DAYS: u32 = 3;
        for &fail_call in &[1usize, 2] {
            let mut source = CounterSource::new();
            source.fail_on_tpm_call = Some(fail_call);
            let mut output = vec![0u8; COUNT * ENCODED_LEN];

            assert_eq!(
                fill_encoded(COUNT, Profile::TpmHybrid, DAYS, &mut source, &mut output),
                Err(Error::TpmRandomFailure),
                "fail_call={fail_call}"
            );

            // No OS bytes are consumed for the failed (and later) chunks.
            let completed = (fail_call - 1) * TPM_CHUNK_IDS;
            assert_eq!(source.tpm_calls, fail_call, "fail_call={fail_call}");
            assert_eq!(source.os_calls, completed, "fail_call={fail_call}");

            for segment in output[..completed * ENCODED_LEN].chunks_exact(ENCODED_LEN) {
                let text = std::str::from_utf8(segment).unwrap();
                assert_eq!(Id126::decode(text).unwrap().timestamp_days(), DAYS);
            }
            assert!(
                output[completed * ENCODED_LEN..]
                    .iter()
                    .all(|&byte| byte == 0),
                "fail_call={fail_call}"
            );
        }
    }
}
