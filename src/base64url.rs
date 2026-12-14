//! Shared, canonical Base64URL codec for every RailID format.
//!
//! Values are bit strings, MSB-first. `total_bits` may be any length; a format
//! with a non-multiple-of-6 length gets zero padding bits, which decoders
//! reject when set. Encoders are byte-for-byte identical to the previous
//! per-format implementations (see the differential tests at the bottom).

#[cfg(all(target_arch = "x86_64", feature = "simd-decode"))]
mod simd;

#[cfg(target_arch = "aarch64")]
mod neon;

/// Unpadded Base64URL alphabet.
pub const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Byte-to-sextet table. `0xFF` marks bytes outside the alphabet.
pub const DECODE_TABLE: [u8; 256] = build_decode_table();

/// Two sextets (12 bits) to one full byte plus the remaining four bits.
///
/// Index is `d0 << 6 | d1`; the value is `(byte << 4) | low_nibble`, where
/// `byte = (d0 << 2) | (d1 >> 4)` and `low_nibble = d1 & 0x0f`.
/// Four characters need two lookups and produce three bytes.
const PAIR_DECODE_TABLE: [u16; 4096] = build_pair_decode_table();

/// Two sextets (12 bits) to two ASCII characters, packed in a `u32`.
/// Four Base64URL characters need only two lookups instead of four.
const PAIR_ENCODE_TABLE: [u32; 4096] = build_pair_encode_table();

const fn build_pair_encode_table() -> [u32; 4096] {
    let mut table = [0u32; 4096];
    let mut index = 0usize;
    while index < 4096 {
        let first = ALPHABET[index >> 6] as u32;
        let second = ALPHABET[index & 0x3f] as u32;
        table[index] = first | (second << 8);
        index += 1;
    }
    table
}

const fn build_pair_decode_table() -> [u16; 4096] {
    let mut table = [0u16; 4096];
    let mut index = 0usize;
    while index < 4096 {
        let first = ((index >> 6) & 0x3f) as u16;
        let second = (index & 0x3f) as u16;
        let byte = (first << 2) | (second >> 4);
        table[index] = (byte << 4) | (second & 0x0f);
        index += 1;
    }
    table
}

const fn build_decode_table() -> [u8; 256] {
    let mut table = [0xFFu8; 256];
    let mut index = 0usize;
    while index < 64 {
        table[ALPHABET[index] as usize] = index as u8;
        index += 1;
    }
    table
}

/// Codec errors. Each format maps these to its own public error type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The encoded input has the wrong length for the format.
    Length,
    /// A byte is outside the Base64URL alphabet.
    Alphabet,
    /// A padding bit (character padding or byte padding) is set.
    Padding,
}

/// Encode `total_bits` MSB-first bits from `bytes` into `output`.
///
/// Returns the number of characters written, `total_bits.div_ceil(6)`. Any
/// unused trailing bits of the last character are zero.
///
/// # Panics
///
/// Panics if `bytes` is too short for `total_bits` or `output` is too short for
/// the encoded length.
#[allow(unsafe_code)]
#[inline]
pub fn encode_into(bytes: &[u8], total_bits: usize, output: &mut [u8]) -> usize {
    #[cfg(target_arch = "aarch64")]
    if total_bits == 192 && bytes.len() >= 24 && output.len() >= 32 {
        let input: &[u8; 24] = bytes[..24].try_into().expect("length checked");
        // SAFETY: lengths were checked above; NEON is baseline on aarch64.
        unsafe {
            neon::encode_192(input, output);
        }
        return 32;
    }

    let full_bytes = total_bits / 8;
    let remainder = total_bits % 8;
    let encoded_len = total_bits.div_ceil(6);
    assert!(bytes.len() >= full_bytes + usize::from(remainder > 0));
    assert!(output.len() >= encoded_len);

    // Three bytes map to exactly four characters for whole byte groups.
    let triple_bytes = (full_bytes / 3) * 3;
    let mut index = 0usize;
    for chunk in bytes[..triple_bytes].chunks_exact(3) {
        let (first, second, third) = (chunk[0], chunk[1], chunk[2]);
        let first_pair = PAIR_ENCODE_TABLE[(usize::from(first) << 4) | usize::from(second >> 4)];
        let second_pair = PAIR_ENCODE_TABLE[(usize::from(second & 0x0f) << 8) | usize::from(third)];
        output[index] = first_pair as u8;
        output[index + 1] = (first_pair >> 8) as u8;
        output[index + 2] = second_pair as u8;
        output[index + 3] = (second_pair >> 8) as u8;
        index += 4;
    }

    let mut accumulator: u32 = 0;
    let mut pending: u32 = 0;
    for byte in &bytes[triple_bytes..full_bytes] {
        accumulator = (accumulator << 8) | u32::from(*byte);
        pending += 8;
        while pending >= 6 {
            pending -= 6;
            output[index] = ALPHABET[((accumulator >> pending) & 0x3f) as usize];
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
            output[index] = ALPHABET[((accumulator >> pending) & 0x3f) as usize];
            index += 1;
        }
    }

    if pending > 0 {
        output[index] = ALPHABET[((accumulator << (6 - pending)) & 0x3f) as usize];
        index += 1;
    }

    debug_assert_eq!(index, encoded_len);
    index
}

