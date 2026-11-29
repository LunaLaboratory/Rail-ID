# RailID native benchmark

> Recorded 2026-11-30 on the reference Windows host. Rust is the primary
> optimization target; the Node binding remains supported for compatibility.

## Environment

| Item | Value |
|---|---|
| OS | windows x86_64 |
| CPU | AMD64 Family 25 Model 120 Stepping 0, AuthenticAMD |
| Logical CPUs | 12 |
| railid | 2.1.0 |
| Build | release |

## Single-thread

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_os_only` | 24-byte ID | 10.38 ns | 96.31 Mops/s |
| `generate_os_only` + `encode_into` | 32-byte string | 17.52 ns | 57.08 Mops/s |

## Batch (1,000,000 IDs)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_many_encoded_batch` | 32-byte slice | 8.26 ns | 121.02 Mops/s |
| `generate_many_encoded_into` | 32-byte slice | 5.12 ns | 195.15 Mops/s |

## Thread scaling (single-ID API, encoded)

| Workers | Median/ID | Throughput | Scaling |
|---:|---:|---:|---:|
| 1 | 17.86 ns | 55.99 Mops/s | 1.00x |
| 2 | 9.71 ns | 102.94 Mops/s | 1.84x |
| 4 | 6.51 ns | 153.53 Mops/s | 2.74x |
| 8 | 4.49 ns | 222.59 Mops/s | 3.98x |
| 12 | 4.26 ns | 234.98 Mops/s | 4.20x |

## Notes

- Single-ID rows call the Rust API directly; they do not include N-API, a JavaScript string allocation, or the Node benchmark's ASCII copy.
- Encoded rows consume every output byte into a checksum so the encoder's stores cannot be eliminated.
- `generate_many_encoded_batch` includes the output allocation; `generate_many_encoded_into` writes into a caller-owned buffer.
- Thread scaling uses the single-ID API, with one thread-local 8 KiB OS pool per worker.
- Absolute values are host-dependent. Run on an idle machine and pin the process when comparing.
