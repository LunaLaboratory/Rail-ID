//! Binary layout, encoding, and decoding for the two RailID v5 formats.
//!
//! Both formats are entirely random: there is no timestamp field, no clock
//! read, and no creation-time ordering. The values are wire-identical to the
//! equivalent v2 values (custom 192-bit with no timestamp, and the `B126`
//! preset). v5 provides dedicated types and a fast path instead of v2's
//! generic format objects.

use core::fmt;
use core::ops::Deref;
use core::str::FromStr;

use crate::v5::error::Error;

/// Base64URL alphabet, unpadded.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Significant bits of the 126-bit value, left-aligned as in v2 `B126`.
const MASK126: u128 = u128::MAX << 2;

/// A fixed-size 32-character encoding of an [`Id192`].
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodedId192([u8; 32]);

impl EncodedId192 {
    /// Borrow the encoded value as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // Every byte comes from ALPHABET, which is ASCII.
        core::str::from_utf8(&self.0).expect("RailID v5 encoding is ASCII")
    }

    /// Borrow the raw encoded bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for EncodedId192 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Debug for EncodedId192 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "EncodedId192({})", self.as_str())
    }
}

impl AsRef<str> for EncodedId192 {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Deref for EncodedId192 {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

/// A 192-bit RailID v5 identifier: 192 random bits, 24 bytes, 32 characters.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id192([u8; 24]);

impl Id192 {
    /// Number of random bits.
    pub const BITS: usize = 192;
    /// Length of the binary representation in bytes.
    pub const BINARY_LEN: usize = 24;
    /// Length of the encoded representation in characters.
    pub const ENCODED_LEN: usize = 32;

    /// Assemble a value from 24 random bytes.
    #[must_use]
    pub const fn from_parts(random: [u8; Self::BINARY_LEN]) -> Self {
        Self(random)
    }

    /// Return the 24-byte binary representation.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; Self::BINARY_LEN] {
        self.0
    }

    /// Borrow the 24-byte binary representation.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; Self::BINARY_LEN] {
        &self.0
    }

    /// Return the 192 random bits as 24 big-endian bytes.
    #[must_use]
    pub const fn random(&self) -> [u8; Self::BINARY_LEN] {
        self.0
    }

    /// Encode as a stack-allocated 32-character unpadded Base64URL value.
    #[must_use]
    pub fn encode_array(&self) -> EncodedId192 {
        let mut output = [0u8; Self::ENCODED_LEN];
        for (index, byte) in output.iter_mut().enumerate() {
            *byte = ALPHABET[sextet_from_bytes(&self.0, index)];
        }
        EncodedId192(output)
    }

    /// Encode into a destination of at least 32 bytes.
    ///
    /// # Panics
    ///
    /// Panics if `output` is shorter than 32 bytes.
    pub fn encode_into(&self, output: &mut [u8]) {
        assert!(
            output.len() >= Self::ENCODED_LEN,
            "output buffer must be at least 32 bytes"
        );
        let encoded = self.encode_array();
        output[..Self::ENCODED_LEN].copy_from_slice(encoded.as_bytes());
    }

    /// Encode as 32-character unpadded Base64URL.
    #[must_use]
    pub fn encode(&self) -> String {
        self.encode_array().as_str().to_owned()
    }

    /// Decode a 32-character unpadded Base64URL v5-192 value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidLength`] unless the input is exactly 32 bytes,
    /// and [`Error::InvalidEncoding`] for characters outside the Base64URL
    /// alphabet or a non-canonical spelling.
    pub fn decode(input: &str) -> Result<Self, Error> {
        if input.len() != Self::ENCODED_LEN {
            return Err(Error::InvalidLength);
        }

        let mut bytes = [0u8; Self::BINARY_LEN];
        let mut accumulator = 0u64;
        let mut available = 0u32;
        let mut position = 0usize;
        for byte in input.bytes() {
            accumulator = (accumulator << 6) | u64::from(decode_sextet(byte)?);
            available += 6;
            if available >= 8 {
                available -= 8;
                bytes[position] = (accumulator >> available) as u8;
                position += 1;
                // Keep only the unconsumed low bits; the six-bit groups must
                // never accumulate beyond 64 bits.
                accumulator &= (1u64 << available) - 1;
            }
        }

        let id = Self(bytes);
        // 32 characters are exactly 192 bits, so every valid spelling is
        // canonical. The comparison keeps that property explicit.
        if id.encode_array().as_str() != input {
            return Err(Error::InvalidEncoding);
        }
        Ok(id)
    }
}

