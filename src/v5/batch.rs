//! Batch generation for the timestamp-less v5 formats.
//!
//! All IDs in a batch are independent random values. Large OS-only batches are
//! split across scoped workers using the shared CPU cap
//! ([`crate::workers::effective_cpus`], affinity, cgroup quota, and
//! `RAILID_MAX_WORKERS`); small batches and all TPM batches stay on the calling
//! thread. TPM reads are serialized and staged before OS bytes are consumed,
//! so a TPM failure never falls back to OS-only randomness.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::v5::error::Error;
use crate::v5::generate::source_error;
use crate::{Profile, RandomSource, SystemRandomSource};

/// Batches smaller than this stay serial to avoid thread-startup cost.
const PARALLEL_MIN_IDS: usize = 64 * 1024;
/// One worker per this many IDs (a lower bound on worker count).
const IDS_PER_WORKER: usize = 16 * 1024;

fn os_worker_count_with_cpus(count: usize, cpus: usize) -> usize {
    if count < PARALLEL_MIN_IDS {
        return 1;
    }
    (count / IDS_PER_WORKER).clamp(1, cpus.max(1))
}

fn os_worker_count(count: usize) -> usize {
    #[cfg(test)]
    if let Some(cpus) = test_hooks::worker_cpus() {
        return os_worker_count_with_cpus(count, cpus);
    }
    os_worker_count_with_cpus(count, crate::workers::effective_cpus())
}

fn encoded_length(count: usize, encoded_len: usize) -> Result<usize, Error> {
    count
        .checked_mul(encoded_len)
        .ok_or(Error::CapacityOverflow)
}

/// Run `fill` over a contiguous output buffer, optionally in scoped workers.
fn fill_parallel<F>(
    count: usize,
    segment_len: usize,
    output: &mut [u8],
    fill: F,
) -> Result<(), Error>
where
    F: Fn(&mut [u8]) -> Result<(), Error> + Sync,
{
    let workers = os_worker_count(count).clamp(1, count.max(1));
    if workers == 1 {
        return fill(output);
    }

    let chunk_len = segment_len * (count / workers + usize::from(count % workers != 0));
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for segment in output.chunks_mut(chunk_len) {
                handles.push(scope.spawn(|| fill(segment)));
            }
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
        Err(_) => Err(Error::WorkerFailure),
    }
}

macro_rules! batch_for_width {
    (
        $suffix:literal,
        $id:ty,
        $encoded_len:expr,
        $random_len:expr,
        $tpm_chunk_ids:expr,
        $gen_into:ident,
        $gen:ident,
        $strings:ident,
        $visit:ident,
        $fill_os:ident,
        $fill_tpm:ident
    ) => {
        #[doc = concat!("Generate `count` v5-", stringify!($suffix), " IDs into a caller-owned buffer.")]
        ///
        /// `output` must be exactly `count` times the encoded width. A failure
        /// may leave a partially written prefix; use the allocating variant
        /// when partial data must not escape.
        pub fn $gen_into(
            count: usize,
            profile: Profile,
            output: &mut [u8],
        ) -> Result<(), Error> {
            let expected = encoded_length(count, $encoded_len)?;
            if output.len() != expected {
                return Err(Error::InvalidLength);
            }
            if count == 0 {
                return Ok(());
            }

            match profile {
                Profile::OsOnlyDegraded => fill_parallel(count, $encoded_len, output, |segment| {
                    let mut source = SystemRandomSource;
                    $fill_os::<SystemRandomSource>(segment, &mut source)
                }),
                Profile::TpmHybrid => {
                    let mut source = SystemRandomSource;
                    $fill_tpm(count, &mut source, output)
                }
            }
        }

        #[doc = concat!("Generate `count` v5-", stringify!($suffix), " IDs as one contiguous buffer.")]
        pub fn $gen(count: usize, profile: Profile) -> Result<Vec<u8>, Error> {
            let total = encoded_length(count, $encoded_len)?;
            let mut output = Vec::new();
            output
                .try_reserve_exact(total)
                .map_err(|_| Error::CapacityOverflow)?;
            output.resize(total, 0);
            $gen_into(count, profile, &mut output)?;
            Ok(output)
        }

        #[doc = concat!("Generate `count` v5-", stringify!($suffix), " IDs as strings.")]
        pub fn $strings(count: usize, profile: Profile) -> Result<Vec<String>, Error> {
            let encoded = $gen(count, profile)?;
            Ok(encoded
                .chunks_exact($encoded_len)
                .map(|segment| {
                    std::str::from_utf8(segment)
                        .expect("RailID v5 encoding is ASCII")
                        .to_owned()
                })
                .collect())
        }

        #[doc = concat!("Visit `count` v5-", stringify!($suffix), " encoded IDs without allocating a batch.")]
        pub fn $visit<F>(count: usize, profile: Profile, mut visit: F) -> Result<(), Error>
        where
            F: FnMut(&[u8]),
        {
            let encoded = $gen(count, profile)?;
            for segment in encoded.chunks_exact($encoded_len) {
                visit(segment);
            }
            Ok(())
        }

        fn $fill_os<S: RandomSource + ?Sized>(
            segment: &mut [u8],
            source: &mut S,
        ) -> Result<(), Error> {
            let mut random = [0u8; $random_len];
            for out in segment.chunks_exact_mut($encoded_len) {
                source.fill_os(&mut random).map_err(source_error)?;
                let id = <$id>::from_parts(random);
                out.copy_from_slice(id.encode_array().as_bytes());
            }
            Ok(())
        }

        fn $fill_tpm<S: RandomSource + ?Sized>(
            count: usize,
            source: &mut S,
            output: &mut [u8],
        ) -> Result<(), Error> {
            debug_assert_eq!(count.checked_mul($encoded_len), Some(output.len()));
            let mut tpm = [0u8; $tpm_chunk_ids * $random_len];
            for chunk in output.chunks_mut($tpm_chunk_ids * $encoded_len) {
                let chunk_ids = chunk.len() / $encoded_len;
                let tpm_bytes = chunk_ids * $random_len;
                source
                    .fill_tpm(&mut tpm[..tpm_bytes])
                    .map_err(source_error)?;

                for (index, segment) in chunk.chunks_exact_mut($encoded_len).enumerate() {
                    let start = index * $random_len;
                    let mut random = [0u8; $random_len];
                    random.copy_from_slice(&tpm[start..start + $random_len]);
                    let mut os = [0u8; $random_len];
                    source.fill_os(&mut os).map_err(source_error)?;
                    for (value, mask) in random.iter_mut().zip(os) {
                        *value ^= mask;
                    }
                    let id = <$id>::from_parts(random);
                    segment.copy_from_slice(id.encode_array().as_bytes());
                }
            }
            Ok(())
        }
    };
}

