//! C ABI for the `railid` crate.
//!
//! Every function writes into caller-owned memory and returns a status code;
//! no allocation or Rust type crosses the boundary. The library is fail-closed:
//! the TPM profile never falls back to OS-only randomness.
//!
//! Build with:
//!
//! ```bash
//! cargo build --manifest-path railid-capi/Cargo.toml --release
//! cargo build --manifest-path railid-capi/Cargo.toml --release --features tpm
//! ```
#![allow(unsafe_code)]

use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::slice;
use std::str;

use railid::{
    generate, generate_many_encoded_into, generate_os_only, reset_after_fork, Profile, RailIdError,
    ENCODED_LEN,
};

/// Success.
pub const RAILID_OK: i32 = 0;
/// A required output pointer was null.
pub const RAILID_ERROR_NULL_POINTER: i32 = -1;
/// The output buffer is smaller than the encoded IDs require.
pub const RAILID_ERROR_BUFFER_TOO_SMALL: i32 = -2;
/// The timestamp does not fit in the v1 field.
pub const RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE: i32 = -3;
/// No usable TPM 2.0 device was available.
pub const RAILID_ERROR_TPM_UNAVAILABLE: i32 = -4;
/// The TPM did not provide random bytes.
pub const RAILID_ERROR_TPM_RANDOM_FAILURE: i32 = -5;
/// The operating system CSPRNG failed.
pub const RAILID_ERROR_OS_RANDOM_FAILURE: i32 = -6;
/// A batch size cannot be represented in memory.
pub const RAILID_ERROR_CAPACITY_OVERFLOW: i32 = -7;
/// The input was invalid (reserved for future decode entry points).
pub const RAILID_ERROR_INVALID_INPUT: i32 = -8;
/// The profile argument is not `0` (TPM) or `1` (OS-only).
pub const RAILID_ERROR_INVALID_PROFILE: i32 = -9;
/// An unexpected panic was caught at the FFI boundary.
pub const RAILID_ERROR_PANIC: i32 = -99;

/// TPM 2.0 hybrid profile selector.
pub const RAILID_PROFILE_TPM_HYBRID: u32 = 0;
/// Explicitly degraded OS-only profile selector.
pub const RAILID_PROFILE_OS_ONLY: u32 = 1;

/// Number of ASCII bytes in an encoded RailID v4 value (126 bits).
pub const RAILID_V4_ENCODED_LEN: usize = 21;

/// Number of ASCII bytes in an encoded v5-192 / v5-126 value.
pub const RAILID_V5_192_ENCODED_LEN: usize = 32;
pub const RAILID_V5_126_ENCODED_LEN: usize = 21;
/// Number of raw bytes written by [`railid_v5_192_decode`].
pub const RAILID_V5_192_BINARY_LEN: usize = 24;
/// Number of raw bytes written by [`railid_v5_126_decode`].
pub const RAILID_V5_126_BINARY_LEN: usize = 16;

/// C ABI revision. This is independent of the crate version and only changes
/// when an exported signature or the status-code contract changes.
pub const RAILID_ABI_VERSION: u32 = 5;

/// Largest TPM-hybrid batch accepted by [`railid_generate_many_encoded`].
pub const RAILID_MAX_TPM_BATCH_IDS: usize = 1_024;
/// Largest OS-only batch accepted by [`railid_generate_many_encoded`].
pub const RAILID_MAX_OS_ONLY_BATCH_IDS: usize = 1_000_000;

fn batch_limit(profile: Profile) -> usize {
    match profile {
        Profile::TpmHybrid => RAILID_MAX_TPM_BATCH_IDS,
        Profile::OsOnlyDegraded => RAILID_MAX_OS_ONLY_BATCH_IDS,
    }
}

fn error_code(error: RailIdError) -> i32 {
    match error {
        RailIdError::TimestampOutOfRange => RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE,
        RailIdError::TpmUnavailable => RAILID_ERROR_TPM_UNAVAILABLE,
        RailIdError::TpmRandomFailure => RAILID_ERROR_TPM_RANDOM_FAILURE,
        RailIdError::OsRandomFailure => RAILID_ERROR_OS_RANDOM_FAILURE,
        RailIdError::CapacityOverflow => RAILID_ERROR_CAPACITY_OVERFLOW,
        RailIdError::InvalidEncoding | RailIdError::InvalidLength => RAILID_ERROR_INVALID_INPUT,
    }
}

