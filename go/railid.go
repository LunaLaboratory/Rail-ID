// Package railid provides Go bindings for the RailID C ABI.
//
// The package links against the shared library produced by the
// railid-capi crate. Build it before building or testing this package:
//
//	cargo build --manifest-path railid-capi/Cargo.toml --release
//
// The loader must then be able to find librailid at run time. On Linux set
// LD_LIBRARY_PATH, on macOS DYLD_LIBRARY_PATH, and on Windows PATH to include
// railid-capi/target/release.
//
// The TPM profile is fail-closed: Generate and GenerateV4 return an error with
// Code == CodeTPMUnavailable instead of falling back to OS randomness. Callers
// that accept the degraded profile must ask for OSOnly explicitly.
package railid

/*
#cgo CFLAGS: -I${SRCDIR}/../railid-capi
#cgo LDFLAGS: -L${SRCDIR}/../railid-capi/target/release -lrailid
#include "railid.h"
*/
import "C"

import (
	"fmt"
	"math"
	"unsafe"
)

const (
	// EncodedLen is the number of ASCII bytes in one v1 RailID.
	EncodedLen = 32
	// V4EncodedLen is the number of ASCII bytes in one v4 RailID.
	V4EncodedLen = 21
	// V5_192EncodedLen and V5_126EncodedLen are the encoded widths of the
	// timestamp-less v5 formats.
	V5_192EncodedLen = 32
	V5_126EncodedLen = 21
)

// Profile selects the randomness backend.
type Profile uint32

const (
	// TPM is the TPM 2.0 hybrid profile. It never falls back to OS randomness.
	TPM Profile = C.RAILID_PROFILE_TPM_HYBRID
	// OSOnly is the explicitly degraded OS-only profile.
	OSOnly Profile = C.RAILID_PROFILE_OS_ONLY

	// MaxTPMBatchIDs caps a TPM-hybrid batch.
	MaxTPMBatchIDs = 1024
	// MaxOSOnlyBatchIDs caps an OS-only batch.
	MaxOSOnlyBatchIDs = 1000000
)

// C ABI status codes. These mirror the RAILID_ERROR_* constants in railid.h.
const (
	CodeOK                  = 0
	CodeNullPointer         = -1
	CodeBufferTooSmall      = -2
	CodeTimestampOutOfRange = -3
	CodeTPMUnavailable      = -4
	CodeTPMRandomFailure    = -5
	CodeOSRandomFailure     = -6
	CodeCapacityOverflow    = -7
	CodeInvalidInput        = -8
	CodeInvalidProfile      = -9
	CodePanic               = -99
)

// Error is an error reported by the RailID C ABI.
type Error struct {
	// Code is the negative C status code, for example CodeTPMUnavailable.
	Code int
	// Message is the static description returned by railid_error_message.
	Message string
}

// Error implements the error interface.
func (e *Error) Error() string {
	if e.Message == "" {
		return fmt.Sprintf("railid: error code %d", e.Code)
	}
	return fmt.Sprintf("railid: %s (code %d)", e.Message, e.Code)
}

// ABIVersion returns the C ABI revision implemented by the loaded library.
func ABIVersion() uint32 {
	return uint32(C.railid_abi_version())
}

// Version returns the railid crate version implemented by the loaded library.
func Version() string {
	return C.GoString(C.railid_version())
}

// Generate returns one v1 RailID (32 characters) for profile.
func Generate(profile Profile) (string, error) {
	buf := make([]byte, EncodedLen)
	var code C.int32_t
	switch profile {
	case TPM:
		code = C.railid_generate_encoded(bytePtr(buf), C.size_t(len(buf)))
	case OSOnly:
		code = C.railid_generate_os_only_encoded(bytePtr(buf), C.size_t(len(buf)))
	default:
		return "", statusError(C.RAILID_ERROR_INVALID_PROFILE)
	}
	if err := statusError(code); err != nil {
		return "", err
	}
	if err := validate(buf, EncodedLen); err != nil {
		return "", err
	}
	return string(buf), nil
}

// GenerateV4 returns one v4 RailID (21 characters) for profile.
func GenerateV4(profile Profile) (string, error) {
	buf := make([]byte, V4EncodedLen)
	var code C.int32_t
	switch profile {
	case TPM:
		code = C.railid_v4_generate_encoded(bytePtr(buf), C.size_t(len(buf)))
	case OSOnly:
		code = C.railid_v4_generate_os_only_encoded(bytePtr(buf), C.size_t(len(buf)))
	default:
		return "", statusError(C.RAILID_ERROR_INVALID_PROFILE)
	}
	if err := statusError(code); err != nil {
		return "", err
	}
	if err := validate(buf, V4EncodedLen); err != nil {
		return "", err
	}
	return string(buf), nil
}

