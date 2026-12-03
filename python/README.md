# railid-native (Python)

Dependency-free Python bindings for [RailID](https://github.com/LunaLaboratory/Rail-ID),
implemented with the standard library's `ctypes` module on top of the
`railid-capi` C ABI (ABI revision 5).

The distribution is named `railid-native`; the import package is `railid`.

```python
import railid

print(railid.version(), railid.abi_version())   # e.g. 4.4.0 4
print(railid.generate("os-only"))               # 32-char RailID v1
print(railid.generate_v4("os-only"))            # 21-char RailID v4
```

## Requirements

- Python 3.9 or newer (CPython; other ctypes-capable implementations may work).
- A built `railid` shared library:
  - Windows: `railid.dll`
  - Linux: `librailid.so`
  - macOS: `librailid.dylib`

Build the C ABI from the repository root:

```bash
cargo build --manifest-path railid-capi/Cargo.toml --release
```

Add `--features tpm` to include the TPM 2.0 hybrid backend. Linux TPM builds
need `pkg-config` and `libtss2-dev`; Windows TPM builds use TBS.

## Installation

From PyPI:

```bash
python -m pip install railid-native==4.4.0
```

From a checkout:

```bash
python -m pip install ./python
```

For development use an editable install:

```bash
python -m pip install -e ./python
```

The wheel contains only this package and `py.typed` (the sdist also carries
the tests and packaging metadata); it does **not** bundle a native library.
Install or build the C ABI separately and point `RAILID_LIBRARY` at it.

```python
import railid

print(railid.generate_v5_192(railid.Profile.OS_ONLY))  # 32 characters
print(railid.generate_v5_126(railid.Profile.OS_ONLY))  # 21 characters
```

The v5 formats contain only random bits; they read no clock and provide no
creation-time ordering. They require C ABI revision 5.

## Library discovery

The loader is lazy and uses the first library that loads successfully:

1. `RAILID_LIBRARY`  Ea path to the shared library, or to a directory
   containing it. If this variable is set, it is authoritative: a load
   failure raises `LibraryError` instead of falling back.
2. Platform names (`railid.dll`, `librailid.so`, `librailid.dylib`) in
   `railid-capi/target/release` and `target/release` directories relative to
   the package and repository roots, then the current directory.
3. `ctypes.util.find_library("railid")`.

A library with an ABI revision other than 4 is rejected with `LibraryError`.
`railid.library_path()` reports the file that was loaded.

Examples:

```bash
# Linux/macOS
export RAILID_LIBRARY="$PWD/railid-capi/target/release/librailid.so"

# Windows PowerShell
$env:RAILID_LIBRARY = "$PWD\railid-capi\target\release\railid.dll"
```

## API

| Function | Result |
| --- | --- |
| `abi_version() -> int` | C ABI revision (4). |
| `version() -> str` | Native crate version, e.g. `"4.4.0"`. |
| `generate(profile="tpm") -> str` | One 32-character v1 ID. |
| `generate_v4(profile="tpm") -> str` | One 21-character v4 ID (126 bits). |
| `generate_many_encoded(profile="tpm", count=0) -> bytes` | `count * 32` v1 IDs, contiguous, no separators. |
| `error_message(code) -> str` | The C ABI message for a status code. |
| `reset_after_fork() -> None` | Discard cached randomness/timestamps after `fork()`. |
| `library_path() -> str` | Path of the loaded shared library. |

Profiles are `"tpm"` (TPM 2.0 hybrid) and `"os-only"` (explicitly degraded OS
CSPRNG). `Profile.TPM`, `Profile.OS_ONLY`, `PROFILE_TPM`, and
`PROFILE_OS_ONLY` are provided, and plain strings may be used anywhere a
profile is accepted.

```python
import railid

blob = railid.generate_many_encoded("os-only", 3)
assert len(blob) == 3 * railid.ENCODED_LEN
ids = [blob[i * 32:(i + 1) * 32].decode("ascii") for i in range(3)]
```

`generate_many_encoded` returns raw bytes; the C ABI has no v4 batch or decode
entry point, so neither is invented here.

## Errors

All native failures raise `RailidError`, a `RuntimeError` subclass with:

- `code`  Ethe negative C status code (`ErrorCode.TpmUnavailable`, etc.);
- `message`  Ethe library's `railid_error_message` text;
- `detail`  Eoptional wrapper context.

The TPM profile is fail-closed. If the library was built without `--features
tpm`, or no usable TPM 2.0 device exists, `generate("tpm")`,
`generate_v4("tpm")`, and `generate_many_encoded("tpm", n)` raise
`RailidError` with code `-4` (`ErrorCode.TpmUnavailable`). They never fall
back to OS randomness.

```python
try:
    value = railid.generate("tpm")
except railid.RailidError as error:
    if error.code == railid.ErrorCode.TpmUnavailable:
        print("no TPM; falling back explicitly")
        value = railid.generate("os-only")
    else:
        raise
```

Invalid profile strings raise `RailidError` with `ErrorCode.InvalidProfile`.
`generate_many_encoded` enforces the C ABI batch caps
(`MAX_TPM_BATCH_IDS = 1024`, `MAX_OS_ONLY_BATCH_IDS = 1_000_000`) before
allocating and raises `ErrorCode.CapacityOverflow` above them. Negative
counts raise `ValueError`; non-integer counts raise `TypeError`.

Outputs are validated: v1 must be exactly 32 characters, v4 exactly 21, and
every character must belong to the unpadded Base64URL alphabet
(`A-Z`, `a-z`, `0-9`, `-`, `_`). Unexpected length or characters raise
`RuntimeError` rather than returning corrupt data.

If the shared library cannot be found, `LibraryError` (a `RuntimeError`) is
raised with the paths that were tried.

## Limitations

- No bundled native binaries; build or install `railid-capi` yourself. The
  PyPI wheel is pure Python.
- The wrapper targets C ABI 4 and refuses other revisions.
- No v4 batch generation and no decode/parse functions (not exposed by the C
  ABI).
- TPM availability depends on the native build (`--features tpm`), the OS
  backend, and the machine. TPM failures are never masked.
- `ctypes` adds a small call overhead per ID; use the batch API for bulk
  generation.
- Only OS randomness is available when the `tpm` feature is off, and that
  profile is explicitly degraded.

## Tests

```bash
cargo build --manifest-path railid-capi/Cargo.toml --release
RAILID_LIBRARY="$PWD/railid-capi/target/release/librailid.so" \
    pytest python/tests
```

On Windows PowerShell:

```powershell
$env:RAILID_LIBRARY = "$PWD\railid-capi\target\release\railid.dll"
pytest python/tests
```

`pytest` is the only test dependency; the runtime package itself imports only
the Python standard library.

## Repository packaging note

The root Rust package should exclude this directory so the Python sources are
not shipped in the crate archive:

```toml
exclude = ["python/**"]
```
