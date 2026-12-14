# Changelog

## 5.6.0 (2026-12-15)

- perf(api): re-apply the `#[inline]` propagation for hot encode/decode wrappers and shared codec entry points on top of the v2 force speedup (see the bench entry below for the first evaluation). Re-measured at the new base (downstream-like interleaved pairs, new time / old time): encode speedup 1.9-3.9x, decode speedup 1.9-5.2x, batch generation speedup 1.1-1.6x; the fat-LTO bench shows the same layout split as before (most decode rows speedup 2.0-2.2x, v2 decode and v5 generate+encode rows regressed in that one binary). See the addendum in `benches/results/20261215-inline-propagation.md`.
- perf(batch): encode v4/v5 batch segments directly into the output buffer and share the scoped-segment supervision between the v4 and v5 parallel fills via `workers::fill_segments` (re-applied with the inline propagation above). Behaviour unchanged.
- perf(v2): build custom formats lazily. `Format::force` no longer computes the advisory warning mask (or its `u128` short-range multiply) up front; `warnings()` derives it on first use, bringing `force` to parity with `force_quiet` (downstream-like build ~14.1 -> ~7.0 ns/call; fat-LTO bench 9.45 -> 0.61 ns/call). The short-range check is now a per-tick `u64` threshold compare, the warning cache is a boxed slice (`Format` 40 -> 32 bytes) reserved to the mask popcount, and the native bench gains `v2 force`/`force_quiet`/`warnings()` rows. Behaviour and warning contents unchanged. See `benches/results/20261215-v2-force.md`.
- bench: evaluate `#[inline]` propagation to downstream (non-LTO) callers plus a direct 126-bit store and direct batch encoding. Downstream-like interleaved pairs improve 2-5x on encode/decode, but the fat-LTO bench regresses v2 decode and v5 generate+encode rows through code layout (removing individual hints made those rows worse), so the implementation was reverted by maintainer decision and kept only as a benchmark record; it was re-applied later the same day on top of the v2 force speedup (see the perf entries above). See `benches/results/20261215-inline-propagation.md`.
- refactor(codec): share `encode_fixed`/`decode_fixed` helpers across v1, v4 and v5 fixed-size types, and encode v5 into the caller's buffer directly instead of copying through `encode_array`. Behaviour unchanged.
- bench: try a two-store output tail for the AVX2 asm kernel; measured within noise (median ratios 1.00-1.16x) and reverted. See `benches/results/20261214-commonization-and-avx2-tail.md`.
## 5.5.1 (2026-12-14)

- bench: transcribe the LLVM-emitted decode kernel into asm and try three modifications (verbatim, two-store tail, hoisted blend-mask broadcast). All pass differential tests; none beats the compiler output reliably (hoisting is consistently slower), so they were reverted. See `benches/results/20261214-llvm-code-variants-benchmark.md`.
- bench: try two more-instruction AVX-512 variants (parallel-candidate V2, 39 instructions; zmm, 42 instructions). Both passed differential tests but lost to the LLVM kernel in alternating-order benchmarks (V2 1.31-1.60x slower; zmm slowest), so they were reverted. See `benches/results/20261214-asm-variants-benchmark.md`.
- fix(asm): preserve `d8-d15` in the NEON kernel (AAPCS64 callee-saved), gate asm to Linux/Windows so macOS builds again, silence dead-code warnings for asm-only builds, add `vzeroupper`, move Win64 constants to `.rdata`, align the AVX2 constant block by deleting dead labels, compress error-path stores, fold the shuffle load, and drop the unneeded AVX512DQ check; forward `asm` to the C ABI/Node/fuzz crates and build it in CI. Summary: `benches/results/20261209-asm-audit-fixes.md`.
- feat(asm): add the aarch64 NEON kernel to asm mode (`decode_192_asm_neon.s`), with a direct-kernel differential test; verified on a Raspberry Pi 4 with Rust 1.85.
- fix(asm): zero the missing offset-4 word in the AVX2 error path (the AVX-512 path was already complete) and add direct-kernel tests that bypass runtime dispatch and compare packing against the scalar decoder for both kernels, including 0xEE-prefilled error buffers.
- perf(asm): shorten the AVX-512 kernel to 32 instructions with a `korq` tree plus `kortestd`, merge-masked delta adds for sextet mapping, and a two-store 24-byte output; all constants verified as full 32-byte vectors. See `benches/results/20261208-avx512-asm-experiment.md`.
- bench: evaluate VPMULTISHIFTQB, VPTERNLOGD, VPERMB and VPCOMPRESSB for the 192-bit decode kernel. VPCOMPRESSB and VPERMB variants were implemented, failed correctness checks and were reverted; the remaining two do not fit the data layout. See `benches/results/20261208-avx512-instruction-experiments.md`.
- bench(v5.5): extend the opt-in asm mode with an AVX-512VL kernel using k-mask range checks, selected at runtime with an AVX2 asm fallback. The kernel is 36 instructions (vs 39 AVX2 asm, 49 LLVM) and differential tests pass, but benchmarks show no reliable gain; see `benches/results/20261208-avx512-asm-experiment.md`.
- bench: count instructions in both decode kernels (asm 39 vs LLVM 49 on the success path) and explain why the shorter asm kernel is still slower: serial mask/sextet dependency chains and memory operands on the critical path. See `benches/results/20261208-instruction-count-comparison.md`.
- bench: re-run five interleaved full benchmark pairs for asm mode vs the default LLVM kernel. The asm mode is 1.12-1.53x slower on 192-bit decode paths and unchanged on 126-bit paths; see `benches/results/20261208-asm-mode-benchmark.md`.

