//! Errors returned by RailID v2 operations.

use core::fmt;

/// Errors that can occur while building a v2 format, generating, or decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The format parameters violate the v2 specification.
    InvalidFormat,
    /// The encoded input has the wrong length.
    InvalidLength,
    /// The input contains a character outside the Base64URL alphabet or `=`.
    InvalidAlphabet,
    /// The input has non-zero padding bits.
    InvalidPadding,
    /// The input is structurally valid but not the canonical spelling.
    NonCanonical,
    /// A timestamp is before the epoch or does not fit the field.
    TimestampOutOfRange,
    /// The system clock could not be read.
    ClockError,
    /// No usable TPM 2.0 device or transport was available.
    TpmUnavailable,
    /// The TPM was reached but did not provide the requested bytes.
    TpmRandomFailure,
    /// The operating system CSPRNG failed.
    OsRandomFailure,
    /// A requested batch size cannot be represented in memory.
    CapacityOverflow,
    /// Timestamp arithmetic exceeded the supported integer width.
    Overflow,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidFormat => "invalid v2 format parameters",
            Self::InvalidLength => "encoded length does not match the format",
            Self::InvalidAlphabet => "invalid unpadded Base64URL character",
            Self::InvalidPadding => "non-zero padding bits",
            Self::NonCanonical => "non-canonical encoding",
            Self::TimestampOutOfRange => "timestamp does not fit the field",
            Self::ClockError => "system clock is unavailable",
            Self::TpmUnavailable => "TPM 2.0 is unavailable",
            Self::TpmRandomFailure => "TPM 2.0 random generation failed",
            Self::OsRandomFailure => "operating system CSPRNG failed",
            Self::CapacityOverflow => "requested ID batch is too large",
            Self::Overflow => "timestamp arithmetic overflow",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for Error {}

impl From<crate::RailIdError> for Error {
    fn from(error: crate::RailIdError) -> Self {
        match error {
            crate::RailIdError::TimestampOutOfRange => Self::TimestampOutOfRange,
            crate::RailIdError::TpmUnavailable => Self::TpmUnavailable,
            crate::RailIdError::TpmRandomFailure => Self::TpmRandomFailure,
            crate::RailIdError::OsRandomFailure => Self::OsRandomFailure,
            crate::RailIdError::CapacityOverflow => Self::CapacityOverflow,
            // The v1 encoding errors cannot be produced by the v2 paths.
            _ => Self::InvalidFormat,
        }
    }
}
