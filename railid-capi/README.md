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

- `len` is the writable size of `out`. One ID needs 32 bytes; a batch needs
  `count * 32` bytes. Short buffers return
  `RAILID_ERROR_BUFFER_TOO_SMALL` before writing.
- Batch output is one contiguous block with no separators or terminators.
- Generated buffers contain ASCII Base64URL, not NUL-terminated strings. Copy
  into a larger buffer if you need a C string.
- `railid_version` and `railid_error_message` return static strings; do not free
  them.
- The functions are thread-safe. Each thread keeps its own clock and OS byte
  pool.
- After `fork()`, call `railid_reset_after_fork()` in the child if the platform
  does not run atfork handlers.

## Version

The C ABI follows the crate version (`2.1.0`). Status codes are stable.