## 5.5.0 (2026-12-07)

- feat(v5.5): add an opt-in `asm` mode that loads a hand-written AVX2 192-bit decode kernel from an external `.s` file (SysV/Win64) via `global_asm!`; default builds keep the LLVM intrinsic kernel. Experimental: performance is at parity or slightly slower; see `benches/results/20261207-handwritten-asm-evaluation.md`.
- bench(v5.5): evaluate a hand-written AVX2 192-bit decode kernel in a separate `.s` file loaded via `global_asm!`. The correct kernel passed all differential tests but measured 1.1-1.9x slower than the Rust intrinsic version, so it was not adopted; see `benches/results/20261207-handwritten-asm-evaluation.md`.

## 5.4.0 (2026-12-05)

- perf(v2): decode into a byte-length-sized slice instead of the full 128-byte Id storage, removing a redundant zeroing of the unused tail; v2 decode is now close to the v5 decode cost.
- perf(v2): store custom-format warnings as a bitmask and materialize their strings lazily in `warnings()`, removing the per-`force` `Vec`/`String` allocations while preserving the API and messages.
- perf(codec): encode four Base64URL characters with two pair-table lookups instead of four, and mask `Id126` trailing bits directly. v5-126 encode drops from ~30.8 to ~7.4 ns/ID and v5-192 from ~20.2 to ~10.1 ns/ID; see `benches/results/20261206-format-cost-analysis.md`.
- perf(codec): write the 192-bit kernel's 24 output bytes with two vector stores instead of 24 scalar stores; add v2 custom-192 benchmark rows and record a six-format generation/encode/decode cost analysis in `benches/results/20261206-format-cost-analysis.md`. The 126-bit form's encode stage, not its decoder, is the remaining bottleneck.
- perf(codec): build the 126-bit five-group vector from two loads instead of a padded stack buffer and write its 15 bytes with one vector store; add an exhaustive last-character differential test. Measure the resulting gap to the 192-bit kernel as within noise; reject a sixth-group kernel that absorbs the final sextet (slower). See `benches/results/20261204-v5-126-simd.md`.
- feat(release): add opt-in Cargo features simd-decode, simd-126, simd-encode (reserved) so the scalar baseline and each SIMD stage can be published as separate 5.x versions; CI now exercises both --no-default-features and all SIMD features.
- refactor: collapse duplicated v5 generation impls, serde visitors, and the C ABI `V5Generate` middle-man trait into macros/function pointers; document the intentional probe/kernel duplication.
- test: freeze pseudo-random v5-192/v5-126 vectors in `tests/conformance.rs` and extend the manual Unix fork regression test with v5 singles and 1K batches (Linux target compile-checked).
- fix(capi): add explicit v5 decode entry points (`railid_v5_192_decode`, `railid_v5_126_decode`) and binary-length constants. Round-trip and malformed-input tests added; header consistency test updated.
- housekeeping: ignore /.local/ and stop tracking an accidentally committed temp diff.
- perf(v5): inline the single-ID generation wrappers and construct `Id192` directly from the random buffer instead of moving it through `from_parts`. v5-192 generation drops from ~12 ns/ID to ~8 ns/ID (full runs); the 24-byte OS fill itself was not the bottleneck.
- fix(v2): replace the bit-by-bit `random_bytes` / `random_field` extraction with a single `u128` load for widths up to 128 bits (wider formats keep the loop). Correct the benchmark row that attributed accessor cost to decoding: v2 B126 decode is ~19-27 ns/ID, comparable to v4/v5.
- perf(codec): decode four Base64URL characters per iteration using a 12-bit pair table (two lookups for three bytes) instead of a per-character accumulator. v5 decode dropped from ~100 ns/ID to ~17-25 ns/ID; all conformance and differential tests still pass. Recorded in `benches/results/20261204-v5-decode-optimized.md`.
- bench: add v1/v2/v4/v5 decode, encode and generation comparisons (including v5 batches) to `benches/native.rs`, drop the redundant re-encode check from v5 decode, and record four full runs plus ratio analysis in `benches/results/20261204-v5-format-comparison.md`.
- feat(v5): bump the C ABI to revision 5 and add `railid_v5_192_*` / `railid_v5_126_*` generation entry points, plus matching Node, Python and Go bindings and v5 decode fuzz targets. Binding tests updated for the new ABI (Phase 4).
- feat(v5): add batch APIs (generate_many_192_*, generate_many_126_*, 
or_each_many_*) with contiguous encoded buffers and the shared affinity/cgroup/RAILID_MAX_WORKERS cap. TPM batches stay serialized and fail-closed (Phase 3).
- perf(codec): replace the v1/v2/v4/v5 Base64URL implementations with one shared src/base64url.rs using a decode lookup table, word-oriented encoding, and no re-encode String allocation in decode. The old codecs remain as test-only differential oracles; randomized byte comparisons and all conformance vectors pass.
- bench: add v5-192/v5-126 encode and decode rows to `benches/native.rs` and record a quick post-change run in `benches/results/20261204-v5-codec-quick.md`.
- release: publish `railid-native` 4.4.0 to PyPI (wheel and sdist), and register a GitHub Actions trusted publisher for future releases from `python.yml`.
- docs: update the Node and Python READMEs for the per-platform npm packages and the PyPI release.
- release: npm @neko-makura/railid@4.4.0 is published as a JS-only package with ten optional per-platform addon packages. The Linux and Windows slices ship at 4.4.0. The two darwin slices ship at 4.3.3, taken from the official 4.3.3 npm tarball, until a macOS runner becomes available; a minor-version mismatch produces a load-time warning.
- feat(node): move the native addons into per-platform npm packages
  (`@neko-makura/railid-<target>`). The main package becomes pure JavaScript and
  selects one through `optionalDependencies`, so a missing macOS runner can no
  longer block `npm-publish` the way it did for 4.4.0 (ADR-014).
