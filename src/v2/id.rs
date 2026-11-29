//! RailID v2 value type, bit packing, encoding, and decoding.

use core::fmt;
use core::ops::Deref;
use core::str::FromStr;

use crate::v2::error::Error;
use crate::v2::format::{Format, Tick, EPOCH_UNIX_US};

/// Largest supported v2 value in bits.
pub const MAX_BITS: usize = 1024;
/// Largest supported v2 value in bytes.
pub const MAX_BYTES: usize = MAX_BITS / 8;
/// Largest supported encoded v2 value in characters.
pub const MAX_ENCODED_LEN: usize = MAX_BITS.div_ceil(6);

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// A fixed-capacity v2 Base64URL encoding.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodedId {
    buffer: [u8; MAX_ENCODED_LEN],
    len: u8,
}

impl EncodedId {
    /// Borrow the encoded value.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // Every byte comes from ALPHABET, which is ASCII.
        core::str::from_utf8(&self.buffer[..usize::from(self.len)]).expect("v2 encoding is ASCII")
    }

    /// Borrow the encoded bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buffer[..usize::from(self.len)]
    }
}

impl fmt::Display for EncodedId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Debug for EncodedId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "EncodedId({})", self.as_str())
    }
}

impl AsRef<str> for EncodedId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Deref for EncodedId {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

/// A RailID v2 value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id {
    bytes: [u8; MAX_BYTES],
    bits: u16,
    timestamp_bits: u8,
    tick: Option<Tick>,
}

impl Id {
    /// Assemble a v2 value from a timestamp and an acquisition buffer.
    ///
    /// `random` is the big-endian acquisition buffer; its most significant
    /// `random_bits` bits are used and the remaining low bits are discarded.
    /// Its length must be `ceil(random_bits / 8)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TimestampOutOfRange`] when `ticks` does not fit the
    /// timestamp field, and [`Error::InvalidFormat`] for a wrong buffer length
    /// or a timestamp supplied to a format without one.
    pub fn from_parts(format: &Format, ticks: Option<u64>, random: &[u8]) -> Result<Self, Error> {
        let total_bits = usize::from(format.total_bits());
        let timestamp_bits = usize::from(format.timestamp_bits());
        let random_bits = usize::from(format.random_bits());
        if random.len() != random_bits.div_ceil(8) {
            return Err(Error::InvalidFormat);
        }

        let mut bytes = [0u8; MAX_BYTES];
        write_timestamp(&mut bytes, ticks, timestamp_bits)?;
        blit_bits(&mut bytes, timestamp_bits, random);
        clear_from(&mut bytes, total_bits);

        Ok(Self::from_array(bytes, format))
    }

    /// Assemble a v2 value by reading entropy directly into the value buffer.
    ///
    /// This avoids the intermediate acquisition buffer used by
    /// [`Id::from_parts`]. The caller has already validated `format` and
    /// `ticks`; this only rechecks the timestamp range and entropy failures.
    pub(crate) fn from_source<S: crate::RandomSource + ?Sized>(
        format: &Format,
        ticks: Option<u64>,
        profile: crate::Profile,
        source: &mut S,
    ) -> Result<Self, Error> {
        let mut bytes = [0u8; MAX_BYTES];
        assemble_from_source(&mut bytes, format, ticks, profile, source)?;
        Ok(Self::from_array(bytes, format))
    }

    fn from_array(bytes: [u8; MAX_BYTES], format: &Format) -> Self {
        Self {
            bytes,
            bits: format.total_bits(),
            timestamp_bits: format.timestamp_bits(),
            tick: format.tick(),
        }
    }

    /// Total length in bits.
    #[must_use]
    pub const fn bits(&self) -> u16 {
        self.bits
    }

    /// Timestamp width in bits.
    #[must_use]
    pub const fn timestamp_bits(&self) -> u8 {
        self.timestamp_bits
    }

    /// Random field width in bits.
    #[must_use]
    pub const fn random_bits(&self) -> u16 {
        self.bits - (self.timestamp_bits as u16)
    }

    /// Timestamp as a tick count, when present.
    #[must_use]
    pub fn timestamp_ticks(&self) -> Option<u64> {
        let bits = usize::from(self.timestamp_bits());
        if bits == 0 {
            return None;
        }
        Some(read_bits(&self.bytes, 0, bits))
    }

