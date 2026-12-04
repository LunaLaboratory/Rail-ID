#ifndef RAILID_H
#define RAILID_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* One RailID: 32 unpadded Base64URL bytes, no terminator. */
#define RAILID_ENCODED_LEN 32u

/* One RailID v4 value: 21 unpadded Base64URL bytes, no terminator. */
#define RAILID_V4_ENCODED_LEN 21u

/* Timestamp-less v5 values: 32 (v5-192) and 21 (v5-126) bytes. */
#define RAILID_V5_192_ENCODED_LEN 32u
#define RAILID_V5_126_ENCODED_LEN 21u

/* Binary lengths written by the v5 decode entry points. */
#define RAILID_V5_192_BINARY_LEN 24u
#define RAILID_V5_126_BINARY_LEN 16u

#define RAILID_PROFILE_TPM_HYBRID 0u
#define RAILID_PROFILE_OS_ONLY 1u

/* Batch caps enforced by railid_generate_many_encoded. */
#define RAILID_MAX_TPM_BATCH_IDS 1024u
#define RAILID_MAX_OS_ONLY_BATCH_IDS 1000000u

/* C ABI revision, independent of the crate version. */
#define RAILID_ABI_VERSION 5u

#define RAILID_OK 0
#define RAILID_ERROR_NULL_POINTER (-1)
#define RAILID_ERROR_BUFFER_TOO_SMALL (-2)
#define RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE (-3)
#define RAILID_ERROR_TPM_UNAVAILABLE (-4)
#define RAILID_ERROR_TPM_RANDOM_FAILURE (-5)
#define RAILID_ERROR_OS_RANDOM_FAILURE (-6)
#define RAILID_ERROR_CAPACITY_OVERFLOW (-7)
#define RAILID_ERROR_INVALID_INPUT (-8)
#define RAILID_ERROR_INVALID_PROFILE (-9)
#define RAILID_ERROR_PANIC (-99)

/*
 * Generate one ID with the TPM 2.0 hybrid profile. Fail-closed: returns
 * RAILID_ERROR_TPM_UNAVAILABLE instead of falling back to OS randomness.
 */
int32_t railid_generate_encoded(uint8_t *out, size_t len);

/* Generate one ID with the explicitly degraded OS-only profile. */
int32_t railid_generate_os_only_encoded(uint8_t *out, size_t len);

/*
 * Generate one RailID v4 (126-bit, 21 characters) with the TPM 2.0 hybrid
 * profile. Fail-closed: returns RAILID_ERROR_TPM_UNAVAILABLE instead of
 * falling back to OS randomness. `len` must be at least
 * RAILID_V4_ENCODED_LEN (21).
 */
int32_t railid_v4_generate_encoded(uint8_t *out, size_t len);

/*
 * Generate one RailID v4 (126-bit, 21 characters) with the explicitly
 * degraded OS-only profile. `len` must be at least RAILID_V4_ENCODED_LEN (21).
 */
int32_t railid_v4_generate_os_only_encoded(uint8_t *out, size_t len);

/*
 * Generate one timestamp-less v5-192 (192 random bits, 32 characters) or
 * v5-126 (126 random bits, 21 characters) value. Fail-closed: the TPM
 * profile never falls back to OS-only randomness.
 */
int32_t railid_v5_192_generate_encoded(uint8_t *out, size_t len);
int32_t railid_v5_192_generate_os_only_encoded(uint8_t *out, size_t len);
int32_t railid_v5_126_generate_encoded(uint8_t *out, size_t len);
int32_t railid_v5_126_generate_os_only_encoded(uint8_t *out, size_t len);

/*
 * Decode one v5 value: 32 (v5-192) or 21 (v5-126) ASCII bytes in,
 * 24 or 16 raw bytes out. Malformed input returns
 * RAILID_ERROR_INVALID_INPUT and writes nothing.
 */
int32_t railid_v5_192_decode(const uint8_t *input, size_t input_len,
                             uint8_t *out, size_t out_len);
int32_t railid_v5_126_decode(const uint8_t *input, size_t input_len,
                             uint8_t *out, size_t out_len);

/*
 * Generate `count` IDs into one contiguous block (`count * 32` bytes, no
 * separators). `profile` is RAILID_PROFILE_TPM_HYBRID or
 * RAILID_PROFILE_OS_ONLY. `count == 0` is always a successful no-op, even
 * with a NULL pointer and an invalid profile. Non-zero batches are capped at
 * RAILID_MAX_TPM_BATCH_IDS (TPM) or RAILID_MAX_OS_ONLY_BATCH_IDS (OS-only);
 * larger requests return RAILID_ERROR_CAPACITY_OVERFLOW. `count * 32` must
 * also not exceed `isize::MAX`.
 *
 * On a non-OK return, any bytes already written to `out` are partial and must
 * not be used. Panics are caught only when the library is built with
 * unwinding; abort/non-unwinding/OOM failures are not caught.
 */
int32_t railid_generate_many_encoded(uint32_t profile, size_t count,
                                     uint8_t *out, size_t len);

/* Discard caches after fork() when no atfork handler is installed. */
void railid_reset_after_fork(void);

/* Static NUL-terminated strings; do not free. */
const char *railid_version(void);
const char *railid_error_message(int32_t code);

/* C ABI revision (RAILID_ABI_VERSION). */
uint32_t railid_abi_version(void);

#ifdef __cplusplus
}
#endif

#endif /* RAILID_H */
