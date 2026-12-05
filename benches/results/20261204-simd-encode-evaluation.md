# SIMD encoder evaluation

Both an AVX2 encoder (128-bit shuffle + 4096-entry gather table) and a NEON
encoder (`vld3_u8` + `vqtbl4q_u8` + `vst4_u8`) were implemented against the
192-bit / 32-character format.

## AVX2 result (x86_64, two full runs)

| Workload | run 1 | run 2 |
|---|---:|---:|
| v1 `encode_into` (scalar pair table) | 27.19 ns/ID | 26.30 ns/ID |
| v5-192 `encode_into` (AVX2 gather) | 27.35 ns/ID | 27.10 ns/ID |

Same harness and width: the AVX2 gather encoder is about 1-3% **slower** than
the scalar pair table on this CPU. The kernel and runtime dispatch were
therefore removed; no SIMD encoding is used on x86_64.

## NEON status

The NEON encoder and decoder compile for `aarch64-unknown-linux-gnu` with
differential tests in the source, but no aarch64 hardware was available to
measure or execute them. They remain enabled on aarch64 as the best available
vector implementation; their throughput is unverified.

