# Inline propagation and batch encode-direct (2026-12-15)

> **Status (2026-12-15):** the implementation changes measured here were first reverted at maintainer decision (tree rolled back, this file kept as the benchmark record), then re-applied later the same day on top of the v2 `Format::force` speedup (`20261215-v2-force.md`). The re-application measurements are in the addendum at the end; the body below is the original experiment record.


## Background

The crate's own benchmarks build with fat LTO and one codegen unit, which
inlines every hot wrapper and constant-propagates the fixed format widths.
Downstream crates that depend on `railid` without LTO see none of that: the
public encode/decode wrappers, `base64url::encode_into`/`decode_into` and the
fixed-size helpers were not marked `#[inline]`, so MIR was not exported
across the crate boundary. Disassembly of the plain release build confirmed
the cost: `encode_into` stayed a runtime loop with a bounds check before
every character store, and each public wrapper was an opaque call.

## Changes measured here

1. `#[inline]` on `base64url::{encode_into, decode_into, encode_fixed,
   decode_fixed}`, on the v1/v4/v5 encode/decode/accessor wrappers, on v2
   `Id::{from_parts, encode, decode}` (not `encode_array`, see below), on
   `generate_os_only`/`generate_with_profile`/`generate_with_source`, and on
   `SystemRandomSource::{fill_os, fill_tpm}`.
2. The 126-bit five-group store writes its 16-byte vector directly to the
   caller's buffer instead of round-tripping through a stack array
   (the 16th byte is zero and the scalar tail overwrites it).
3. v4/v5 batch fills encode straight into the output segment with
   `encode_into` instead of building an `encode_array()` temporary and
   copying it over. v4 gains a crate-private `Id126::encode_into` that its
   `encode_array` now also uses.

## Method

A temporary probe example (removed before committing) exercised the public
API from a separate crate linked against a plain `--release` build (no LTO),
mirroring a typical downstream consumer. Old and new binaries were run in
interleaved same-session pairs (5 pairs); single-ID rows were pinned to one
logical CPU at high priority. Times are medians across the pairs;
speedup （高速化率） = old ÷ new.

## Results (downstream-like build, ns/ID)

| Workload | New time | Old time | Speedup |
|---|---:|---:|---:|
| `v1 encode_into` | 10.26 | 20.23 | 1.97x |
| `v5-192 encode_into` | 9.97 | 20.23 | 2.03x |
| `v5-126 encode_into` | 6.39 | 18.68 | 2.92x |
| `v4 encode_array` | 10.43 | 40.01 | 3.84x |
| `v5-192 decode` | 4.49 | 12.48 | 2.78x |
| `v5-126 decode` | 5.52 | 13.21 | 2.39x |
| `v1 decode` | 4.53 | 23.84 | 5.26x |
| `v4 decode` | 5.98 | 23.62 | 3.95x |
| `v2 B126 decode` | 11.59 | 23.91 | 2.06x |
| `v2 192 decode` | 11.90 | 23.05 | 1.94x |
| `v1 generate_os_only` | 19.78 | 29.91 | 1.51x |
| `v5-192 generate_os_only` + encode | 22.05 | 36.73 | 1.67x |
| `v2 B126 encode_array` | 21.90 | 22.10 | 1.01x |
| `v2 192 encode_array` | 23.14 | 23.98 | 1.04x |
| `fill_os` 24 bytes | 11.51 | 11.64 | 1.01x |
| `v5-192 generate_os_only` | 12.00 | 11.60 | 0.97x |
| `v5-126 generate_os_only` | 9.98 | 9.94 | 1.00x |

Batch rows (16,384 IDs per call, median of 30 samples, ns/ID):

| Workload | New time | Old time | Speedup |
|---|---:|---:|---:|
| `v5-192 generate_many_encoded_into` | 26.86 | 30.86 | 1.15x |
| `v5-126 generate_many_encoded_into` | 17.73 | 21.83 | 1.23x |
| `v4 generate_many_encoded_into` | 19.39 | 28.01 | 1.44x |
| `v1 generate_many_encoded_into` | 23.05 | 27.15 | 1.18x |

Batch medians are noisy; every batch pair landed faster for v4/v5.

## Fat-LTO bench comparison

The same comparison was run with the project's own fat-LTO harness
(`cargo bench --bench native -- --single`, old binary built from the
pre-change tree, 7 interleaved pairs pinned to one logical CPU at high
priority; a reversed-order rerun confirmed the same pattern). Results are
mixed under LTO, unlike the downstream-like build above:

| Workload | New time | Old time | Speedup |
|---|---:|---:|---:|
| `v5-192 decode` | 3.56 | 7.10 | 1.99x |
| `v5-126 decode` | 3.56 | 7.23 | 2.03x |
| `decode` (v1) | 4.17 | 6.47 | 1.55x |
| `v4 decode` | 4.43 | 9.46 | 2.14x |
| `v4 encode_into` | 6.77 | 14.88 | 2.20x |
| `v4 generate_os_only` + encode | 16.15 | 20.57 | 1.27x |
| `generate_os_only` + `encode_into` (v1) | 14.11 | 15.74 | 1.12x |
| `v5-192 generate_os_only` + encode | 12.14 | 8.53 | 0.70x |
| `v5-126 generate_os_only` + encode | 7.71 | 6.64 | 0.86x |
| `v2 B126 decode` | 12.48 | 8.54 | 0.68x |
| `v2 192 decode` | 14.82 | 8.46 | 0.57x |
| `encode_into` (v1) | 5.88 | 5.55 | 0.94x |
| `v5-192 encode_into` | 5.76 | 5.33 | 0.93x |
| `v5-126 encode_into` | 4.46 | 3.84 | 0.86x |
| fill/generate-only, v2 encode rows | — | — | ~1.00x |

Three follow-up variants were measured against the old binary to check
whether the regressed rows were structural (speedups below):

- Removing the v2 `decode` inline hint: v2 decode speedup 0.77x/0.52x (no fix).
- Removing the `decode_into` inline hint: the v5/v1 decode gains vanish
  (speedup 0.95x/1.12x) and v2 decode gets worse (0.50x/0.46x).
- Removing the v5 `encode_array` inline hints: v5 generate+encode worsens
  to speedup 0.37x/0.29x, so the hint helps there too.

Every removal variant made its target rows worse or unchanged, which
points to code-layout sensitivity of the single fat-LTO bench binary
rather than a structural codegen regression: the identical code is faster
on every row in the downstream-like build. The fully-inlined tree was the best measured variant overall at the time;
it was nevertheless reverted by maintainer decision and later re-applied (see status note and addendum).

## Rejected variants

- **Chunk-zip encode loop with one `u32` store per group** (replacing the
  indexed loop): speedup only 0.67-0.77x on every fixed encode row in
  interleaved pairs. The iterator form blocks the unrolling the
  constant-propagated indexed loop gets. Reverted.
- **`#[inline]` on v2 `encode_array`**: neutral for B126 but speedup 0.90x
  (6 of 7 pairs slower) for custom-192 in the probe loop, presumably from
  code bloat at several call sites. `encode` keeps its inline hint and
  calls the out-of-line `encode_array`; v2 decode keeps its inline hint
  (speedup 1.45-1.75x in the same probe).
- **`#[inline]` on the v2 `Format` field getters**: no measurable benefit,
  slight negative drift across rows. Reverted.

## Commonization (no separate perf claim)

The v4 and v5 parallel batch fills duplicated the scoped-worker
supervision block (spawn per chunk, join all, first error wins, panic
contained as `WorkerFailure`). That logic now lives once in
`workers::fill_segments`; each module keeps its own worker-count policy,
chunk sizing, and serial fallback. The v4 test-only panic-injection hook
still works through the segment index parameter, and the existing
panic-containment tests pass unchanged.

## Verification

- `cargo test` (debug), `--features serde`, `--no-default-features
  --features serde`, `--features asm`, and the all-SIMD feature set: pass.
- `cargo clippy --all-targets` with `-D warnings` for the asm, all-SIMD and
  TPM feature sets, `cargo doc` with warnings denied, and `cargo fmt
  --check`: clean.
- Cross-checks: `aarch64-unknown-linux-gnu` and `aarch64-apple-darwin` and
  `x86_64-apple-darwin` with `--features asm`, plus `i686` and `armv7`
  checks: clean. NEON runtime behaviour is unchanged (no aarch64 hardware
  available in this session; the differential tests cover it where run).

## Addendum: re-application on top of the v2 force speedup (2026-12-15)

The two implementation commits were cherry-picked unchanged onto the
v2-force tree (`perf(api)` inline propagation, then `perf(batch)` direct
batch encoding + `workers::fill_segments`). Both harnesses were re-run
interleaved against binaries built from the pre-change tree at the same
base commit, pinned to one logical CPU at high priority.

Downstream-like probe (5 pairs) reproduced the original gains almost
exactly (ns/ID):

