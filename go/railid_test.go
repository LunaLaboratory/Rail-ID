package railid_test

import (
	"errors"
	"regexp"
	"testing"

	railid "github.com/LunaLaboratory/Rail-ID/go"
)

func checkEncoded(t *testing.T, value string, wantLen int) {
	t.Helper()
	if len(value) != wantLen {
		t.Fatalf("encoded length = %d, want %d (%q)", len(value), wantLen, value)
	}
	for i := 0; i < len(value); i++ {
		b := value[i]
		switch {
		case b >= 'A' && b <= 'Z':
		case b >= 'a' && b <= 'z':
		case b >= '0' && b <= '9':
		case b == '-', b == '_':
		default:
			t.Fatalf("byte %d = %#02x is not unpadded Base64URL (%q)", i, b, value)
		}
	}
}

func asRailIDError(t *testing.T, err error) *railid.Error {
	t.Helper()
	var e *railid.Error
	if !errors.As(err, &e) {
		t.Fatalf("error %v is not *railid.Error", err)
	}
	if e.Code >= 0 {
		t.Fatalf("error code = %d, want negative", e.Code)
	}
	if e.Message == "" {
		t.Fatal("error message is empty")
	}
	return e
}

func TestABIVersionAndVersion(t *testing.T) {
	if got := railid.ABIVersion(); got != 5 {
		t.Fatalf("ABIVersion() = %d, want 5", got)
	}
	version := railid.Version()
	if !regexp.MustCompile(`^\d+\.\d+\.\d+$`).MatchString(version) {
		t.Fatalf("Version() = %q, want a semver", version)
	}
}

func TestGenerateOSOnlyV1(t *testing.T) {
	seen := make(map[string]bool)
	for i := 0; i < 64; i++ {
		id, err := railid.Generate(railid.OSOnly)
		if err != nil {
			t.Fatalf("Generate(OSOnly): %v", err)
		}
		checkEncoded(t, id, railid.EncodedLen)
		if seen[id] {
			t.Fatalf("duplicate v1 ID %q", id)
		}
		seen[id] = true
	}
}

func TestGenerateOSOnlyV4(t *testing.T) {
	seen := make(map[string]bool)
	for i := 0; i < 64; i++ {
		id, err := railid.GenerateV4(railid.OSOnly)
		if err != nil {
			t.Fatalf("GenerateV4(OSOnly): %v", err)
		}
		checkEncoded(t, id, railid.V4EncodedLen)
		if seen[id] {
			t.Fatalf("duplicate v4 ID %q", id)
		}
		seen[id] = true
	}
}

func TestGenerateManyEncoded(t *testing.T) {
	for _, count := range []int{0, 1, 100} {
		batch, err := railid.GenerateManyEncoded(railid.OSOnly, count)
		if err != nil {
			t.Fatalf("GenerateManyEncoded(OSOnly, %d): %v", count, err)
		}
		if len(batch) != count*railid.EncodedLen {
			t.Fatalf("count %d: len = %d, want %d", count, len(batch), count*railid.EncodedLen)
		}
		if count == 0 && batch == nil {
			t.Fatal("count 0 returned a nil slice")
		}
		seen := make(map[string]bool, count)
		for offset := 0; offset < len(batch); offset += railid.EncodedLen {
			id := string(batch[offset : offset+railid.EncodedLen])
			checkEncoded(t, id, railid.EncodedLen)
			if seen[id] {
				t.Fatalf("count %d: duplicate batch ID %q", count, id)
			}
			seen[id] = true
		}
	}
}

func TestGenerateManyEncodedLimits(t *testing.T) {
	if _, err := railid.GenerateManyEncoded(railid.OSOnly, -1); err == nil {
		t.Fatal("negative count was accepted")
	} else if e := asRailIDError(t, err); e.Code != railid.CodeInvalidInput {
		t.Fatalf("negative count code = %d, want %d", e.Code, railid.CodeInvalidInput)
	}

	_, err := railid.GenerateManyEncoded(railid.TPM, railid.MaxTPMBatchIDs+1)
	if err == nil {
		t.Fatal("oversized TPM batch was accepted")
	}
	if e := asRailIDError(t, err); e.Code != railid.CodeCapacityOverflow {
		t.Fatalf("oversized batch code = %d, want %d", e.Code, railid.CodeCapacityOverflow)
	}
}

