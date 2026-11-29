# RailID native benchmark

> Recorded 2026-11-30 on the reference Windows host. Rust is the primary
> optimization target; the Node binding remains supported for compatibility.
>
> The bench profile uses fat LTO to match the Node addon. SSSE3 encoding was
> implemented and measured, but for 32-byte IDs the target-feature call and
> XMM save/restore cost more than the scalar pair-table encoder (30-35 ns vs
> about 17.5 ns for generate+encode in the same non-LTO harness), so the
> scalar path remains the default. The Linux/macOS clock fast paths are
> compile-checked for x86_64 Linux and aarch64 macOS but could not be run on
> this Windows host.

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
| `generate_os_only` | 24-byte ID | 6.60 ns | 151.41 Mops/s |
| `generate_os_only` + `encode_into` | 32-byte string | 11.96 ns | 83.65 Mops/s |
| `encode_into` (varied input) | 32-byte string | 6.83 ns | 146.46 Mops/s |

## Batch (1,000,000 IDs)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_many_encoded_batch` | 32-byte slice | 6.93 ns | 144.33 Mops/s |
| `generate_many_encoded_into` | 32-byte slice | 3.05 ns | 327.91 Mops/s |

## Thread scaling (single-ID API, encoded)

| Workers | Median/ID | Throughput | Scaling |
|---:|---:|---:|---:|
| 1 | 18.38 ns | 54.41 Mops/s | 1.00x |
| 2 | 9.70 ns | 103.06 Mops/s | 1.89x |
| 4 | 6.44 ns | 155.18 Mops/s | 2.85x |
| 8 | 4.09 ns | 244.34 Mops/s | 4.49x |
| 12 | 3.77 ns | 265.53 Mops/s | 4.88x |

## Notes

- Single-ID rows call the Rust API directly; they do not include N-API, a JavaScript string allocation, or the Node benchmark's ASCII copy.
- Encoded rows consume every output byte into a checksum so the encoder's stores cannot be eliminated.
- The encode-only row includes a 24-byte `from_bytes` copy and the output checksum.
- The bench profile uses fat LTO and one codegen unit, matching the Node addon.
- `generate_many_encoded_batch` includes the output allocation; `generate_many_encoded_into` writes into a caller-owned buffer.
- Thread scaling uses the single-ID API, with one thread-local 8 KiB OS pool per worker.
- Absolute values are host-dependent. Run on an idle machine and pin the process when comparing.
