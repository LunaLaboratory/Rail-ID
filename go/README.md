# RailID for Go

cgo bindings for the [RailID](https://github.com/LunaLaboratory/Rail-ID) C ABI.
The package links against the shared library built from `railid-capi`.

This module is part of the main repository (`github.com/LunaLaboratory/Rail-ID/go`).
It is versioned independently from the Rust crate: the initial Go module tag is
`go/v1.0.0`, while `Version()` reports the native `railid` crate version.

## Build

The C library must be built before compiling or testing the Go package:

```bash
cargo build --manifest-path railid-capi/Cargo.toml --release
```

Then, from `go/`:

```bash
CGO_ENABLED=1 go test ./...
```

At run time the loader must find `librailid`:

| Platform | Variable |
| --- | --- |
| Linux | `LD_LIBRARY_PATH=railid-capi/target/release` |
| macOS | `DYLD_LIBRARY_PATH=railid-capi/target/release` |
| Windows | add `railid-capi\target\release` to `PATH` |

The default C ABI build has OS-only randomness. Build with
`--features tpm` to compile the TPM 2.0 backend; the TPM profile is
fail-closed either way and never falls back to OS randomness.

## Usage

```go
package main

import (
	"errors"
	"fmt"
	"log"

	railid "github.com/LunaLaboratory/Rail-ID/go"
)

func main() {
	fmt.Println(railid.ABIVersion(), railid.Version())

	// Explicitly degraded OS-only profile.
	id, err := railid.Generate(railid.OSOnly)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(id) // 32 unpadded Base64URL characters

	// TPM 2.0 hybrid profile. Returns CodeTPMUnavailable instead of
	// silently using OS randomness.
	if _, err := railid.Generate(railid.TPM); err != nil {
		var railErr *railid.Error
		if errors.As(err, &railErr) && railErr.Code == railid.CodeTPMUnavailable {
			log.Println("no TPM available")
		}
	}
}
```

## API

- `GenerateV5_192(profile)` / `GenerateV5_126(profile)` return
  timestamp-less 32- / 21-character identifiers (C ABI revision 5).

| Function | Result |
| --- | --- |
| `ABIVersion() uint32` | C ABI revision (currently 4) |
| `Version() string` | `railid` crate version |
| `Generate(profile) (string, error)` | v1 ID, 32 characters |
| `GenerateV4(profile) (string, error)` | v4 ID, 21 characters |
| `GenerateManyEncoded(profile, count) ([]byte, error)` | `count*32` v1 IDs, no separators |

`Profile` is either `railid.TPM` or `railid.OSOnly`. `Error` carries the C
status `Code` and the static `Message` from `railid_error_message`; the
`Code*` constants mirror `RAILID_ERROR_*` in `railid.h`.

Batch limits are `MaxTPMBatchIDs` (1024) and `MaxOSOnlyBatchIDs` (1000000).
A zero count returns an empty slice. The C ABI has no v4 batch or decode
entry point, so this package does not expose them.

The implementation validates every returned ID's length and alphabet
(unpadded Base64URL: `A-Z a-z 0-9 - _`). A mismatch indicates that the loaded
library does not match this binding and is returned as `CodeInvalidInput`.