- ci(python): publish `railid-native` to PyPI with Trusted Publishing on a `v*`
  tag push, after building the sdist and wheel and checking the tag versions.
- No wire-format, C ABI, or Rust API changes.

## 5.3.0 (2026-12-05)

- Version-only release; wire format and code are identical to 5.2.0.

## 5.2.0 (2026-12-05)

- fix(build): gate the 126-bit AVX2 decode_20 kernel behind simd-126 so the 5.1.0 default (simd-decode only) passes -D warnings.
- feat(v5): add `v5::Id192` and `v5::Id126`, timestamp-less 192-bit and 126-bit formats that are wire-identical to the equivalent v2 values. Includes stack encodings, canonical decoding, fail-closed hybrid/OS-only generation, serde support, and generate/decode/inspect --v5-192|--v5-126 CLI flags. Phase 1 only; C ABI and language bindings follow in later phases.
- docs: add the draft v5 specification and implementation plan. v5 proposes timestamp-less 192-bit and 126-bit formats plus a faster Base64URL codec; planning only, no code or wire commitment yet.

## 5.1.0 (2026-12-05)

- fix(aarch64): split the NEON alphabet into four distinct 16-byte tables for `vqtbl4q_u8`; the previous code repeated the first chunk, so sextets >= 16 encoded as A..P. Found by runtime tests on a Raspberry Pi 4 with Rust 1.85; all aarch64 unit tests now pass.
- docs: fix the Phase 5 version split in `docs/RELEASE-PLAN-v5.md` (5.0 core, 5.1 decode SIMD, 5.2 126-bit acceleration, 5.3 optional encode SIMD) and record the publish order.
- bench: evaluate folding the 126-bit scalar tail into the AVX2 kernel (`_mm256_extract_epi8`); measured slower (17.9 ns/ID vs 16.0 ns/ID) and reverted. Result recorded in `benches/results/20261204-v5-126-simd.md`.
- perf(codec): replace the reused 32-character path for 126-bit decode with a dedicated five-group AVX2 kernel. v5-126 decode drops from 23.8-24.2 ns/ID to 16.0 ns/ID, now within ~12% of v5-192 (14.2 ns/ID).
- perf(codec): SIMD-decode the 126-bit form (20 characters via the AVX2/NEON kernel, last character and the two storage padding bits in scalar). v5-126 decode improves from ~42.6 ns/ID to ~23.8-24.2 ns/ID. Remove the unused AVX2 encoder kernel (it was slower than the scalar pair table).
- feat(aarch64): add NEON decode/encode kernels for the 192-bit format with runtime-safe dispatch and differential tests; compile-checked for aarch64 (runtime unverified).
- bench: evaluate an AVX2 encoder but reject it (~1-3% slower than the scalar pair table); record numbers in `benches/results/20261204-simd-encode-evaluation.md`.
- docs: record the v5.1 SIMD platform scope in SPEC-v5 §9 and ADR-017 (x86_64 AVX2 only; scalar fallback elsewhere; NEON deferred).
- perf(codec): dispatch 192-bit (32-character) decoding through an AVX2 kernel at runtime, with alphabet validation and a scalar fallback for other formats/CPUs. Library decode drops from ~23-25 ns/ID to ~6.4-6.7 ns/ID; 21-character formats are unchanged. Differential and conformance tests pass.

## 5.0.0 (2026-12-05)


## 4.4.0 - 2026-12-03

- release: publish the Python and Go bindings, Node v2 async batch APIs, and
  the WASI feasibility work. No v1/v2/v4 wire-format changes; existing APIs
  remain compatible.
- feat(node): add `generateV2ManyAsync` and `generateV2ManyEncodedAsync` with
  the existing v2 format arguments, TPM/OS-only caps, error mapping, and
  no-tpm mapping.
- feat(python): add the `railid-native` ctypes binding over the C ABI.
- feat(go): add the `github.com/LunaLaboratory/Rail-ID/go` cgo binding over
  the C ABI.
- docs: record `wasm32-wasip1` and browser WASM feasibility.
- ci: add CodeQL, dependency review, OpenSSF Scorecard, Dependabot, release
  asset re-attestation, and a reproducible C ABI check.
- perf(python): validate v1 batch output in one C-level `bytes.translate`
  pass instead of a per-ID Python loop.
- perf(go): use a table-driven batch output check and add checked-in
  benchmarks.
- fix(bulk): apply the same affinity, cgroup, and `RAILID_MAX_WORKERS` cap to
  v1 worker counts that v4 already used.
