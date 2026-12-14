//! Binary layout, encoding, and decoding for RailID v4.

use core::fmt;
use core::ops::Deref;
use core::str::FromStr;

use crate::v4::error::Error;

/// Total number of bits in a RailID v4 value.
pub const BITS: usize = 126;
/// Number of bytes in the binary storage form.
pub const BINARY_LEN: usize = 16;
/// Number of characters in an encoded RailID v4 value.
pub const ENCODED_LEN: usize = 21;
/// Number of timestamp bits.
pub const TIMESTAMP_BITS: u32 = 24;
/// Number of random bits.
pub const RANDOM_BITS: u32 = 102;
/// Number of bytes in the random field.
pub const RANDOM_BYTES: usize = 13;
/// Maximum value of the 24-bit day count.
pub const TIMESTAMP_MAX: u32 = 0x00FF_FFFF;
/// Unix time of the v4 epoch, 2020-01-01T00:00:00Z, in seconds.
pub const EPOCH_UNIX_SECONDS: u64 = 1_577_836_800;
/// Unix time of the v4 epoch, 2020-01-01T00:00:00Z, in milliseconds.
pub const EPOCH_UNIX_MILLIS: u64 = EPOCH_UNIX_SECONDS * 1_000;

const _: () = assert!(TIMESTAMP_BITS + RANDOM_BITS == BITS as u32);
const _: () = assert!(BINARY_LEN * 8 - BITS == 2);
const _: () = assert!(RANDOM_BYTES * 8 - RANDOM_BITS as usize == 2);
const _: () = assert!(ENCODED_LEN * 6 == BITS);

/// Bit mask covering the 126 significant storage bits.
const VALUE_MASK: u128 = (1u128 << BITS) - 1;
/// Bit mask covering the 102-bit random field.
const RANDOM_MASK: u128 = (1u128 << RANDOM_BITS) - 1;
/// Bytes of leading storage that are not part of the 13-byte random field.
const RANDOM_OFFSET: usize = BINARY_LEN - RANDOM_BYTES;

#[cfg(test)]
const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// A fixed-size Base64URL encoding of an [`Id126`].
///
/// This is stack-allocated and can be used without a heap allocation. It is
/// only constructed from a valid `Id126`, so [`EncodedId126::as_str`] cannot
/// fail.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodedId126([u8; ENCODED_LEN]);

const _: () = assert!(core::mem::size_of::<EncodedId126>() == ENCODED_LEN);
const _: () = assert!(core::mem::align_of::<EncodedId126>() == 1);

impl EncodedId126 {
    /// Borrow the encoded value as a string slice.
    #[must_use]
    #[inline]
    pub fn as_str(&self) -> &str {
        // Every byte comes from BASE64URL_ALPHABET, which is ASCII.
        core::str::from_utf8(&self.0).expect("RailID v4 encoding is ASCII")
    }

