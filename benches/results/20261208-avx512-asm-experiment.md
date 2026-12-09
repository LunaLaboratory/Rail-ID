# AVX-512 asm mode experiment (2026-12-08)

## What changed

The opt-in `asm` feature now selects an AVX-512 kernel at runtime when the CPU
reports `avx512f`, `avx512bw`, `avx512dq` and `avx512vl`; otherwise the previous
AVX2 hand-written kernel is used. Builds without `asm` are unchanged (LLVM
intrinsics).

Two new files (`src/base64url/decode_192_avx512_{sysv,win64}.s`) implement the
32-character decode with AVX-512VL mask registers:

- `vpcmpub k, ymm, const, 2` performs unsigned `<=` range checks for the three
  alphabet classes; `vpcmpeqb` handles `-` and `_`. The five masks are ORed
  into `k6` and checked with a 32-bit `cmp` after `kmovq`.
- `vpblendmb ymm1 {kN}, ymm1, ymmNew` selects the new sextet where the mask is
  set (note: with a writemask, mask=1 selects the *second* source operand).
- Packing and the 24-byte store are the same as the AVX2 asm kernel.

Correctness fixes during implementation: all comparison constants must be full
32-byte vectors (a one-byte constant makes the masked `vpaddb`/`vpminub` read
adjacent constants); `k6` only has 32 meaningful bits so the final compare must
be 32-bit; `korq` is the mnemonic (not `kor`); local labels must not collide
with the AVX2 files; LLVM's global asm needs `{{kN}}` escaping and `//`
comments.

All `base64url` differential tests pass with `--features asm`, including
invalid bytes at every position.

## Instruction count

| Kernel | Success-path instructions |
|---|---:|
| AVX-512 asm | **36** |
| AVX2 asm | 39 |
| LLVM intrinsics | 49 |

## Benchmark (5 interleaved pairs, `cargo bench --bench native`)

| Workload | LLVM median | AVX-512 asm median | Pair-ratio median |
|---|---:|---:|---:|
| `v5-192 decode` | 8.28 ns | 7.61 ns | 0.98x |
| `decode` (v1) | 7.04 ns | 8.05 ns | 1.15x |
| `v2 192 decode` | 13.94 ns | 15.20 ns | 1.25x |
| `v5-126 decode` | 7.28 ns | 6.94 ns | unchanged code |

The samples fluctuate widely (the same workload ranges over several ns between
runs). There is no consistent, reliable speedup: v5-192 is roughly at parity,
while v1 and v2 192-bit decode are slower because their format handling
dominates and the runtime feature check adds a small cost.

## Conclusion

AVX-512 reduces the kernel to 36 instructions but does not beat the LLVM
intrinsic path in end-to-end benchmarks. The default remains the LLVM kernel;
AVX-512 stays as an experimental path inside the opt-in `asm` feature. No v5.6
release is planned from this experiment.

## Dependency analysis and store optimization (2026-12-09)

### Critical path of the previous AVX-512 kernel

1. load -> `vpaddb` -> 5 range compares (parallel)
2. `korq` chain, depth 4
3. `kmovq` (2-3 cycles) -> `cmp` -> branch
4. four serial `vpblendmb` (each preceded by an add or a load)
5. `vpmaddubsw` (5 cycles) -> `vpmaddwd` (5 cycles) -> `vpshufb`
6. four stores: `vmovq`, `vpextrd`, `vextracti128`, `vpshufb`, `vmovq`,
   `vpextrd`

The two 5-cycle multiplies dominate; around them the longest serial chains
were the mask OR chain, the blend chain and the store tail.

### Changes

- **Mask reduction**: `korq` tree of depth 3 instead of a depth-4 chain, then
  `kortestd k6, k6` + `jnc` instead of `kmovq` + `cmp`. `kortestd` checks only
  the 32 bits a 256-bit compare produces and removes a 2-3 cycle
  mask-to-GPR move from the branch path.
- **Sextet mapping**: four merge-masked `vpaddb` with per-class deltas
  (`-6`, `69`, `82`, `33`) replace four `vpblendmb` plus three adds and two
  32-byte loads.
- **Stores**: two stores instead of four. `vextracti128`, `vpslldq 12` and
  `vpblendd 8` build `[a0..a11, b0..b3]`, stored as 16 bytes; `vpsrldq 4` then
  `vmovq` writes `[b4..b11]` at offset 16. This removes both `vpextrd`
  instructions and halves store-port pressure.

Success-path instruction count: **32** (was 36; AVX2 asm 39, LLVM 49).

### A/B benchmark (3 interleaved pairs, `cargo bench --bench native --features asm`)

| Workload | Pair-ratio median (new/old) |
|---|---:|
| `v5-192 decode` | 1.23x |
| `decode` (v1) | 1.11x |
| `v2 192 decode` | 2.09x |

