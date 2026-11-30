//! RailID v4 generation.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::v4::error::Error;
use crate::v4::id::{Id126, EPOCH_UNIX_MILLIS, RANDOM_BYTES, TIMESTAMP_MAX};
use crate::{Profile, RandomSource, SystemRandomSource};

/// 100 ms ticks in one UTC day.
const TICKS_PER_DAY: u64 = 86_400_000 / 100;
/// 100 ms ticks between the Unix epoch and the v4 epoch.
const EPOCH_TICKS: u64 = EPOCH_UNIX_MILLIS / 100;
/// Milliseconds in one UTC day.
const MILLIS_PER_DAY: u128 = 86_400_000;

impl Id126 {
    /// Generate a RailID v4 value with an explicitly selected profile.
    ///
    /// [`Profile::TpmHybrid`] is fail-closed: if the TPM cannot supply
    /// randomness, generation fails and the OS CSPRNG is not used as a
    /// fallback. [`Profile::OsOnlyDegraded`] is the explicit OS-only profile.
    ///
    /// The day is derived from the existing fork-safe 100 ms clock. The clock
    /// clamps its cached tick, so within a thread the UTC day never moves
    /// backwards.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TimestampOutOfRange`] before the v4 epoch or above the
    /// 24-bit day field, and the corresponding entropy error when the
    /// selected profile fails.
    pub fn generate(profile: Profile) -> Result<Self, Error> {
        let days = current_days()?;
        let mut source = SystemRandomSource;
        Self::generate_with_source(profile, days, &mut source)
    }

    /// Generate a RailID v4 value from the OS CSPRNG only.
    ///
    /// This is equivalent to `Id126::generate(Profile::OsOnlyDegraded)` and is
    /// an explicit, self-documenting escape hatch. It is not the TPM profile.
    ///
    /// # Errors
    ///
    /// See [`Id126::generate`].
    pub fn generate_os_only() -> Result<Self, Error> {
        let days = current_days()?;
        let mut source = SystemRandomSource;
        Self::generate_with_source(Profile::OsOnlyDegraded, days, &mut source)
    }

    /// Generate a RailID v4 value from an explicit day and entropy source.
    ///
    /// This entry point is intended for conformance tests and custom TPM
    /// transports. `random` is acquired from the requested profile and reduced
    /// to 102 bits by [`Id126::from_parts`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::TimestampOutOfRange`] when `days` exceeds
    /// [`TIMESTAMP_MAX`], or the error reported by the requested random
    /// source. The TPM profile never falls back to the OS CSPRNG.
    pub fn generate_with_source<S: RandomSource + ?Sized>(
        profile: Profile,
        days: u32,
        source: &mut S,
    ) -> Result<Self, Error> {
        if days > TIMESTAMP_MAX {
            return Err(Error::TimestampOutOfRange);
        }

        let mut random = [0u8; RANDOM_BYTES];
        match profile {
            Profile::TpmHybrid => {
                let mut tpm = [0u8; RANDOM_BYTES];
                source.fill_tpm(&mut tpm).map_err(source_error)?;
                source.fill_os(&mut random).map_err(source_error)?;
                for (value, mask) in random.iter_mut().zip(tpm) {
                    *value ^= mask;
                }
            }
            Profile::OsOnlyDegraded => {
                source.fill_os(&mut random).map_err(source_error)?;
            }
        }

        Self::from_parts(days, random)
    }

    /// Generate a RailID v4 value using a caller-supplied time.
    ///
    /// This bypasses the clock cache and is intended for tests and
    /// deterministic replay. The time is truncated to UTC whole days.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TimestampOutOfRange`] when `now` is before
    /// 2020-01-01T00:00:00Z or above the 24-bit day field, and propagates
    /// entropy failures.
    pub fn generate_with_time(profile: Profile, now: SystemTime) -> Result<Self, Error> {
        let days = days_from_system_time(now)?;
        let mut source = SystemRandomSource;
        Self::generate_with_source(profile, days, &mut source)
    }
}

/// Return the current UTC day count derived from the 100 ms clock.
pub(crate) fn current_days() -> Result<u32, Error> {
    let ticks = crate::clock::current_ticks().map_err(|_| Error::TimestampOutOfRange)?;
    days_from_ticks(ticks)
}

/// Convert 100 ms ticks since the Unix epoch to a day count.
pub(crate) fn days_from_ticks(ticks: u64) -> Result<u32, Error> {
    if ticks < EPOCH_TICKS {
        return Err(Error::TimestampOutOfRange);
    }

    let days = (ticks - EPOCH_TICKS) / TICKS_PER_DAY;
    if days > u64::from(TIMESTAMP_MAX) {
        return Err(Error::TimestampOutOfRange);
    }

    Ok(days as u32)
}

fn days_from_system_time(now: SystemTime) -> Result<u32, Error> {
    let millis = now
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::TimestampOutOfRange)?
        .as_millis();
    days_from_unix_millis(millis)
}

/// Convert Unix milliseconds to a day count since the v4 epoch.
pub(crate) fn days_from_unix_millis(millis: u128) -> Result<u32, Error> {
    if millis < u128::from(EPOCH_UNIX_MILLIS) {
        return Err(Error::TimestampOutOfRange);
    }

    let days = (millis - u128::from(EPOCH_UNIX_MILLIS)) / MILLIS_PER_DAY;
    if days > u128::from(TIMESTAMP_MAX) {
        return Err(Error::TimestampOutOfRange);
    }

    Ok(days as u32)
}

