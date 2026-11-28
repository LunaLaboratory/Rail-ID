//! RailID v2 generation.

use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::v2::error::Error;
use crate::v2::format::{Format, Preset, Tick, EPOCH_UNIX_US};
use crate::v2::id::Id;
use crate::{Profile, RandomSource, SystemRandomSource};

thread_local! {
    /// Per-tick monotonic floor: `(fork generation, ticks)` for each
    /// [`Tick::ALL`](crate::v2::Tick::ALL) index.
    static LAST_TICKS: Cell<[(u64, u64); 7]> = const { Cell::new([(0, 0); 7]) };
}

/// Generate a v2 value with the standard TPM hybrid profile.
///
/// # Errors
///
/// Returns a timestamp error when the clock cannot be represented, and the
/// corresponding entropy error when the TPM or OS CSPRNG fails.
pub fn generate(format: &Format) -> Result<Id, Error> {
    generate_with_profile(format, Profile::TpmHybrid)
}

/// Generate a v2 value with an explicit entropy profile.
///
/// # Errors
///
/// See [`generate`].
pub fn generate_with_profile(format: &Format, profile: Profile) -> Result<Id, Error> {
    let ticks = if format.has_timestamp() {
        let tick = format.tick().ok_or(Error::InvalidFormat)?;
        let now_us = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::TimestampOutOfRange)?
            .as_micros();
        Some(monotonic_ticks(tick, now_us, format.timestamp_bits())?)
    } else {
        None
    };

    let mut source = SystemRandomSource;
    generate_with_source_and_profile(format, profile, ticks, &mut source)
}

/// Generate a preset and encode it without constructing an [`Id`] or
/// [`EncodedId`](crate::v2::EncodedId).
///
/// This is a low-level fast path for adapters that already know the preset and
/// only need the canonical string bytes. Prefer [`generate`].
///
/// `BYTES` is the binary length and `CHARS` the encoded length:
/// `B32 = (4, 6)`, `B64 = (8, 11)`, `B126 = (16, 21)`, `B192 = (24, 32)`,
/// `B256 = (32, 43)`, `B512 = (64, 86)`.
///
/// # Errors
///
/// See [`generate`].
#[doc(hidden)]
pub fn generate_encoded_preset<const BYTES: usize, const CHARS: usize>(
    preset: Preset,
    profile: Profile,
) -> Result<[u8; CHARS], Error> {
    let format = Format::preset(preset);
    let total_bits = usize::from(format.total_bits());
    debug_assert_eq!(total_bits.div_ceil(8), BYTES);
    debug_assert_eq!(total_bits.div_ceil(6), CHARS);

    let ticks = if format.has_timestamp() {
        let tick = format.tick().ok_or(Error::InvalidFormat)?;
        let now_us = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::TimestampOutOfRange)?
            .as_micros();
        Some(monotonic_ticks(tick, now_us, format.timestamp_bits())?)
    } else {
        None
    };

    let mut source = SystemRandomSource;
    let mut bytes = [0u8; BYTES];
    crate::v2::id::assemble_from_source(&mut bytes, &format, ticks, profile, &mut source)?;
    Ok(crate::v2::id::encode_fixed::<CHARS>(&bytes, total_bits))
}

/// Generate a v2 value using a caller-supplied time.
///
/// This bypasses the monotonic tick cache and is intended for tests and
/// deterministic replay.
///
/// # Errors
///
/// Returns [`Error::TimestampOutOfRange`] when `now` is before the v2 epoch or
/// does not fit the timestamp field.
pub fn generate_with_time(format: &Format, profile: Profile, now: SystemTime) -> Result<Id, Error> {
    let now_us = now
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::TimestampOutOfRange)?
        .as_micros();
    let ticks = if format.has_timestamp() {
        let tick = format.tick().ok_or(Error::InvalidFormat)?;
        Some(ticks_from_us(tick, now_us, format.timestamp_bits())?)
    } else {
        None
    };

    let mut source = SystemRandomSource;
    generate_with_source_and_profile(format, profile, ticks, &mut source)
}