    /// Timestamp as microseconds since the Unix epoch, when present.
    #[must_use]
    pub fn timestamp_us(&self) -> Option<u128> {
        let ticks = self.timestamp_ticks()?;
        let tick = self.tick?;
        Some(EPOCH_UNIX_US + u128::from(ticks) * u128::from(tick.tick_us()))
    }

    /// Timestamp as milliseconds since the Unix epoch, when present.
    #[must_use]
    pub fn timestamp_ms(&self) -> Option<u128> {
        self.timestamp_us().map(|value| value / 1000)
    }

    /// Random field as right-aligned big-endian bytes.
    ///
    /// The buffer has `ceil(random_bits / 8)` bytes and the excess high bits of
    /// the first byte are zero. This mirrors the v1 `RailId::random` accessor.
    /// For a buffer that [`Id::from_parts`] accepts, use [`Id::random_field`].
    #[must_use]
    pub fn random_bytes(&self) -> Vec<u8> {
        let random_bits = usize::from(self.random_bits());
        let timestamp_bits = usize::from(self.timestamp_bits());
        let byte_count = random_bits.div_ceil(8);
        let mut output = vec![0u8; byte_count];
        for index in 0..random_bits {
            if get_bit(&self.bytes, timestamp_bits + index) != 0 {
                let position = byte_count * 8 - random_bits + index;
                output[position / 8] |= 1 << (7 - position % 8);
            }
        }
        output
    }

    /// Random field as left-aligned field bytes accepted by [`Id::from_parts`].
    ///
    /// The buffer has `ceil(random_bits / 8)` bytes, the value starts at the
    /// most significant bit, and the unused low bits are zero. Round-tripping
    /// `from_parts(format, ticks, &id.random_field())` reproduces `id`.
    #[must_use]
    pub fn random_field(&self) -> Vec<u8> {
        let random_bits = usize::from(self.random_bits());
        let timestamp_bits = usize::from(self.timestamp_bits());
        let byte_count = random_bits.div_ceil(8);
        let mut output = vec![0u8; byte_count];
        for index in 0..random_bits {
            if get_bit(&self.bytes, timestamp_bits + index) != 0 {
                output[index / 8] |= 1 << (7 - index % 8);
            }
        }
        output
    }

    /// Random field as lowercase hexadecimal.
    #[must_use]
    pub fn random_hex(&self) -> String {
        use core::fmt::Write;

        let bytes = self.random_bytes();
        let mut output = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            let _ = write!(output, "{byte:02x}");
        }
        output
    }

    /// Borrow the significant bytes of the binary form.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.bits).div_ceil(8)]
    }

    /// Encode as a stack-allocated canonical string.
    #[must_use]
    pub fn encode_array(&self) -> EncodedId {
        let mut buffer = [0u8; MAX_ENCODED_LEN];
        let len = encode_into(&self.bytes, usize::from(self.bits), &mut buffer);
        EncodedId {
            buffer,
            len: len as u8,
        }
    }

    /// Encode directly into a destination of at least [`MAX_ENCODED_LEN`] bytes.
    pub(crate) fn encode_into(&self, output: &mut [u8]) -> usize {
        encode_into(&self.bytes, usize::from(self.bits), output)
    }

    /// Encode as a canonical string.
    #[must_use]
    pub fn encode(&self) -> String {
        self.encode_array().as_str().to_owned()
    }

    /// Decode a canonical v2 string using the expected format.
    ///
    /// # Errors
    ///
    /// Returns the error described in the v2 specification: [`Error::InvalidLength`],
    /// [`Error::InvalidAlphabet`], [`Error::InvalidPadding`], or
    /// [`Error::NonCanonical`].
    pub fn decode(format: &Format, input: &str) -> Result<Self, Error> {
        let total_bits = usize::from(format.total_bits());
        let expected_len = format.encoded_len();
        if input.len() != expected_len {
            return Err(Error::InvalidLength);
        }

        let mut bytes = [0u8; MAX_BYTES];
        let mut last_digit = 0u8;
        for (index, byte) in input.bytes().enumerate() {
            let digit = decode_char(byte)?;
            last_digit = digit;
            for offset in 0..6 {
                if (digit >> (5 - offset)) & 1 == 1 {
                    set_bit(&mut bytes, index * 6 + offset);
                }
            }
        }

        let char_pad = expected_len * 6 - total_bits;
        if char_pad > 0 && last_digit & ((1u8 << char_pad) - 1) != 0 {
            return Err(Error::InvalidPadding);
        }

        for index in total_bits..format.byte_len() * 8 {
            if get_bit(&bytes, index) != 0 {
                return Err(Error::InvalidPadding);
            }
        }

        let id = Self {
            bytes,
            bits: format.total_bits(),
            timestamp_bits: format.timestamp_bits(),
            tick: format.tick(),
        };

        if id.encode() != input {
            return Err(Error::NonCanonical);
        }

        Ok(id)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.encode())
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Id({})", self.encode())
    }
}