| Workload | New time | Old time | Speedup |
|---|---:|---:|---:|
| `v1 encode_into` | 9.54 | 19.95 | 2.09x |
| `v5-192 encode_into` | 10.08 | 19.39 | 1.92x |
| `v5-126 encode_into` | 6.22 | 18.48 | 2.97x |
| `v4 encode_array` | 10.10 | 38.93 | 3.85x |
| `v5-192 decode` | 4.66 | 12.29 | 2.64x |
| `v5-126 decode` | 5.61 | 13.29 | 2.37x |
| `v1 decode` | 4.66 | 24.29 | 5.21x |
| `v4 decode` | 6.12 | 23.46 | 3.83x |
| `v2 B126 decode` | 11.82 | 23.13 | 1.96x |
| `v2 192 decode` | 11.60 | 22.87 | 1.97x |
| `v1 generate_os_only` | 17.41 | 29.17 | 1.68x |
| `v5-192 generate_os_only` + encode | 23.19 | 37.34 | 1.61x |
| `v5-192 generate_many_encoded_into` | 20.04 | 22.72 | 1.13x |
| `v5-126 generate_many_encoded_into` | 15.07 | 17.78 | 1.18x |
| `v4 generate_many_encoded_into` | 15.50 | 24.19 | 1.56x |
| `v1 generate_many_encoded_into` | 18.23 | 21.50 | 1.18x |

`fill_os`, generate-only and v2 encode rows stayed at speedup 0.98-1.14x.

Fat-LTO bench (7 pairs) showed the same split as before (ns/ID, selected
rows; everything else 0.93-1.04x):

| Workload | New time | Old time | Speedup |
|---|---:|---:|---:|
| `v5-192 decode` | 4.26 | 8.90 | 2.09x |
| `v5-126 decode` | 3.69 | 8.30 | 2.25x |
| `decode` (v1) | 4.14 | 7.49 | 1.81x |
| `v4 decode` | 5.28 | 10.79 | 2.04x |
| `v4 encode_into` | 6.66 | 14.20 | 2.13x |
| `v4 generate_os_only` + encode | 15.72 | 25.17 | 1.60x |
| `generate_os_only` + `encode_into` (v1) | 16.16 | 16.55 | 1.02x |
| `v5-192 generate_os_only` + encode | 13.26 | 9.42 | 0.71x |
| `v5-126 generate_os_only` + encode | 7.92 | 6.66 | 0.84x |
| `v2 B126 decode` | 12.88 | 9.66 | 0.75x |
| `v2 192 decode` | 18.19 | 7.88 | 0.43x |
| `v2 B126 encode` | 15.57 | 13.43 | 0.86x |
| `v5-192 encode_into` | 6.26 | 5.58 | 0.89x |
| `v2 force` (192-bit default) | 0.78 | 0.62 | 0.79x |
| `v2 force_quiet` (200-bit default) | 0.79 | 0.61 | 0.77x |
| `v2 force` + first `warnings()` | 296.59 | 281.42 | 0.95x |

The `v2 force` rows moved by +0.17 ns — sub-nanosecond layout noise,
directionally consistent with the other regressed rows in this binary.
The v2 force speedup itself is unaffected (orthogonal code; see
`20261215-v2-force.md`).

Verification on the re-applied tree: `cargo test` (debug), `--features
asm`, clippy with `-D warnings`, `cargo fmt --check`, and the
`aarch64-unknown-linux-gnu --features asm` check all pass.

### Cause investigation for the two regressed LTO rows (2026-12-15)

Follow-up per-hint variants were built and measured against the same old
binary (7 pinned pairs each; speedup = old ÷ new, medians):

| Variant | `v2 192 decode` | `v2 B126 decode` | `v5-192 gen+encode` |
|---|---:|---:|---:|
| As re-applied | 0.43x | 0.75x | 0.71x |
| Remove `fill_os`/`fill_tpm` hints | 0.55x | 0.69x | 0.69x |
| `v2::Id::decode` = `#[inline(never)]` | 0.53x | 0.69x | — |
| `decode_into` = `#[inline(never)]` | 0.48x | 0.48x | — |
| Remove v1 `encode_array` hint (unrelated) | 0.52x | 0.68x | 0.75x |
| Move bench fn definition (bench-only) | 0.52x | 0.69x | 0.74x |
| `encode_into` = `#[inline(never)]` | — | — | 0.38x |
| SIMD kernels = `#[inline(never)]` | 0.48x | 0.74x | — |

No variant fixes either row; several make them worse (and removing
`decode_into` inlining also deletes the v1/v5 decode gains: speedup
0.85-0.89x). The identical source is *faster* on both rows in the
downstream-like build (speedup 1.97x and 1.61x), and unrelated layout
perturbations move the regressed rows by ±15% without flipping them.
Conclusion: the regression is specific to this one fat-LTO bench
binary's code placement (instruction-fetch/alignment of those loops),
not to the generated code for the library functions themselves. It is
not expected to reproduce deterministically in other LTO binaries,
whose layouts differ per application.