/// A fixed-size 21-character encoding of an [`Id126`].
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodedId126([u8; 21]);

impl EncodedId126 {
    /// Borrow the encoded value as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).expect("RailID v5 encoding is ASCII")
    }

    /// Borrow the raw encoded bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 21] {
        &self.0
    }
}

impl fmt::Display for EncodedId126 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Debug for EncodedId126 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "EncodedId126({})", self.as_str())
    }
}

impl AsRef<str> for EncodedId126 {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Deref for EncodedId126 {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

/// A 126-bit RailID v5 identifier: 126 random bits, 16 bytes, 21 characters.
///
/// The two least significant bits of the last byte are always zero. The binary
/// representation and encoded string match v2 `B126` exactly, so v5-126 is an
/// optimized alias of that format.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id126([u8; 16]);

impl Id126 {
    /// Number of random bits.
    pub const BITS: usize = 126;
    /// Length of the binary representation in bytes.
    pub const BINARY_LEN: usize = 16;
    /// Length of the encoded representation in characters.
    pub const ENCODED_LEN: usize = 21;

    /// Assemble a value from 16 bytes, masking the two trailing bits.
    #[must_use]
    pub fn from_parts(random: [u8; Self::BINARY_LEN]) -> Self {
        let value = u128::from_be_bytes(random) & MASK126;
        Self(value.to_be_bytes())
    }

    /// Return the 16-byte binary representation.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; Self::BINARY_LEN] {
        self.0
    }

    /// Borrow the 16-byte binary representation.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; Self::BINARY_LEN] {
        &self.0
    }

    /// Return the 126 random bits as 16 big-endian bytes with the two trailing
    /// bits cleared.
    #[must_use]
    pub fn random(&self) -> [u8; Self::BINARY_LEN] {
        self.0
    }

    /// Encode as a stack-allocated 21-character unpadded Base64URL value.
    #[must_use]
    pub fn encode_array(&self) -> EncodedId126 {
        let value = self.value() >> 2;
        let mut output = [0u8; Self::ENCODED_LEN];
        for (index, byte) in output.iter_mut().enumerate() {
            let shift = Self::BITS - 6 * (index + 1);
            *byte = ALPHABET[((value >> shift) & 0x3f) as usize];
        }
        EncodedId126(output)
    }

    /// Encode into a destination of at least 21 bytes.
    ///
    /// # Panics
    ///
    /// Panics if `output` is shorter than 21 bytes.
    pub fn encode_into(&self, output: &mut [u8]) {
        assert!(
            output.len() >= Self::ENCODED_LEN,
            "output buffer must be at least 21 bytes"
        );
        let encoded = self.encode_array();
        output[..Self::ENCODED_LEN].copy_from_slice(encoded.as_bytes());
    }

    /// Encode as 21-character unpadded Base64URL.
    #[must_use]
    pub fn encode(&self) -> String {
        self.encode_array().as_str().to_owned()
    }

    /// Decode a 21-character unpadded Base64URL v5-126 value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidLength`] unless the input is exactly 21 bytes,
    /// and [`Error::InvalidEncoding`] for characters outside the Base64URL
    /// alphabet or a non-canonical spelling.
    pub fn decode(input: &str) -> Result<Self, Error> {
        if input.len() != Self::ENCODED_LEN {
            return Err(Error::InvalidLength);
        }

        let mut value = 0u128;
        for byte in input.bytes() {
            value = (value << 6) | u128::from(decode_sextet(byte)?);
        }

        let id = Self((value << 2).to_be_bytes());
        if id.encode_array().as_str() != input {
            return Err(Error::InvalidEncoding);
        }
        Ok(id)
    }

    /// Return the 126 significant bits as a big-endian integer.
    fn value(&self) -> u128 {
        u128::from_be_bytes(self.0) & MASK126
    }
}

/// Extract the `index`-th six-bit group from a big-endian byte slice.
fn sextet_from_bytes(bytes: &[u8], index: usize) -> usize {
    let bit = index * 6;
    let first = bit / 8;
    let offset = bit % 8;
    let mut window = u32::from(bytes[first]) << 8;
    if first + 1 < bytes.len() {
        window |= u32::from(bytes[first + 1]);
    }
    ((window >> (10 - offset)) & 0x3f) as usize
}

fn decode_sextet(byte: u8) -> Result<u8, Error> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'-' => Ok(62),
        b'_' => Ok(63),
        _ => Err(Error::InvalidEncoding),
    }
}

impl fmt::Display for Id192 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.encode())
    }
}

impl fmt::Debug for Id192 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Id192({})", self.encode())
    }
}

