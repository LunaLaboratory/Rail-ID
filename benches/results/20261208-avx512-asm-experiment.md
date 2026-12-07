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
