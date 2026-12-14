//! AVX2 Base64URL decode kernels: 32 characters (192-bit) and 20/21 characters
//! (the SIMD part of 126-bit).
//!
//! Every other width and every CPU without AVX2 uses the scalar codec.

#![allow(unsafe_code)]

use super::Error;

#[cfg(any(
    not(all(feature = "asm", any(target_os = "linux", target_os = "windows"))),
    feature = "simd-126"
))]
use std::arch::x86_64::*;

// v5.5 opt-in "asm mode". Without the feature, LLVM's intrinsic kernel is
// used unchanged. Two files expose the same symbol because SysV and Win64
// pass arguments in different registers. macOS is excluded (symbol prefix).
#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "windows"))]
extern "C" {
    fn railid_decode_192_asm(input: *const u8, output: *mut u8) -> i32;
}
#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "windows"))]
extern "C" {
    fn railid_decode_192_avx512(input: *const u8, output: *mut u8) -> i32;
}
#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "linux"))]
extern "C" {
    fn railid_decode_192_avx512(input: *const u8, output: *mut u8) -> i32;
}
#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "linux"))]
extern "C" {
    fn railid_decode_192_asm(input: *const u8, output: *mut u8) -> i32;
}

#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "windows"))]
std::arch::global_asm!(include_str!("decode_192_asm_win64.s"), options(att_syntax));
#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "linux"))]
std::arch::global_asm!(include_str!("decode_192_asm_sysv.s"), options(att_syntax));

#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "windows"))]
std::arch::global_asm!(include_str!("decode_192_avx512_win64.s"));
#[cfg(all(target_arch = "x86_64", feature = "asm", target_os = "linux"))]
std::arch::global_asm!(include_str!("decode_192_avx512_sysv.s"));

/// Validate and map one 32-byte character vector to 32 sextets.
///
/// Only the low `valid_bits` bytes are validated; the remaining bytes are
/// padding 'A' bytes supplied by the caller.
#[target_feature(enable = "avx2")]
#[cfg(any(
    not(all(feature = "asm", any(target_os = "linux", target_os = "windows"))),
    feature = "simd-126"
))]
unsafe fn sextets_32(source: __m256i, valid_bits: u32) -> Result<__m256i, Error> {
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
    let bad = _mm256_movemask_epi8(_mm256_andnot_si256(valid, _mm256_set1_epi8(-1))) as u32;
    let mask = if valid_bits >= 32 {
        u32::MAX
    } else {
        (1u32 << valid_bits) - 1
    };
    if bad & mask != 0 {
        return Err(Error::Alphabet);
    }

    let mut sextets = _mm256_blendv_epi8(upper, _mm256_add_epi8(lower, twenty_six), lower_ok);
    sextets = _mm256_blendv_epi8(sextets, _mm256_add_epi8(digit, fifty_two), digit_ok);
    sextets = _mm256_blendv_epi8(sextets, sixty_two, minus_ok);
    Ok(_mm256_blendv_epi8(
        sextets,
        _mm256_set1_epi8(63),
        underscore_ok,
    ))
}

/// Compact each 128-bit lane's four u32 groups into 12 contiguous bytes.
#[target_feature(enable = "avx2")]
#[cfg(any(
    not(all(feature = "asm", any(target_os = "linux", target_os = "windows"))),
    feature = "simd-126"
))]
unsafe fn compact_groups(packed: __m256i) -> __m256i {
    _mm256_shuffle_epi8(
        packed,
        _mm256_setr_epi8(
            2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, -1, -1, -1, -1, 2, 1, 0, 6, 5, 4, 10, 9, 8, 14,
            13, 12, -1, -1, -1, -1,
        ),
    )
}

/// Pack eight four-sextet groups into 24 bytes with two vector stores.
#[cfg(not(all(feature = "asm", any(target_os = "linux", target_os = "windows"))))]
#[target_feature(enable = "avx2")]
unsafe fn pack_groups(sextets: __m256i, output: &mut [u8]) {
    debug_assert!(output.len() >= 24);
    let weights8 = _mm256_setr_epi8(
        64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1,
        64, 1, 64, 1, 64, 1,
    );
    let pairs = _mm256_maddubs_epi16(sextets, weights8);
    let weights16 = _mm256_setr_epi16(
        4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1,
    );
    let compact = compact_groups(_mm256_madd_epi16(pairs, weights16));
    let mut scratch = [0u8; 32];
    _mm256_storeu_si256(scratch.as_mut_ptr().cast::<__m256i>(), compact);
    std::ptr::copy_nonoverlapping(scratch.as_ptr(), output.as_mut_ptr(), 12);
    std::ptr::copy_nonoverlapping(scratch[16..].as_ptr(), output[12..].as_mut_ptr(), 12);
}

/// Decode 32 Base64URL characters into 24 bytes.
///
/// # Safety
///
/// The caller must ensure the CPU supports AVX2.
#[cfg(all(
    target_arch = "x86_64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
))]
#[target_feature(enable = "avx2")]
pub(super) unsafe fn decode_192(input: &[u8; 32], output: &mut [u8]) -> Result<(), Error> {
    debug_assert!(output.len() >= 24);
    let status = if std::is_x86_feature_detected!("avx512f")
        && std::is_x86_feature_detected!("avx512bw")
        && std::is_x86_feature_detected!("avx512vl")
    {
        railid_decode_192_avx512(input.as_ptr(), output.as_mut_ptr())
    } else {
        railid_decode_192_asm(input.as_ptr(), output.as_mut_ptr())
    };
    if output.len() > 24 {
        output[24..].fill(0);
    }
    if status == 0 {
        Ok(())
    } else {
        Err(Error::Alphabet)
    }
}