/// Decode the 21-character 126-bit form: 20 characters through the dedicated
/// 5-group SIMD kernel, then the final character in scalar.
#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    feature = "simd-126"
))]
#[allow(unsafe_code)]
fn decode_126_simd(input: &[u8; 21], output: &mut [u8]) -> Result<(), Error> {
    assert!(output.len() >= 16);

    #[cfg(target_arch = "x86_64")]
    {
        let first: &[u8; 20] = input[..20].try_into().expect("length checked");
        // SAFETY: AVX2 was checked by the dispatcher.
        // `decode_20` stores a full 16-byte vector whose last byte is zero;
        // the scalar tail below overwrites it. `output` has at least 16
        // bytes (asserted above).
        let result = unsafe { simd::decode_20(first, output) };
        if result.is_err() {
            output.fill(0);
            return result;
        }
    }

    #[cfg(target_arch = "aarch64")]
    {
        let mut padded = [b'A'; 32];
        padded[..20].copy_from_slice(&input[..20]);
        let mut decoded = [0u8; 24];
        // SAFETY: NEON is baseline on aarch64.
        let result = unsafe { neon::decode_192(&padded, &mut decoded) };
        if result.is_err() {
            output.fill(0);
            return result;
        }
        output[..15].copy_from_slice(&decoded[..15]);
    }

    let last = DECODE_TABLE[input[20] as usize];
    if last == 0xFF {
        output.fill(0);
        return Err(Error::Alphabet);
    }
    // 21 characters are exactly 126 bits, so the last sextet is entirely
    // payload. The two unused bits are the low bits of byte 15, left zero by
    // the left shift below.
    output[15] = last << 2;
    if output.len() > 16 {
        output[16..].fill(0);
    }
    Ok(())
}

/// Decode `input` into the first `total_bits` bits of `output`.
///
/// With the `simd-decode` feature, 192-bit (32-character) inputs use the AVX2
/// (x86_64) or NEON (aarch64) kernel. With `simd-126`, the 21-character form
/// additionally uses a dedicated five-group kernel plus a scalar tail. Every
/// other format, CPU and feature configuration uses the scalar pair-table
/// path. All paths reject malformed input identically and produce
/// byte-identical output.
///
/// # Errors
///
/// See `decode_into_scalar`.
#[allow(unsafe_code)]
#[inline]
pub fn decode_into(
    input: &[u8],
    total_bits: usize,
    byte_len: usize,
    output: &mut [u8],
) -> Result<(), Error> {
    #[cfg(all(target_arch = "x86_64", feature = "simd-126"))]
    if total_bits == 126
        && byte_len == 16
        && input.len() == 21
        && output.len() >= 16
        && std::is_x86_feature_detected!("avx2")
    {
        let array: &[u8; 21] = input.try_into().expect("length checked");
        return decode_126_simd(array, output);
    }

    #[cfg(all(target_arch = "x86_64", feature = "simd-decode"))]
    if total_bits == 192
        && byte_len == 24
        && input.len() == 32
        && std::is_x86_feature_detected!("avx2")
    {
        let array: &[u8; 32] = input.try_into().expect("length checked");
        assert!(output.len() >= 24);
        // SAFETY: the feature detection above guarantees AVX2 support.
        let result = unsafe { simd::decode_192(array, output) };
        // Match the scalar path: it clears the whole buffer before decoding,
        // so an error leaves zeros and any trailing bytes stay zero.
        if result.is_err() {
            output.fill(0);
        } else if output.len() > 24 {
            output[24..].fill(0);
        }
        return result;
    }

    #[cfg(all(target_arch = "aarch64", feature = "simd-126"))]
    if total_bits == 126 && byte_len == 16 && input.len() == 21 && output.len() >= 16 {
        let array: &[u8; 21] = input.try_into().expect("length checked");
        return decode_126_simd(array, output);
    }

    #[cfg(all(target_arch = "aarch64", feature = "simd-decode"))]
    if total_bits == 192 && byte_len == 24 && input.len() == 32 && output.len() >= 24 {
        let array: &[u8; 32] = input.try_into().expect("length checked");
        // SAFETY: lengths were checked above; NEON is baseline on aarch64.
        let result = unsafe { neon::decode_192(array, output) };
        if result.is_err() {
            output.fill(0);
        } else if output.len() > 24 {
            output[24..].fill(0);
        }
        return result;
    }

    decode_into_scalar(input, total_bits, byte_len, output)
}