impl FromStr for Id {
    type Err = Error;

    /// This cannot be implemented without a format; it always fails.
    fn from_str(_input: &str) -> Result<Self, Self::Err> {
        Err(Error::InvalidFormat)
    }
}

/// Decode a canonical v2 string using the expected format.
///
/// # Errors
///
/// See [`Id::decode`].
pub fn decode(format: &Format, input: &str) -> Result<Id, Error> {
    Id::decode(format, input)
}

pub(crate) fn encode_into(bytes: &[u8], total_bits: usize, output: &mut [u8]) -> usize {
    let full_bytes = total_bits / 8;
    let remainder = total_bits % 8;
    // Small formats are already cheap with the accumulator; the triple loop
    // only pays off once there are several groups.
    let triple_bytes = if full_bytes >= 9 {
        (full_bytes / 3) * 3
    } else {
        0
    };
    let mut index = 0usize;
    debug_assert!(output.len() >= total_bits.div_ceil(6));

    // Three bytes map to exactly four characters. Handling them as a group
    // avoids the per-byte accumulator shift for most preset lengths.
    for chunk in bytes[..triple_bytes].chunks_exact(3) {
        let first = chunk[0];
        let second = chunk[1];
        let third = chunk[2];
        output[index] = ALPHABET[usize::from(first >> 2)];
        output[index + 1] = ALPHABET[usize::from(((first & 0x03) << 4) | (second >> 4))];
        output[index + 2] = ALPHABET[usize::from(((second & 0x0f) << 2) | (third >> 6))];
        output[index + 3] = ALPHABET[usize::from(third & 0x3f)];
        index += 4;
    }

    let mut accumulator: u32 = 0;
    let mut pending: u32 = 0;
    for byte in &bytes[triple_bytes..full_bytes] {
        accumulator = (accumulator << 8) | u32::from(*byte);
        pending += 8;
        while pending >= 6 {
            pending -= 6;
            output[index] = ALPHABET[usize::from(((accumulator >> pending) & 0x3f) as u8)];
            index += 1;
        }
        accumulator &= if pending == 0 {
            0
        } else {
            (1u32 << pending) - 1
        };
    }

    if remainder > 0 {
        let last = u32::from(bytes[full_bytes]) >> (8 - remainder);
        accumulator = (accumulator << remainder) | last;
        pending += remainder as u32;
        while pending >= 6 {
            pending -= 6;
            output[index] = ALPHABET[usize::from(((accumulator >> pending) & 0x3f) as u8)];
            index += 1;
        }
    }

    if pending > 0 {
        output[index] = ALPHABET[usize::from(((accumulator << (6 - pending)) & 0x3f) as u8)];
        index += 1;
    }

    index
}

pub(crate) fn encode_fixed<const CHARS: usize>(bytes: &[u8], total_bits: usize) -> [u8; CHARS] {
    let mut output = [0u8; CHARS];
    let len = encode_into(bytes, total_bits, &mut output);
    debug_assert_eq!(len, CHARS);
    output
}

fn decode_char(byte: u8) -> Result<u8, Error> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'-' => Ok(62),
        b'_' => Ok(63),
        _ => Err(Error::InvalidAlphabet),
    }
}

fn get_bit(bytes: &[u8; MAX_BYTES], index: usize) -> u8 {
    if index >= MAX_BITS {
        return 0;
    }
    (bytes[index / 8] >> (7 - index % 8)) & 1
}

fn set_bit(bytes: &mut [u8; MAX_BYTES], index: usize) {
    if index >= MAX_BITS {
        return;
    }
    bytes[index / 8] |= 1 << (7 - index % 8);
}

