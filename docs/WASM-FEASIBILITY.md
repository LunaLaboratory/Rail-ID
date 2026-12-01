# WASM feasibility

Status: feasibility study, not a supported target.

## What was tested

- Toolchain: Rust 1.100 (WSL), `wasm32-wasip1` and
  `wasm32-unknown-unknown` targets, Wasmtime 51.
- A small crate depended on `railid` by path and called
  `v4::Id126::generate_os_only`, `v4::generate_many_encoded(70_000,
  Profile::OsOnlyDegraded)`, and `railid::generate_os_only`.

## Results

| Target | Build | Runtime | Notes |
|---|---|---|---|
| `wasm32-wasip1` | passes with default features (no `tpm`) | works in Wasmtime | `available_parallelism() == 1`; a 70K v4 batch produced 1,470,000 bytes; a release binary is about 138 KiB |
| `wasm32-unknown-unknown` | fails with default `getrandom`; passes with `getrandom/wasm_js` | not run | requires wasm-bindgen JS glue for entropy; `std` time and threads need a browser/JS shim |

The WASI result is the useful one: the existing crate compiles and generates
v4/v1 values without source changes when the `tpm` feature is off. The batch
path stays serial because `available_parallelism` is 1; the scoped-thread code
is not exercised.

## Constraints

- TPM is unavailable. WASM can only use the explicitly degraded OS-only
  profile; there is no silent fallback.
- Browser entropy requires `getrandom/wasm_js` and a wasm-bindgen wrapper.
  `wasm32-unknown-unknown` does not provide `SystemTime`/`Instant` reliably, so
  a browser wrapper must inject the UTC day (for example from `Date.now()`) or
  enable a clock shim.
- Threads are not available on WASI without wasi-threads. The code must stay on
  the serial path; do not set `RAILID_MAX_WORKERS > 1` in a WASM build.
- The v4 day is 24-bit UTC days; a browser wrapper must use UTC, not local time.
- The 102-bit random field and collision bound are unchanged.

## Recommendation

- **WASI** is feasible now. A later release can add a `wasm` feature that
  forces serial batch generation and document `wasmtime` as the supported
  runtime.
- **Browser/WASM** should be a separate wrapper crate (`railid-wasm`) with
  wasm-bindgen, `getrandom/wasm_js`, a JS clock source, and serial generation.
  It should not be enabled by default in the core crate.
- Add CI checks for `cargo check --target wasm32-wasip1 --no-default-features
  --features serde` and a Wasmtime smoke test. The browser wrapper needs its
  own JS test harness.
- Do not claim browser support or use TPM in WASM until the wrapper and clock
  injection are implemented and tested.
