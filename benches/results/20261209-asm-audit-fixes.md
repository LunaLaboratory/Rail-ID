# asm audit: findings and fixes (2026-12-09)

A read-only audit of the `asm` path reviewed ABI usage, constants, masks,
buffer lengths, feature/cfg coverage and instruction-level opportunities.
This file records what was fixed and what was deliberately left.

## Fixed

| Finding | Fix |
|---|---|
| NEON kernel clobbered `d8-d15` (callee-saved in AAPCS64) | Save/restore `d8-d15` in the prologue and on both exits |
| `asm` on macOS did not compile (`pack_groups` cfg, Mach-O sections, test cfg) | All asm pieces are gated on `linux`/`windows`; the intrinsic kernel is used elsewhere. Verified with `cargo check --target x86_64-apple-darwin --features asm` and `--tests --target aarch64-apple-darwin --features asm` |
| `asm` without `simd-126` failed `-D warnings` (dead code) | `sextets_32`, `compact_groups` and the intrinsics import are cfg-gated on "intrinsic path or simd-126" |
| No `vzeroupper` before returning from x86 kernels | Added before every return in the four x86 files |
| AVX2 `.rodata` vectors were 10 bytes off alignment because of dead `C*` labels | Removed the dead constants (also `A512_V26/V52/V62/V63`); vectors now start at `.align 32` |
| Windows COFF `.rodata` was writable | Changed to `.section .rdata` in the two Win64 files |
| Error paths used six scalar stores | Compressed to three 64-bit stores |
| `vpshufb` loaded its index vector separately | Folded into the memory operand |
| The `avx512dq` runtime check was unnecessary | Removed from dispatch, the test helper and the docs |
| `asm` was not forwarded to the satellite crates and CI never built it | Added `asm = ["railid/asm"]` to capi/node/fuzz and asm test/clippy steps to CI |

## Not changed

- `I5` (port the 2-store packing to AVX2) and `I6` (shorter AVX2 mask OR chain):
  both are plausible micro-optimizations, but on this host their effect is
  below the measurement floor, so they were not adopted.
- `I8` (CFI/unwind metadata): the kernels are leaf functions with no frame;
  low priority.
- The ASM kernels remain opt-in and experimental; the default is the LLVM
  intrinsic kernel.

## Verification

- x86_64: full test suite, `base64url` with `asm`, clippy with and without
  default features, aarch64 cross-checks, macOS cross-checks.
- Raspberry Pi 4 (aarch64, Rust 1.85): `cargo test --features asm` and clippy
  pass with the NEON ABI fix.