- bench: record multi-language v1/v4 ns/op, MB/s, B/op, allocs/op, IDs/s, and
  GC/op for Rust, Node, Python, Go, and WASI in
  `benches/results/20261202-multilang-v4.md`, plus randomness/encoding,
  parallelism, batch-size, and duplicate checks in
  `benches/results/20261202-random-encode-parallel-cache.md`.
- bench: add 100M/1B/10B native release+LTO runs with caller buffers,
  exact duplicate checks, v4 day/v1 tick validation, CPU and peak-memory
  measurements, and per-chunk time series in
  `benches/results/20261202-large-scale.md`.

## 4.3.3 - 2026-12-01

- release: migrate the canonical repository to
  `LunaLaboratory/Rail-ID`. Cargo and npm repository metadata, documentation,
  and release verification commands now use the new location.
- ci: recreate the `npm-release` environment, tag rulesets, immutable
  releases, SHA-pinned Actions, signed-tag gate, and the attested C ABI/SBOM
  release pipeline in the new repository.
- No wire-format or API changes. 4.3.2 remains the last release published from
  `nekomakura-nyan/rail-id`; 4.3.3 and later publish from LunaLaboratory.

## 4.3.2 - 2026-12-01

- perf(v4): TPM batches read up to 52 bytes (four 13-byte random fields) per
  `TPM2_GetRandom` call instead of one field. A 1,024-ID batch drops from 1,024
  to 256 TPM commands and measured about 1.75x faster on the reference host.
  TPM work stays serialized; a chunk is read before its OS bytes, so failures
  remain fail-closed with no OS-only fallback.
- ci: build the C ABI release bundles in CI on Linux x64, Linux arm64, and
  Windows, attest them with build provenance, attach a CycloneDX SBOM, and
  upload them with a versioned `SHA256SUMS`. Add a tag-only Linux `cargo
  package` gate before npm publishing.
- ci: enable immutable releases and require SHA-pinned GitHub Actions.
- security: release tags must be annotated and signed. CI verifies GitHub's
  tag verification before npm publishing or artifact upload. The release
  signing key is registered as an SSH signing key; `v4.3.2` onward require a
  verified signature. `v4.3.1` predates the policy.

## 4.3.1 - 2026-11-30

- fix(workers): replace `i64::div_ceil` in the Linux cgroup quota parser with
  stable arithmetic. The call is unstable in Rust and made `railid 4.3.0`
  fail to build on Linux; Windows was unaffected because the code is
  Linux-gated. `railid` and `railid-tpm` 4.3.0 are yanked.
- All 4.3.0 features are included: async and caller-owned v4 batches, V8
  external-memory accounting, the checked-in v4 benchmark, and the
  `RAILID_MAX_WORKERS`/affinity/cgroup worker cap.

## 4.3.0 - 2026-11-30

- feat(node): add `generateV4ManyEncodedAsync` and
  `generateV4ManyEncodedOsOnlyAsync`, which run the batch on a libuv worker
  thread and resolve to a Buffer.
- feat(node): add `generateV4ManyEncodedInto` and
  `generateV4ManyEncodedOsOnlyInto` for caller-owned buffers. This avoids a
  21 MB allocation per batch; the buffer length must be a multiple of 21 and
  the TPM/OS-only caps still apply.
- feat(node): report allocating v4 batch Buffers to V8's external-memory
  accounting and subtract the size in a finalizer, so repeated 1M-ID batches
  trigger GC instead of growing RSS. The 40 x 1M test peaked around 102 MB
  instead of the previous ~891 MB.
- perf(v4): add a checked-in `cargo bench --bench v4` harness covering single
  generation, serial vs parallel batches, and allocating vs caller-owned
  buffers.
- perf(v4): add `RAILID_MAX_WORKERS` (once per process, clamped to the
  platform cap) and use Windows affinity plus Linux cgroup CPU quota to bound
  scoped workers. The 64K/16K policy is unchanged.
- fix(v4): use checked multiplication in the batch debug assertions.
- docs: document the new APIs, worker cap, and benchmark profile caveats.

## 4.2.2 - 2026-11-30

- fix(v4): contain batch worker panics and return `Error::WorkerFailure`
  instead of unwinding. A failed scoped-thread spawn no longer panics through
  the Rust or Node batch APIs. Node batch exports also use `catch_unwind`.
- fix(v4): if `pthread_atfork` registration fails, bypass the OS byte pool and
  fill directly from the OS. A forked child can no longer replay inherited
  bytes. Added v4 single/batch fork coverage.
- fix(v4): reach the full 24-bit day range through the cached 100 ms clock
  without applying the 42-bit v1 field limit. Single-ID generation stays on the
  cached clock (no per-ID `SystemTime::now()`); the measured cost is unchanged.
- fix(node): reject non-integer, negative, `NaN`, `Infinity`, `2^32`, and
  over-limit counts before allocation instead of silently wrapping `u32`.
  Native errors now carry stable `code` values (`TpmUnavailable`,
  `TpmRandomFailure`, `OsRandomFailure`, `TimestampOutOfRange`, `InvalidInput`,
  `CapacityOverflow`, `WorkerFailure`).
- fix(node): cap v2 batches at 1,024 TPM / 1,000,000 OS-only IDs and add
  `catch_unwind` to batch/async exports.
- fix(capi): cap C bulk calls, make `count == 0` an unconditional no-op, map
  worker panics to `RAILID_ERROR_PANIC`, and derive the macOS dylib
  current/compatibility versions from the crate and ABI revisions.
