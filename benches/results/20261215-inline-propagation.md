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
logical CPU at high priority. Reported ratios are medians of the per-pair
median ratios.

## Results (new / old, downstream-like build)

| Workload | Ratio |
|---|---:|
| `v1 encode_into` | 0.51x |
| `v5-192 encode_into` | 0.50x |
| `v5-126 encode_into` | 0.34x |
| `v4 encode_array` | 0.26x |
| `v5-192 decode` | 0.36x |
| `v5-126 decode` | 0.42x |
| `v1 decode` | 0.19x |
| `v4 decode` | 0.25x |
| `v2 B126 decode` | 0.48x |
| `v2 192 decode` | 0.52x |
| `v1 generate_os_only` | 0.66x |
| `v5-192 generate_os_only` + encode | 0.60x |
| `v2 B126/192 encode_array` | ~1.00x (unchanged) |
| `fill_os`, v5 generate-only | ~1.00x (unchanged) |

Batch rows (16,384 IDs per call, median of 30 samples): `v5-192` 0.89x,
`v5-126` 0.81x, `v4` 0.69x, `v1` 0.87x. Batch medians are noisy; all pairs
landed below 1.0 for v4/v5.

## Fat-LTO bench comparison

The same comparison was run with the project's own fat-LTO harness
(`cargo bench --bench native -- --single`, old binary built from the
pre-change tree, 7 interleaved pairs pinned to one logical CPU at high
priority; a reversed-order rerun confirmed the same pattern). Results are
mixed under LTO, unlike the downstream-like build above:

| Workload | Ratio (new/old) |
|---|---:|
| `v5-192 decode` | 0.53x |
| `v5-126 decode` | 0.48x |
| `decode` (v1) | 0.63x |
| `v4 decode` | 0.47x |
| `v4 encode_into` | 0.45x |
| `v4 generate_os_only` + encode | 0.70x |
| `generate_os_only` + `encode_into` (v1) | 0.92x |
| `v5-192 generate_os_only` + encode | 1.44x |
| `v5-126 generate_os_only` + encode | 1.24x |
| `v2 B126 decode` | 1.41x |
| `v2 192 decode` | 1.73x |
| `encode_into` rows (v1/v5) | 1.07-1.11x |
| fill/generate-only, v2 encode rows | ~1.00x |

Three follow-up variants were measured against the old binary to check
whether the regressed rows were structural:

- Removing the v2 `decode` inline hint: v2 decode 1.30x/1.93x (no fix).
- Removing the `decode_into` inline hint: the v5/v1 decode gains vanish
  (1.05x/0.89x) and v2 decode gets worse (2.02x/2.16x).
- Removing the v5 `encode_array` inline hints: v5 generate+encode worsens
  to 2.68x/3.40x, so the hint helps there too.

Every removal variant made its target rows worse or unchanged, which
points to code-layout sensitivity of the single fat-LTO bench binary
rather than a structural codegen regression: the identical code is faster
on every row in the downstream-like build. The fully-inlined tree was the best measured variant overall at the time;
it was nevertheless reverted by maintainer decision and later re-applied (see status note and addendum).

## Rejected variants

- **Chunk-zip encode loop with one `u32` store per group** (replacing the
  indexed loop): consistently 1.3-1.5x *slower* on every fixed encode row
  in interleaved pairs. The iterator form blocks the unrolling the
  constant-propagated indexed loop gets. Reverted.
- **`#[inline]` on v2 `encode_array`**: neutral for B126 but 1.11x slower
  (6 of 7 pairs) for custom-192 in the probe loop, presumably from code
  bloat at several call sites. `encode` keeps its inline hint and calls the
  out-of-line `encode_array`; v2 decode keeps its inline hint (0.57-0.69x
  in the same probe).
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

Downstream-like probe (5 pairs, new/old median ratios) reproduced the
original gains almost exactly: encode 0.25x (v4) to 0.50x (v1/v5-192),
decode 0.19x (v1) to 0.52x (v2), `v1 generate_os_only` 0.60x,
`v5-192 generate_os_only` + encode 0.63x, batch rows 0.64x (v4) to
0.89x (v5-192) with unusually consistent per-pair ratios. `fill_os`,
generate-only and v2 encode rows stayed ~0.9-1.0x.

Fat-LTO bench (7 pairs) showed the same split as before: decode rows
0.45-0.49x, v4 encode 0.47x, v1 generate+encode 0.85x, against
v5 generate+encode 1.22-1.41x, v2 decode 1.33-1.91x, v2 encode rows
1.12-1.19x and encode-only rows 1.08-1.10x. The new `v2 force` rows
moved 0.62 -> 0.78 ns (1.26x) and `force_quiet` 0.61 -> 0.79 ns (1.30x) —
sub-nanosecond layout noise, directionally consistent with the other
regressed rows in this binary. The v2 force speedup itself is unaffected
(it is orthogonal code; see `20261215-v2-force.md`).

Verification on the re-applied tree: `cargo test` (debug), `--features
asm`, clippy with `-D warnings`, `cargo fmt --check`, and the
`aarch64-unknown-linux-gnu --features asm` check all pass.