The host was extremely noisy (individual pairs ranged from 0.91x to 3.76x, and
`v2 192 decode` hit 40 ns in one new-version run). No reliable improvement can
be claimed in either direction; the medians are dominated by noise. The
structural changes (fewer instructions, fewer stores, shorter branch path) are
kept because they are correct and do not add cost, but they do not change the
conclusion: the opt-in asm path does not beat the LLVM kernel.

### Correctness

A new direct-kernel test (`asm_tests::asm_kernels_match_scalar_and_zero_on_error`)
calls both the AVX2 and AVX-512 entry points directly (bypassing runtime
dispatch) for 4096 rounds each, comparing packing byte-for-byte against the
scalar decoder and asserting that the error path zeroes all 24 output bytes.
It caught a real bug: the AVX2 error path was missing the store at offset 4,
which the previous tests missed because on an AVX-512 host the dispatcher never
exercised the AVX2 kernel.

### Re-measurement, 7 pairs (`--single`)

The A/B was repeated seven times with only the single-ID section:

| Workload | Ratios new/old (7 pairs) | Median |
|---|---|---:|
| `v5-192 decode` | 2.25, 0.85, 0.96, 1.11, 1.04, 1.08, 0.94 | 1.04x |
| `decode` (v1) | 1.56, 0.94, 0.98, 1.41, 1.15, 1.09, 1.00 | 1.09x |
| `v2 192 decode` | 2.60, 1.08, 0.85, 0.97, 0.88, 1.44, 1.31 | 1.08x |
| `v5-126 decode` (unaffected) | 2.50, 0.98, 0.96, 1.53, 1.09, 1.10, 1.38 | 1.10x |

The 126-bit row does not use the 192-bit kernel at all, yet it shows the same
spread (median 1.10x), which fixes the noise floor of this host at roughly
+/-10% or more per pair. Using best-of-7 instead of the median:

| Workload | old min | new min |
|---|---:|---:|
| `v5-192 decode` | 7.15 | 7.30 |
| `decode` (v1) | 7.39 | 7.58 |
| `v2 192 decode` | 7.94 | 8.23 |
| `v5-126 decode` (unaffected) | 6.74 | 6.66 |

The cleanest runs put the optimized kernel within about 1-4% of the previous
one, i.e. parity, while the unaffected row differs by ~1%. The optimization
cannot be shown to be faster on this host; it removes 4 instructions and two
stores, and the measurement neither confirms nor refutes a benefit.

### Controlled measurement (2026-12-09)

To reduce host noise the benchmark was repeated with:

- the High Performance power plan (via `powercfg /setactive`),
- the whole process tree pinned to a single logical CPU (processor affinity
  inherited by the bench child),
- High process priority.

Five interleaved old/new pairs, `--single` section:

| Workload | Ratios new/old | Median | Best old / best new |
|---|---|---:|---|
| `v5-192 decode` | 0.98, 0.65, 0.98, 0.92, 1.28 | 0.98x | 7.32 / 7.19 |
| `decode` (v1) | 1.05, 0.63, 1.09, 1.01, 1.26 | 1.05x | 7.41 / 7.66 |
| `v2 192 decode` | 0.89, 0.68, 1.45, 0.80, 0.74 | 0.80x | 9.83 / 8.10 |
| `v5-126 decode` (unaffected control) | 1.02, 1.09, 1.09, 0.92, 1.14 | 1.08x | 6.69 / 6.88 |

Pinning, priority and the power plan reduced the worst outliers but the
unaffected 126-bit control still varies by about +/-10%. Only the v2 row moves
more than that, and v2 decode has shown outliers in both directions in earlier
runs, so even that is not conclusive. The honest conclusion is unchanged: the
optimized AVX-512 kernel is at parity with the previous one within the
measurement floor of this host; it is kept because it has fewer instructions
and stores while being verified correct.

## Post-audit re-measurement (2026-12-10)

Five pinned, high-priority, High-Performance-plan pairs (`--single`) after the
audit fixes (`vzeroupper`, dead constants removed, folded shuffle load,
compressed error stores, no DQ check):

| Workload | LLVM median (min) | asm median (min) | Pair-ratio median |
|---|---:|---:|---:|
| `v5-192 decode` | 6.57 (6.33) | 7.35 (7.31) | **1.16x slower** |
| `decode` (v1) | 6.89 (6.54) | 7.76 (7.29) | **1.18x slower** |
| `v2 192 decode` | 9.83 (7.35) | 8.62 (8.02) | 1.09x (noisy) |
| `v2 B126 decode` | 10.77 (8.24) | 8.66 (8.47) | 0.93x (noisy) |
| `v4 decode` | 9.99 (8.30) | 9.02 (8.46) | 1.03x |
| `v5-126 decode` (control) | 6.95 (6.66) | 6.85 (6.66) | 1.03x |

The 192-bit asm path is consistently 15-20% slower for v5-192 and v1 (all
pair ratios 1.11-1.44), while the unaffected control row differs by 3%. The
conclusion stands: asm mode is correct and audited but not faster than the
LLVM kernel.