/// Generate one TPM-hybrid ID and write 32 unpadded Base64URL bytes to `out`.
///
/// The TPM profile is fail-closed: if the TPM is unavailable, the function
/// returns [`RAILID_ERROR_TPM_UNAVAILABLE`] and writes nothing.
///
/// # Safety
///
/// `out` must point to at least `len` writable bytes. `len` must be at least 32.
#[no_mangle]
pub unsafe extern "C" fn railid_generate_encoded(out: *mut u8, len: usize) -> i32 {
    generate_encoded(Profile::TpmHybrid, out, len)
}

/// Generate one OS-only ID and write 32 unpadded Base64URL bytes to `out`.
///
/// # Safety
///
/// `out` must point to at least `len` writable bytes. `len` must be at least 32.
#[no_mangle]
pub unsafe extern "C" fn railid_generate_os_only_encoded(out: *mut u8, len: usize) -> i32 {
    generate_encoded(Profile::OsOnlyDegraded, out, len)
}

unsafe fn generate_encoded(profile: Profile, out: *mut u8, len: usize) -> i32 {
    if out.is_null() {
        return RAILID_ERROR_NULL_POINTER;
    }
    if len < ENCODED_LEN {
        return RAILID_ERROR_BUFFER_TOO_SMALL;
    }

    let result = catch_unwind(AssertUnwindSafe(|| {
        let id = match profile {
            Profile::TpmHybrid => generate()?,
            Profile::OsOnlyDegraded => generate_os_only()?,
        };
        // SAFETY: the caller guarantees `len >= 32` writable bytes.
        let output = slice::from_raw_parts_mut(out, ENCODED_LEN);
        id.encode_into(output);
        Ok(())
    }));

    match result {
        Ok(Ok(())) => RAILID_OK,
        Ok(Err(error)) => error_code(error),
        Err(_) => RAILID_ERROR_PANIC,
    }
}

fn v4_error_code(error: railid::v4::Error) -> i32 {
    use railid::v4::Error;
    match error {
        Error::TimestampOutOfRange => RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE,
        Error::InvalidLength | Error::InvalidEncoding => RAILID_ERROR_INVALID_INPUT,
        Error::CapacityOverflow => RAILID_ERROR_CAPACITY_OVERFLOW,
        Error::OsRandomFailure => RAILID_ERROR_OS_RANDOM_FAILURE,
        Error::TpmUnavailable => RAILID_ERROR_TPM_UNAVAILABLE,
        Error::TpmRandomFailure => RAILID_ERROR_TPM_RANDOM_FAILURE,
        Error::WorkerFailure => RAILID_ERROR_PANIC,
    }
}

/// Generate one RailID v4 value with the TPM 2.0 hybrid profile and write
/// 21 unpadded Base64URL bytes to `out`.
///
/// The TPM profile is fail-closed: if the TPM is unavailable, the function
/// returns [`RAILID_ERROR_TPM_UNAVAILABLE`] and writes nothing. There is no
/// OS-only fallback; use [`railid_v4_generate_os_only_encoded`] explicitly.
///
/// # Safety
///
/// `out` must point to at least `len` writable bytes. `len` must be at least
/// [`RAILID_V4_ENCODED_LEN`] (21).
#[no_mangle]
pub unsafe extern "C" fn railid_v4_generate_encoded(out: *mut u8, len: usize) -> i32 {
    v4_generate_encoded(Profile::TpmHybrid, out, len)
}

/// Generate one RailID v4 value with the explicitly degraded OS-only profile
/// and write 21 unpadded Base64URL bytes to `out`.
///
/// # Safety
///
/// `out` must point to at least `len` writable bytes. `len` must be at least
/// [`RAILID_V4_ENCODED_LEN`] (21).
#[no_mangle]
pub unsafe extern "C" fn railid_v4_generate_os_only_encoded(out: *mut u8, len: usize) -> i32 {
    v4_generate_encoded(Profile::OsOnlyDegraded, out, len)
}

unsafe fn v4_generate_encoded(profile: Profile, out: *mut u8, len: usize) -> i32 {
    if out.is_null() {
        return RAILID_ERROR_NULL_POINTER;
    }
    if len < RAILID_V4_ENCODED_LEN {
        return RAILID_ERROR_BUFFER_TOO_SMALL;
    }

    let result = catch_unwind(AssertUnwindSafe(|| {
        let id = match profile {
            Profile::TpmHybrid => railid::v4::Id126::generate(Profile::TpmHybrid)?,
            Profile::OsOnlyDegraded => railid::v4::Id126::generate_os_only()?,
        };
        // SAFETY: the caller guarantees `len >= 21` writable bytes.
        let output = slice::from_raw_parts_mut(out, RAILID_V4_ENCODED_LEN);
        output.copy_from_slice(id.encode_array().as_bytes());
        Ok(())
    }));

    match result {
        Ok(Ok(())) => RAILID_OK,
        Ok(Err(error)) => v4_error_code(error),
        Err(_) => RAILID_ERROR_PANIC,
    }
}