pub(crate) fn source_error(error: crate::RailIdError) -> Error {
    match error {
        crate::RailIdError::TpmUnavailable => Error::TpmUnavailable,
        crate::RailIdError::TpmRandomFailure => Error::TpmRandomFailure,
        crate::RailIdError::TimestampOutOfRange => Error::TimestampOutOfRange,
        // The v4 profile only maps OS failures to the remaining cases.
        _ => Error::OsRandomFailure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4::EPOCH_UNIX_SECONDS;
    use std::time::Duration;

    struct CountingSource {
        os: u8,
        tpm: u8,
        tpm_calls: usize,
        os_calls: usize,
    }

    impl CountingSource {
        fn new(os: u8, tpm: u8) -> Self {
            Self {
                os,
                tpm,
                tpm_calls: 0,
                os_calls: 0,
            }
        }
    }

    impl RandomSource for CountingSource {
        fn fill_tpm(&mut self, out: &mut [u8]) -> Result<(), crate::RailIdError> {
            self.tpm_calls += 1;
            out.fill(self.tpm);
            Ok(())
        }

        fn fill_os(&mut self, out: &mut [u8]) -> Result<(), crate::RailIdError> {
            self.os_calls += 1;
            out.fill(self.os);
            Ok(())
        }
    }

    struct UnavailableTpm;

    impl RandomSource for UnavailableTpm {
        fn fill_tpm(&mut self, _out: &mut [u8]) -> Result<(), crate::RailIdError> {
            Err(crate::RailIdError::TpmUnavailable)
        }

        fn fill_os(&mut self, _out: &mut [u8]) -> Result<(), crate::RailIdError> {
            panic!("the OS CSPRNG must not be used after a TPM failure");
        }
    }

    #[test]
    fn os_only_does_not_touch_the_tpm() {
        let mut source = CountingSource::new(0xAA, 0x55);
        let id = Id126::generate_with_source(Profile::OsOnlyDegraded, 0, &mut source).unwrap();
        assert_eq!(source.tpm_calls, 0);
        assert_eq!(source.os_calls, 1);
        assert_eq!(id.random()[0], 0x2A);
    }

    #[test]
    fn hybrid_xors_both_sources() {
        let mut source = CountingSource::new(0xAA, 0x55);
        let id = Id126::generate_with_source(Profile::TpmHybrid, 1, &mut source).unwrap();
        assert_eq!(source.tpm_calls, 1);
        assert_eq!(source.os_calls, 1);
        assert_eq!(id.encode(), "AAAB_________________");
        let mut expected = [0xFFu8; RANDOM_BYTES];
        expected[0] = 0x3F;
        assert_eq!(id.random(), expected);
    }

    #[test]
    fn tpm_profile_is_fail_closed() {
        let mut source = UnavailableTpm;
        assert_eq!(
            Id126::generate_with_source(Profile::TpmHybrid, 0, &mut source),
            Err(Error::TpmUnavailable)
        );
    }

    #[test]
    fn generation_rejects_out_of_range_days() {
        let mut source = CountingSource::new(0xAA, 0x55);
        assert_eq!(
            Id126::generate_with_source(Profile::TpmHybrid, TIMESTAMP_MAX + 1, &mut source),
            Err(Error::TimestampOutOfRange)
        );
        assert_eq!(source.tpm_calls, 0);
        assert_eq!(source.os_calls, 0);
    }

    #[test]
    fn unix_millis_are_truncated_to_utc_days() {
        let epoch = u128::from(EPOCH_UNIX_MILLIS);
        assert_eq!(
            days_from_unix_millis(epoch - 1),
            Err(Error::TimestampOutOfRange)
        );
        assert_eq!(days_from_unix_millis(epoch), Ok(0));
        assert_eq!(days_from_unix_millis(epoch + 86_399_999), Ok(0));
        assert_eq!(days_from_unix_millis(epoch + 86_400_000), Ok(1));
        assert_eq!(days_from_unix_millis(epoch + 2 * 86_400_000), Ok(2));

        let max = epoch + u128::from(TIMESTAMP_MAX) * 86_400_000;
        assert_eq!(days_from_unix_millis(max), Ok(TIMESTAMP_MAX));
        assert_eq!(
            days_from_unix_millis(max + 86_400_000),
            Err(Error::TimestampOutOfRange)
        );
    }

    #[test]
    fn ticks_are_truncated_to_utc_days() {
        assert_eq!(
            days_from_ticks(EPOCH_TICKS - 1),
            Err(Error::TimestampOutOfRange)
        );
        assert_eq!(days_from_ticks(EPOCH_TICKS), Ok(0));
        assert_eq!(days_from_ticks(EPOCH_TICKS + TICKS_PER_DAY - 1), Ok(0));
        assert_eq!(days_from_ticks(EPOCH_TICKS + TICKS_PER_DAY), Ok(1));
    }

    #[test]
    fn time_before_the_epoch_is_rejected() {
        let before = UNIX_EPOCH + Duration::from_secs(1_577_836_799);
        assert_eq!(
            Id126::generate_with_time(Profile::TpmHybrid, before),
            Err(Error::TimestampOutOfRange)
        );

        let exact = UNIX_EPOCH + Duration::from_secs(EPOCH_UNIX_SECONDS);
        let id = Id126::generate_with_time(Profile::OsOnlyDegraded, exact).unwrap();
        assert_eq!(id.timestamp_days(), 0);
    }

    #[test]
    fn generation_days_are_monotonic_within_a_thread() {
        let first = current_days().unwrap();
        let second = current_days().unwrap();
        assert!(second >= first);
    }
}