- ci: require the tag-restricted `npm-release` environment for publishing,
  remove the arbitrary-run manual publish path, make publishing idempotent,
  check all nine ABI-4 symbols, compile the header as C/C++, and add a Windows
  MSVC smoke test. macOS test/C ABI jobs are advisory while GitHub macOS
  runners are scarce.
- test: worker-policy boundaries are host-independent and pass on 1-vCPU
  hosts; add uneven chunk, mid-batch failure, and v4 fork tests.
- docs: correct the v4 entropy model (102 bits, `n²/2^103`), worker policy,
  sort semantics, day clock, and benchmark profile notes.

## 4.2.1 - 2026-11-30

- perf(v4): split OS-only encoded batches of at least 64K IDs across scoped
  workers (up to one worker per 16K IDs, bounded by `bulk_worker_count`).
  Smaller batches and all TPM batches stay serialized; the TPM profile remains
  fail-closed. Output stays contiguous and there are no API or wire format
  changes. A 1M-ID OS-only batch drops from about 8.0 to 2.4 ns/ID in Rust and
  from about 25 to 5.5 ns/ID in Node on the reference Windows host with the
  fat-LTO benchmark profile.
- docs: add the normative v4-126 specification and a v4 section in the README.
- bench(v4): record Windows Rust/Node v4-126 vs v1-192 numbers.
- Note: the 4.2.1 npm artifact was published through a manual retry because a
  macOS runner was unavailable. Its provenance points to main `4c3bb11` while
  the tarball was built from tag `43af54a`; 4.2.2 removes the manual path and
  restores tag-bound provenance.

## 4.2.0 - 2026-11-30

- feat(v4): add `v4::generate_many_encoded_into` and
  `v4::generate_many_encoded` for contiguous 21-byte v4 records. The day is
  sampled once per batch; the TPM profile remains fail-closed.
- feat(node): add `generateV4Buffer`, `generateV4BufferOsOnly`,
  `generateV4ManyEncoded`, and `generateV4ManyEncodedOsOnly`. The default
  entry uses TPM; the no-tpm entry maps the unsuffixed names to OS-only.
  Limits are 1,024 TPM and 1,000,000 OS-only IDs.
- The v4 C ABI/CLI are unchanged (ABI 4); npm is version-synced at 4.2.0.

## 4.1.0 - 2026-11-30

- feat(capi): add v4 126-bit single-value entry points
  `railid_v4_generate_encoded` and `railid_v4_generate_os_only_encoded`.
  The C ABI revision is now 4; the v1 C ABI functions and status codes are
  unchanged.
- feat(cli): add `generate --v4`, `decode --v4`, and `inspect --v4` for the
  126-bit format. The default CLI remains v1 192-bit.
- The Node API is unchanged; the npm package is bumped to 4.1.0 to stay in
  sync. Buffer and batch v4 APIs remain deferred to 4.2.0.

## 4.0.0 - 2026-11-30

- feat(v4): add `railid::v4::Id126`, a native 126-bit format with a 24-bit
  UTC day count since 2020-01-01 and a 102-bit CSPRNG random field, encoded as
  21 unpadded Base64URL characters. Out-of-range days are rejected; the TPM
  profile remains fail-closed. The 192-bit format remains the v1 API and wire
  format.
- feat(node): add `generateV4()` and `generateV4OsOnly()` for the 126-bit
  single-string format. `generate()`/`generateOsOnly()` remain the 192-bit API.
- v4 C ABI/CLI are deferred to 4.1.0; Buffer and batch APIs are deferred to
  4.2.0.

## 3.1.0 - 2026-11-30

- release: 3.1.0 adds the optional serde feature, property/fuzz coverage,
  layout guards, and the Raspberry Pi 4 arm64 verification. The v1/v2 wire
  formats and C ABI revision 3 are unchanged.
- feat(serde): optional `serde` feature serializes `RailId` and
  `EncodedRailId` as their canonical 32-character strings and rejects malformed
  values on deserialization.
- test(proptest): add property tests for v1 byte/parts round-trip, malformed
  decode (no panic), and v2 preset round-trip.
- test(fuzz): add `cargo-fuzz` targets for the v1 and v2 decoders with seed
  inputs and a 20-second CI smoke run.
- perf(layout): mark `RailId` and `EncodedRailId` as `#[repr(transparent)]` and
  assert their size/alignment at compile time.

- bench(arm64): verify v3.0.0 on a Raspberry Pi 4 (Cortex-A72, 4 cores). Rust:
  240.91 ns single, 278.32 ns encoded, 63.35 ns/ID batch-into, 3.97x at 4
  workers. Node: 843.86 ns single, 87.28 ns/ID batch, 3.83x at 4 workers.
  Five fixed IDs decode/inspect identically on x86_64 and arm64, 200k generated
  IDs were unique, and the C ABI SONAME/symbols/C smoke test pass. Results:
  `benches/results/20261130-rpi4-arm64-v3.md`.
- bench(native): read the ARM Linux CPU model from `Model`/`Hardware` when
  `/proc/cpuinfo` has no `model name` field.

## 3.0.0 - 2026-11-30

- release: v3 makes the Rust-native path and the new C ABI the primary
  surfaces. The v1 and v2 wire formats are unchanged; the Node binding remains
  supported and is maintained for compatibility.
- feat(capi): add `railid-capi`, a `cdylib` C ABI with a caller-owned buffer
  API, fixed status codes, static version/error strings, a fork-safe
  `railid_reset_after_fork`, `railid_abi_version`, and a checked-in
  `railid.h`. The TPM profile remains fail-closed.
