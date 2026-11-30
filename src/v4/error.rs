//! Errors returned by RailID v4 operations.

use core::fmt;

/// Errors that can occur while generating or decoding a v4 [`Id126`].
///
/// [`Id126`]: crate::v4::Id126
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The timestamp is before 2020-01-01 or does not fit the 24-bit day field.
    TimestampOutOfRange,
    /// The encoded input is not exactly 21 characters long.
    InvalidLength,
    /// The input is not canonical unpadded Base64URL.
    InvalidEncoding,
    /// A requested batch size cannot be represented in memory.
    CapacityOverflow,
    /// The operating system CSPRNG failed.
    OsRandomFailure,
    /// No usable TPM 2.0 device or TSS transport was available.
    TpmUnavailable,
    /// The TPM was reached but did not provide random bytes.
    TpmRandomFailure,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::TimestampOutOfRange => "timestamp is outside the 24-bit day range",
            Self::InvalidLength => "RailID v4 must be exactly 21 characters",
            Self::InvalidEncoding => "invalid unpadded Base64URL encoding",
            Self::CapacityOverflow => "requested RailID v4 batch is too large",
            Self::OsRandomFailure => "operating system CSPRNG failed",
            Self::TpmUnavailable => "TPM 2.0 is unavailable",
            Self::TpmRandomFailure => "TPM 2.0 random generation failed",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for Error {}
