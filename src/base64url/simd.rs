//! AVX2 Base64URL decode kernel for the 192-bit (32-character) format.
//!
//! Every other width and every CPU without AVX2 uses the scalar codec. The
//! kernel is deliberately tiny: alphabet validation plus 32 -> 24 byte packing.

#![allow(unsafe_code)]

use super::Error;

use std::arch::x86_64::*;

/// Decode 32 Base64URL characters into 24 bytes.
///
/// # Errors
///
/// Returns [`Error::Alphabet`] if any byte is outside the alphabet.
///
/// # Safety
///
/// The caller must ensure the CPU supports AVX2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn decode_192(input: &[u8; 32], output: &mut [u8]) -> Result<(), Error> {
    debug_assert!(output.len() >= 24);

    let source = _mm256_loadu_si256(input.as_ptr().cast::<__m256i>());
    let twenty_six = _mm256_set1_epi8(26);
    let fifty_two = _mm256_set1_epi8(52);
    let sixty_two = _mm256_set1_epi8(62);

    let upper = _mm256_sub_epi8(source, _mm256_set1_epi8(b'A' as i8));
    let lower = _mm256_sub_epi8(source, _mm256_set1_epi8(b'a' as i8));
    let digit = _mm256_sub_epi8(source, _mm256_set1_epi8(b'0' as i8));

    // Signed comparisons are safe: all alphabet bytes are below 0x80.
    let upper_ok = _mm256_and_si256(
        _mm256_cmpgt_epi8(upper, _mm256_set1_epi8(-1)),
        _mm256_cmpgt_epi8(twenty_six, upper),
    );
    let lower_ok = _mm256_and_si256(
        _mm256_cmpgt_epi8(lower, _mm256_set1_epi8(-1)),
        _mm256_cmpgt_epi8(twenty_six, lower),
    );
    let digit_ok = _mm256_and_si256(
        _mm256_cmpgt_epi8(digit, _mm256_set1_epi8(-1)),
        _mm256_cmpgt_epi8(_mm256_set1_epi8(10), digit),
    );
    let minus_ok = _mm256_cmpeq_epi8(source, _mm256_set1_epi8(b'-' as i8));
    let underscore_ok = _mm256_cmpeq_epi8(source, _mm256_set1_epi8(b'_' as i8));

    let valid = _mm256_or_si256(
        _mm256_or_si256(upper_ok, lower_ok),
        _mm256_or_si256(_mm256_or_si256(digit_ok, minus_ok), underscore_ok),
    );
    if _mm256_movemask_epi8(_mm256_andnot_si256(valid, _mm256_set1_epi8(-1))) != 0 {
        return Err(Error::Alphabet);
    }

    let mut sextets = _mm256_blendv_epi8(upper, _mm256_add_epi8(lower, twenty_six), lower_ok);
    sextets = _mm256_blendv_epi8(sextets, _mm256_add_epi8(digit, fifty_two), digit_ok);
    sextets = _mm256_blendv_epi8(sextets, sixty_two, minus_ok);
    sextets = _mm256_blendv_epi8(sextets, _mm256_set1_epi8(63), underscore_ok);

    // d0*64 + d1 and d2*64 + d3, then (first << 12) | second -> 24 bits.
    let weights8 = _mm256_setr_epi8(
        64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1,
        64, 1, 64, 1, 64, 1,
    );
    let pairs = _mm256_maddubs_epi16(sextets, weights8);
    let weights16 = _mm256_setr_epi16(
        4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1,
    );
    let packed = _mm256_madd_epi16(pairs, weights16);

    let mut lanes = [0u32; 8];
    _mm256_storeu_si256(lanes.as_mut_ptr().cast::<__m256i>(), packed);
    for (index, value) in lanes.iter().enumerate() {
        output[index * 3] = (*value >> 16) as u8;
        output[index * 3 + 1] = (*value >> 8) as u8;
        output[index * 3 + 2] = *value as u8;
    }
    Ok(())
}

