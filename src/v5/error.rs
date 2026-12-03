//! Errors returned by RailID v5 operations.

use core::fmt;

/// Errors that can occur while generating or decoding a v5 identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The encoded input is not exactly 32 or 21 characters long.
    InvalidLength,
    /// The input is not canonical unpadded Base64URL.
    InvalidEncoding,
    /// A requested batch size cannot be represented in memory.
    CapacityOverflow,
    /// A batch worker thread panicked while generating output.
    WorkerFailure,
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
            Self::InvalidLength => "RailID v5 must be exactly 32 or 21 characters",
            Self::InvalidEncoding => "invalid unpadded Base64URL encoding",
            Self::CapacityOverflow => "requested RailID v5 batch is too large",
            Self::WorkerFailure => "a RailID v5 batch worker panicked",
            Self::OsRandomFailure => "operating system CSPRNG failed",
            Self::TpmUnavailable => "TPM 2.0 is unavailable",
            Self::TpmRandomFailure => "TPM 2.0 random generation failed",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for Error {}