/// Generate a v2 value with the standard profile from a custom entropy source.
///
/// # Errors
///
/// See [`generate_with_source_and_profile`].
pub fn generate_with_source<S: RandomSource + ?Sized>(
    format: &Format,
    ticks: Option<u64>,
    source: &mut S,
) -> Result<Id, Error> {
    generate_with_source_and_profile(format, Profile::TpmHybrid, ticks, source)
}

/// Generate a v2 value from a custom entropy source.
///
/// `ticks` must be `Some` exactly when the format has a timestamp.
///
/// # Errors
///
/// Returns [`Error::InvalidFormat`] for a mismatch between `ticks` and the
/// format, and propagates entropy and timestamp failures.
pub fn generate_with_source_and_profile<S: RandomSource + ?Sized>(
    format: &Format,
    profile: Profile,
    ticks: Option<u64>,
    source: &mut S,
) -> Result<Id, Error> {
    Id::from_source(format, ticks, profile, source)
}

fn ticks_from_us(tick: Tick, now_us: u128, bits: u8) -> Result<u64, Error> {
    if now_us < EPOCH_UNIX_US {
        return Err(Error::TimestampOutOfRange);
    }
    let ticks = (now_us - EPOCH_UNIX_US) / u128::from(tick.tick_us());
    if bits < 64 && ticks >= (1u128 << bits) {
        return Err(Error::TimestampOutOfRange);
    }
    if ticks > u128::from(u64::MAX) {
        return Err(Error::TimestampOutOfRange);
    }
    Ok(ticks as u64)
}