func TestInvalidProfile(t *testing.T) {
	const bad railid.Profile = 2

	if _, err := railid.Generate(bad); err == nil {
		t.Fatal("Generate accepted an invalid profile")
	} else if e := asRailIDError(t, err); e.Code != railid.CodeInvalidProfile {
		t.Fatalf("Generate code = %d, want %d", e.Code, railid.CodeInvalidProfile)
	}

	if _, err := railid.GenerateV4(bad); err == nil {
		t.Fatal("GenerateV4 accepted an invalid profile")
	} else if e := asRailIDError(t, err); e.Code != railid.CodeInvalidProfile {
		t.Fatalf("GenerateV4 code = %d, want %d", e.Code, railid.CodeInvalidProfile)
	}

	if _, err := railid.GenerateManyEncoded(bad, 1); err == nil {
		t.Fatal("GenerateManyEncoded accepted an invalid profile")
	} else if e := asRailIDError(t, err); e.Code != railid.CodeInvalidProfile {
		t.Fatalf("GenerateManyEncoded code = %d, want %d", e.Code, railid.CodeInvalidProfile)
	}
}

// The TPM profile is fail-closed. On a host without a TPM the C ABI reports
// TPMUnavailable; when a TPM is present the generated value must still be
// well-formed. Generate must never silently produce an OS-only value.
func TestTPMProfile(t *testing.T) {
	id, err := railid.Generate(railid.TPM)
	switch {
	case err != nil:
		e := asRailIDError(t, err)
		if e.Code != railid.CodeTPMUnavailable && e.Code != railid.CodeTPMRandomFailure {
			t.Fatalf("TPM error code = %d, want %d or %d", e.Code,
				railid.CodeTPMUnavailable, railid.CodeTPMRandomFailure)
		}
	case len(id) != railid.EncodedLen:
		t.Fatalf("TPM v1 length = %d, want %d", len(id), railid.EncodedLen)
	default:
		checkEncoded(t, id, railid.EncodedLen)
	}

	id4, err := railid.GenerateV4(railid.TPM)
	switch {
	case err != nil:
		e := asRailIDError(t, err)
		if e.Code != railid.CodeTPMUnavailable && e.Code != railid.CodeTPMRandomFailure {
			t.Fatalf("TPM v4 error code = %d, want %d or %d", e.Code,
				railid.CodeTPMUnavailable, railid.CodeTPMRandomFailure)
		}
	case len(id4) != railid.V4EncodedLen:
		t.Fatalf("TPM v4 length = %d, want %d", len(id4), railid.V4EncodedLen)
	default:
		checkEncoded(t, id4, railid.V4EncodedLen)
	}
}

func TestErrorString(t *testing.T) {
	_, err := railid.Generate(railid.Profile(42))
	e := asRailIDError(t, err)
	if got, want := e.Error(), "railid: invalid profile (code -9)"; got != want {
		t.Fatalf("Error() = %q, want %q", got, want)
	}
	plain := (&railid.Error{Code: -123})
	if got, want := plain.Error(), "railid: error code -123"; got != want {
		t.Fatalf("Error() without message = %q, want %q", got, want)
	}
}

func TestGenerateV5Widths(t *testing.T) {
	for _, tc := range []struct {
		name   string
		fn     func(railid.Profile) (string, error)
		length int
	}{
		{"v5-192", railid.GenerateV5_192, railid.V5_192EncodedLen},
		{"v5-126", railid.GenerateV5_126, railid.V5_126EncodedLen},
	} {
		value, err := tc.fn(railid.OSOnly)
		if err != nil {
			t.Fatalf("%s: %v", tc.name, err)
		}
		if len(value) != tc.length {
			t.Fatalf("%s length = %d, want %d", tc.name, len(value), tc.length)
		}
	}
}