///
/// `byte_len` is the format's storage length in bytes; the caller passes a
/// buffer of at least that length. The whole buffer is cleared first, so byte
/// padding is zero and any trailing bytes of a larger buffer stay zero.
///
/// # Errors
///
/// Returns [`Error::Length`] for a wrong input length,
/// [`Error::Alphabet`] for a byte outside the alphabet, and
/// [`Error::Padding`] when a padding bit is set. Padding checks make
/// Encode a fixed-size value into a stack-allocated array.
#[inline]
pub(crate) fn encode_fixed<const BITS: usize, const BYTES: usize, const CHARS: usize>(
    bytes: &[u8; BYTES],
) -> [u8; CHARS] {
    debug_assert_eq!(BITS.div_ceil(6), CHARS);
    let mut output = [0u8; CHARS];
    encode_into(bytes, BITS, &mut output);
    output
}

/// Decode a fixed-size value, checking the encoded length first.
///
/// Returns [`Error::Length`] when `input` is not `encoded_len` bytes long;
/// callers map it to their own public error type.
#[inline]
pub(crate) fn decode_fixed<const BITS: usize, const BYTES: usize>(
    input: &str,
    encoded_len: usize,
) -> Result<[u8; BYTES], Error> {
    if input.len() != encoded_len {
        return Err(Error::Length);
    }
    let mut bytes = [0u8; BYTES];
    decode_into(input.as_bytes(), BITS, BYTES, &mut bytes)?;
    Ok(bytes)
}