fn monotonic_ticks(tick: Tick, now_us: u128, bits: u8) -> Result<u64, Error> {
    let ticks = ticks_from_us(tick, now_us, bits)?;
    let generation = crate::fork::generation();
    let index = usize::from(tick.index());
    Ok(LAST_TICKS.with(|slots| {
        let mut values = slots.get();
        let (last_generation, last_ticks) = values[index];
        let value = if last_generation == generation {
            ticks.max(last_ticks)
        } else {
            ticks
        };
        values[index] = (generation, value);
        slots.set(values);
        value
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v2::format::{Preset, TimeSelection, TimeSpec};
    use crate::RailIdError;

    struct CountingSource {
        os: u8,
        tpm: u8,
        tpm_calls: usize,
    }

    impl RandomSource for CountingSource {
        fn fill_tpm(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
            self.tpm_calls += 1;
            out.fill(self.tpm);
            Ok(())
        }

        fn fill_os(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
            out.fill(self.os);
            Ok(())
        }
    }

    #[test]
    fn os_only_does_not_touch_the_tpm() {
        let format = Format::preset(Preset::B192);
        let mut source = CountingSource {
            os: 0xAA,
            tpm: 0x55,
            tpm_calls: 0,
        };
        let id = generate_with_source_and_profile(
            &format,
            Profile::OsOnlyDegraded,
            Some(0),
            &mut source,
        )
        .unwrap();
        assert_eq!(source.tpm_calls, 0);
        assert_eq!(id.encode().len(), 32);
    }

    #[test]
    fn hybrid_xors_both_sources() {
        let format = Format::preset(Preset::B126);
        let mut source = CountingSource {
            os: 0xAA,
            tpm: 0x55,
            tpm_calls: 0,
        };
        let id = generate_with_source(&format, None, &mut source).unwrap();
        assert_eq!(source.tpm_calls, 1);
        assert_eq!(id.random_hex(), format!("{}{}", "3f", "ff".repeat(15)));
    }

    #[test]
    fn direct_source_matches_from_parts_across_formats() {
        let formats = [
            Format::preset(Preset::B32),
            Format::preset(Preset::B64),
            Format::preset(Preset::B126),
            Format::preset(Preset::B192),
            Format::preset(Preset::B256),
            Format::preset(Preset::B512),
            Format::force(200, TimeSelection::Default).unwrap(),
            Format::force(1024, TimeSelection::Default).unwrap(),
        ];

        for format in formats {
            let ticks = format.has_timestamp().then_some(7);
            let random = vec![0xFFu8; usize::from(format.random_bits()).div_ceil(8)];
            let expected = Id::from_parts(&format, ticks, &random).unwrap();

            let mut source = CountingSource {
                os: 0xA5,
                tpm: 0x5A,
                tpm_calls: 0,
            };
            let actual =
                generate_with_source_and_profile(&format, Profile::TpmHybrid, ticks, &mut source)
                    .unwrap();

            assert_eq!(
                actual.as_bytes(),
                expected.as_bytes(),
                "direct fill differs for {} bits",
                format.total_bits()
            );
            assert_eq!(source.tpm_calls, 1);
        }
    }

    #[test]
    fn encoded_preset_round_trips() {
        fn check<const BYTES: usize, const CHARS: usize>(preset: Preset) {
            let bytes =
                generate_encoded_preset::<BYTES, CHARS>(preset, Profile::OsOnlyDegraded).unwrap();
            let format = Format::preset(preset);
            let text = core::str::from_utf8(&bytes).unwrap();
            assert_eq!(text.len(), format.encoded_len());
            let id = Id::decode(&format, text).unwrap();
            assert_eq!(id.bits(), format.total_bits());
        }

        check::<4, 6>(Preset::B32);
        check::<8, 11>(Preset::B64);
        check::<16, 21>(Preset::B126);
        check::<24, 32>(Preset::B192);
        check::<32, 43>(Preset::B256);
        check::<64, 86>(Preset::B512);
    }

    #[test]
    fn deterministic_time_produces_the_expected_tick() {
        let format = Format::preset(Preset::B192);
        let now = UNIX_EPOCH + std::time::Duration::from_micros(EPOCH_UNIX_US as u64 + 250_000);
        let id = generate_with_time(&format, Profile::OsOnlyDegraded, now).unwrap();
        assert_eq!(id.timestamp_ticks(), Some(2));
        assert_eq!(id.timestamp_ms(), Some(1_577_836_800_200));
    }

    #[test]
    fn before_epoch_is_rejected() {
        let format = Format::preset(Preset::B192);
        let now = UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        assert_eq!(
            generate_with_time(&format, Profile::TpmHybrid, now),
            Err(Error::TimestampOutOfRange)
        );
    }

    #[test]
    fn no_timestamp_ignores_the_clock() {
        let format = Format::force(200, TimeSelection::None).unwrap();
        let mut source = CountingSource {
            os: 0x11,
            tpm: 0x22,
            tpm_calls: 0,
        };
        let id = generate_with_source(&format, None, &mut source).unwrap();
        assert_eq!(id.timestamp_ticks(), None);
        assert_eq!(id.bits(), 200);
    }

    #[test]
    fn decoupled_timestamp_width_is_honored() {
        let format = Format::force(
            192,
            TimeSelection::Specified(TimeSpec::new(Tick::Millis1, 42)),
        )
        .unwrap();
        let mut source = CountingSource {
            os: 0x00,
            tpm: 0x00,
            tpm_calls: 0,
        };
        let id = generate_with_source(&format, Some(1), &mut source).unwrap();
        assert_eq!(id.timestamp_bits(), 42);
        assert_eq!(id.random_bits(), 150);
        assert_eq!(id.timestamp_ticks(), Some(1));
    }

    #[test]
    fn monotonic_floor_is_per_tick() {
        let epoch = EPOCH_UNIX_US;
        let first = monotonic_ticks(Tick::Millis100, epoch + 1_000_000_000, 44).unwrap();
        assert_eq!(first, 10_000);

        // A different tick keeps its own floor and does not disturb 100 ms.
        let _ = monotonic_ticks(Tick::Millis1, epoch + 1_000, 52).unwrap();

        let second = monotonic_ticks(Tick::Millis100, epoch + 500_000_000, 44).unwrap();
        assert_eq!(second, first);
    }
}
