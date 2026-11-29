# railid-capi

C ABI for the `railid` crate. The library writes into caller-owned buffers and
returns status codes; no allocation or Rust type crosses the boundary. The TPM
profile is fail-closed and never falls back to OS-only randomness.

## Build

```bash
# OS-only (no TPM dependency)
cargo build --manifest-path railid-capi/Cargo.toml --release

# TPM 2.0 hybrid profile
cargo build --manifest-path railid-capi/Cargo.toml --release --features tpm
```

Outputs:

| Platform | Shared library |
|---|---|
| Windows | `railid-capi/target/release/railid.dll` |
| Linux | `railid-capi/target/release/librailid.so` |
| macOS | `railid-capi/target/release/librailid.dylib` |

Copy [`railid.h`](railid.h) next to the binary. Link with `-lrailid` (and the
usual platform TPM libraries when the `tpm` feature is enabled).

## Example

```c
#include <stdio.h>
#include "railid.h"

int main(void) {
    unsigned char id[RAILID_ENCODED_LEN];
    int32_t status = railid_generate_os_only_encoded(id, sizeof(id));
    if (status != RAILID_OK) {
        fprintf(stderr, "railid: %s\n", railid_error_message(status));
        return 1;
    }
    fwrite(id, 1, sizeof(id), stdout);
    fputc('\n', stdout);
    return 0;
}
```

## Rules

- `len` is the writable size of `out`. A v1 ID needs 32 bytes
  (`RAILID_ENCODED_LEN`); a v4 ID needs 21 bytes (`RAILID_V4_ENCODED_LEN`). A
  batch needs `count * 32` bytes. Short buffers return
  `RAILID_ERROR_BUFFER_TOO_SMALL` before writing, and `count * 32` above
  `isize::MAX` returns `RAILID_ERROR_CAPACITY_OVERFLOW`. A zero-count batch is
  a no-op and accepts `NULL`.
- The v4 entry points are `railid_v4_generate_encoded` (TPM 2.0 hybrid) and
  `railid_v4_generate_os_only_encoded` (explicitly degraded). The v4 TPM
  profile is fail-closed and returns `RAILID_ERROR_TPM_UNAVAILABLE` instead of
  falling back to OS randomness. v4 batches are not part of this ABI revision.
- Batch output is one contiguous block with no separators or terminators.
  On a non-OK return, bytes already written are partial and must not be used.
- Generated buffers contain ASCII Base64URL, not NUL-terminated strings. Copy
  into a larger buffer if you need a C string.
- `railid_version` and `railid_error_message` return static strings; do not free
  them.
- `railid_abi_version()` returns `RAILID_ABI_VERSION` (currently `4`). Check it
  at load time; the crate version is informational and may change without an
  ABI change.
- Panics are converted to `RAILID_ERROR_PANIC` only for unwinding builds.
  Abort/non-unwinding/OOM failures are not caught; the process may terminate.
- The functions are thread-safe. Each thread keeps its own clock and OS byte
  pool.
- After `fork()`, call `railid_reset_after_fork()` in the child if the platform
  does not run atfork handlers.

## Library names and ABI version

The Linux build sets `SONAME=librailid.so` and the macOS build sets
`install_name=@rpath/librailid.dylib`, matching Cargo's unversioned output, so
a normal `-lrailid` link loads without a manual symlink. `railid_abi_version()`
(`RAILID_ABI_VERSION`, currently `4`) is the machine-readable ABI check. A
distributor that wants a versioned filename can rename the library and adjust
the platform install name with the usual packaging tools.

## Version

The C ABI follows `RAILID_ABI_VERSION` (`4`). Status codes are stable within
that revision. The crate/package version (`3.1.0`) is available through
`railid_version()`.
