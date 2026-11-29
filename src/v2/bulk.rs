//! v2 batch generation and contiguous encoded batches.

use std::str;

use super::error::Error;
use super::format::{Format, Preset};
use super::generate::{current_ticks, generate_with_source_and_profile};
use super::id::{assemble_from_source, encode_into};
use crate::{Profile, SystemRandomSource, BULK_MIN_IDS_PER_WORKER};

/// A contiguous batch of encoded v2 values.
///
/// Every entry has the same [`encoded_len`](Self::encoded_len) because all
/// values in a batch share one [`Format`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedBatch {
    data: Vec<u8>,
    encoded_len: u8,
}

impl EncodedBatch {
    fn new(data: Vec<u8>, encoded_len: u8) -> Self {
        debug_assert!(
            encoded_len > 0 && data.len() % usize::from(encoded_len) == 0,
            "encoded batch must be a whole number of values"
        );
        Self { data, encoded_len }
    }

    /// Number of IDs in the batch.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len() / usize::from(self.encoded_len)
    }

    /// Whether the batch contains no IDs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Encoded length of one ID in bytes.
    #[must_use]
    pub fn encoded_len(&self) -> usize {
        usize::from(self.encoded_len)
    }

    /// Borrow the contiguous encoded bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    /// Borrow one encoded value.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&str> {
        let start = index.checked_mul(self.encoded_len())?;
        let end = start.checked_add(self.encoded_len())?;
        let bytes = self.data.get(start..end)?;
        Some(str::from_utf8(bytes).expect("v2 encoding is ASCII"))
    }

    /// Iterate over the encoded values.
    pub fn iter(&self) -> impl Iterator<Item = &str> + '_ {
        self.data
            .chunks_exact(self.encoded_len())
            .map(|value| str::from_utf8(value).expect("v2 encoding is ASCII"))
    }

    /// Consume the batch and return its contiguous bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}

/// Generate `count` encoded v2 values into one contiguous batch.
///
/// The OS-only profile splits the output into disjoint segments and generates
/// them in parallel. The TPM hybrid profile is serialized by the TPM device.
///
/// # Errors
///
/// Returns [`Error::CapacityOverflow`] when `count * encoded_len` cannot be
/// allocated, and propagates timestamp or entropy failures.
pub fn generate_many_encoded(
    format: &Format,
    count: usize,
    profile: Profile,
) -> Result<EncodedBatch, Error> {
    let encoded_len = u8::try_from(format.encoded_len()).map_err(|_| Error::InvalidFormat)?;
    if count == 0 {
        return Ok(EncodedBatch::new(Vec::new(), encoded_len));
    }

    let total_bytes = count
        .checked_mul(usize::from(encoded_len))
        .ok_or(Error::CapacityOverflow)?;
    let mut data = zeroed_vec(total_bytes)?;
    generate_many_encoded_into(format, count, profile, &mut data)?;

    Ok(EncodedBatch::new(data, encoded_len))
}

/// Generate `count` encoded v2 values into a caller-provided buffer.
///
/// `data` must be exactly `count * format.encoded_len()` bytes. This is the
/// allocation-free counterpart of [`generate_many_encoded`]; every byte is
/// overwritten.
///
/// # Errors
///
/// Returns [`Error::CapacityOverflow`] for a length or multiplication mismatch,
/// and propagates timestamp or entropy failures.
pub fn generate_many_encoded_into(
    format: &Format,
    count: usize,
    profile: Profile,
    data: &mut [u8],
) -> Result<(), Error> {
    let encoded_len = u8::try_from(format.encoded_len()).map_err(|_| Error::InvalidFormat)?;
    let expected = count
        .checked_mul(usize::from(encoded_len))
        .ok_or(Error::CapacityOverflow)?;
    if data.len() != expected {
        return Err(Error::CapacityOverflow);
    }
    if count == 0 {
        return Ok(());
    }

    match profile {
        Profile::OsOnlyDegraded => fill_parallel(format, encoded_len, data),
        Profile::TpmHybrid => fill_segment(format, encoded_len, data, profile),
    }
}