macro_rules! v5_decode {
    ($name:ident, $id:ty, $encoded_len:expr, $binary_len:expr) => {
        #[doc = concat!("Decode one v5 value (", stringify!($encoded_len), " ASCII bytes in, ", stringify!($binary_len), " bytes out).")]
        ///
        /// # Safety
        ///
        /// `input` must point to `input_len` readable bytes and `out` to at
        /// least `out_len` writable bytes.
        #[no_mangle]
        pub unsafe extern "C" fn $name(
            input: *const u8,
            input_len: usize,
            out: *mut u8,
            out_len: usize,
        ) -> i32 {
            if input.is_null() || out.is_null() {
                return RAILID_ERROR_NULL_POINTER;
            }
            if input_len != $encoded_len {
                return RAILID_ERROR_INVALID_INPUT;
            }
            if out_len < $binary_len {
                return RAILID_ERROR_BUFFER_TOO_SMALL;
            }
            let bytes = slice::from_raw_parts(input, input_len);
            let text = match str::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => return RAILID_ERROR_INVALID_INPUT,
            };
            let decoded = catch_unwind(AssertUnwindSafe(|| <$id>::decode(text)));
            match decoded {
                Ok(Ok(id)) => {
                    // SAFETY: the caller guarantees `out_len` writable bytes.
                    let destination = slice::from_raw_parts_mut(out, $binary_len);
                    destination.copy_from_slice(&id.to_bytes());
                    RAILID_OK
                }
                Ok(Err(error)) => v5_error_code(error),
                Err(_) => RAILID_ERROR_PANIC,
            }
        }
    };
}

v5_decode!(
    railid_v5_192_decode,
    railid::v5::Id192,
    RAILID_V5_192_ENCODED_LEN,
    RAILID_V5_192_BINARY_LEN
);
v5_decode!(
    railid_v5_126_decode,
    railid::v5::Id126,
    RAILID_V5_126_ENCODED_LEN,
    RAILID_V5_126_BINARY_LEN
);

fn v5_error_code(error: railid::v5::Error) -> i32 {
    use railid::v5::Error;
    match error {
        Error::InvalidLength | Error::InvalidEncoding => RAILID_ERROR_INVALID_INPUT,
        Error::CapacityOverflow => RAILID_ERROR_CAPACITY_OVERFLOW,
        Error::OsRandomFailure => RAILID_ERROR_OS_RANDOM_FAILURE,
        Error::TpmUnavailable => RAILID_ERROR_TPM_UNAVAILABLE,
        Error::TpmRandomFailure => RAILID_ERROR_TPM_RANDOM_FAILURE,
        Error::WorkerFailure => RAILID_ERROR_PANIC,
    }
}

macro_rules! v5_generate {
    ($name:ident, $os_only:ident, $encoded_len:expr, $hybrid:expr, $degraded:expr) => {
        #[doc = concat!("Generate one timestamp-less v5 value (", stringify!($encoded_len), " bytes) with TPM hybrid.")]
        ///
        /// # Safety
        ///
        /// `out` must point to at least `len` writable bytes.
        #[no_mangle]
        pub unsafe extern "C" fn $name(out: *mut u8, len: usize) -> i32 {
            v5_generate_encoded(Profile::TpmHybrid, out, len, $encoded_len, $hybrid, $degraded)
        }

        #[doc = concat!("Generate one timestamp-less v5 value (", stringify!($encoded_len), " bytes) with OS-only randomness.")]
        ///
        /// # Safety
        ///
        /// `out` must point to at least `len` writable bytes.
        #[no_mangle]
        pub unsafe extern "C" fn $os_only(out: *mut u8, len: usize) -> i32 {
            v5_generate_encoded(Profile::OsOnlyDegraded, out, len, $encoded_len, $hybrid, $degraded)
        }
    };
}

v5_generate!(
    railid_v5_192_generate_encoded,
    railid_v5_192_generate_os_only_encoded,
    RAILID_V5_192_ENCODED_LEN,
    || railid::v5::Id192::generate(Profile::TpmHybrid).map(|id| id.encode()),
    || railid::v5::Id192::generate_os_only().map(|id| id.encode())
);
v5_generate!(
    railid_v5_126_generate_encoded,
    railid_v5_126_generate_os_only_encoded,
    RAILID_V5_126_ENCODED_LEN,
    || railid::v5::Id126::generate(Profile::TpmHybrid).map(|id| id.encode()),
    || railid::v5::Id126::generate_os_only().map(|id| id.encode())
);

