# Instruction count comparison: asm mode vs LLVM kernel (2026-12-08)

## Method

- asm: the current `decode_192_asm_win64.s` was assembled with MinGW `gcc
  -c -mavx2` and disassembled with `objdump -d`.
- LLVM: `cargo rustc --lib --release --features simd-decode -- --emit=asm`
  and the `decode_192` function body was extracted from the emitted assembly.
- Only real mnemonic lines are counted; continuation lines for multi-byte
  encodings and `.seh_*` directives are excluded.

## Totals

| Kernel | Success path | Error path extra | Total |
|---|---:|---:|---:|
| Hand-written asm | **39** | 15 | 54 |
| LLVM from Rust intrinsics | **49** (includes 6 prologue/epilogue instructions) | ~3 | 49 |

## Breakdown (success path)

| Phase | asm | LLVM |
|---|---:|---:|
| Load / zero validity accumulator | 2 | 4 (incl. `xmm6`/`xmm7` saves) |
| Alphabet validation + mask accumulation | 26 | 21 |
| Sextet mapping | folded into validation | 8 |
| `vpmaddubsw` / `vpmaddwd` / compaction | 4 | 5 |
| Stores + epilogue | 7 | 11 |

The hand-written kernel has **fewer instructions** than the compiler output,
yet the benchmark measured it 1.12-1.53x slower on 192-bit decode. Instruction
count is therefore not the explanation for the slowdown.

## Why fewer instructions are still slower

1. **Serial dependency chains.** The asm version accumulates validity into a
   single `ymm2` with five dependent `vpor`s and builds sextets in a single
   `ymm1` through four dependent `vpblendvb`s (each lower/digit blend also
   depends on a preceding `vpaddb`). LLVM keeps several independent mask
   registers (`ymm5`, `ymm6`, `ymm4`, `ymm2`, `ymm3`) and ORs them in a tree,
   so the CPU can execute those comparisons in parallel. Critical-path length,
   not instruction count, dominates this short kernel.
2. **Extra memory operands on the critical path.** The asm kernel reloads the
   clamp constants with RIP-relative `vpaddb`/`vpminub` operands in every
   range check. LLVM hoists some of them into broadcast registers and uses
   memory operands only where they do not extend the dependency chain.
3. **The 6 saved prologue/epilogue instructions are off the hot path.** LLVM's
   `vmovaps` saves of `xmm6`/`xmm7` are independent of the arithmetic and
   overlap with it; removing them in asm saves instructions but not cycles.
4. **Alignment and decode width** may contribute but are second order: the asm
   function uses `.p2align 5`, LLVM uses `.p2align 4`.

## Conclusion

There is no point in further reducing the asm instruction count: it is already
below LLVM's. A faster hand-written kernel would need a less dependent schedule
(multiple independent mask/sextet accumulators) and ideally AVX-512
(`vpternlogd`, masked compress stores) with runtime dispatch. Neither is part
of the current opt-in asm mode, which remains experimental and slower than the
default LLVM path.