/// Generate `count` encoded v2 values as owned strings.
///
/// # Errors
///
/// See [`generate_many_encoded`].
pub fn generate_many_strings(
    format: &Format,
    count: usize,
    profile: Profile,
) -> Result<Vec<String>, Error> {
    let batch = generate_many_encoded(format, count, profile)?;
    let mut values = Vec::new();
    values
        .try_reserve_exact(batch.len())
        .map_err(|_| Error::CapacityOverflow)?;
    for value in batch.iter() {
        values.push(value.to_owned());
    }
    Ok(values)
}

fn zeroed_vec(count: usize) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    data.try_reserve_exact(count)
        .map_err(|_| Error::CapacityOverflow)?;
    data.resize(count, 0);
    Ok(data)
}

fn worker_count(count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let cpus = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .max(1);
    (count / BULK_MIN_IDS_PER_WORKER).max(1).min(cpus)
}

fn fill_parallel(format: &Format, encoded_len: u8, data: &mut [u8]) -> Result<(), Error> {
    if let Some(preset) = preset_of(format) {
        return match preset {
            Preset::B32 => fill_parallel_with(data, encoded_len, &|segment| {
                fill_preset_segment::<4, 6>(format, segment, Profile::OsOnlyDegraded)
            }),
            Preset::B64 => fill_parallel_with(data, encoded_len, &|segment| {
                fill_preset_segment::<8, 11>(format, segment, Profile::OsOnlyDegraded)
            }),
            Preset::B126 => fill_parallel_with(data, encoded_len, &|segment| {
                fill_preset_segment::<16, 21>(format, segment, Profile::OsOnlyDegraded)
            }),
            Preset::B192 => fill_parallel_with(data, encoded_len, &|segment| {
                fill_preset_segment::<24, 32>(format, segment, Profile::OsOnlyDegraded)
            }),
            Preset::B256 => fill_parallel_with(data, encoded_len, &|segment| {
                fill_preset_segment::<32, 43>(format, segment, Profile::OsOnlyDegraded)
            }),
            Preset::B512 => fill_parallel_with(data, encoded_len, &|segment| {
                fill_preset_segment::<64, 86>(format, segment, Profile::OsOnlyDegraded)
            }),
        };
    }

    fill_parallel_with(data, encoded_len, &|segment| {
        fill_segment(format, encoded_len, segment, Profile::OsOnlyDegraded)
    })
}