type V5Generator = fn() -> Result<String, railid::v5::Error>;

unsafe fn v5_generate_encoded(
    profile: Profile,
    out: *mut u8,
    len: usize,
    encoded_len: usize,
    hybrid: V5Generator,
    degraded: V5Generator,
) -> i32 {
    if out.is_null() {
        return RAILID_ERROR_NULL_POINTER;
    }
    if len < encoded_len {
        return RAILID_ERROR_BUFFER_TOO_SMALL;
    }

    let result = catch_unwind(AssertUnwindSafe(|| {
        let text = match profile {
            Profile::TpmHybrid => hybrid()?,
            Profile::OsOnlyDegraded => degraded()?,
        };
        // SAFETY: the caller guarantees `len >= encoded_len` writable bytes.
        let output = slice::from_raw_parts_mut(out, encoded_len);
        output.copy_from_slice(text.as_bytes());
        Ok(())
    }));

    match result {
        Ok(Ok(())) => RAILID_OK,
        Ok(Err(error)) => v5_error_code(error),
        Err(_) => RAILID_ERROR_PANIC,
    }
}

/// Generate `count` IDs and write `count * 32` unpadded Base64URL bytes to
/// `out`.
///
/// `profile` is [`RAILID_PROFILE_TPM_HYBRID`] or [`RAILID_PROFILE_OS_ONLY`].
/// The output is one contiguous block with no separators or terminators.
///
/// A zero `count` is always a successful no-op, even when `out` is null and
/// `profile` is invalid. Non-zero batches are capped at
/// [`RAILID_MAX_TPM_BATCH_IDS`] (TPM) or [`RAILID_MAX_OS_ONLY_BATCH_IDS`]
/// (OS-only); larger requests return [`RAILID_ERROR_CAPACITY_OVERFLOW`].
///
/// # Safety
///
/// `out` must point to at least `count * 32` writable bytes, and `len` must be
/// at least that size.
#[no_mangle]
pub unsafe extern "C" fn railid_generate_many_encoded(
    profile: u32,
    count: usize,
    out: *mut u8,
    len: usize,
) -> i32 {
    // The documented contract makes count == 0 a no-op regardless of the other
    // arguments, so check it before validating the profile or pointer.
    if count == 0 {
        return RAILID_OK;
    }
    let profile = match profile {
        RAILID_PROFILE_TPM_HYBRID => Profile::TpmHybrid,
        RAILID_PROFILE_OS_ONLY => Profile::OsOnlyDegraded,
        _ => return RAILID_ERROR_INVALID_PROFILE,
    };
    if count > batch_limit(profile) {
        return RAILID_ERROR_CAPACITY_OVERFLOW;
    }
    if out.is_null() {
        return RAILID_ERROR_NULL_POINTER;
    }
    let expected = match count.checked_mul(ENCODED_LEN) {
        Some(expected) if expected <= isize::MAX as usize => expected,
        _ => return RAILID_ERROR_CAPACITY_OVERFLOW,
    };
    if len < expected {
        return RAILID_ERROR_BUFFER_TOO_SMALL;
    }

    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller guarantees `len >= count * 32` writable bytes.
        let output = slice::from_raw_parts_mut(out, expected);
        generate_many_encoded_into(count, profile, output)
    }));

    match result {
        Ok(Ok(())) => RAILID_OK,
        Ok(Err(error)) => error_code(error),
        Err(_) => RAILID_ERROR_PANIC,
    }
}

/// Discard buffered randomness and cached timestamps after `fork()`.
///
/// Unix builds register an atfork handler automatically; call this explicitly
/// when the process was cloned by another mechanism.
#[no_mangle]
pub extern "C" fn railid_reset_after_fork() {
    reset_after_fork();
}

/// Return the static crate version string (NUL-terminated).
#[no_mangle]
pub extern "C" fn railid_version() -> *const c_char {
    const VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
    VERSION.as_ptr().cast()
}

/// Return the C ABI revision (`RAILID_ABI_VERSION`).
#[no_mangle]
pub extern "C" fn railid_abi_version() -> u32 {
    RAILID_ABI_VERSION
}