    /// Borrow the raw encoded bytes.
    #[must_use]
    #[inline]
    pub const fn as_bytes(&self) -> &[u8; ENCODED_LEN] {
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

/// A 126-bit RailID v4 identifier.
///
/// The storage is 16 bytes right-aligned to 126 bits, so the two most
/// significant bits of byte 0 are always zero. The 24-bit day count is stored
/// first in big-endian order, followed by the 102-bit random field:
///
/// ```text
/// bit 125                     bit 102 bit 101                       bit 0
/// +-------------------------------+--------------------------------------+
/// | 24-bit days since 2020-01-01  | 102-bit random                       |
/// +-------------------------------+--------------------------------------+
/// ```
///
/// An `Id126` is fixed-length, `Copy`, and sorts by UTC day when compared as a
/// byte array because the day count is the most significant field. Within the
/// same day the order is random.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Id126([u8; BINARY_LEN]);

const _: () = assert!(core::mem::size_of::<Id126>() == BINARY_LEN);
const _: () = assert!(core::mem::align_of::<Id126>() == 1);

impl Id126 {
    /// Assemble a value from a day count and a 102-bit random value.
    ///
    /// `random` is interpreted as a big-endian 102-bit integer in 13 bytes.
    /// Only the low 102 bits are used: the two most significant bits of
    /// `random[0]` are ignored and are always zero in [`Id126::random`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::TimestampOutOfRange`] when `days` exceeds
    /// [`TIMESTAMP_MAX`].
    #[inline]
    pub fn from_parts(days: u32, random: [u8; RANDOM_BYTES]) -> Result<Self, Error> {
        if days > TIMESTAMP_MAX {
            return Err(Error::TimestampOutOfRange);
        }

        let mut padded = [0u8; BINARY_LEN];
        padded[RANDOM_OFFSET..].copy_from_slice(&random);
        let random = u128::from_be_bytes(padded) & RANDOM_MASK;
        let value = (u128::from(days) << RANDOM_BITS) | random;

        Ok(Self(value.to_be_bytes()))
    }

    /// Return the 16-byte binary representation.
    #[must_use]
    #[inline]
    pub const fn to_bytes(self) -> [u8; BINARY_LEN] {
        self.0
    }

    /// Borrow the 16-byte binary representation.
    #[must_use]
    #[inline]
    pub const fn as_bytes(&self) -> &[u8; BINARY_LEN] {
        &self.0
    }

    /// Return the number of whole UTC days since 2020-01-01T00:00:00Z.
    #[must_use]
    #[inline]
    pub fn timestamp_days(&self) -> u32 {
        // The value is right-aligned to 126 bits, so the day count fits.
        (self.value() >> RANDOM_BITS) as u32
    }

    /// Return the Unix time of the start of the encoded UTC day, in seconds.
    ///
    /// The v4 timestamp has one-day resolution; this is the day boundary, not
    /// the exact instant at which the ID was generated.
    #[must_use]
    #[inline]
    pub fn timestamp_unix_seconds(&self) -> u64 {
        EPOCH_UNIX_SECONDS + u64::from(self.timestamp_days()) * 86_400
    }

    /// Return the Unix time of the start of the encoded UTC day, in
    /// milliseconds.
    ///
    /// The v4 timestamp has one-day resolution; this is the day boundary, not
    /// the exact instant at which the ID was generated.
    #[must_use]
    #[inline]
    pub fn timestamp_unix_millis(&self) -> u64 {
        EPOCH_UNIX_MILLIS + u64::from(self.timestamp_days()) * 86_400_000
    }

    /// Return the 102-bit random field as 13 big-endian bytes.
    ///
    /// The value is right-aligned: the two most significant bits of byte 0
    /// are always zero because only 102 of the 104 bits in 13 bytes are valid.
    #[must_use]
    #[inline]
    pub fn random(&self) -> [u8; RANDOM_BYTES] {
        let random = (self.value() & RANDOM_MASK).to_be_bytes();
        let mut output = [0u8; RANDOM_BYTES];
        output.copy_from_slice(&random[RANDOM_OFFSET..]);
        output
    }

    /// Encode as a stack-allocated 21-character unpadded Base64URL value.
    #[must_use]
    #[inline]
    pub fn encode_array(&self) -> EncodedId126 {
        let mut encoded = EncodedId126([0u8; ENCODED_LEN]);
        self.encode_into(&mut encoded.0);
        encoded
    }

    /// Encode into a destination of at least [`ENCODED_LEN`] bytes.
    ///
    /// # Panics
    ///
    /// Panics if `output` is shorter than 21 bytes.
    #[inline]
    pub(crate) fn encode_into(&self, output: &mut [u8]) {
        assert!(
            output.len() >= ENCODED_LEN,
            "output buffer must be at least 21 bytes"
        );
        // v4 right-aligns its 126 bits in 16 bytes; the shared codec reads the
        // bit string from the start of the byte slice, so shift it left by the
        // two storage padding bits before encoding.
        let shifted = (self.value() << 2).to_be_bytes();
        crate::base64url::encode_into(&shifted, BITS, output);
    }

    /// Encode as 21-character unpadded Base64URL.
    #[must_use]
    #[inline]
    pub fn encode(&self) -> String {
        self.encode_array().as_str().to_owned()
    }

    /// Decode a 21-character unpadded Base64URL RailID v4 value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidLength`] unless the input is exactly 21 bytes,
    /// and [`Error::InvalidEncoding`] for characters outside the Base64URL
    /// alphabet, padding, or a non-canonical spelling.
    #[inline]
    pub fn decode(input: &str) -> Result<Self, Error> {
        let shifted = crate::base64url::decode_fixed::<BITS, BINARY_LEN>(input, ENCODED_LEN)
            .map_err(|error| match error {
                crate::base64url::Error::Length => Error::InvalidLength,
                _ => Error::InvalidEncoding,
            })?;
        let value = u128::from_be_bytes(shifted) >> 2;
        Ok(Self(value.to_be_bytes()))
    }

    /// Return the 126 significant bits as a big-endian integer.
    fn value(&self) -> u128 {
        u128::from_be_bytes(self.0) & VALUE_MASK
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

impl FromStr for Id126 {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::decode(input)
    }
}

impl AsRef<[u8]> for Id126 {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

/// Decode a 21-character unpadded Base64URL RailID v4 value.
///
/// # Errors
///
/// See [`Id126::decode`].
pub fn decode(input: &str) -> Result<Id126, Error> {
    Id126::decode(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_constants_are_consistent() {
        assert_eq!(BITS, 126);
        assert_eq!(BINARY_LEN, 16);
        assert_eq!(ENCODED_LEN, 21);
        assert_eq!(TIMESTAMP_BITS, 24);
        assert_eq!(RANDOM_BITS, 102);
        assert_eq!(RANDOM_BYTES, 13);
        assert_eq!(TIMESTAMP_MAX, 0x00FF_FFFF);
        assert_eq!(EPOCH_UNIX_SECONDS, 1_577_836_800);
        assert_eq!(EPOCH_UNIX_MILLIS, 1_577_836_800_000);
    }

    #[test]
    fn known_vectors() {
        let id = Id126::from_parts(0, [0u8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.encode(), "AAAAAAAAAAAAAAAAAAAAA");
        assert_eq!(Id126::decode("AAAAAAAAAAAAAAAAAAAAA").unwrap(), id);

        let id = Id126::from_parts(1, [0u8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.encode(), "AAABAAAAAAAAAAAAAAAAA");
        assert_eq!(Id126::decode("AAABAAAAAAAAAAAAAAAAA").unwrap(), id);

        let id = Id126::from_parts(TIMESTAMP_MAX, [0xFFu8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.encode(), "_____________________");
        assert_eq!(Id126::decode("_____________________").unwrap(), id);

        let id = Id126::from_parts(0, [0xFFu8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.encode(), "AAAA_________________");
        assert_eq!(Id126::decode("AAAA_________________").unwrap(), id);
    }

    #[test]
    fn storage_is_right_aligned_to_126_bits() {
        let id = Id126::from_parts(TIMESTAMP_MAX, [0xFFu8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.as_bytes()[0], 0x3f);
        assert_eq!(&id.as_bytes()[1..], &[0xFFu8; 15]);

        let id = Id126::from_parts(0, [0u8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.as_bytes(), &[0u8; BINARY_LEN]);
    }

    #[test]
    fn random_field_is_masked_and_round_trips() {
        let mut random = [0u8; RANDOM_BYTES];
        random[0] = 0xFF;
        random[1..].fill(0x5A);
        let id = Id126::from_parts(7, random).unwrap();

        let mut expected = random;
        expected[0] &= 0x3f;
        assert_eq!(id.random(), expected);
        assert_eq!(id.random()[0] & 0xC0, 0);
        assert_eq!(Id126::from_parts(7, id.random()).unwrap(), id);
    }

    #[test]
    fn timestamp_conversions_use_utc_day_starts() {
        for days in [0, 1, 2, 365, 3_650, TIMESTAMP_MAX] {
            let id = Id126::from_parts(days, [0u8; RANDOM_BYTES]).unwrap();
            assert_eq!(id.timestamp_days(), days);
            assert_eq!(
                id.timestamp_unix_seconds(),
                EPOCH_UNIX_SECONDS + u64::from(days) * 86_400
            );
            assert_eq!(
                id.timestamp_unix_millis(),
                EPOCH_UNIX_MILLIS + u64::from(days) * 86_400_000
            );
        }

        assert_eq!(
            Id126::from_parts(0, [0u8; RANDOM_BYTES])
                .unwrap()
                .timestamp_unix_seconds(),
            1_577_836_800
        );
        assert_eq!(
            Id126::from_parts(1, [0u8; RANDOM_BYTES])
                .unwrap()
                .timestamp_unix_millis(),
            1_577_923_200_000
        );
    }

    #[test]
    fn days_above_the_maximum_are_rejected() {
        assert!(Id126::from_parts(TIMESTAMP_MAX, [0u8; RANDOM_BYTES]).is_ok());
        assert_eq!(
            Id126::from_parts(TIMESTAMP_MAX + 1, [0u8; RANDOM_BYTES]),
            Err(Error::TimestampOutOfRange)
        );
        assert_eq!(
            Id126::from_parts(u32::MAX, [0u8; RANDOM_BYTES]),
            Err(Error::TimestampOutOfRange)
        );
    }

    #[test]
    fn invalid_lengths_are_rejected() {
        for input in ["", "A", &"A".repeat(20), &"A".repeat(22)] {
            assert_eq!(Id126::decode(input), Err(Error::InvalidLength));
        }
    }

    #[test]
    fn invalid_alphabet_and_padding_are_rejected() {
        let mut input = "A".repeat(21);
        input.replace_range(0..1, "=");
        assert_eq!(Id126::decode(&input), Err(Error::InvalidEncoding));

        let mut input = "A".repeat(21);
        input.replace_range(20..21, "+");
        assert_eq!(Id126::decode(&input), Err(Error::InvalidEncoding));

        let mut input = "A".repeat(21);
        input.replace_range(20..21, "/");
        assert_eq!(Id126::decode(&input), Err(Error::InvalidEncoding));

        // A trailing pad character is outside the alphabet.
        assert_eq!(
            Id126::decode("AAAAAAAAAAAAAAAAAAAA="),
            Err(Error::InvalidEncoding)
        );
    }

    #[test]
    fn decode_rejects_non_ascii_input() {
        // 19 ASCII characters plus a two-byte character is 21 bytes.
        let input = "AAAAAAAAAAAAAAAAAAAé";
        assert_eq!(Id126::decode(input), Err(Error::InvalidEncoding));
    }

    #[test]
    fn encoded_array_matches_string_and_round_trips() {
        let id = Id126::from_parts(12_345, [0xA5u8; RANDOM_BYTES]).unwrap();
        let array = id.encode_array();
        assert_eq!(array.as_str(), id.encode());
        assert_eq!(array.as_str().len(), ENCODED_LEN);
        assert_eq!(array.as_bytes().len(), ENCODED_LEN);
        assert_eq!(Id126::decode(array.as_str()).unwrap(), id);
        assert_eq!(id.to_bytes(), *id.as_bytes());
        assert_eq!(<Id126 as AsRef<[u8]>>::as_ref(&id), id.as_bytes());
    }

    #[test]
    fn from_str_and_display() {
        let id = Id126::from_parts(42, [7u8; RANDOM_BYTES]).unwrap();
        assert_eq!(id.to_string(), id.encode());
        assert_eq!("".parse::<Id126>(), Err(Error::InvalidLength));
        assert_eq!(id.encode().parse::<Id126>().unwrap(), id);
    }

    #[test]
    fn codec_matches_legacy_u128_encoding() {
        for days in [0u32, 1, 42, 1_000_000, TIMESTAMP_MAX] {
            for seed in 0u8..64 {
                let random = [seed.wrapping_mul(37).wrapping_add(days as u8); RANDOM_BYTES];
                let id = Id126::from_parts(days, random).expect("from_parts");

                // The previous encoder shifted the 126-bit value directly.
                let value = id.value();
                let mut legacy = [0u8; ENCODED_LEN];
                for (index, byte) in legacy.iter_mut().enumerate() {
                    let shift = BITS - 6 * (index + 1);
                    *byte = BASE64URL_ALPHABET[((value >> shift) & 0x3f) as usize];
                }
                assert_eq!(id.encode_array().as_bytes(), &legacy);
            }
        }
    }
}