fn fill_parallel_with<F>(data: &mut [u8], encoded_len: u8, fill: &F) -> Result<(), Error>
where
    F: Fn(&mut [u8]) -> Result<(), Error> + Sync,
{
    let count = data.len() / usize::from(encoded_len);
    let workers = worker_count(count);
    if workers <= 1 {
        return fill(data);
    }

    let chunk_ids = count.div_ceil(workers);
    let chunk_bytes = chunk_ids
        .checked_mul(usize::from(encoded_len))
        .ok_or(Error::CapacityOverflow)?;
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for segment in data.chunks_mut(chunk_bytes) {
            handles.push(scope.spawn(move || fill(segment)));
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

fn preset_of(format: &Format) -> Option<Preset> {
    let preset = Preset::from_bits(format.total_bits())?;
    let default = preset.default_time();
    let bits = default.map_or(0, |time| time.bits);
    let tick = default.map(|time| time.tick);
    (format.timestamp_bits() == bits && format.tick() == tick).then_some(preset)
}

fn timestamp_interval(format: &Format, profile: Profile) -> Option<usize> {
    format.tick().map(|tick| {
        if profile.is_degraded() {
            usize::try_from((tick.tick_us() / 10).max(1)).unwrap_or(usize::MAX)
        } else {
            // TPM calls are milliseconds long; sample the clock per ID.
            1
        }
    })
}

fn fill_segment(
    format: &Format,
    encoded_len: u8,
    segment: &mut [u8],
    profile: Profile,
) -> Result<(), Error> {
    // Sample the timestamp once per group. The interval assumes each ID takes
    // less than 10 us; it keeps the sample within one tick on the supported
    // platforms while avoiding a realtime clock read per ID.
    let tick = format.tick();
    let interval = timestamp_interval(format, profile);
    let mut ticks = None;
    let mut remaining = 0usize;
    let mut source = SystemRandomSource;

    for value in segment.chunks_exact_mut(usize::from(encoded_len)) {
        if let (Some(tick), Some(interval)) = (tick, interval) {
            if remaining == 0 {
                ticks = Some(current_ticks(tick, format.timestamp_bits())?);
                remaining = interval;
            }
            remaining -= 1;
        }

        let id = generate_with_source_and_profile(format, profile, ticks, &mut source)?;
        id.encode_into(value);
    }
    Ok(())
}

fn fill_preset_segment<const BYTES: usize, const CHARS: usize>(
    format: &Format,
    segment: &mut [u8],
    profile: Profile,
) -> Result<(), Error> {
    let total_bits = usize::from(format.total_bits());
    debug_assert_eq!(total_bits.div_ceil(8), BYTES);
    debug_assert_eq!(total_bits.div_ceil(6), CHARS);
    debug_assert_eq!(segment.len() % CHARS, 0);

    let tick = format.tick();
    let interval = timestamp_interval(format, profile);
    let mut ticks = None;
    let mut remaining = 0usize;
    let mut source = SystemRandomSource;
    // Every preset fills all significant bytes on each pass: timestamp bytes
    // are copied, random bytes are filled, and the trailing partial byte is
    // masked. Reuse the buffer instead of zeroing BYTES per ID.
    let mut bytes = [0u8; BYTES];

    for value in segment.chunks_exact_mut(CHARS) {
        if let (Some(tick), Some(interval)) = (tick, interval) {
            if remaining == 0 {
                ticks = Some(current_ticks(tick, format.timestamp_bits())?);
                remaining = interval;
            }
            remaining -= 1;
        }

        assemble_from_source(&mut bytes, format, ticks, profile, &mut source)?;
        let written = encode_into(&bytes, total_bits, value);
        debug_assert_eq!(written, CHARS);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v2::id::decode;
    use crate::v2::{Preset, TimeSelection};

    #[test]
    fn encoded_batches_round_trip() {
        let formats = [
            Format::preset(Preset::B32),
            Format::preset(Preset::B192),
            Format::preset(Preset::B512),
            Format::force(128, TimeSelection::Default).unwrap(),
            Format::force(200, TimeSelection::None).unwrap(),
        ];

        for format in formats {
            let batch = generate_many_encoded(&format, 257, Profile::OsOnlyDegraded).unwrap();
            assert_eq!(batch.len(), 257);
            assert_eq!(batch.encoded_len(), format.encoded_len());
            assert_eq!(batch.as_bytes().len(), 257 * format.encoded_len());
            for index in 0..batch.len() {
                let value = batch.get(index).unwrap();
                let id = decode(&format, value).unwrap();
                assert_eq!(usize::from(id.bits()), usize::from(format.total_bits()));
            }
        }
    }

    #[test]
    fn string_batches_have_the_expected_shape() {
        let format = Format::preset(Preset::B126);
        let values = generate_many_strings(&format, 64, Profile::OsOnlyDegraded).unwrap();
        assert_eq!(values.len(), 64);
        for value in values {
            assert_eq!(value.len(), format.encoded_len());
            decode(&format, &value).unwrap();
        }
    }

    #[test]
    fn empty_batches_keep_the_stride() {
        let format = Format::preset(Preset::B192);
        let batch = generate_many_encoded(&format, 0, Profile::OsOnlyDegraded).unwrap();
        assert!(batch.is_empty());
        assert_eq!(batch.encoded_len(), 32);
        assert!(batch.as_bytes().is_empty());
    }
}
