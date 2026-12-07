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

## Why it was slower (disassembly analysis)

Both kernels were disassembled after the experiment (LLVM-emitted `.s` from
`cargo rustc --release -- --emit=asm`, and `objdump -d` on the assembled `.s`).

| Kernel | Real instructions (success path) |
|---|---:|
| LLVM output from the Rust intrinsics | 49 (including prologue/epilogue) |
| Hand-written asm, vector-store version | 82 (plus 9 on the error path) |

The hand-written version lost for four concrete reasons:

1. **Validation used a slower formulation.** The intrinsic version reduces
   each unsigned alphabet range check to three instructions:
   `vpaddb source, -offset` -> `vpminub 26, ...` -> `vpcmpeqb` against the
   clamped value. The hand-written version used two signed comparisons,
   `vpandn`, `vpand` and `vpor` per range (6-7 instructions). Three ranges
   meant roughly 9-12 extra instructions.
2. **Redundant broadcasts.** LLVM folds constants directly into memory
   operands of `vpaddb` / `vpblendvb`, while the assembly issued about ten
   `vpbroadcastb` instructions to materialise the same constants into
   registers.
3. **Boolean chains instead of blends.** Sextet selection was built from
   `vpandn`/`vpand`/`vpor` chains; LLVM emits four `vpblendvb` instructions
   with memory operands, one per alphabet class.
4. **More store and stack traffic.** LLVM writes the 24 bytes with `vpshufb`
   plus `vmovq` and two `vpextrd` per 128-bit lane (four stores). The assembly
   used a 64-byte stack frame, saved a full `ymm6`, stored a 32-byte scratch
   vector and copied six 32-bit words out of it.

## Was there room for improvement?

Yes, but only to reach parity, not to beat the intrinsic version. Adopting
LLVM's validation trick, memory-operand blends, direct `vpshufb`/`vpextrd`
stores, and omitting the `ymm6` save on SysV would remove roughly 25-30
instructions and bring the hand-written kernel to about the same 49
instructions as the compiler output. After that, the two implementations
would emit essentially the same instruction stream, so the measured 1.1-1.9x
slowdown would disappear but no speedup would remain.

A real advantage would need a different instruction set, not better
hand-coding of AVX2: for example AVX-512 `vpternlogd` for validation and
`vcompress`/masked stores for packing, with explicit runtime dispatch and CPU
support checks. That is a separate project and is not part of v5.5.
