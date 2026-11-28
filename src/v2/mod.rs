//! RailID v2: variable-length identifiers with an optional timestamp.
//!
//! A v2 format is described by [`Format`], which is either a fixed [`Preset`]
//! or a custom format built through [`Format::force`]. The total length is
//! configurable from 16 to 1024 bits, and the timestamp field is optional.
//!
//! The format is not encoded in the value: generation and decoding must use
//! the same [`Format`].
//!
//! ```
//! use railid::v2::{Format, Preset};
//!
//! let format = Format::preset(Preset::B192);
//! assert_eq!(format.total_bits(), 192);
//! assert_eq!(format.timestamp_bits(), 44);
//! assert_eq!(format.random_bits(), 148);
//! ```

mod bulk;
mod error;
mod format;
mod generate;
mod id;

pub use bulk::{
    generate_many_encoded, generate_many_encoded_into, generate_many_strings, EncodedBatch,
};
pub use error::Error;
pub use format::{
    default_time_for, Format, Preset, Tick, TimeSelection, TimeSpec, Warning, WarningCode,
    EPOCH_UNIX_US, MAX_TIMESTAMP_BITS, MAX_TOTAL_BITS, MIN_RECOMMENDED_RANDOM_BITS, MIN_TOTAL_BITS,
};
pub use generate::{
    generate, generate_encoded_preset, generate_with_profile, generate_with_source,
    generate_with_source_and_profile, generate_with_time,
};
pub use id::{decode, EncodedId, Id, MAX_BITS, MAX_BYTES, MAX_ENCODED_LEN};
