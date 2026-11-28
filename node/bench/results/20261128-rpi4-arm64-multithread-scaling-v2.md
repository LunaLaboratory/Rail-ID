# NanoID / UUIDv4 / RailID OS-only multi-thread scaling

Generated: 2026-11-28T14:07:02.114Z

| Item | Value |
|---|---|
| OS | Linux 7.0.0-1024-raspi (linux arm64) |
| CPU | Cortex-A72 |
| Logical CPUs | 4 |
| Node.js | v22.22.1 |
| IDs per sample | 1,000,000 |
| Samples / warmups | 5 / 2 |

| Workload | Workers | Median/ID | Total throughput | Scaling vs 1 worker |
|---|---:|---:|---:|---:|
| NanoID 21 | 1 | 777.11 ns | 1.29 Mops/s | 1.00x |
| NanoID 21 | 2 | 433.73 ns | 2.31 Mops/s | 1.79x |
| NanoID 21 | 4 | 231.09 ns | 4.33 Mops/s | 3.36x |
| NanoID 21 | 6 | 231.98 ns | 4.31 Mops/s | 3.35x |
| NanoID 21 | 8 | 250.84 ns | 3.99 Mops/s | 3.10x |
| NanoID 21 | 12 | 238.69 ns | 4.19 Mops/s | 3.26x |
| UUIDv4 (uuid) | 1 | 2334.86 ns | 428.29 kops/s | 1.00x |
| UUIDv4 (uuid) | 2 | 1333.62 ns | 749.84 kops/s | 1.75x |
| UUIDv4 (uuid) | 4 | 790.40 ns | 1.27 Mops/s | 2.95x |
| UUIDv4 (uuid) | 6 | 835.25 ns | 1.20 Mops/s | 2.80x |
| UUIDv4 (uuid) | 8 | 822.07 ns | 1.22 Mops/s | 2.84x |
| UUIDv4 (uuid) | 12 | 865.74 ns | 1.16 Mops/s | 2.70x |
| RailID OS-only | 1 | 796.25 ns | 1.26 Mops/s | 1.00x |
| RailID OS-only | 2 | 395.46 ns | 2.53 Mops/s | 2.01x |
| RailID OS-only | 4 | 205.60 ns | 4.86 Mops/s | 3.87x |
| RailID OS-only | 6 | 208.75 ns | 4.79 Mops/s | 3.81x |
| RailID OS-only | 8 | 208.81 ns | 4.79 Mops/s | 3.81x |
| RailID OS-only | 12 | 208.41 ns | 4.80 Mops/s | 3.82x |
| RailID v2 B192 | 1 | 1778.45 ns | 562.29 kops/s | 1.00x |
| RailID v2 B192 | 2 | 932.11 ns | 1.07 Mops/s | 1.91x |
| RailID v2 B192 | 4 | 454.58 ns | 2.20 Mops/s | 3.91x |
| RailID v2 B192 | 6 | 477.78 ns | 2.09 Mops/s | 3.72x |
| RailID v2 B192 | 8 | 466.14 ns | 2.15 Mops/s | 3.82x |
| RailID v2 B192 | 12 | 450.51 ns | 2.22 Mops/s | 3.95x |

## Notes

- Each worker uses an independent NanoID pool, UUID call path, or RailID OS-only native call.
- Worker startup and teardown are excluded from the timed rounds.
- Round time includes worker message dispatch and result collection.
- RailID OS-only is the explicitly degraded profile; TPM is not included because the device is serialized.
- Checksum: 92352039602
