# RailID native benchmark (post serde/fuzz/proptest)

> Recorded 2026-11-30 on the reference Windows host after adding the optional
> `serde` feature, proptest/fuzz targets, and `repr(transparent)`/layout
> asserts. The host was shared (50-70% CPU), so absolute values are
> load-limited.
>
> A/B against the v3.0.0 tag using alternating direct bench-binary runs showed
> no regression: generation ~12-16 ns on both, encoded ~22-29 ns on both, and
> encode-only ~11-13 ns on both. The 7.98/12.38 ns in the v3.0.0 result was
> recorded on a quieter host.

## Environment

| Item | Value |
|---|---|
| OS | windows x86_64 |
| CPU | AMD64 Family 25 Model 120 Stepping 0, AuthenticAMD |
| Logical CPUs | 12 |
| railid | 3.0.0 |
| Build | release |

## Single-thread

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_os_only` | 24-byte ID | 9.10 ns | 109.90 Mops/s |
| `generate_os_only` + `encode_into` | 32-byte string | 18.57 ns | 53.86 Mops/s |
| `encode_into` (varied input) | 32-byte string | 10.78 ns | 92.76 Mops/s |

## Batch (1,000,000 IDs)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_many_encoded_batch` | 32-byte slice | 11.02 ns | 90.76 Mops/s |
| `generate_many_encoded_into` | 32-byte slice | 5.55 ns | 180.17 Mops/s |

## Thread scaling (single-ID API, encoded)

| Workers | Median/ID | Throughput | Scaling |
|---:|---:|---:|---:|
| 1 | 25.76 ns | 38.81 Mops/s | 1.00x |
| 2 | 14.39 ns | 69.51 Mops/s | 1.79x |
| 4 | 8.62 ns | 116.06 Mops/s | 2.99x |
| 8 | 5.41 ns | 184.83 Mops/s | 4.76x |
| 12 | 4.78 ns | 209.36 Mops/s | 5.39x |

## Notes

- Single-ID rows call the Rust API directly; they do not include N-API, a JavaScript string allocation, or the Node benchmark's ASCII copy.
- Encoded rows consume every output byte into a checksum so the encoder's stores cannot be eliminated.
- The encode-only row includes a 24-byte `from_bytes` copy and the output checksum.
- The bench profile uses fat LTO and one codegen unit, matching the Node addon.
- `generate_many_encoded_batch` includes the output allocation; `generate_many_encoded_into` writes into a caller-owned buffer.
- Thread scaling uses the single-ID API, with one thread-local 8 KiB OS pool per worker.
- Absolute values are host-dependent. Run on an idle machine and pin the process when comparing.
