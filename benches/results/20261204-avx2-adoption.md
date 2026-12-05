# AVX2 decode adopted in the library

The 192-bit (32-character) decode path now dispatches to an AVX2 kernel at
runtime; all other widths and non-AVX2 CPUs keep the scalar pair-table path.
`src/base64url/simd.rs` is the only unsafe module (`#![allow(unsafe_code)]`
inside a crate-level `#![deny(unsafe_code)]`).

## Safety / correctness

- `is_x86_feature_detected!("avx2")` gates the kernel; the fallback is the
  previous scalar implementation.
- The kernel checks the alphabet with a movemask and returns `Error::Alphabet`.
- `decode_into` and `decode_into_scalar` are differentially tested on 1024
  random 192-bit vectors plus invalid bytes at every one of the 32 positions.
- All existing conformance, property and legacy-oracle tests pass.

## Library benchmark (two full runs, release + fat LTO)

| Workload | before | after 1 | after 2 |
|---|---:|---:|---:|
| v5-192 decode | 24.96 / 22.89 ns/ID | 6.72 ns/ID | 6.39 ns/ID |
| v1 decode (same 192-bit path) | 22.01 / 24.98 ns/ID | 6.68 ns/ID | 6.57 ns/ID |
| v5-126 decode (21 chars, scalar) | 17.23 / 18.45 ns/ID | 17.19 ns/ID | 17.15 ns/ID |
| v4 decode (21 chars, scalar) | 22.83 / 17.91 ns/ID | 17.95 ns/ID | 18.91 ns/ID |
| v2 B126 decode (21 chars, scalar) | 18.90 / 27.15 ns/ID | 19.19 ns/ID | 18.45 ns/ID |

The 21-character formats are unchanged because the kernel only handles the
32-character case; they remain a candidate for a future SIMD+scalar-tail path.

## Not done

- aarch64/NEON runtime verification on real hardware: completed on a Raspberry Pi 4 with Rust 1.85 (the encoder's `vqtbl4q_u8` table was initially repeated instead of split, and was fixed)
- SIMD encode on x86_64 (evaluated and rejected; see 20261204-simd-encode-evaluation.md)