fn read_bits(bytes: &[u8; MAX_BYTES], start: usize, len: usize) -> u64 {
    let mut value = 0u64;
    for index in 0..len {
        value = (value << 1) | u64::from(get_bit(bytes, start + index));
    }
    value
}

fn blit_bits(destination: &mut [u8], start: usize, source: &[u8]) {
    if source.is_empty() {
        return;
    }
    let byte = start / 8;
    let shift = start % 8;
    if shift == 0 {
        destination[byte..byte + source.len()].copy_from_slice(source);
        return;
    }

    let mut carry = 0u8;
    for (index, value) in source.iter().enumerate() {
        destination[byte + index] |= (value >> shift) | carry;
        carry = value << (8 - shift);
    }
    if byte + source.len() < destination.len() {
        destination[byte + source.len()] |= carry;
    }
}

/// Fill a zeroed value buffer from an entropy source.
///
/// `budget` is the buffer size in bytes; `format` must fit it exactly. The
/// caller must pass a zeroed array and owns the timestamp validation.
pub(crate) fn assemble_from_source<const N: usize, S: crate::RandomSource + ?Sized>(
    bytes: &mut [u8; N],
    format: &Format,
    ticks: Option<u64>,
    profile: crate::Profile,
    source: &mut S,
) -> Result<(), Error> {
    let total_bits = usize::from(format.total_bits());
    let timestamp_bits = usize::from(format.timestamp_bits());
    let random_bits = usize::from(format.random_bits());
    let byte_count = random_bits.div_ceil(8);
    let start_byte = timestamp_bits / 8;
    let shift = timestamp_bits % 8;
    debug_assert!(total_bits.div_ceil(8) <= N);

    write_timestamp(bytes, ticks, timestamp_bits)?;

    let head = if shift == 0 {
        0
    } else {
        bytes[start_byte] & (0xFF << (8 - shift))
    };

    let random = &mut bytes[start_byte..start_byte + byte_count];
    source.fill_os(random)?;
    if !profile.is_degraded() {
        let mut tpm = [0u8; N];
        source.fill_tpm(&mut tpm[..byte_count])?;
        for (value, mask) in random.iter_mut().zip(&tpm[..byte_count]) {
            *value ^= *mask;
        }
    }

    if shift != 0 {
        // The timestamp occupies `shift` leading bits of `start_byte`.
        // Keep them while shifting the random field into place.
        let carry = bytes[start_byte + byte_count - 1] << (8 - shift);
        for index in (1..byte_count).rev() {
            bytes[start_byte + index] = (bytes[start_byte + index - 1] << (8 - shift))
                | (bytes[start_byte + index] >> shift);
        }
        bytes[start_byte] = head | (bytes[start_byte] >> shift);
        if start_byte + byte_count < N {
            bytes[start_byte + byte_count] |= carry;
        }
    }

    clear_from(bytes, total_bits);
    Ok(())
}

fn write_timestamp(
    destination: &mut [u8],
    ticks: Option<u64>,
    timestamp_bits: usize,
) -> Result<(), Error> {
    if timestamp_bits == 0 {
        return if ticks.is_some() {
            Err(Error::InvalidFormat)
        } else {
            Ok(())
        };
    }

    let value = ticks.ok_or(Error::InvalidFormat)?;
    if timestamp_bits < 64 && value >= (1u64 << timestamp_bits) {
        return Err(Error::TimestampOutOfRange);
    }
    let shifted = if timestamp_bits == 64 {
        value
    } else {
        value << (64 - timestamp_bits)
    };
    let byte_count = timestamp_bits.div_ceil(8);
    blit_bits(destination, 0, &shifted.to_be_bytes()[..byte_count]);
    Ok(())
}

