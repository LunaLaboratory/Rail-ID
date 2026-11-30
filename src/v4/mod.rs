//! RailID v4: native 126-bit identifiers.
//!
//! A v4 value is exactly 126 bits and encodes to 21 characters of unpadded
//! Base64URL. The binary layout is a 24-bit count of UTC days since
//! 2020-01-01T00:00:00Z followed by 102 bits from a CSPRNG:
//!
//! ```text
//! 24-bit days | 102-bit random
//! ```
//!
//! Storage is a 16-byte value right-aligned to 126 bits, so the two most
//! significant bits of the first byte are always zero. The random field is
//! returned as 13 bytes right-aligned to 102 bits, so the two most significant
//! bits of its first byte are always zero.
//!
//! The timestamp has one-day resolution. Generation derives the day from the
//! cached 100 ms wall-clock tick, which keeps a monotonic floor while the cache
//! persists (the floor is process/thread-local). A backwards clock step does
//! not move the day backwards in that window, but v4 makes no cross-process
//! monotonic guarantee. The full 24-bit range is reachable because the 42-bit
//! v1 tick limit is not applied to the v4 day path. Generation before the v4
//! epoch or above the 24-bit range fails with [`Error::TimestampOutOfRange`]
//! instead of clamping.
//!
//! The default [`Profile::TpmHybrid`] profile is fail-closed: if the TPM cannot
//! provide randomness, generation fails and there is no OS-only fallback.
//! [`Profile::OsOnlyDegraded`] is available only as an explicit opt-in.
//!
//! ```
//! use railid::v4::Id126;
//!
//! let id = Id126::from_parts(0, [0u8; 13]).expect("valid parts");
//! assert_eq!(id.encode(), "AAAAAAAAAAAAAAAAAAAAA");
//! assert_eq!(id.timestamp_unix_seconds(), 1_577_836_800);
//! ```
//!
//! [`Profile::TpmHybrid`]: crate::Profile::TpmHybrid
//! [`Profile::OsOnlyDegraded`]: crate::Profile::OsOnlyDegraded

mod batch;
mod error;
mod generate;
mod id;

pub use batch::{generate_many_encoded, generate_many_encoded_into};
pub use error::Error;
pub use id::{
    decode, EncodedId126, Id126, BINARY_LEN, BITS, ENCODED_LEN, EPOCH_UNIX_MILLIS,
    EPOCH_UNIX_SECONDS, RANDOM_BITS, RANDOM_BYTES, TIMESTAMP_BITS, TIMESTAMP_MAX,
};
