//! RailID v5: timestamp-less 192-bit and 126-bit identifiers.
//!
//! Both formats are entirely random. They have no timestamp field, read no
//! clock, and provide no creation-time ordering. They are wire-identical to the
//! equivalent v2 values (custom 192-bit with no timestamp, and the `B126`
//! preset) but use dedicated types and a direct generation path.
//!
//! ```text
//! v5-192: 192 random bits | 24 bytes | 32 Base64URL characters
//! v5-126: 126 random bits | 16 bytes (bottom two bits zero) | 21 characters
//! ```
//!
//! Encoded strings are **not** self-describing: a v5-192 value is
//! indistinguishable by shape from a v1 value, and a v5-126 value from a v4
//! value. Decode with the intended type, and store an external format tag when
//! values of different formats share a field.
//!
//! ```rust
//! use railid::v5::{Id126, Id192};
//!
//! let id = Id192::from_parts([0u8; 24]);
//! assert_eq!(id.encode(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
//! assert_eq!(Id192::decode(&id.encode()).unwrap(), id);
//!
//! let id = Id126::from_parts([0xFFu8; 16]);
//! assert_eq!(id.encode(), "_____________________");
//! ```

mod batch;
mod error;
mod generate;
mod id;

pub use batch::{
    for_each_many_126_encoded, for_each_many_192_encoded, generate_many_126_encoded,
    generate_many_126_encoded_into, generate_many_126_strings, generate_many_192_encoded,
    generate_many_192_encoded_into, generate_many_192_strings,
};
pub use error::Error;
pub use id::{EncodedId126, EncodedId192, Id126, Id192};
