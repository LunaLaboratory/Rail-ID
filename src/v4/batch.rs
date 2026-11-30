//! Batch generation for the native 126-bit v4 format.
//!
//! Each batch samples the UTC day once and uses one entropy source for every
//! ID. The encoded output is contiguous: `count` segments of exactly
//! [`ENCODED_LEN`] ASCII Base64URL bytes with no separators.
//!
//! Large OS-only batches (at least 64K IDs) are split across scoped worker
//! threads, using up to one worker per 16K IDs and bounded by
//! [`crate::bulk_worker_count`]. Smaller OS-only batches stay sequential, and
//! the TPM profile always stays serialized because the TPM is a single device
//! and must remain fail-closed.

use crate::v4::error::Error;
use crate::v4::generate::{current_days, source_error};
use crate::v4::id::{Id126, ENCODED_LEN, RANDOM_BYTES};
use crate::{Profile, RandomSource, SystemRandomSource};

// v4-specific: avoid thread-startup regressions on medium batches.
const V4_PARALLEL_MIN_IDS: usize = 64 * 1024;
const V4_MIN_IDS_PER_WORKER: usize = 16 * 1024;

fn os_worker_count(count: usize) -> usize {
    if count < V4_PARALLEL_MIN_IDS {
        return 1;
    }
    let by_work = count / V4_MIN_IDS_PER_WORKER;
    crate::bulk_worker_count(count).min(by_work).max(1)
}

/// Generate `count` encoded RailID v4 values into a caller-provided buffer.
///
/// `output` must be exactly `count * 21` bytes. The day is sampled once from
/// the existing fork-safe clock, so every ID in a batch carries the same UTC
/// day. The TPM profile remains fail-closed and never falls back to the OS
/// CSPRNG; TPM batches are serialized.
///
/// `count == 0` is a no-op and requires an empty `output`.
///
/// If a worker fails, `output` may be only partially written. Use
/// [`generate_many_encoded`] when a failed batch must not leave partial data
/// behind: the allocating variant drops its buffer instead of returning it.
///
/// # Errors
///
/// Returns [`Error::CapacityOverflow`] if `count * 21` overflows `usize`,
/// [`Error::InvalidLength`] when `output` is not exactly `count * 21` bytes,
/// and propagates timestamp or entropy failures.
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
        Profile::TpmHybrid => fill_serial(count, profile, days, source, output),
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
    debug_assert_eq!(output.len(), count * ENCODED_LEN);

    let workers = os_worker_count(count);
    if workers <= 1 {
        return fill_serial(count, Profile::OsOnlyDegraded, days, source, output);
    }

    let chunk_ids = count.div_ceil(workers);
    let chunk_bytes = chunk_ids
        .checked_mul(ENCODED_LEN)
        .ok_or(Error::CapacityOverflow)?;
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for segment in output.chunks_mut(chunk_bytes) {
            handles.push(scope.spawn(move || fill_os_segment(days, segment)));
        }

        for handle in handles {
            match handle.join() {
                Ok(result) => result?,
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
        Ok(())
    })
}

/// Fill one contiguous worker segment. Each worker owns its OS source and never
/// samples the clock, so all segments share the batch day.
fn fill_os_segment(days: u32, segment: &mut [u8]) -> Result<(), Error> {
    let mut source = SystemRandomSource;
    let mut random = [0u8; RANDOM_BYTES];
    for out in segment.chunks_exact_mut(ENCODED_LEN) {
        source.fill_os(&mut random).map_err(source_error)?;
        let id = Id126::from_parts(days, random)?;
        out.copy_from_slice(id.encode_array().as_bytes());
    }
    Ok(())
}

/// Fill a batch on the calling thread. Used for every TPM batch and for OS-only
/// batches too small to justify workers.
fn fill_serial<S: RandomSource + ?Sized>(
    count: usize,
    profile: Profile,
    days: u32,
    source: &mut S,
    output: &mut [u8],
) -> Result<(), Error> {
    debug_assert_eq!(output.len(), count * ENCODED_LEN);

    for segment in output.chunks_exact_mut(ENCODED_LEN) {
        let id = Id126::generate_with_source(profile, days, source)?;
        segment.copy_from_slice(id.encode_array().as_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4::id::TIMESTAMP_MAX;
    use crate::RailIdError;
    use std::collections::HashSet;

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

    #[test]
    fn os_worker_count_avoids_over_threading_medium_batches() {
        assert_eq!(os_worker_count(32_000), 1);
        assert!(os_worker_count(64 * 1024) > 1);

        let workers = os_worker_count(1_000_000);
        assert!(workers > 1);
        assert!(workers <= crate::bulk_worker_count(1_000_000));
    }

    #[test]
    fn large_parallel_batch_is_well_formed_and_unique() {
        // Crosses the 64K-ID parallel threshold.
        const COUNT: usize = 70_000;
        assert!(os_worker_count(COUNT) > 1);

        let batch = generate_many_encoded(COUNT, Profile::OsOnlyDegraded).unwrap();
        assert_eq!(batch.len(), COUNT * ENCODED_LEN);

        let first_days =
            Id126::decode(std::str::from_utf8(&batch[..ENCODED_LEN]).expect("ASCII batch"))
                .unwrap()
                .timestamp_days();

        let mut unique = HashSet::with_capacity(COUNT);
        for (index, segment) in batch.chunks_exact(ENCODED_LEN).enumerate() {
            assert_eq!(segment.len(), ENCODED_LEN, "segment {index}");
            let encoded = std::str::from_utf8(segment).expect("ASCII segment");
            let id = Id126::decode(encoded).unwrap();
            assert_eq!(id.encode_array().as_bytes(), segment, "segment {index}");
            assert_eq!(id.timestamp_days(), first_days, "segment {index}");
            assert!(unique.insert(segment), "duplicate segment {index}");
        }
        assert_eq!(unique.len(), COUNT);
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
        assert!(os_worker_count(COUNT) > 1);

        let mut output = vec![0u8; COUNT * ENCODED_LEN];
        let mut source = UnavailableTpm;
        assert_eq!(
            fill_encoded(COUNT, Profile::TpmHybrid, 0, &mut source, &mut output),
            Err(Error::TpmUnavailable)
        );
        assert!(output.iter().all(|&byte| byte == 0));
    }
}