/// Return a static, human-readable message for a status code (NUL-terminated).
#[no_mangle]
pub extern "C" fn railid_error_message(code: i32) -> *const c_char {
    const OK: &[u8] = b"ok\0";
    const NULL: &[u8] = b"null output pointer\0";
    const BUFFER: &[u8] = b"output buffer too small\0";
    const TIMESTAMP: &[u8] = b"timestamp is out of range\0";
    const TPM_MISSING: &[u8] = b"TPM 2.0 is unavailable\0";
    const TPM_RANDOM: &[u8] = b"TPM 2.0 random generation failed\0";
    const OS_RANDOM: &[u8] = b"operating system CSPRNG failed\0";
    const CAPACITY: &[u8] = b"requested ID batch is too large\0";
    const INVALID: &[u8] = b"invalid input\0";
    const PROFILE: &[u8] = b"invalid profile\0";
    const PANIC: &[u8] = b"unexpected panic\0";
    const UNKNOWN: &[u8] = b"unknown error\0";

    let message = match code {
        RAILID_OK => OK,
        RAILID_ERROR_NULL_POINTER => NULL,
        RAILID_ERROR_BUFFER_TOO_SMALL => BUFFER,
        RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE => TIMESTAMP,
        RAILID_ERROR_TPM_UNAVAILABLE => TPM_MISSING,
        RAILID_ERROR_TPM_RANDOM_FAILURE => TPM_RANDOM,
        RAILID_ERROR_OS_RANDOM_FAILURE => OS_RANDOM,
        RAILID_ERROR_CAPACITY_OVERFLOW => CAPACITY,
        RAILID_ERROR_INVALID_INPUT => INVALID,
        RAILID_ERROR_INVALID_PROFILE => PROFILE,
        RAILID_ERROR_PANIC => PANIC,
        _ => UNKNOWN,
    };
    message.as_ptr().cast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    const ABI_VERSION: u32 = 5;

    fn decode_one(bytes: &[u8]) -> String {
        let text = std::str::from_utf8(bytes).expect("ASCII");
        railid::decode(text).expect("valid RailID");
        text.to_owned()
    }

    fn decode_v4_one(bytes: &[u8]) -> String {
        let text = std::str::from_utf8(bytes).expect("ASCII");
        railid::v4::Id126::decode(text).expect("valid RailID v4");
        text.to_owned()
    }

    fn decode_v5_192(bytes: &[u8]) -> String {
        let text = std::str::from_utf8(bytes).expect("ASCII");
        railid::v5::Id192::decode(text).expect("valid RailID v5-192");
        text.to_owned()
    }

    fn decode_v5_126(bytes: &[u8]) -> String {
        let text = std::str::from_utf8(bytes).expect("ASCII");
        railid::v5::Id126::decode(text).expect("valid RailID v5-126");
        text.to_owned()
    }

    #[test]
    fn v5_os_only_encoded_round_trips() {
        let mut out192 = [0u8; RAILID_V5_192_ENCODED_LEN];
        assert_eq!(
            unsafe { railid_v5_192_generate_os_only_encoded(out192.as_mut_ptr(), out192.len()) },
            RAILID_OK
        );
        assert_eq!(decode_v5_192(&out192).len(), 32);

        let mut out126 = [0u8; RAILID_V5_126_ENCODED_LEN];
        assert_eq!(
            unsafe { railid_v5_126_generate_os_only_encoded(out126.as_mut_ptr(), out126.len()) },
            RAILID_OK
        );
        assert_eq!(decode_v5_126(&out126).len(), 21);
    }

    #[test]
    fn v5_short_and_null_buffers_are_rejected() {
        assert_eq!(
            unsafe { railid_v5_192_generate_os_only_encoded(std::ptr::null_mut(), 32) },
            RAILID_ERROR_NULL_POINTER
        );
        let mut short = [0u8; 20];
        assert_eq!(
            unsafe { railid_v5_126_generate_os_only_encoded(short.as_mut_ptr(), short.len()) },
            RAILID_ERROR_BUFFER_TOO_SMALL
        );
    }

    #[test]
    fn v5_decode_round_trips_both_widths() {
        let mut encoded192 = [0u8; RAILID_V5_192_ENCODED_LEN];
        assert_eq!(
            unsafe {
                railid_v5_192_generate_os_only_encoded(encoded192.as_mut_ptr(), encoded192.len())
            },
            RAILID_OK
        );
        let mut raw192 = [0u8; RAILID_V5_192_BINARY_LEN];
        assert_eq!(
            unsafe {
                railid_v5_192_decode(
                    encoded192.as_ptr(),
                    encoded192.len(),
                    raw192.as_mut_ptr(),
                    raw192.len(),
                )
            },
            RAILID_OK
        );
        let text = std::str::from_utf8(&encoded192).expect("ASCII");
        assert_eq!(
            &raw192,
            &railid::v5::Id192::decode(text).expect("valid").to_bytes()
        );

        let mut encoded126 = [0u8; RAILID_V5_126_ENCODED_LEN];
        assert_eq!(
            unsafe {
                railid_v5_126_generate_os_only_encoded(encoded126.as_mut_ptr(), encoded126.len())
            },
            RAILID_OK
        );
        let mut raw126 = [0u8; RAILID_V5_126_BINARY_LEN];
        assert_eq!(
            unsafe {
                railid_v5_126_decode(
                    encoded126.as_ptr(),
                    encoded126.len(),
                    raw126.as_mut_ptr(),
                    raw126.len(),
                )
            },
            RAILID_OK
        );
        let text = std::str::from_utf8(&encoded126).expect("ASCII");
        assert_eq!(
            &raw126,
            &railid::v5::Id126::decode(text).expect("valid").to_bytes()
        );
    }

    #[test]
    fn v5_decode_rejects_bad_inputs() {
        let mut input = [b'A'; RAILID_V5_192_ENCODED_LEN];
        let mut out = [0u8; RAILID_V5_192_BINARY_LEN];
        assert_eq!(
            unsafe {
                railid_v5_192_decode(std::ptr::null(), input.len(), out.as_mut_ptr(), out.len())
            },
            RAILID_ERROR_NULL_POINTER
        );
        assert_eq!(
            unsafe {
                railid_v5_192_decode(input.as_ptr(), input.len() - 1, out.as_mut_ptr(), out.len())
            },
            RAILID_ERROR_INVALID_INPUT
        );
        assert_eq!(
            unsafe {
                railid_v5_192_decode(input.as_ptr(), input.len(), out.as_mut_ptr(), out.len() - 1)
            },
            RAILID_ERROR_BUFFER_TOO_SMALL
        );
        input[0] = b'=';
        assert_eq!(
            unsafe {
                railid_v5_192_decode(input.as_ptr(), input.len(), out.as_mut_ptr(), out.len())
            },
            RAILID_ERROR_INVALID_INPUT
        );
    }

    #[test]
    fn v5_tpm_profile_fails_closed_without_tpm() {
        let mut output = [0u8; RAILID_V5_192_ENCODED_LEN];
        let code = unsafe { railid_v5_192_generate_encoded(output.as_mut_ptr(), output.len()) };
        // The stub backend reports unavailability; with real TPM hardware a
        // well-formed ID is produced instead.
        assert!(matches!(
            code,
            RAILID_OK | RAILID_ERROR_TPM_UNAVAILABLE | RAILID_ERROR_TPM_RANDOM_FAILURE
        ));
    }

    #[test]
    fn v4_os_only_encoded_round_trips() {
        let mut output = [0u8; RAILID_V4_ENCODED_LEN];
        let code = unsafe { railid_v4_generate_os_only_encoded(output.as_mut_ptr(), output.len()) };
        assert_eq!(code, RAILID_OK);
        let text = decode_v4_one(&output);
        assert_eq!(text.len(), RAILID_V4_ENCODED_LEN);
        assert_eq!(text.len(), 21);
    }

    #[cfg(not(feature = "tpm"))]
    #[test]
    fn v4_tpm_profile_fails_closed_without_tpm() {
        let mut output = [0u8; RAILID_V4_ENCODED_LEN];
        output.fill(0xAA);
        let code = unsafe { railid_v4_generate_encoded(output.as_mut_ptr(), output.len()) };
        assert_eq!(code, RAILID_ERROR_TPM_UNAVAILABLE);
        // Fail-closed: nothing was written.
        assert_eq!(output, [0xAA; RAILID_V4_ENCODED_LEN]);
    }

    #[test]
    fn v4_short_and_null_buffers_are_rejected() {
        let mut output = [0u8; RAILID_V4_ENCODED_LEN];
        assert_eq!(
            unsafe {
                railid_v4_generate_os_only_encoded(output.as_mut_ptr(), RAILID_V4_ENCODED_LEN - 1)
            },
            RAILID_ERROR_BUFFER_TOO_SMALL
        );
        assert_eq!(
            unsafe { railid_v4_generate_os_only_encoded(std::ptr::null_mut(), 0) },
            RAILID_ERROR_NULL_POINTER
        );
        assert_eq!(
            unsafe { railid_v4_generate_encoded(output.as_mut_ptr(), RAILID_V4_ENCODED_LEN - 1) },
            RAILID_ERROR_BUFFER_TOO_SMALL
        );
        assert_eq!(
            unsafe { railid_v4_generate_encoded(std::ptr::null_mut(), 0) },
            RAILID_ERROR_NULL_POINTER
        );
    }

    #[test]
    fn v4_concurrent_os_only_calls_are_unique() {
        use std::collections::HashSet;
        use std::sync::{Arc, Barrier};

        let threads = 4;
        let per_thread = 256;
        let barrier = Arc::new(Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    let mut ids = Vec::with_capacity(per_thread);
                    for _ in 0..per_thread {
                        let mut output = [0u8; RAILID_V4_ENCODED_LEN];
                        let code = unsafe {
                            railid_v4_generate_os_only_encoded(output.as_mut_ptr(), output.len())
                        };
                        assert_eq!(code, RAILID_OK);
                        ids.push(output);
                    }
                    ids
                })
            })
            .collect();

        let mut seen = HashSet::with_capacity(threads * per_thread);
        for handle in handles {
            for id in handle.join().expect("worker") {
                assert!(seen.insert(id), "duplicate v4 ID across threads");
            }
        }
    }

    #[test]
    fn os_only_encoded_round_trips() {
        let mut output = [0u8; ENCODED_LEN];
        let code = unsafe { railid_generate_os_only_encoded(output.as_mut_ptr(), output.len()) };
        assert_eq!(code, RAILID_OK);
        let text = decode_one(&output);
        assert_eq!(text.len(), ENCODED_LEN);
    }

    #[test]
    fn short_and_null_buffers_are_rejected() {
        let mut output = [0u8; ENCODED_LEN];
        assert_eq!(
            unsafe { railid_generate_os_only_encoded(output.as_mut_ptr(), ENCODED_LEN - 1) },
            RAILID_ERROR_BUFFER_TOO_SMALL
        );
        assert_eq!(
            unsafe { railid_generate_os_only_encoded(std::ptr::null_mut(), 0) },
            RAILID_ERROR_NULL_POINTER
        );
    }

    #[test]
    fn batch_writes_count_ids() {
        let count = 4usize;
        let mut output = [0u8; 4 * ENCODED_LEN];
        let code = unsafe {
            railid_generate_many_encoded(
                RAILID_PROFILE_OS_ONLY,
                count,
                output.as_mut_ptr(),
                output.len(),
            )
        };
        assert_eq!(code, RAILID_OK);
        for index in 0..count {
            let start = index * ENCODED_LEN;
            decode_one(&output[start..start + ENCODED_LEN]);
        }
    }

    #[test]
    fn invalid_profile_is_rejected() {
        let mut output = [0u8; ENCODED_LEN];
        assert_eq!(
            unsafe { railid_generate_many_encoded(7, 1, output.as_mut_ptr(), output.len()) },
            RAILID_ERROR_INVALID_PROFILE
        );
    }

    #[test]
    fn batch_above_isize_max_is_rejected() {
        let count = (isize::MAX as usize / ENCODED_LEN) + 1;
        let mut output = [0u8; ENCODED_LEN];
        let code = unsafe {
            railid_generate_many_encoded(
                RAILID_PROFILE_OS_ONLY,
                count,
                output.as_mut_ptr(),
                isize::MAX as usize,
            )
        };
        assert_eq!(code, RAILID_ERROR_CAPACITY_OVERFLOW);
    }

    #[test]
    fn zero_count_accepts_a_null_buffer() {
        let code = unsafe {
            railid_generate_many_encoded(RAILID_PROFILE_OS_ONLY, 0, std::ptr::null_mut(), 0)
        };
        assert_eq!(code, RAILID_OK);
    }

    #[test]
    fn zero_count_is_a_noop_even_with_an_invalid_profile() {
        let code = unsafe { railid_generate_many_encoded(7, 0, std::ptr::null_mut(), 0) };
        assert_eq!(code, RAILID_OK);
    }

    #[test]
    fn batch_caps_are_enforced() {
        let mut output = [0u8; ENCODED_LEN];

        assert_eq!(
            unsafe {
                railid_generate_many_encoded(
                    RAILID_PROFILE_OS_ONLY,
                    RAILID_MAX_OS_ONLY_BATCH_IDS + 1,
                    output.as_mut_ptr(),
                    output.len(),
                )
            },
            RAILID_ERROR_CAPACITY_OVERFLOW
        );
        assert_eq!(
            unsafe {
                railid_generate_many_encoded(
                    RAILID_PROFILE_TPM_HYBRID,
                    RAILID_MAX_TPM_BATCH_IDS + 1,
                    output.as_mut_ptr(),
                    output.len(),
                )
            },
            RAILID_ERROR_CAPACITY_OVERFLOW
        );

        // Just below the cap is not a capacity error (it fails later only
        // because this test's output buffer is intentionally too small).
        assert_eq!(
            unsafe {
                railid_generate_many_encoded(
                    RAILID_PROFILE_TPM_HYBRID,
                    RAILID_MAX_TPM_BATCH_IDS,
                    output.as_mut_ptr(),
                    output.len(),
                )
            },
            RAILID_ERROR_BUFFER_TOO_SMALL
        );
    }

    #[test]
    fn abi_version_is_five() {
        assert_eq!(railid_abi_version(), ABI_VERSION);
        assert_eq!(RAILID_ABI_VERSION, ABI_VERSION);
    }

    #[test]
    fn header_constants_match_implementation() {
        let header = include_str!("../railid.h");

        for (name, value) in [
            ("RAILID_ABI_VERSION", format!("{}u", RAILID_ABI_VERSION)),
            (
                "RAILID_V4_ENCODED_LEN",
                format!("{}u", RAILID_V4_ENCODED_LEN),
            ),
            (
                "RAILID_MAX_TPM_BATCH_IDS",
                format!("{}u", RAILID_MAX_TPM_BATCH_IDS),
            ),
            (
                "RAILID_MAX_OS_ONLY_BATCH_IDS",
                format!("{}u", RAILID_MAX_OS_ONLY_BATCH_IDS),
            ),
            (
                "RAILID_ERROR_NULL_POINTER",
                format!("({RAILID_ERROR_NULL_POINTER})"),
            ),
            (
                "RAILID_ERROR_BUFFER_TOO_SMALL",
                format!("({RAILID_ERROR_BUFFER_TOO_SMALL})"),
            ),
            (
                "RAILID_ERROR_TPM_UNAVAILABLE",
                format!("({RAILID_ERROR_TPM_UNAVAILABLE})"),
            ),
            (
                "RAILID_ERROR_CAPACITY_OVERFLOW",
                format!("({RAILID_ERROR_CAPACITY_OVERFLOW})"),
            ),
            (
                "RAILID_ERROR_INVALID_PROFILE",
                format!("({RAILID_ERROR_INVALID_PROFILE})"),
            ),
        ] {
            let expected = format!("#define {name} {value}");
            assert!(
                header.contains(&expected),
                "railid.h is missing {expected:?}"
            );
        }

        for symbol in [
            "railid_generate_encoded",
            "railid_generate_os_only_encoded",
            "railid_v4_generate_encoded",
            "railid_v4_generate_os_only_encoded",
            "railid_v5_192_generate_encoded",
            "railid_v5_192_generate_os_only_encoded",
            "railid_v5_126_generate_encoded",
            "railid_v5_126_generate_os_only_encoded",
            "railid_v5_192_decode",
            "railid_v5_126_decode",
            "railid_generate_many_encoded",
            "railid_reset_after_fork",
            "railid_version",
            "railid_error_message",
            "railid_abi_version",
        ] {
            assert!(
                header.contains(&format!("{symbol}(")),
                "railid.h is missing the declaration for {symbol}"
            );
        }
    }

    #[test]
    fn concurrent_calls_are_unique() {
        use std::collections::HashSet;
        use std::sync::{Arc, Barrier};

        let threads = 8;
        let per_thread = 512;
        let barrier = Arc::new(Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    let mut ids = Vec::with_capacity(per_thread);
                    for _ in 0..per_thread {
                        let mut output = [0u8; ENCODED_LEN];
                        let code = unsafe {
                            railid_generate_os_only_encoded(output.as_mut_ptr(), output.len())
                        };
                        assert_eq!(code, RAILID_OK);
                        ids.push(output);
                    }
                    ids
                })
            })
            .collect();

        let mut seen = HashSet::with_capacity(threads * per_thread);
        for handle in handles {
            for id in handle.join().expect("worker") {
                assert!(seen.insert(id), "duplicate ID across threads");
            }
        }
    }

    #[test]
    fn metadata_is_nul_terminated() {
        let version = unsafe { CStr::from_ptr(railid_version()) };
        assert_eq!(version.to_str().expect("UTF-8"), env!("CARGO_PKG_VERSION"));

        let message = unsafe { CStr::from_ptr(railid_error_message(RAILID_ERROR_NULL_POINTER)) };
        assert!(message.to_string_lossy().contains("null"));
    }
}