- fix(capi): reject batches whose `count * 32` exceeds `isize::MAX`, accept a
  NULL buffer for zero-count batches, and document partial writes and the
  `catch_unwind` limits. Add `RAILID_ABI_VERSION` (3), an ABI-version export,
  and matching Linux/macOS SONAME/install names.
- fix(clock): use Linux `CLOCK_MONOTONIC_COARSE` id 6 (the previous constant 5
  was `CLOCK_REALTIME_COARSE`), validate `tv_nsec`, and ignore a forked
  parent's cached tick when the generation changes.
- feat(cli): `generate-many` streams contiguous encoded batches in chunks of
  1M IDs and adds `--raw` (32-byte records without separators) and
  `--output PATH`. The string-vector allocation per batch is gone.
- fix(cli): `--output` writes through a same-directory temporary file and
  re-checks the target before the rename. A target that changed type, was
  replaced, or became a FIFO/device during generation is rejected; special
  files are written directly. Generation/write failures leave the old target
  untouched.
- perf(clock): 64-bit Linux uses `CLOCK_MONOTONIC_COARSE` and macOS uses
  `mach_continuous_time` for the same 100 ms tick cache as Windows. Other
  platforms keep the `Instant` clock. The Unix paths are compile-checked for
  `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin`.
- perf(v1): SSSE3 Base64URL encoding was implemented and measured. For 32-byte
  IDs the target-feature call and XMM save/restore cost more than the scalar
  pair-table encoder (30-35 ns vs about 17.5 ns for generate+encode in the
  non-LTO harness), so the scalar path remains the default.
- bench(native): `benches/native.rs` now covers single-ID generation, encoding,
  the encoder alone, batch generation, and thread scaling. The bench profile
  uses fat LTO to match the Node addon. Reference Ryzen 5 8500G: 7.98 ns per
  OS-only `RailId`, 12.38 ns including encoding, 7.28 ns/ID for
  `generate_many_encoded_batch`, and 3.54 ns/ID for
  `generate_many_encoded_into` at 1M IDs.
- docs: Rust is the primary optimization target. The Node binding remains
  supported and is maintained for compatibility; Node applications should use
  the batch APIs for throughput.
- perf(v1): the Windows single-ID clock uses `GetTickCount64` with a
  thread-local tick cache and a 100 ms wall-clock resync. Component timing:
  clock 49 -> 3-6 ns/op; the full core dropped from 72 to about 42 ns/op on a
  loaded host.
- perf(v1): fuse the OS-only reduction and packing in
  `RailId::from_os_random`, and encode through a 4096-entry pair table directly
  into the Node binding's 32-byte Latin-1 buffer. A/B against the fast-clock
  build: length-only 1.141x, forced ASCII copy 1.088x.
- perf(v1): reduce the 152-bit OS sample to 150 bits with three word loads and
  assemble the timestamp and random fields as three 64-bit stores. The
  `generate_os_only` path calls the fused packer directly instead of the
  profile dispatcher.
- bench(node): the v1 OS-only single row measures 76.31 ns (down from 109.11 ns)
  on the reference Ryzen 5 8500G with one isolated physical core. See
  `node/bench/results/20261130-windows-amd64-node-v3.md`.
- perf(v2): preset batches encode directly into the destination segment and
  reuse the value scratch buffer instead of zeroing it per ID. A/B against the
  2.1.0 path: B32 -7%, B192 -4%, B512 -6% after the direct-encode change;
  direct encoding itself measured B32 -15%, B256 -6%, B512 -7%.

## 2.1.0 - 2026-11-29

- feat(v2): add `generate_many_encoded` and `generate_many_strings`, plus the
  Node `generateV2Many` and `generateV2ManyEncoded` APIs. OS-only batches use
  scoped parallel segments; TPM batches stay serialized. Timestamps are sampled
  once per group, within one tick at the supported per-ID costs. Presets use the
  const-sized generator and encoder directly.
- perf(v2): preset batches skip `Id`/`EncodedId`. 1M OS-only IDs on Windows x64:
  B32 3.85 ns/ID, B192 13.29 ns/ID, B256 14.82 ns/ID, B512 36.28 ns/ID.
- perf(v2): build batch string arrays directly as Latin-1 N-API strings. B192
  at 200k IDs improved from about 306 to 104 ns/ID.
- perf(batch): encoded batches use `Buffer.allocUnsafe` plus native
  `*_encoded_into` functions, so the output is filled without a zero pass.
  v1 1M IDs: 8.47 -> 7.58 ns/ID; v2 B512: 36.28 -> 25.91 ns/ID.
- perf(bulk): encode OS-only and TPM batches directly into the destination
  buffer, removing a 32-byte copy per ID. A 1M-ID OS-only batch measured
  11.63 -> 10.44 ns/ID on Windows x64 (~1.13x).
- release: 2.1.0 for `railid`, `railid-tpm`, and the npm package.

## 2.0.2 - 2026-11-29

- perf(v2): encode byte-aligned formats in 3-byte groups. Native A/B on
  Windows x64: B192 -5.4%, B256 -9.6%, B512 -12.0%, force B1024 -20.2%.
  On Raspberry Pi 4: B192 1.28 -> 1.05 us, B512 2.06 -> 1.64 us, force B1024
  4.16 -> 3.37 us. B32/B64 keep the accumulator path.