/// Decode 32 Base64URL characters into 24 bytes.
///
/// # Safety
///
/// The caller must ensure the CPU supports AVX2.
#[cfg(not(all(
    target_arch = "x86_64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
)))]
#[target_feature(enable = "avx2")]
pub(super) unsafe fn decode_192(input: &[u8; 32], output: &mut [u8]) -> Result<(), Error> {
    let source = _mm256_loadu_si256(input.as_ptr().cast::<__m256i>());
    let sextets = sextets_32(source, 32)?;
    pack_groups(sextets, output);
    Ok(())
}

/// Write five packed three-byte groups (15 bytes) with one vector store.
///
/// The 16th stored byte is zero (the shuffle zero-fills unused lanes) and
/// the caller overwrites it with the scalar tail byte, so the caller must
/// provide at least 16 writable bytes even though only 15 are meaningful.
#[cfg(feature = "simd-126")]
#[target_feature(enable = "avx2")]
unsafe fn store_5_groups(packed: __m256i, output: &mut [u8]) {
    debug_assert!(output.len() >= 16);
    // Compact bytes 0..2, 4..6, 8..10, 12..14 of each 128-bit lane into the
    // low bytes of that lane; invalid lanes are marked with 0x80.
    let compact = compact_groups(packed);
    let low = _mm256_castsi256_si128(compact);
    let high = _mm256_extracti128_si256::<1>(compact);
    // Move the fifth group (bytes 0..2 of `high`) into bytes 12..14 and keep
    // bytes 0..11 from `low`.
    let high_shifted = _mm_slli_si128::<12>(high);
    let combined = _mm_blend_epi32::<0x8>(low, high_shifted);
    _mm_storeu_si128(output.as_mut_ptr().cast::<__m128i>(), combined);
}

/// Decode the first 20 characters of a 126-bit value into 15 bytes.
///
/// # Safety
///
/// The caller must ensure the CPU supports AVX2 and that `output` has at
/// least 16 writable bytes (the vector store also writes a zero byte at
/// offset 15, which the caller overwrites).
#[cfg(feature = "simd-126")]
#[target_feature(enable = "avx2")]
pub(super) unsafe fn decode_20(input: &[u8; 20], output: &mut [u8]) -> Result<(), Error> {
    // Two loads cover all 20 characters without building a padded stack
    // buffer. Bytes past the 20th are zero and ignored by the 20-bit
    // validation mask, so they cannot affect either validation or output.
    let low = _mm_loadu_si128(input.as_ptr().cast::<__m128i>());
    let tail = std::ptr::read_unaligned(input[16..].as_ptr().cast::<u32>());
    let high = _mm_cvtsi32_si128(tail as i32);
    let source = _mm256_inserti128_si256(_mm256_castsi128_si256(low), high, 1);
    let sextets = sextets_32(source, 20)?;

    let weights8 = _mm256_setr_epi8(
        64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1, 64, 1,
        64, 1, 64, 1, 64, 1,
    );
    let pairs = _mm256_maddubs_epi16(sextets, weights8);
    let weights16 = _mm256_setr_epi16(
        4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1, 4096, 1,
    );
    store_5_groups(_mm256_madd_epi16(pairs, weights16), output);
    Ok(())
}

/// Direct tests of the assembly kernels, bypassing the runtime dispatch so
/// both the AVX2 and AVX-512 paths are checked on every capable host.
#[cfg(all(
    test,
    target_arch = "x86_64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
))]
mod asm_tests {
    use super::*;
    use crate::base64url::tests::pseudo_random;

    fn avx512_available() -> bool {
        std::is_x86_feature_detected!("avx512f")
            && std::is_x86_feature_detected!("avx512bw")
            && std::is_x86_feature_detected!("avx512vl")
    }

    #[test]
    #[allow(unsafe_code)]
    fn asm_kernels_match_scalar_and_zero_on_error() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let avx2 = |input: &[u8; 32], out: &mut [u8; 24]| unsafe {
            railid_decode_192_asm(input.as_ptr(), out.as_mut_ptr())
        };
        let avx512 = |input: &[u8; 32], out: &mut [u8; 24]| unsafe {
            railid_decode_192_avx512(input.as_ptr(), out.as_mut_ptr())
        };

        let mut seed = 77u64;
        for round in 0..4096u32 {
            let mut bytes = [0u8; 24];
            for byte in &mut bytes {
                *byte = pseudo_random(&mut seed);
            }
            let mut encoded = [0u8; 32];
            crate::base64url::encode_into(&bytes, 192, &mut encoded);

            let mut expected = [0u8; 24];
            crate::base64url::decode_into_scalar(&encoded, 192, 24, &mut expected).unwrap();

            let mut out = [0xEEu8; 24];
            assert_eq!(avx2(&encoded, &mut out), 0);
            assert_eq!(out, expected, "AVX2 packing, round {round}");

            if avx512_available() {
                let mut out = [0xEEu8; 24];
                assert_eq!(avx512(&encoded, &mut out), 0);
                assert_eq!(out, expected, "AVX-512 packing, round {round}");
            }

            // One invalid character: every kernel must zero all 24 bytes.
            let mut bad = encoded;
            bad[(round % 32) as usize] = b'=';
            let mut out = [0xEEu8; 24];
            assert_eq!(avx2(&bad, &mut out), 1);
            assert_eq!(out, [0u8; 24], "AVX2 error path, round {round}");
            if avx512_available() {
                let mut out = [0xEEu8; 24];
                assert_eq!(avx512(&bad, &mut out), 1);
                assert_eq!(out, [0u8; 24], "AVX-512 error path, round {round}");
            }
        }
    }
}
