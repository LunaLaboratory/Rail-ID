# AVX-512 instruction experiments (2026-12-08)

Requested instructions: `VPMULTISHIFTQB`, `VPTERNLOGD`, `VPERMB`,
`VPCOMPRESSB`/`VPEXPANDB`. The host (Ryzen 5 8500G) reports `avx512f`, `bw`,
`vl`, `vbmi` and `vbmi2`, so all of them are available to the assembler and CPU.

## Applicability assessment

| Instruction | Applicability | Outcome |
|---|---|---|
| `VPTERNLOGD` | Could compute boolean masks in vector registers | Not adopted. Validity is already five `vpcmpub`/`vpcmpeqb` masks ORed with four `korq` instructions in `k` registers; a vector boolean would add `vpmovmskb` and register pressure without removing the compares. |
| `VPMULTISHIFTQB` | Extracts byte-granular bitfields from qwords | Not applicable. The input is 8-bit alphabet bytes, not pre-packed 6-bit fields; extracting six-bit fields still needs shift/OR work, so it does not reduce the pack sequence. |
| `VPCOMPRESSB`/`VPEXPANDB` | Compress the three useful bytes of each packed u32 lane | Tried. `vpcompressb` is lane-wise on ymm, and the following masked store writes the mask positions (every fourth byte skipped), leaving gaps and writing past a 24-byte buffer. Fixing it needs extra shuffles, so it was reverted. |
| `VPERMB` | 64-byte byte permutation to compact 24 bytes in one instruction | Tried with a 256-bit index vector. The masked result was incorrect (indices/zeroing did not line up with the packed u32 bytes). A zmm form with a different index layout would be needed; reverted. |

## Baseline that remains

The working opt-in AVX-512 kernel uses `vpcmpub` (unsigned `<=`) for range
checks, `vpcmpeqb` for `-`/`_`, `korq` for mask OR, `vpblendmb` for sextet
selection, and `vpmaddubsw`/`vpmaddwd` plus `vpshufb` for packing/stores. It is
36 instructions on the success path (AVX2 asm: 39, LLVM: 49) and all
differential tests pass.

Five interleaved benchmark pairs against the default LLVM kernel gave no
reliable win (`v5-192 decode` pair-ratio median 0.98x, `v1` 1.15x, `v2 192`
1.25x). Instruction count alone did not translate into cycles.

## Conclusion

None of the four requested instructions improves this kernel in its current
data layout. The experimental compress/permb variants were removed and the tree
was restored to the 36-instruction AVX-512 kernel. No v5.6 release is planned.