- release: 2.0.2 for `railid`, `railid-tpm`, and the npm package.

## 2.0.1 - 2026-11-29

- build(node): strip release addon symbols. Linux binaries shrink by 17-25%
  (the TPM addon by 12%); a local repack drops the npm tarball from 4.40 MB to
  4.02 MB. Windows is unchanged, and macOS is verified by CI.
- release: 2.0.1 for `railid`, `railid-tpm`, and the npm package.

## 2.0.0 - 2026-11-28

- feat(v2): add the variable-length RailID v2 format under `railid::v2`.
  Presets are 32, 64, 126, 192 (default), 256, and 512 bits with optional
  timestamps; custom lengths 16 E024 are available through an explicit force
  path. v2 uses the 2020-01-01 epoch and seven fixed tick profiles.
- feat(v2): every custom format returns non-fatal, reason-carrying warnings
  (`CUSTOM_LENGTH`, `TIME_WITHOUT_DEFAULT`, `NO_TIME_ON_LONG`,
  `NON_DEFAULT_TIME`, `DECOUPLED_TIME`, `SHORT_RANDOM_FIELD`, `SHORT_RANGE`,
  `UNNECESSARY_FORCE`).
- feat(v2): 128-bit timestamp arithmetic and exact microsecond decoding.
- feat(node): `generateV2`, `generateV2Buffer`, `decodeV2`, and `formatV2` on
  both the default and `no-tpm` entry points.
- perf(v2): OS-only presets use zero-argument N-API entry points, the random
  field is filled directly into the value buffer, presets encode through a
  const-sized path without constructing `Id`/`EncodedId`, and the Node addon is
  built with full LTO. B32 single-ID throughput is now about 1.4x v1 on the
  Windows reference host.
- perf(v2): custom/forced formats pack the whole descriptor into one N-API
  argument and use a numeric cache key instead of a joined string. The force
  path is about 2.2x faster on Windows x64 and Raspberry Pi 4.
- feat(cli): `--bits`, `--time`, `--time-bits`, `--no-time`, and `--force` for
  `generate` and `decode`.
- security: a `pthread_atfork` child handler invalidates the buffered OS
  randomness and tick caches after `fork`, preventing duplicate IDs in forked
  processes. Add `railid::reset_after_fork()` for explicit resets. The Linux TPM
  context reopens after a fork.
- security: repository and prebuilt Linux builds use getrandom's raw
  `getrandom(2)` syscall backend
  (`--cfg getrandom_backend="linux_raw"`) so libc symbol interposition such as
  `LD_PRELOAD` cannot replace the OS CSPRNG.
- security: `TPM2TOOLS_TCTI` / `TCTI` / `TEST_TCTI` are ignored unless
  `RAILID_TPM_ALLOW_TCTI=1` is set.
- security: CI runs `cargo audit` over every lockfile, GitHub Actions are
  pinned by commit SHA, and tags publish the npm tarball with provenance when
  Trusted Publishing is configured.
- docs: add `docs/SPEC-v2.md` and ADR-012. v1/v2 wire compatibility is
  explicitly not provided; v1 remains unchanged.
- release: unified 2.0.0 for `railid`, `railid-tpm`, and the npm package.
  `railid-tpm` gains the TCTI opt-in and fork-safe context handling.

## 1.2.0 - 2026-11-27

- feat(node): add the `@neko-makura/railid/no-tpm` entry point for hosts without
  a TPM 2.0 device. It maps `generate()`, `generateBuffer()` and the batch APIs
  to the explicit OS-only profile and reports `backend() === "os-only"`. The
  default entry point stays fail-closed; there is no implicit fallback.
- release: unified 1.2.0 for `railid`, `railid-tpm` and the npm package.
  `railid-tpm` has no functional change.
- bench: added Raspberry Pi 4 (Cortex-A72, Node 22) results and fixed a
  worker-thread measurement artifact that cost about 500 ns per native call on
  arm64.

## 1.1.1 - 2026-11-27

- Unified release: `railid` 1.1.1, `railid-tpm` 1.1.1, and npm
  `@neko-makura/railid` 1.1.1. `railid-tpm` has no functional change; its
  version now follows the project release, and `railid` requires `railid-tpm`
  `1.1`.
- feat(node): prebuilt addons for Linux arm64 (glibc and musl), Linux armv7,
  Linux riscv64, and Windows arm64, alongside Linux x64 (glibc TPM + OS-only,
  musl OS-only), Windows x64, and macOS x64/arm64. The npm tarball now ships 11
  binaries in one package.
- feat(node): `scripts/build.js` accepts `--target <platform-arch>[-<libc>]`
  and `--list`; `scripts/verify.js` checks each binary's container format,
  architecture and N-API symbol; `scripts/build-in-docker.sh` builds musl and
  cross targets in a container.
- ci: added native arm64 runners for Linux, Windows and macOS, plus QEMU
  runtime tests for armv7 and riscv64. The addon is tested on Node 18, 20, 22
  and 24 for both glibc and musl.
- docs: aligned all crate and package versions, documented the platform matrix
  and the single-tarball decision (ADR-010), and fixed the install examples to
  `railid = "1.1"`.

## 1.1.0 - 2026-11-27

