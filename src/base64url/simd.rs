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
        _mm256_or_si256(
            _mm256_or_si256(digit_ok, minus_ok),
            underscore_ok,
        ),
    );
    if _mm256_movemask_epi8(_mm256_andnot_si256(valid, _mm256_set1_epi8(-1))) != 0 {
        return Err(Error::Alphabet);
    }

    let mut sextets = _mm256_blendv_epi8(upper, _mm256_add_epi8(lower, twenty_six), lower_ok);
    sextets = _mm256_blendv_epi8(sextets, _mm256_add_epi8(digit, fifty_two), digit_ok);
    sextets = _mm256_blendv_epi8(sextets, sixty_two, minus_ok);
    sextets = _mm256_blendv_epi8(
        sextets,
        _mm256_set1_epi8(63),
        underscore_ok,
    );

    // d0*64 + d1 and d2*64 + d3, then (first << 12) | second -> 24 bits.
    let weights8 = _mm256_setr_epi8(
        64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1,
        64, 1, 64, 1, 64, 1, 64, 1,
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