impl fmt::Display for Id126 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.encode())
    }
}

impl fmt::Debug for Id126 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Id126({})", self.encode())
    }
}

impl FromStr for Id192 {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::decode(input)
    }
}

impl FromStr for Id126 {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::decode(input)
    }
}

impl AsRef<[u8]> for Id192 {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl AsRef<[u8]> for Id126 {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_are_consistent() {
        assert_eq!(Id192::BITS, 192);
        assert_eq!(Id192::BINARY_LEN, 24);
        assert_eq!(Id192::ENCODED_LEN, 32);
        assert_eq!(Id126::BITS, 126);
        assert_eq!(Id126::BINARY_LEN, 16);
        assert_eq!(Id126::ENCODED_LEN, 21);
    }

    #[test]
    fn known_vectors() {
        let zero192 = Id192::from_parts([0u8; 24]);
        assert_eq!(zero192.encode(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        assert_eq!(Id192::decode(zero192.encode().as_str()).unwrap(), zero192);

        let ones192 = Id192::from_parts([0xFFu8; 24]);
        assert_eq!(ones192.encode(), "________________________________");
        assert_eq!(Id192::decode(ones192.encode().as_str()).unwrap(), ones192);

        let zero126 = Id126::from_parts([0u8; 16]);
        assert_eq!(zero126.encode(), "AAAAAAAAAAAAAAAAAAAAA");
        assert_eq!(Id126::decode(zero126.encode().as_str()).unwrap(), zero126);

        let ones126 = Id126::from_parts([0xFFu8; 16]);
        assert_eq!(ones126.encode(), "_____________________");
        assert_eq!(Id126::decode(ones126.encode().as_str()).unwrap(), ones126);
        assert_eq!(ones126.as_bytes()[15], 0xfc);
    }

    #[test]
    fn random_field_is_preserved() {
        let mut bytes = [0u8; 24];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let id = Id192::from_parts(bytes);
        assert_eq!(id.random(), bytes);
        assert_eq!(id.to_bytes(), bytes);
        assert_eq!(Id192::decode(&id.encode()).unwrap(), id);

        let mut bytes = [0u8; 16];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = 0xF0 | index as u8;
        }
        let id = Id126::from_parts(bytes);
        let mut expected = bytes;
        expected[15] &= 0xfc;
        assert_eq!(id.random(), expected);
        assert_eq!(Id126::from_parts(id.random()), id);
    }

    #[test]
    fn encode_into_matches_encode() {
        let id192 = Id192::from_parts([0xA5u8; 24]);
        let mut buffer = [0u8; 40];
        id192.encode_into(&mut buffer);
        assert_eq!(&buffer[..32], id192.encode().as_bytes());

        let id126 = Id126::from_parts([0x5Au8; 16]);
        let mut buffer = [0u8; 40];
        id126.encode_into(&mut buffer);
        assert_eq!(&buffer[..21], id126.encode().as_bytes());
    }

    #[test]
    fn invalid_lengths_and_alphabets_are_rejected() {
        assert_eq!(Id192::decode(""), Err(Error::InvalidLength));
        assert_eq!(Id192::decode(&"A".repeat(31)), Err(Error::InvalidLength));
        assert_eq!(Id126::decode(&"A".repeat(22)), Err(Error::InvalidLength));

        let mut bad = "A".repeat(32);
        bad.replace_range(0..1, "=");
        assert_eq!(Id192::decode(&bad), Err(Error::InvalidEncoding));
        bad.replace_range(0..1, "+");
        assert_eq!(Id192::decode(&bad), Err(Error::InvalidEncoding));

        let mut bad = "A".repeat(21);
        bad.replace_range(20..21, "/");
        assert_eq!(Id126::decode(&bad), Err(Error::InvalidEncoding));
        assert_eq!(
            Id126::decode("AAAAAAAAAAAAAAAAAAAé"),
            Err(Error::InvalidEncoding)
        );
    }

    #[test]
    fn from_str_display_and_as_ref() {
        let id192 = Id192::from_parts([7u8; 24]);
        assert_eq!(id192.to_string(), id192.encode());
        assert_eq!(id192.encode().parse::<Id192>().unwrap(), id192);
        assert_eq!(AsRef::<[u8]>::as_ref(&id192), id192.as_bytes());

        let id126 = Id126::from_parts([7u8; 16]);
        assert_eq!(id126.to_string(), id126.encode());
        assert_eq!(id126.encode().parse::<Id126>().unwrap(), id126);
        assert_eq!(AsRef::<[u8]>::as_ref(&id126), id126.as_bytes());
    }
}
