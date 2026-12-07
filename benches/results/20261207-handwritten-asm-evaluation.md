# Hand-written assembly evaluation for the 192-bit decoder (2026-12-07, v5.5 candidate)

## What was tried

The 192-bit AVX2 decode kernel was rewritten in a separate assembly file and
loaded with `global_asm!(include_str!(...))` behind an opt-in `simd-asm`
feature. Two entry points (SysV `rdi`/`rsi`, Win64 `rcx`/`rdx`) exposed the same
Rust-visible symbol. The assembly reproduced the full kernel: alphabet range
validation, sextet mapping, `vpmaddubsw`/`vpmaddwd` packing, and output stores.
macOS was excluded because Mach-O prefixes symbols with `_`.

Correctness was reached after four assembler-level fixes: `.att_syntax` is
required by Rust's integrated assembler, `vpcmpgtb` operand order, `vpandn`
operand order, and the little-endian byte order of each packed `u32` lane. With
those fixes, the full `base64url` test suite (including invalid bytes at every
position and the differential tests against scalar) passed.

## Measurements (`cargo bench --bench native`, release + fat LTO)

First version, scalar byte-by-byte output loop:

| Kernel | run 1 | run 2 |
|---|---:|---:|
| hand-written asm | 31.57 ns | 21.47 ns |
| Rust intrinsics | 13.92 ns | 13.12 ns |

Second version, `vpshufb` compaction plus six 32-bit stores:

| Kernel | run 1 | run 2 | run 3 |
|---|---:|---:|---:|
| hand-written asm | 12.80 ns | 14.22 ns | 17.35 ns |
| Rust intrinsics | 11.77 ns | 9.84 ns | 9.26 ns |

The hand-written version is consistently about 1.1-1.9x slower. LLVM already
schedules the intrinsic kernel well, and the hand-written validation sequence
uses more instructions than the compiler-generated one.

## Decision

**Not adopted.** The `simd-asm` feature and both `.s` files were removed; the
source tree is back to the 5.4.0 state with no assembly language in source.
v5.5 has no content from this experiment. Rust `std::arch` intrinsics remain
the only SIMD mechanism.
