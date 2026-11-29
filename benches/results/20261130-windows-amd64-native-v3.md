# RailID native benchmark (v3.0.0)

> Recorded 2026-11-30 on the reference Windows host. This is the v3.0.0
> candidate after the C ABI `isize::MAX` fix, the Linux clock-id fix, and
> the atomic CLI output change. The bench profile uses fat LTO to match the
> Node addon. SSSE3 remains evaluated but not the default: for 32-byte IDs
> the target-feature call and XMM save/restore cost more than the scalar
> pair-table encoder.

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
| `generate_os_only` | 24-byte ID | 7.98 ns | 125.24 Mops/s |
| `generate_os_only` + `encode_into` | 32-byte string | 12.38 ns | 80.79 Mops/s |
| `encode_into` (varied input) | 32-byte string | 7.27 ns | 137.58 Mops/s |

## Batch (1,000,000 IDs)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_many_encoded_batch` | 32-byte slice | 7.28 ns | 137.42 Mops/s |
| `generate_many_encoded_into` | 32-byte slice | 3.54 ns | 282.48 Mops/s |

## Thread scaling (single-ID API, encoded)

| Workers | Median/ID | Throughput | Scaling |
|---:|---:|---:|---:|
| 1 | 20.44 ns | 48.93 Mops/s | 1.00x |
| 2 | 10.97 ns | 91.13 Mops/s | 1.86x |
| 4 | 6.42 ns | 155.76 Mops/s | 3.18x |
| 8 | 4.92 ns | 203.22 Mops/s | 4.15x |
| 12 | 3.93 ns | 254.69 Mops/s | 5.20x |

## Notes

- Single-ID rows call the Rust API directly; they do not include N-API, a JavaScript string allocation, or the Node benchmark's ASCII copy.
- Encoded rows consume every output byte into a checksum so the encoder's stores cannot be eliminated.
- The encode-only row includes a 24-byte `from_bytes` copy and the output checksum.
- The bench profile uses fat LTO and one codegen unit, matching the Node addon.
- `generate_many_encoded_batch` includes the output allocation; `generate_many_encoded_into` writes into a caller-owned buffer.
- Thread scaling uses the single-ID API, with one thread-local 8 KiB OS pool per worker.
- Absolute values are host-dependent. Run on an idle machine and pin the process when comparing.