fn clear_from(destination: &mut [u8], start: usize) {
    let byte = start / 8;
    let shift = start % 8;

    // The value buffer starts zeroed and a field write touches at most one
    // byte beyond its last significant byte (the bit-shift carry). Clear only
    // the trailing partial byte and that possible carry byte.
    if shift == 0 {
        if byte < destination.len() {
            destination[byte] = 0;
        }
        return;
    }

    destination[byte] &= 0xFF << (8 - shift);
    if byte + 1 < destination.len() {
        destination[byte + 1] = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v2::format::{Preset, TimeSelection, TimeSpec};

    fn preset(preset: Preset) -> Format {
        Format::preset(preset)
    }

    fn force(total: u16, selection: TimeSelection) -> Format {
        Format::force(total, selection).unwrap()
    }

    #[test]
    fn positive_vectors() {
        let cases = [
            (preset(Preset::B32), 0, "AAAAAA"),
            (preset(Preset::B64), 0, "AAAAAAAAAAA"),
            (preset(Preset::B126), 0, "AAAAAAAAAAAAAAAAAAAAA"),
            (preset(Preset::B192), 0, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
            (preset(Preset::B192), 1, "AAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAA"),
            (
                preset(Preset::B256),
                0,
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            ),
            (
                preset(Preset::B256),
                1,
                "AAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            ),
        ];

        for (format, ticks, expected) in cases {
            let random = vec![0u8; usize::from(format.random_bits()).div_ceil(8)];
            let ticks = if format.has_timestamp() {
                Some(ticks)
            } else {
                None
            };
            let id = Id::from_parts(&format, ticks, &random).unwrap();
            assert_eq!(id.encode(), expected);
            assert_eq!(Id::decode(&format, expected).unwrap(), id);
        }
    }

    #[test]
    fn b512_and_custom_vectors() {
        let format = preset(Preset::B512);
        let random = vec![0u8; usize::from(format.random_bits()).div_ceil(8)];
        let id = Id::from_parts(&format, Some(0), &random).unwrap();
        assert_eq!(id.encode().len(), 86);
        assert!(id.encode().bytes().all(|byte| byte == b'A'));

        let format = force(1024, TimeSelection::Default);
        let random = vec![0u8; usize::from(format.random_bits()).div_ceil(8)];
        let id = Id::from_parts(&format, Some(0), &random).unwrap();
        assert_eq!(id.encode().len(), 171);
    }

    #[test]
    fn random_truncation_keeps_the_most_significant_bits() {
        let format = preset(Preset::B192);

        let mut random = vec![0u8; 19];
        random[18] = 0x0F;
        let id = Id::from_parts(&format, Some(0), &random).unwrap();
        assert_eq!(id.encode(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");

        let mut random = vec![0u8; 19];
        random[0] = 0xF0;
        let id = Id::from_parts(&format, Some(0), &random).unwrap();
        assert_eq!(id.encode(), "AAAAAAAPAAAAAAAAAAAAAAAAAAAAAAAA");

        let format = preset(Preset::B126);
        let mut random = vec![0u8; 16];
        random[15] = 0x03;
        let id = Id::from_parts(&format, None, &random).unwrap();
        assert_eq!(id.encode(), "AAAAAAAAAAAAAAAAAAAAA");

        let mut random = vec![0u8; 16];
        random[0] = 0xFC;
        let id = Id::from_parts(&format, None, &random).unwrap();
        assert_eq!(id.encode(), "_AAAAAAAAAAAAAAAAAAAA");
    }

    #[test]
    fn all_ones_vectors() {
        let format = preset(Preset::B192);
        let random = vec![0xFFu8; 19];
        let id = Id::from_parts(&format, Some(0), &random).unwrap();
        assert_eq!(id.encode(), "AAAAAAAP________________________");

        let id = Id::from_parts(&format, Some(u64::MAX >> 20), &random).unwrap();
        assert_eq!(id.encode(), "________________________________");
    }

    #[test]
    fn rejects_bad_padding() {
        let format = preset(Preset::B256);
        let mut input = "A".repeat(42);
        input.push('D');
        assert_eq!(Id::decode(&format, &input), Err(Error::InvalidPadding));

        let format = preset(Preset::B32);
        let input = "AAAAAP";
        assert_eq!(Id::decode(&format, input), Err(Error::InvalidPadding));

        let format = preset(Preset::B64);
        let input = "AAAAAAAAAAD";
        assert_eq!(Id::decode(&format, input), Err(Error::InvalidPadding));

        let format = preset(Preset::B512);
        let mut input = "A".repeat(85);
        input.push('P');
        assert_eq!(Id::decode(&format, &input), Err(Error::InvalidPadding));
    }

    #[test]
    fn rejects_bad_length_and_alphabet() {
        let format = preset(Preset::B192);
        assert_eq!(
            Id::decode(&format, &"A".repeat(31)),
            Err(Error::InvalidLength)
        );
        assert_eq!(
            Id::decode(&format, &"A".repeat(33)),
            Err(Error::InvalidLength)
        );
        let mut input = "A".repeat(32);
        input.replace_range(0..1, "=");
        assert_eq!(Id::decode(&format, &input), Err(Error::InvalidAlphabet));
    }

    #[test]
    fn timestamps_and_random_fields() {
        let format = preset(Preset::B192);
        let random = vec![0u8; 19];
        let id = Id::from_parts(&format, Some(1), &random).unwrap();
        assert_eq!(id.timestamp_ticks(), Some(1));
        assert_eq!(id.timestamp_us(), Some(EPOCH_UNIX_US + 100_000));
        assert_eq!(id.timestamp_ms(), Some(1_577_836_800_100));
        assert_eq!(id.random_hex(), "00".repeat(19));

        let format = force(126, TimeSelection::Specified(TimeSpec::MILLIS_100));
        assert_eq!(format.timestamp_bits(), 44);
        assert_eq!(format.random_bits(), 82);
    }

    #[test]
    fn timestamp_out_of_range() {
        let format = preset(Preset::B192);
        let random = vec![0u8; 19];
        assert_eq!(
            Id::from_parts(&format, Some(1u64 << 44), &random),
            Err(Error::TimestampOutOfRange)
        );
        assert_eq!(
            Id::from_parts(&format, None, &random),
            Err(Error::InvalidFormat)
        );
    }

    #[test]
    fn round_trip_across_formats() {
        let formats = [
            preset(Preset::B32),
            preset(Preset::B64),
            preset(Preset::B126),
            preset(Preset::B192),
            preset(Preset::B256),
            preset(Preset::B512),
            force(16, TimeSelection::Default),
            force(128, TimeSelection::Default),
            force(200, TimeSelection::Default),
            force(1024, TimeSelection::Default),
        ];

        for format in formats {
            let random = vec![0x5Au8; usize::from(format.random_bits()).div_ceil(8)];
            let ticks = if format.has_timestamp() {
                Some(7)
            } else {
                None
            };
            let id = Id::from_parts(&format, ticks, &random).unwrap();
            let encoded = id.encode();
            assert_eq!(encoded.len(), format.encoded_len());
            assert_eq!(Id::decode(&format, &encoded).unwrap(), id);
        }
    }

    #[test]
    fn encode_array_matches_bitwise_reference() {
        for total_bits in 16..=1024u16 {
            let format = force(total_bits, TimeSelection::Default);
            let random = vec![0xA5u8; usize::from(format.random_bits()).div_ceil(8)];
            let ticks = format.has_timestamp().then_some(0);
            let id = Id::from_parts(&format, ticks, &random).unwrap();

            let encoded = id.encode_array();
            let expected_len = usize::from(total_bits).div_ceil(6);
            assert_eq!(encoded.as_bytes().len(), expected_len, "bits={total_bits}");

            let mut reference = Vec::with_capacity(expected_len);
            for index in 0..expected_len {
                let mut value = 0u8;
                for offset in 0..6 {
                    value = (value << 1) | get_bit(&id.bytes, index * 6 + offset);
                }
                reference.push(ALPHABET[usize::from(value)]);
            }
            assert_eq!(
                encoded.as_bytes(),
                reference.as_slice(),
                "bits={total_bits}"
            );
        }
    }

    #[test]
    fn random_field_round_trips_through_from_parts() {
        let formats = [
            preset(Preset::B126),
            preset(Preset::B192),
            preset(Preset::B256),
            preset(Preset::B512),
            force(200, TimeSelection::Default),
            force(126, TimeSelection::Specified(TimeSpec::MILLIS_100)),
        ];

        for format in formats {
            let random = vec![0x5Au8; usize::from(format.random_bits()).div_ceil(8)];
            let ticks = if format.has_timestamp() {
                Some(7)
            } else {
                None
            };
            let id = Id::from_parts(&format, ticks, &random).unwrap();
            let field = id.random_field();
            assert_eq!(
                Id::from_parts(&format, ticks, &field).unwrap(),
                id,
                "round trip for {} bits",
                format.total_bits()
            );
        }
    }
}
