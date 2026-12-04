# Testing RailID

## Test layers

| Layer | Location | Checks |
|---|---|---|
| Unit tests | `src/rand.rs`, `src/os_random.rs`, `src/clock.rs`, `src/fork.rs`, `src/tpm.rs` (Windows TBS only), `src/lib.rs`, `src/v2/` | bit reduction, buffer refills, fork invalidation, partial/empty responses, TBS wire format, time conversion, v2 formats and warnings |
| Integration tests | `tests/conformance.rs`, `tests/v2.rs`, `tests/v4.rs`, `tests/v5.rs`, `tests/cli.rs`, `tests/serde.rs` | v1/v2/v4/v5 vectors, encode/decode, length/alphabet/padding, timestamp range, ordering, bulk, streaming, batch, warnings, CLI subcommands, serde round-trip |
| Property tests | `tests/proptest.rs` | v1 byte/parts round-trip, malformed decode does not panic, v2 preset round-trip |
| Fuzz smoke | `fuzz/` | `cargo-fuzz` targets for v1, v2, v4 and v5-192/v5-126 decoders; seeds in `fuzz/seeds/` |
| C ABI | `railid-capi/src/lib.rs` | buffer validation, status codes, batch layout, static metadata |
| Doc tests | `src/lib.rs`, `src/v2/mod.rs` | public examples compile/run |
| Node addon | `node/test.js` | v1/v2 generation, no-tpm entry, format warnings, limits |
| Hardware checks | `tests/conformance.rs` + manual | real TPM generation and concurrent TPM access |

The integration suite uses only the public API. The TPM transport tests on
Windows use a scripted entropy source and do not require hardware; the real TPM
tests are opt-in.

## Commands

```bash
cargo test                                      # core, no TPM dependency
cargo test --features serde                    # serde round-trip tests
cargo test --features tpm                       # core + TPM backend
cargo test --manifest-path railid-tpm/Cargo.toml # backend unit tests (stub by default)
cargo test --manifest-path railid-capi/Cargo.toml # C ABI tests
cargo test --test v5                             # timestamp-less v5 formats
cargo test --features serde --test serde          # includes v5 serde round trips
cargo test --manifest-path railid-capi/Cargo.toml --features tpm
cargo test --test fork -- --ignored             # manual fork regression test
cargo +nightly fuzz run decode_v1               # from the repository root
cargo +nightly fuzz run decode_v2
```

On Linux, `--features tpm` requires `pkg-config` and `libtss2-dev`. The core
tests run without either.

Checks:

```bash
cargo fmt --check
cargo clippy --all-targets --features tpm,serde -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --features tpm,serde
```

Or use `scripts/build.ps1` / `scripts/build.sh` (see [BUILD.md](BUILD.md)).

## Hardware TPM checks

Set `RAILID_REQUIRE_TPM=1` so tests that expect a TPM fail if it is missing.

```powershell
$env:RAILID_REQUIRE_TPM = "1"
cargo test --features tpm --test conformance windows_tpm_profile_generates_or_fails_closed
cargo test --features tpm --test conformance tpm_generation_is_thread_safe_when_required
Remove-Item Env:RAILID_REQUIRE_TPM
```

```bash
RAILID_REQUIRE_TPM=1 cargo test --features tpm --test conformance
```

The Windows test covers the TBS command marshalling/response parser and real
generation. The concurrency test runs 8 threads ÁE10 generations and verifies
that the process-level TPM serialization holds.

## Linux without a TPM

The core tests need no TSS at all:

```bash
cargo test
```

To compile and test the TPM feature with TSS installed but no device:

```bash
cargo test --features tpm
```

`generate()` should return `TpmUnavailable`; OS-only and format tests still run.
Use the Docker recipe in `../README.md` for a clean Linux build environment.

## Conformance coverage

The integration tests cover:

- 192-bit / 24-byte / 32-character invariants
- frozen v5-192 / v5-126 vectors (known byte arrays and fixed strings)
- timestamp boundaries (0, max, overflow)
- random field top/bottom bit placement
- all-ones / zero known vectors
- 10,000 deterministic layout round trips
- invalid length, alphabet, padding, and non-canonical input
- binary ordering and timestamp-first comparison
- hybrid XOR/reduction
- partial TPM reads (including empty responses)
- TPM/OS failure propagation with no fallback
- bulk OS-only uniqueness and chunking
- TPM 64-byte batching and 19-byte slices
- encoding array/batch/streaming APIs
- CLI version/help/generate/decode/inspect and error exit codes

## Benchmarks

Benchmarks are not pass/fail tests. The primary harness is the dependency-free
native benchmark in [`../benches/native.rs`](../benches/native.rs):

```bash
cargo bench --bench native
cargo bench --bench native -- --quick
cargo bench --bench native -- --single
cargo bench --bench native --features tpm -- --tpm
```

It reports single-ID generation, encoding, the encoder alone, batch generation,
and thread scaling. The bench profile uses fat LTO to match the Node addon. On
the reference Ryzen 5 8500G: 7.98 ns per OS-only `RailId`, 12.38 ns including
encoding, and 3.54 ns/ID for `generate_many_encoded_into` at 1M IDs. Results
from the reference host are in [`../benches/results/`](../benches/results/).
The single-thread table also includes v5-192/v5-126 encode and decode rows, with a
quick post-change run in
[`../benches/results/20261204-v5-codec-quick.md`](../benches/results/20261204-v5-codec-quick.md).
The format-comparison rows (v1/v2/v4/v5, including batches) and the four-run
summary are in
[`../benches/results/20261204-v5-format-comparison.md`](../benches/results/20261204-v5-format-comparison.md).
The decoder pair-table optimization and its before/after numbers are in
[`../benches/results/20261204-v5-decode-optimized.md`](../benches/results/20261204-v5-decode-optimized.md).
Both result files carry a correction: the old v2 decode row measured a
`random_bytes()` accessor, not decoding. The accessor now uses a `u128`
extraction fast path.
The Node harness and results are in [`../node/bench/`](../node/bench/); the
Node binding is maintained for compatibility, not as the primary performance
target. A WSL2 Linux run (with the OS CSPRNG caveat) is recorded in
[`../benches/results/20261130-linux-x86_64-wsl-v3.md`](../benches/results/20261130-linux-x86_64-wsl-v3.md);
macOS is compile-checked for `aarch64-apple-darwin`. A Raspberry Pi 4 arm64
run (Rust, C ABI, Node, 4-worker scaling, and cross-architecture vectors) is in
[`../benches/results/20261130-rpi4-arm64-v3.md`](../benches/results/20261130-rpi4-arm64-v3.md).
README figures are historical development measurements and should be re-run on
the target hardware.

## Known gaps

- Real TPM hardware tests are manual/opt-in; CI may lack a TPM.
- 32-bit targets are `cargo check` only; CI has no 32-bit runtime job.
- macOS core/C ABI tests run in CI, but real macOS TPM hardware is not exercised.
- The manual fork test is Unix-only and now covers v5-192/v5-126 as well; on Windows it is compile-checked out.
- Fuzz smoke runs for 20 seconds per target in CI; long-running fuzzing is
  manual. The targets cover the v1, v2, v4 and both v5 string decoders.
- Benchmark numbers are machine-, power-plan-, and firmware-dependent.