- Release `railid` 1.1.0. `railid-tpm` is unchanged and remains 1.0.0.
- Node package is scoped as `@neko-makura/railid`; npm rejected the unscoped
  `railid` name as too similar to the existing `rail-id` package. Version 1.1.0
  is the first npm release.
- perf(core): added a thread-local 8 KiB OS byte pool for single-ID
  `generate_os_only` / hybrid OS half. `generate_os_only` dropped from about
  201 ns to 154 ns per ID in the Node benchmark.
- perf(core): added a thread-local 100 ms `TickClock`; single-ID and bulk-worker
  timestamps refresh at most once per tick and never move backwards. Bulk OS-only
  loops refresh the clock every 4,096 IDs; explicit time APIs bypass the cache.
- perf(core): retuned bulk worker measurement. On the 6-core/12-thread reference
  host, 12 workers remained fastest for 1M encoded IDs (93.3 Mops/s tuned run),
  so `available_parallelism()` keeps the default.
- feat(node): added `generateBuffer()` and `generateOsOnlyBuffer()` returning
  32 ASCII bytes without a JS string. A per-call Buffer allocation is slower
  than the string path; batch APIs remain the throughput path.
- perf(node): `generate`, `generateOsOnly`, `generateMany`, and async string
  batches now build JS strings directly with `napi_create_string_latin1` from
  the stack, avoiding a Rust `String` allocation and UTF-8 conversion.
- bench(node): final results: RailID OS-only 9.34 Mops/s single, 37.34 Mops/s at
  12 workers; string array 129.22 ns/ID; encoded batch 93.58 Mops/s; NanoID
  12.43 single / 56.39 at 12 workers; UUIDv4 3.40 / 13.22. See the `*-final.md`
  result files.

## 1.0.0 - 2026-11-25

- Initial public release of `railid` and `railid-tpm` on crates.io.
- 192-bit timestamp-first RailID v1 format with unpadded Base64URL encoding.
- TPM 2.0 + OS CSPRNG hybrid profile, fail-closed; explicit OS-only degraded
  profile.
- Bulk generation, streaming string APIs, and contiguous encoded batches.
- `railid` core has one direct dependency (`getrandom`); the optional
  `railid-tpm` backend contains the Linux TSS and Windows TBS transports.
- MIT license for the `railid` and `railid-tpm` crates.

## 2026-11-26

- Moved the public source to the standalone `rail-id` repository.
- Made the documentation self-contained: benchmark harness and Node.js addon
  are no longer referenced as part of this repository.
- feat(node): added native N-API bindings as npm package `@neko-makura/railid`.
  Sync APIs (`generate`, `generateOsOnly`, `generateMany`,
  `generateManyEncoded`, `decode`, `version`) and async bulk APIs
  (`generateManyAsync`, `generateManyEncodedAsync`) are included.
- Linux ships both a TPM binary (requires `libtss2`) and an OS-only binary;
  `index.js` falls back to OS-only when the TPM binary cannot be loaded.
  Windows ships TPM, macOS ships OS-only.
- Added a GitHub Actions matrix for Linux x64, Windows x64, macOS x64/arm64,
  and npm tarball assembly. **npm publication is intentionally left for the
  final review step.**
- bench(node): added `node/bench/` comparing native RailID with `uuid` 14.0.3
  and `nanoid` 6.0.2 under forced string materialization. Local Windows result:
  UUIDv4 1.52 Mops/s, NanoID 6.31 Mops/s, RailID OS-only 2.90 Mops/s, RailID
  TPM 213 ops/s, encoded batch 29.6-36.4 Mops/s. See
  `node/bench/results/20261127-windows-amd64-native-vs-uuid-nanoid.md`.
- bench(node): added `worker_threads` scaling (1/2/4/6/8/12 workers). On the
  6-core/12-thread reference host: NanoID 6.10 -> 36.11 Mops/s (5.91x), UUIDv4
  1.39 -> 8.75 Mops/s (6.29x), RailID OS-only 2.68 -> 18.32 Mops/s (6.85x).
  See `node/bench/results/20261127-windows-amd64-multithread-scaling.md`.
- bench(node): clean rerun after stopping background load. Single ID: UUIDv4
  3.23 Mops/s, NanoID 12.42 Mops/s, RailID OS-only 4.97 Mops/s, TPM 219 ops/s,
  encoded batch 68.5-73.9 Mops/s. 12-worker scaling: NanoID 54.69 Mops/s
  (4.57x), UUIDv4 13.31 Mops/s (4.04x), RailID OS-only 26.42 Mops/s (5.20x).
  See the `*-clean.md` result files.
- bench(node): added NanoID component analysis. `getRandomValues(21)` costs
  ~1.13 us/call; a 32 KiB pool refill costs ~39.5 us and covers ~1,560 IDs
  (~25 ns/ID). Forced-copy cost: NanoID 93 ns, UUIDv4 303 ns, RailID OS-only
  213 ns. See `node/bench/results/20261127-windows-amd64-nanoid-analysis.md`.
- bench(node): added batch comparison. NanoID/UUIDv4 have no bulk API, so their
  rows are JS loops. JS string arrays: NanoID 7.06 Mops/s, RailID 6.22 Mops/s,
  UUIDv4 1.93 Mops/s. Flat 1M buffers: RailID encoded batch 49.98 Mops/s,
  NanoID 21 packed 11.44 Mops/s, UUIDv4 36 packed 3.34 Mops/s. See
  `node/bench/results/20261127-windows-amd64-batch-comparison.md`.

