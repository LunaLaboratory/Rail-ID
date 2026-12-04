//! RailID v5 generation.
//!
//! Neither format reads a clock. The value is the selected random source's
//! output, optionally XORed with TPM bytes, reduced to the format width. The
//! TPM profile is fail-closed: a TPM failure never falls back to OS randomness.

use crate::v5::error::Error;
use crate::v5::id::{Id126, Id192};
use crate::{Profile, RandomSource, SystemRandomSource};

impl Id192 {
    /// Generate a v5-192 value with an explicitly selected profile.
    ///
    /// # Errors
    ///
    /// Returns the entropy error reported by the selected source.
    #[inline]
    pub fn generate(profile: Profile) -> Result<Self, Error> {
        let mut source = SystemRandomSource;
        Self::generate_with_source(profile, &mut source)
    }

    /// Generate a v5-192 value from the OS CSPRNG only.
    ///
    /// This is an explicit opt-in, not a fallback.
    ///
    /// # Errors
    ///
    /// See [`Id192::generate`].
    #[inline]
    pub fn generate_os_only() -> Result<Self, Error> {
        Self::generate(Profile::OsOnlyDegraded)
    }

    /// Generate a v5-192 value from an explicit entropy source.
    ///
    /// Intended for conformance tests and custom TPM transports.
    ///
    /// # Errors
    ///
    /// Returns the error reported by the requested source. The TPM profile
    /// never falls back to the OS CSPRNG.
    pub fn generate_with_source<S: RandomSource + ?Sized>(
        profile: Profile,
        source: &mut S,
    ) -> Result<Self, Error> {
        let mut random = [0u8; Self::BINARY_LEN];
        match profile {
            Profile::TpmHybrid => {
                let mut tpm = [0u8; Self::BINARY_LEN];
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
        Ok(Self::from_random(random))
    }
}

impl Id126 {
    /// Generate a v5-126 value with an explicitly selected profile.
    ///
    /// # Errors
    ///
    /// Returns the entropy error reported by the selected source.
    #[inline]
    pub fn generate(profile: Profile) -> Result<Self, Error> {
        let mut source = SystemRandomSource;
        Self::generate_with_source(profile, &mut source)
    }

    /// Generate a v5-126 value from the OS CSPRNG only.
    ///
    /// This is an explicit opt-in, not a fallback.
    ///
    /// # Errors
    ///
    /// See [`Id126::generate`].
    #[inline]
    pub fn generate_os_only() -> Result<Self, Error> {
        Self::generate(Profile::OsOnlyDegraded)
    }

    /// Generate a v5-126 value from an explicit entropy source.
    ///
    /// The two trailing bits of the 16-byte value are masked by
    /// [`Id126::from_parts`].
    ///
    /// # Errors
    ///
    /// Returns the error reported by the requested source. The TPM profile
    /// never falls back to the OS CSPRNG.
    pub fn generate_with_source<S: RandomSource + ?Sized>(
        profile: Profile,
        source: &mut S,
    ) -> Result<Self, Error> {
        let mut random = [0u8; Self::BINARY_LEN];
        match profile {
            Profile::TpmHybrid => {
                let mut tpm = [0u8; Self::BINARY_LEN];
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
        Ok(Self::from_parts(random))
    }
}

pub(crate) fn source_error(error: crate::RailIdError) -> Error {
    match error {
        crate::RailIdError::TpmUnavailable => Error::TpmUnavailable,
        crate::RailIdError::TpmRandomFailure => Error::TpmRandomFailure,
        _ => Error::OsRandomFailure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn os_only_never_touches_the_tpm() {
        let mut source = CountingSource::new(0xAA, 0x55);
        let id = Id192::generate_with_source(Profile::OsOnlyDegraded, &mut source).unwrap();
        assert_eq!(source.tpm_calls, 0);
        assert_eq!(source.os_calls, 1);
        assert_eq!(id.random(), [0xAAu8; 24]);
    }

    #[test]
    fn hybrid_xors_both_sources_for_both_widths() {
        let mut source = CountingSource::new(0xAA, 0x55);
        let id = Id192::generate_with_source(Profile::TpmHybrid, &mut source).unwrap();
        assert_eq!(source.tpm_calls, 1);
        assert_eq!(source.os_calls, 1);
        assert_eq!(id.random(), [0xFFu8; 24]);

        let mut source = CountingSource::new(0xAA, 0x55);
        let id = Id126::generate_with_source(Profile::TpmHybrid, &mut source).unwrap();
        assert_eq!(source.tpm_calls, 1);
        assert_eq!(source.os_calls, 1);
        let mut expected = [0xFFu8; 16];
        expected[15] = 0xFC;
        assert_eq!(id.random(), expected);
    }

    #[test]
    fn tpm_profile_is_fail_closed() {
        let mut source = UnavailableTpm;
        assert_eq!(
            Id192::generate_with_source(Profile::TpmHybrid, &mut source),
            Err(Error::TpmUnavailable)
        );
        let mut source = UnavailableTpm;
        assert_eq!(
            Id126::generate_with_source(Profile::TpmHybrid, &mut source),
            Err(Error::TpmUnavailable)
        );
    }

    #[test]
    fn os_only_generation_produces_distinct_values() {
        let first = Id192::generate_os_only().unwrap();
        let second = Id192::generate_os_only().unwrap();
        assert_ne!(first, second);
        let first = Id126::generate_os_only().unwrap();
        let second = Id126::generate_os_only().unwrap();
        assert_ne!(first, second);
    }
}