batch_for_width!(
    192,
    crate::v5::Id192,
    32,
    24,
    2,
    generate_many_192_encoded_into,
    generate_many_192_encoded,
    generate_many_192_strings,
    for_each_many_192_encoded,
    fill_os_segment_192,
    fill_tpm_encoded_192
);
batch_for_width!(
    126,
    crate::v5::Id126,
    21,
    16,
    4,
    generate_many_126_encoded_into,
    generate_many_126_encoded,
    generate_many_126_strings,
    for_each_many_126_encoded,
    fill_os_segment_126,
    fill_tpm_encoded_126
);

#[cfg(test)]
mod test_hooks {
    use std::cell::Cell;

    thread_local! {
        static CPUS: Cell<Option<usize>> = const { Cell::new(None) };
    }

    pub fn worker_cpus() -> Option<usize> {
        CPUS.with(|cell| cell.get())
    }

    pub fn set_worker_cpus(cpus: usize) {
        CPUS.with(|cell| cell.set(Some(cpus)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v5::{Id126, Id192};

    #[test]
    fn worker_policy_respects_cpu_and_size_caps() {
        assert_eq!(os_worker_count_with_cpus(1024, 8), 1);
        assert_eq!(os_worker_count_with_cpus(64 * 1024, 8), 4);
        assert_eq!(os_worker_count_with_cpus(1_000_000, 1), 1);
        assert_eq!(os_worker_count_with_cpus(1_000_000, 12), 12);
    }

    #[test]
    fn batch_outputs_are_contiguous_and_well_formed() {
        for count in [0usize, 1, 7, 1024] {
            let batch = generate_many_192_encoded(count, Profile::OsOnlyDegraded).expect("batch");
            assert_eq!(batch.len(), count * 32);
            for segment in batch.chunks_exact(32) {
                let text = std::str::from_utf8(segment).expect("ascii");
                let id = Id192::decode(text).expect("valid v5-192");
                assert_eq!(id.encode_array().as_bytes(), segment);
            }
        }

        let batch = generate_many_126_encoded(512, Profile::OsOnlyDegraded).expect("batch");
        assert_eq!(batch.len(), 512 * 21);
        for segment in batch.chunks_exact(21) {
            let text = std::str::from_utf8(segment).expect("ascii");
            let id = Id126::decode(text).expect("valid v5-126");
            assert_eq!(id.encode_array().as_bytes(), segment);
        }
    }

    #[test]
    fn generating_into_validates_the_buffer() {
        let mut short = [0u8; 31];
        assert_eq!(
            generate_many_192_encoded_into(1, Profile::OsOnlyDegraded, &mut short),
            Err(Error::InvalidLength)
        );
        let mut good = [0u8; 64];
        assert_eq!(
            generate_many_192_encoded_into(2, Profile::OsOnlyDegraded, &mut good),
            Ok(())
        );
    }

    #[test]
    fn parallel_and_serial_batches_are_well_formed() {
        test_hooks::set_worker_cpus(4);
        let parallel =
            generate_many_192_encoded(64 * 1024, Profile::OsOnlyDegraded).expect("parallel");
        test_hooks::set_worker_cpus(1);
        let serial = generate_many_192_encoded(64 * 1024, Profile::OsOnlyDegraded).expect("serial");
        assert_eq!(parallel.len(), serial.len());
        for segment in parallel.chunks_exact(32) {
            Id192::decode(std::str::from_utf8(segment).expect("ascii")).expect("valid ID");
        }
    }

    #[test]
    fn strings_and_visitors_work() {
        let strings = generate_many_192_strings(8, Profile::OsOnlyDegraded).expect("strings");
        assert_eq!(strings.len(), 8);
        for text in &strings {
            assert_eq!(text.len(), 32);
            assert_eq!(Id192::decode(text).expect("decode").encode(), *text);
        }

        let mut seen = 0usize;
        for_each_many_192_encoded(16, Profile::OsOnlyDegraded, |_| seen += 1).expect("visit");
        assert_eq!(seen, 16);
    }
}