/// every accepted spelling canonical, so no re-encode comparison is needed.
fn decode_into_scalar(
    input: &[u8],
    total_bits: usize,
    byte_len: usize,
    output: &mut [u8],
) -> Result<(), Error> {
    let encoded_len = total_bits.div_ceil(6);
    if input.len() != encoded_len {
        return Err(Error::Length);
    }
    assert!(output.len() >= byte_len);
    output.fill(0);

    let char_pad = encoded_len * 6 - total_bits;
    let mut position = 0usize;
    let mut index = 0usize;

    // Four characters carry exactly three bytes. A single lookup replaces four
    // shifts and stores, and one OR of the sextets validates the whole group.
    while index + 4 <= input.len() {
        let first = DECODE_TABLE[input[index] as usize];
        let second = DECODE_TABLE[input[index + 1] as usize];
        let third = DECODE_TABLE[input[index + 2] as usize];
        let fourth = DECODE_TABLE[input[index + 3] as usize];
        // Valid sextets are at most 0x3f; a 0xFF sentinel sets a high bit.
        if first | second | third | fourth > 0x3f {
            return Err(Error::Alphabet);
        }
        let first_key = ((u16::from(first) << 6) | u16::from(second)) as usize;
        let second_key = ((u16::from(third) << 6) | u16::from(fourth)) as usize;
        let left = PAIR_DECODE_TABLE[first_key] as usize;
        let right = PAIR_DECODE_TABLE[second_key] as usize;
        output[position] = (left >> 4) as u8;
        output[position + 1] = (((left & 0x0f) << 4) | (right >> 8)) as u8;
        output[position + 2] = ((((right >> 4) & 0x0f) << 4) | (right & 0x0f)) as u8;
        position += 3;
        index += 4;
    }

    // Formats whose length is not a multiple of four characters finish with
    // the bit accumulator (at most three characters remain).
    let mut accumulator = 0u64;
    let mut pending = 0u32;
    for &byte in &input[index..] {
        let digit = DECODE_TABLE[byte as usize];
        if digit == 0xFF {
            return Err(Error::Alphabet);
        }
        accumulator = (accumulator << 6) | u64::from(digit);
        pending += 6;
        while pending >= 8 {
            pending -= 8;
            output[position] = (accumulator >> pending) as u8;
            position += 1;
        }
        accumulator &= (1u64 << pending) - 1;
    }
    if pending > 0 && position < byte_len {
        output[position] = (accumulator << (8 - pending)) as u8;
        position += 1;
    }

    if char_pad > 0 {
        let last = DECODE_TABLE[*input.last().expect("non-empty input") as usize];
        if last & ((1u8 << char_pad) - 1) != 0 {
            return Err(Error::Padding);
        }
    }

    debug_assert_eq!(position, byte_len);
    let byte_pad = byte_len * 8 - total_bits;
    if byte_pad > 0 && output[byte_len - 1] & ((1u8 << byte_pad) - 1) != 0 {
        return Err(Error::Padding);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The previous per-format implementations, kept only as a differential
    // oracle. They are removed once the new codec is proven byte-identical.
    mod legacy {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

        pub fn pair_table_encode(input: &[u8]) -> [u8; 32] {
            let mut table = [0u16; 4096];
            for (value, pair) in table.iter_mut().enumerate() {
                *pair = u16::from(ALPHABET[value >> 6]) | (u16::from(ALPHABET[value & 0x3f]) << 8);
            }
            let mut output = [0u8; 32];
            for group in 0..8 {
                let source = group * 3;
                let value = (u32::from(input[source]) << 16)
                    | (u32::from(input[source + 1]) << 8)
                    | u32::from(input[source + 2]);
                let first = table[(value >> 12) as usize].to_le_bytes();
                let second = table[(value & 0x0fff) as usize].to_le_bytes();
                let target = group * 4;
                output[target..target + 2].copy_from_slice(&first);
                output[target + 2..target + 4].copy_from_slice(&second);
            }
            output
        }

        pub fn generic_encode(bytes: &[u8], total_bits: usize) -> Vec<u8> {
            let full_bytes = total_bits / 8;
            let remainder = total_bits % 8;
            let triple_bytes = if full_bytes >= 9 {
                (full_bytes / 3) * 3
            } else {
                0
            };
            let mut output = Vec::new();
            for chunk in bytes[..triple_bytes].chunks_exact(3) {
                let (first, second, third) = (chunk[0], chunk[1], chunk[2]);
                output.push(ALPHABET[usize::from(first >> 2)]);
                output.push(ALPHABET[usize::from(((first & 0x03) << 4) | (second >> 4))]);
                output.push(ALPHABET[usize::from(((second & 0x0f) << 2) | (third >> 6))]);
                output.push(ALPHABET[usize::from(third & 0x3f)]);
            }
            let mut accumulator: u32 = 0;
            let mut pending: u32 = 0;
            for byte in &bytes[triple_bytes..full_bytes] {
                accumulator = (accumulator << 8) | u32::from(*byte);
                pending += 8;
                while pending >= 6 {
                    pending -= 6;
                    output.push(ALPHABET[((accumulator >> pending) & 0x3f) as usize]);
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
                    output.push(ALPHABET[((accumulator >> pending) & 0x3f) as usize]);
                }
            }
            if pending > 0 {
                output.push(ALPHABET[((accumulator << (6 - pending)) & 0x3f) as usize]);
            }
            output
        }

        pub fn generic_decode(input: &[u8], total_bits: usize) -> Vec<u8> {
            fn digit(byte: u8) -> Option<u8> {
                match byte {
                    b'A'..=b'Z' => Some(byte - b'A'),
                    b'a'..=b'z' => Some(byte - b'a' + 26),
                    b'0'..=b'9' => Some(byte - b'0' + 52),
                    b'-' => Some(62),
                    b'_' => Some(63),
                    _ => None,
                }
            }
            let mut bytes = vec![0u8; total_bits.div_ceil(8)];
            for (index, &byte) in input.iter().enumerate() {
                let value = digit(byte).expect("legacy test uses valid input");
                for offset in 0..6 {
                    if (value >> (5 - offset)) & 1 == 1 {
                        let bit = index * 6 + offset;
                        bytes[bit / 8] |= 1 << (7 - bit % 8);
                    }
                }
            }
            bytes
        }
    }

    pub(super) fn pseudo_random(seed: &mut u64) -> u8 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (*seed >> 56) as u8
    }

    #[test]
    fn matches_legacy_192_bit_encoders() {
        let mut seed = 1u64;
        for _ in 0..2048 {
            let mut bytes = [0u8; 24];
            for byte in &mut bytes {
                *byte = pseudo_random(&mut seed);
            }
            let mut output = [0u8; 32];
            let written = encode_into(&bytes, 192, &mut output);
            assert_eq!(written, 32);
            assert_eq!(output, legacy::pair_table_encode(&bytes));
            assert_eq!(output.as_slice(), legacy::generic_encode(&bytes, 192));

            let mut decoded = [0u8; 24];
            decode_into(&output, 192, 24, &mut decoded).expect("decode");
            assert_eq!(decoded, bytes);
            assert_eq!(decoded.as_slice(), legacy::generic_decode(&output, 192));
        }
    }

    #[test]
    fn matches_legacy_126_bit_encoders() {
        let mut seed = 2u64;
        for _ in 0..2048 {
            let mut bytes = [0u8; 16];
            for byte in &mut bytes {
                *byte = pseudo_random(&mut seed);
            }
            // v5 left-aligns the 126 bits, so the two trailing bits are zero.
            let mut bytes = [0u8; 16];
            for byte in &mut bytes {
                *byte = pseudo_random(&mut seed);
            }
            bytes[15] &= 0xfc;
            let mut output = [0u8; 21];
            let written = encode_into(&bytes, 126, &mut output);
            assert_eq!(written, 21);
            assert_eq!(output.as_slice(), legacy::generic_encode(&bytes, 126));

            let mut decoded = [0u8; 16];
            decode_into(&output, 126, 16, &mut decoded).expect("decode");
            assert_eq!(decoded, bytes);
        }
    }

    #[test]
    fn matches_legacy_variable_width_formats() {
        let mut seed = 3u64;
        for total_bits in [16usize, 22, 32, 64, 126, 128, 192, 256, 512, 1000] {
            let byte_len = total_bits.div_ceil(8);
            let encoded_len = total_bits.div_ceil(6);
            let mut bytes = vec![0u8; byte_len];
            for byte in &mut bytes {
                *byte = pseudo_random(&mut seed);
            }
            // The v2 encoder only looks at `total_bits` bits; clear trailing
            // byte padding so both implementations see the same bit string.
            let byte_pad = byte_len * 8 - total_bits;
            if byte_pad > 0 {
                let mask = !((1u8 << byte_pad) - 1);
                bytes[byte_len - 1] &= mask;
            }
            let char_pad = encoded_len * 6 - total_bits;
            if char_pad > 0 {
                let mask = !((1u8 << char_pad) - 1);
                bytes[byte_len - 1] &= mask;
            }

            let mut output = vec![0u8; encoded_len];
            let written = encode_into(&bytes, total_bits, &mut output);
            assert_eq!(written, encoded_len);
            assert_eq!(output, legacy::generic_encode(&bytes, total_bits));

            let mut decoded = vec![0u8; byte_len];
            decode_into(&output, total_bits, byte_len, &mut decoded).expect("decode");
            assert_eq!(decoded, bytes);
            assert_eq!(decoded, legacy::generic_decode(&output, total_bits));
        }
    }

    #[cfg(all(target_arch = "x86_64", feature = "simd-decode"))]
    #[test]
    fn avx2_matches_scalar_and_rejects_bad_alphabet() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut seed = 9u64;
        for _ in 0..1024 {
            let mut bytes = [0u8; 24];
            for byte in &mut bytes {
                *byte = super::tests::pseudo_random(&mut seed);
            }
            let mut encoded = [0u8; 32];
            encode_into(&bytes, 192, &mut encoded);

            let mut avx = [0u8; 24];
            let mut scalar = [0u8; 24];
            decode_into(&encoded, 192, 24, &mut avx).expect("AVX2 decode");
            super::decode_into_scalar(&encoded, 192, 24, &mut scalar).expect("scalar decode");
            assert_eq!(avx, bytes);
            assert_eq!(avx, scalar);
        }

        let mut valid = [b'A'; 32];
        let mut decoded = [0u8; 24];
        let mut scalar_decoded = [0u8; 24];
        assert_eq!(decode_into(&valid, 192, 24, &mut decoded), Ok(()));
        // Invalid bytes at every position, and every possible byte value at
        // one position: SIMD and scalar must agree exactly.
        for index in 0..32 {
            for value in 0u16..256 {
                valid[index] = value as u8;
                let avx = decode_into(&valid, 192, 24, &mut decoded);
                let scalar = super::decode_into_scalar(&valid, 192, 24, &mut scalar_decoded);
                assert_eq!(avx, scalar, "index {index}, byte {value}");
                if avx.is_ok() {
                    assert_eq!(decoded, scalar_decoded);
                }
                assert_eq!(decoded, scalar_decoded, "buffer state");

                // Oversized buffers must be zeroed identically by both paths.
                let mut avx_buf = [0xEEu8; 40];
                let mut scalar_buf = [0xEEu8; 40];
                let avx = decode_into(&valid, 192, 24, &mut avx_buf);
                let scalar = super::decode_into_scalar(&valid, 192, 24, &mut scalar_buf);
                assert_eq!(avx, scalar);
                assert_eq!(avx_buf, scalar_buf, "oversized buffer state");
            }
            valid[index] = b'A';
        }
    }

    #[cfg(all(target_arch = "x86_64", feature = "simd-126"))]
    #[test]
    fn avx2_126_matches_scalar_and_rejects_bad_alphabet() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        // 126-bit: 20 characters through SIMD, one scalar, two padding bits.
        let mut seed = 13u64;
        for _ in 0..1024 {
            let mut bytes = [0u8; 16];
            for byte in &mut bytes {
                *byte = super::tests::pseudo_random(&mut seed);
            }
            bytes[15] &= 0xfc;
            let id = crate::v5::Id126::from_parts(bytes);
            let mut encoded = [0u8; 21];
            encoded.copy_from_slice(id.encode().as_bytes());

            let mut simd = [0u8; 16];
            let mut scalar = [0u8; 16];
            decode_into(&encoded, 126, 16, &mut simd).expect("126 SIMD decode");
            super::decode_into_scalar(&encoded, 126, 16, &mut scalar).expect("126 scalar decode");
            assert_eq!(simd, scalar);
            assert_eq!(simd, bytes);
        }

        // 21 characters are exactly 126 bits, so every last sextet is
        // canonical; the two storage padding bits come from the left shift.
        let mut last = [b'A'; 21];
        last[20] = b'B';
        let mut out = [0u8; 16];
        let mut scalar_out = [0u8; 16];
        assert_eq!(decode_into(&last, 126, 16, &mut out), Ok(()));
        super::decode_into_scalar(&last, 126, 16, &mut scalar_out).expect("scalar");
        assert_eq!(out, scalar_out);
        assert_eq!(out[15] & 0x03, 0);

        for index in 0..21 {
            let mut bad = [b'A'; 21];
            bad[index] = b'=';
            let mut simd_out = [0xEEu8; 16];
            let mut scalar_out = [0xEEu8; 16];
            let simd_result = decode_into(&bad, 126, 16, &mut simd_out);
            let scalar_result = super::decode_into_scalar(&bad, 126, 16, &mut scalar_out);
            assert_eq!(simd_result, Err(Error::Alphabet), "index {index}");
            assert_eq!(simd_result, scalar_result);
            assert_eq!(simd_out, scalar_out);
        }
    }
    #[cfg(all(target_arch = "aarch64", feature = "simd-decode"))]
    #[test]
    #[allow(unsafe_code)]
    fn neon_kernels_match_scalar() {
        let mut seed = 12u64;
        for _ in 0..1024 {
            let mut bytes = [0u8; 24];
            for byte in &mut bytes {
                *byte = super::tests::pseudo_random(&mut seed);
            }
            let mut encoded = [0u8; 32];
            unsafe { super::neon::encode_192(&bytes, &mut encoded) };
            assert_eq!(encoded, legacy::pair_table_encode(&bytes));

            let mut decoded = [0u8; 24];
            unsafe { super::neon::decode_192(&encoded, &mut decoded) }.expect("decode");
            assert_eq!(decoded, bytes);

            let mut decoded2 = [0u8; 24];
            decode_into(&encoded, 192, 24, &mut decoded2).expect("decode");
            assert_eq!(decoded2, bytes);
        }

        let mut input = [b'A'; 32];
        let mut output = [0u8; 24];
        for index in 0..32 {
            input[index] = b'=';
            assert_eq!(
                unsafe { super::neon::decode_192(&input, &mut output) },
                Err(Error::Alphabet),
                "index {index}"
            );
            input[index] = b'A';
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_126_last_char_matches_scalar() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        for value in 0u8..64 {
            let mut encoded = [b'A'; 21];
            encoded[20] = super::ALPHABET[value as usize];
            let mut simd = [0u8; 16];
            let mut scalar = [0u8; 16];
            decode_into(&encoded, 126, 16, &mut simd).expect("simd");
            super::decode_into_scalar(&encoded, 126, 16, &mut scalar).expect("scalar");
            if simd != scalar {
                println!(
                    "mismatch char={:?} sextet={} simd={} scalar={}",
                    encoded[20] as char, value, simd[15], scalar[15]
                );
            }
            assert_eq!(simd, scalar);
        }
    }

    #[cfg(all(target_arch = "aarch64", feature = "simd-126"))]
    #[test]
    fn neon_126_matches_scalar() {
        // 126-bit path on aarch64: 20 chars through NEON, 1 scalar, padding check.
        let mut seed = 13u64;
        for _ in 0..1024 {
            let mut bytes = [0u8; 16];
            for byte in &mut bytes {
                *byte = super::tests::pseudo_random(&mut seed);
            }
            bytes[15] &= 0xfc;
            let id = crate::v5::Id126::from_parts(bytes);
            let mut encoded = [0u8; 21];
            encoded.copy_from_slice(id.encode().as_bytes());

            let mut decoded = [0u8; 16];
            decode_into(&encoded, 126, 16, &mut decoded).expect("NEON 126 decode");
            assert_eq!(decoded, bytes);
        }

        let mut last = [b'A'; 21];
        last[20] = b'B';
        let mut out = [0u8; 16];
        let mut scalar_out = [0u8; 16];
        assert_eq!(decode_into(&last, 126, 16, &mut out), Ok(()));
        super::decode_into_scalar(&last, 126, 16, &mut scalar_out).expect("scalar");
        assert_eq!(out, scalar_out);
    }

    #[test]
    fn rejects_bad_alphabet_and_padding() {
        let valid = b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        let mut decoded = [0u8; 24];
        assert_eq!(decode_into(valid, 192, 24, &mut decoded), Ok(()));

        let mut bad = *valid;
        bad[0] = b'=';
        assert_eq!(
            decode_into(&bad, 192, 24, &mut decoded),
            Err(Error::Alphabet)
        );
        assert_eq!(
            decode_into(&valid[..31], 192, 24, &mut decoded),
            Err(Error::Length)
        );

        // 21 characters are exactly 126 bits, so all-ones is canonical; the
        // two unused bits of the 16-byte storage are written as zero.
        let ones = b"_____________________";
        let mut decoded126 = [0u8; 16];
        assert_eq!(decode_into(ones, 126, 16, &mut decoded126), Ok(()));
        assert_eq!(decoded126[15] & 0x03, 0);
        let mut zeroed = *ones;
        zeroed[20] = b'8'; // sextet 60
        assert!(decode_into(&zeroed, 126, 16, &mut decoded126).is_ok());

        // A 22-bit format has four characters with two character-padding bits;
        // 'B' (sextet 1) has a set low bit and must be rejected.
        let padded = b"AAAB";
        assert_eq!(
            decode_into(padded, 22, 3, &mut [0u8; 3]),
            Err(Error::Padding)
        );
    }
}