// GenerateV5_192 returns one timestamp-less 192-bit RailID (32 characters).
func GenerateV5_192(profile Profile) (string, error) {
	return generateV5(profile, V5_192EncodedLen,
		func(p *C.uint8_t, n C.size_t) C.int32_t {
			return C.railid_v5_192_generate_encoded(p, n)
		},
		func(p *C.uint8_t, n C.size_t) C.int32_t {
			return C.railid_v5_192_generate_os_only_encoded(p, n)
		})
}

// GenerateV5_126 returns one timestamp-less 126-bit RailID (21 characters).
func GenerateV5_126(profile Profile) (string, error) {
	return generateV5(profile, V5_126EncodedLen,
		func(p *C.uint8_t, n C.size_t) C.int32_t {
			return C.railid_v5_126_generate_encoded(p, n)
		},
		func(p *C.uint8_t, n C.size_t) C.int32_t {
			return C.railid_v5_126_generate_os_only_encoded(p, n)
		})
}

type v5Generator func(*C.uint8_t, C.size_t) C.int32_t

func generateV5(profile Profile, length int, hybrid, osOnly v5Generator) (string, error) {
	buf := make([]byte, length)
	var code C.int32_t
	switch profile {
	case TPM:
		code = hybrid(bytePtr(buf), C.size_t(len(buf)))
	case OSOnly:
		code = osOnly(bytePtr(buf), C.size_t(len(buf)))
	default:
		return "", statusError(C.RAILID_ERROR_INVALID_PROFILE)
	}
	if err := statusError(code); err != nil {
		return "", err
	}
	if err := validate(buf, length); err != nil {
		return "", err
	}
	return string(buf), nil
}

// GenerateManyEncoded returns count v1 RailIDs concatenated without
// separators, so the result is exactly count*EncodedLen bytes.
//
// A count of zero returns an empty slice. The C ABI has no v4 batch or decode
// entry points, and this package does not invent any.
func GenerateManyEncoded(profile Profile, count int) ([]byte, error) {
	if count < 0 {
		return nil, statusError(C.RAILID_ERROR_INVALID_INPUT)
	}
	if count == 0 {
		return []byte{}, nil
	}
	limit := 0
	switch profile {
	case TPM:
		limit = MaxTPMBatchIDs
	case OSOnly:
		limit = MaxOSOnlyBatchIDs
	default:
		return nil, statusError(C.RAILID_ERROR_INVALID_PROFILE)
	}
	if count > limit {
		return nil, statusError(C.RAILID_ERROR_CAPACITY_OVERFLOW)
	}
	if count > math.MaxInt/EncodedLen {
		return nil, statusError(C.RAILID_ERROR_CAPACITY_OVERFLOW)
	}
	buf := make([]byte, count*EncodedLen)
	code := C.railid_generate_many_encoded(
		C.uint32_t(profile), C.size_t(count), bytePtr(buf), C.size_t(len(buf)),
	)
	if err := statusError(code); err != nil {
		return nil, err
	}
	if err := validateBatch(buf, count); err != nil {
		return nil, err
	}
	return buf, nil
}

// validateBatch checks the whole contiguous block once instead of calling
// validate for every ID. The per-segment loop dominated large batches.
func validateBatch(buf []byte, count int) error {
	want := count * EncodedLen
	if len(buf) != want {
		return &Error{
			Code:    CodeInvalidInput,
			Message: fmt.Sprintf("malformed library batch: got %d bytes, want %d", len(buf), want),
		}
	}
	for index, b := range buf {
		if !isBase64URL(b) {
			return &Error{
				Code:    CodeInvalidInput,
				Message: fmt.Sprintf("malformed library batch: byte %#02x at offset %d is not unpadded Base64URL", b, index),
			}
		}
	}
	return nil
}

// bytePtr returns a writable pointer to buf. Callers guarantee len(buf) > 0.
func bytePtr(buf []byte) *C.uint8_t {
	return (*C.uint8_t)(unsafe.Pointer(&buf[0]))
}

// statusError converts a C status code into a Go error, consulting the
// library for the static message. Code 0 is not an error.
func statusError(code C.int32_t) error {
	if code == C.RAILID_OK {
		return nil
	}
	return &Error{
		Code:    int(code),
		Message: C.GoString(C.railid_error_message(code)),
	}
}

// validate checks the package's output contract. A mismatch means the loaded
// library does not match this binding; it is never a user-input error.
func validate(buf []byte, want int) error {
	if len(buf) != want {
		return &Error{
			Code:    CodeInvalidInput,
			Message: fmt.Sprintf("malformed library output: got %d bytes, want %d", len(buf), want),
		}
	}
	for _, b := range buf {
		if !isBase64URL(b) {
			return &Error{
				Code:    CodeInvalidInput,
				Message: fmt.Sprintf("malformed library output: byte %#02x is not unpadded Base64URL", b),
			}
		}
	}
	return nil
}

var base64URLTable = func() [256]bool {
	var table [256]bool
	for _, b := range []byte("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_") {
		table[b] = true
	}
	return table
}()

func isBase64URL(b byte) bool {
	return base64URLTable[b]
}
