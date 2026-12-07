# asm mode vs default (LLVM) benchmark comparison (2026-12-08)

## Method

`cargo bench --bench native` was run five times for each mode, interleaved
(`asm`, default, `asm`, default, ...), on the same Windows x86_64 host with the
release/fat-LTO profile. `--features asm` switches the 192-bit AVX2 decoder to
the hand-written kernel in `src/base64url/decode_192_asm_*.s`; every other code
path is identical. Median of the five runs is reported.

## Results (ns/ID)

| Workload | LLVM default | asm mode | asm / LLVM |
|---|---:|---:|---:|
| `v5-192 decode` | 6.53 | 7.76 | **1.19x slower** |
| `decode` (v1, 192-bit) | 6.70 | 7.52 | **1.12x slower** |
| `v2 192 decode` | 7.47 | 11.40 | **1.53x slower** |
| `v5-126 decode` | 6.92 | 6.78 | 0.98x (unchanged) |
| `v4 decode` | 8.34 | 8.38 | 1.00x (unchanged) |
| `v2 B126 decode` | 8.13 | 8.09 | 1.00x (unchanged) |
| `v5-192 encode_into` | 5.27 | 5.27 | 1.00x |
| `v5-126 encode_into` | 3.85 | 3.74 | 0.97x |
| `generate_os_only` | 7.09 | 6.63 | noise (same code) |
| `generate_many_encoded_into` | 6.44 | 5.44 | noise (same code) |

Raw samples for the affected rows:

- `v5-192 decode`: LLVM `[6.62, 6.53, 6.90, 6.49, 6.49]`, asm
  `[7.35, 8.09, 7.76, 7.28, 7.93]`
- `decode` (v1): LLVM `[6.70, 6.67, 6.70, 6.83, 7.80]`, asm
  `[7.23, 7.84, 7.52, 7.28, 7.73]`
- `v2 192 decode`: LLVM `[7.44, 7.47, 7.17, 9.49, 11.33]`, asm
  `[7.73, 7.68, 14.15, 11.40, 15.98]`

All 192-bit decode paths are slower in asm mode. The three 126-bit decode
paths are unchanged, as expected, because the assembly only replaces the
32-character kernel. Rows whose ratios are below 1.0 (entropy fill, batch
generation) exercise identical code in both modes and reflect host drift, not
an asm-mode effect.

## Conclusion

Keep asm mode **off by default** (as released in 5.5.0). It is functional and
covered by the same differential tests, but it provides no performance benefit:
the LLVM intrinsic kernel remains faster on every 192-bit decode workload.
The earlier disassembly analysis (`20261207-handwritten-asm-evaluation.md`)
explains the gap: the 56-instruction hand-written kernel still exceeds LLVM's
49-instruction sequence.
