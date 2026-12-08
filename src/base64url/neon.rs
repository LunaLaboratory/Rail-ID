//! NEON Base64URL kernels for the 192-bit (32-character) format.
//!
//! NEON is baseline on aarch64, so no runtime feature detection is needed.
//! Every other format/target uses the scalar codec. The kernels are
//! compile-checked for `aarch64-unknown-linux-gnu` and differential-tested on
//! real aarch64 hardware (Raspberry Pi 4, Rust 1.85).

#![allow(unsafe_code)]

use std::arch::aarch64::*;

#[cfg(feature = "simd-decode")]
use super::Error;

// v5.x asm experiment: hand-written NEON kernel for the 192-bit decoder.
#[cfg(all(
    target_arch = "aarch64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
))]
extern "C" {
    fn railid_decode_192_neon_asm(input: *const u8, output: *mut u8) -> i32;
}

#[cfg(all(
    target_arch = "aarch64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
))]
std::arch::global_asm!(include_str!("decode_192_asm_neon.s"));

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[inline]
fn alphabet4() -> uint8x16x4_t {
    // `vqtbl4q_u8` selects one of the four 16-byte tables with the high nibble
    // of the index and a byte within that table with the low nibble. The
    // alphabet must therefore be split into four *different* chunks; repeating
    // the first chunk makes every sextet >= 16 encode as A..P.
    unsafe {
        uint8x16x4_t(
            vld1q_u8(ALPHABET[0..16].as_ptr()),
            vld1q_u8(ALPHABET[16..32].as_ptr()),
            vld1q_u8(ALPHABET[32..48].as_ptr()),
            vld1q_u8(ALPHABET[48..64].as_ptr()),
        )
    }
}

/// Map eight Base64URL bytes to eight sextets, rejecting invalid bytes.
#[cfg(feature = "simd-decode")]
#[cfg(not(all(
    target_arch = "aarch64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
)))]
#[inline]
fn sextets(input: uint8x8_t) -> Result<uint8x8_t, Error> {
    unsafe {
        let upper = vsub_u8(input, vdup_n_u8(b'A'));
        let lower = vsub_u8(input, vdup_n_u8(b'a'));
        let digit = vsub_u8(input, vdup_n_u8(b'0'));
        let upper_ok = vcle_u8(upper, vdup_n_u8(25));
        let lower_ok = vcle_u8(lower, vdup_n_u8(25));
        let digit_ok = vcle_u8(digit, vdup_n_u8(9));
        let minus_ok = vceq_u8(input, vdup_n_u8(b'-'));
        let underscore_ok = vceq_u8(input, vdup_n_u8(b'_'));

        let valid = vorr_u8(
            vorr_u8(upper_ok, lower_ok),
            vorr_u8(vorr_u8(digit_ok, minus_ok), underscore_ok),
        );
        if vmaxv_u8(vmvn_u8(valid)) != 0 {
            return Err(Error::Alphabet);
        }

        let mut value = vbsl_u8(lower_ok, vadd_u8(lower, vdup_n_u8(26)), upper);
        value = vbsl_u8(digit_ok, vadd_u8(digit, vdup_n_u8(52)), value);
        value = vbsl_u8(minus_ok, vdup_n_u8(62), value);
        Ok(vbsl_u8(underscore_ok, vdup_n_u8(63), value))
    }
}

#[inline]
fn encode_sextets(sextets: uint8x8_t) -> uint8x8_t {
    unsafe {
        let indices = vcombine_u8(sextets, vdup_n_u8(0));
        vget_low_u8(vqtbl4q_u8(alphabet4(), indices))
    }
}

/// Decode 32 Base64URL characters into 24 bytes.
///
/// # Errors
///
/// [`Error::Alphabet`] when any byte is outside the Base64URL alphabet.
///
/// # Safety
///
/// `input` must point to 32 readable bytes and `output` to 24 writable bytes.
/// Decode 32 Base64URL characters into 24 bytes using the hand-written
/// NEON kernel (opt-in `asm` feature).
///
/// # Safety
///
/// `input` must point to 32 readable bytes and `output` to 24 writable bytes.
#[cfg(all(
    target_arch = "aarch64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
))]
#[allow(unsafe_code)]
pub(super) unsafe fn decode_192(input: &[u8; 32], output: &mut [u8]) -> Result<(), Error> {
    debug_assert!(output.len() >= 24);
    let status = railid_decode_192_neon_asm(input.as_ptr(), output.as_mut_ptr());
    if output.len() > 24 {
        output[24..].fill(0);
    }
    if status == 0 {
        Ok(())
    } else {
        Err(Error::Alphabet)
    }
}

#[cfg(feature = "simd-decode")]
#[cfg(not(all(
    target_arch = "aarch64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
)))]
pub(super) unsafe fn decode_192(input: &[u8; 32], output: &mut [u8]) -> Result<(), Error> {
    debug_assert!(output.len() >= 24);
    let chars = vld4_u8(input.as_ptr());
    let s0 = sextets(chars.0)?;
    let s1 = sextets(chars.1)?;
    let s2 = sextets(chars.2)?;
    let s3 = sextets(chars.3)?;

    let first = vorr_u8(vshl_n_u8(s0, 2), vshr_n_u8(s1, 4));
    let second = vorr_u8(vshl_n_u8(s1, 4), vshr_n_u8(s2, 2));
    let third = vorr_u8(vshl_n_u8(s2, 6), s3);
    vst3_u8(output.as_mut_ptr(), uint8x8x3_t(first, second, third));
    Ok(())
}

/// Encode 24 bytes into 32 Base64URL characters.
///
/// # Safety
///
/// `input` must point to 24 readable bytes and `output` to 32 writable bytes.
pub(super) unsafe fn encode_192(input: &[u8; 24], output: &mut [u8]) {
    debug_assert!(output.len() >= 32);
    let bytes = vld3_u8(input.as_ptr());
    let s0 = vshr_n_u8(bytes.0, 2);
    let s1 = vorr_u8(
        vshl_n_u8(vand_u8(bytes.0, vdup_n_u8(3)), 4),
        vshr_n_u8(bytes.1, 4),
    );
    let s2 = vorr_u8(
        vshl_n_u8(vand_u8(bytes.1, vdup_n_u8(15)), 2),
        vshr_n_u8(bytes.2, 6),
    );
    let s3 = vand_u8(bytes.2, vdup_n_u8(63));

    vst4_u8(
        output.as_mut_ptr(),
        uint8x8x4_t(
            encode_sextets(s0),
            encode_sextets(s1),
            encode_sextets(s2),
            encode_sextets(s3),
        ),
    );
}

#[cfg(all(
    test,
    target_arch = "aarch64",
    feature = "asm",
    any(target_os = "linux", target_os = "windows")
))]
mod asm_tests {
    use super::*;
    use crate::base64url::tests::pseudo_random;

    #[test]
    #[allow(unsafe_code)]
    fn neon_asm_matches_scalar_and_zero_on_error() {
        let mut seed = 91u64;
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
            let status = unsafe { railid_decode_192_neon_asm(encoded.as_ptr(), out.as_mut_ptr()) };
            assert_eq!(status, 0);
            assert_eq!(out, expected, "packing, round {round}");

            let mut bad = encoded;
            bad[(round % 32) as usize] = b'=';
            let mut out = [0xEEu8; 24];
            let status = unsafe { railid_decode_192_neon_asm(bad.as_ptr(), out.as_mut_ptr()) };
            assert_eq!(status, 1);
            assert_eq!(out, [0u8; 24], "error path, round {round}");
        }
    }
}