/// Two Base64URL characters packed into the low 16 bits of a `u32`.
const PAIR_ENCODE_TABLE: [u32; 4096] = build_pair_encode_table();

const fn build_pair_encode_table() -> [u32; 4096] {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut table = [0u32; 4096];
    let mut value = 0usize;
    while value < 4096 {
        let first = alphabet[value >> 6] as u32;
        let second = alphabet[value & 0x3f] as u32;
        table[value] = first | (second << 8);
        value += 1;
    }
    table
}

/// Encode 24 bytes into 32 Base64URL characters with AVX2/SSE4.1 gather.
///
/// # Safety
///
/// The caller must ensure the CPU supports AVX2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn encode_192(input: &[u8; 24], output: &mut [u8]) {
    debug_assert!(output.len() >= 32);

    let mut padded = [0u8; 32];
    padded[..24].copy_from_slice(input);
    // Each 12-byte half holds four 3-byte groups. Load 16 bytes at each
    // offset so the shuffle indices always stay within one 128-bit lane.
    let pairs_first = _mm_setr_epi8(0, 1, 3, 4, 6, 7, 9, 10, -1, -1, -1, -1, -1, -1, -1, -1);
    let pairs_second = _mm_setr_epi8(1, 2, 4, 5, 7, 8, 10, 11, -1, -1, -1, -1, -1, -1, -1, -1);
    let base = PAIR_ENCODE_TABLE.as_ptr().cast::<i32>();

    for half in 0..2usize {
        let source = _mm_loadu_si128(padded[half * 12..].as_ptr().cast::<__m128i>());
        let first_bytes = _mm_shuffle_epi8(source, pairs_first);
        let second_bytes = _mm_shuffle_epi8(source, pairs_second);
        let (v_first, v_second) = (first_bytes, second_bytes);

        // A u16 lane holds b0 | b1 << 8. Build the two 12-bit pair-table
        // indices: (b0 << 4) | (b1 >> 4) and ((b1 & 15) << 8) | b2.
        // Build the two 12-bit pair-table indices for each 3-byte group.
        let mut first_pairs = [0u8; 16];
        let mut second_pairs = [0u8; 16];
        _mm_storeu_si128(first_pairs.as_mut_ptr().cast::<__m128i>(), v_first);
        _mm_storeu_si128(second_pairs.as_mut_ptr().cast::<__m128i>(), v_second);

        let mut indices_a = [0u16; 4];
        let mut indices_b = [0u16; 4];
        for group in 0..4 {
            let b0 = u16::from(first_pairs[group * 2]);
            let b1 = u16::from(first_pairs[group * 2 + 1]);
            let b2 = u16::from(second_pairs[group * 2 + 1]);
            indices_a[group] = (b0 << 4) | (b1 >> 4);
            indices_b[group] = ((b1 & 0x0f) << 8) | b2;
        }
        let index_first = _mm_cvtepu16_epi32(_mm_loadu_si128(indices_a.as_ptr().cast::<__m128i>()));
        let index_second =
            _mm_cvtepu16_epi32(_mm_loadu_si128(indices_b.as_ptr().cast::<__m128i>()));

        let mut pairs_a = [0u32; 4];
        let mut pairs_b = [0u32; 4];
        _mm_storeu_si128(
            pairs_a.as_mut_ptr().cast::<__m128i>(),
            _mm_i32gather_epi32(base, index_first, 4),
        );
        _mm_storeu_si128(
            pairs_b.as_mut_ptr().cast::<__m128i>(),
            _mm_i32gather_epi32(base, index_second, 4),
        );

        for group in 0..4 {
            let at = half * 16 + group * 4;
            output[at] = pairs_a[group] as u8;
            output[at + 1] = (pairs_a[group] >> 8) as u8;
            output[at + 2] = pairs_b[group] as u8;
            output[at + 3] = (pairs_b[group] >> 8) as u8;
        }
    }
}
