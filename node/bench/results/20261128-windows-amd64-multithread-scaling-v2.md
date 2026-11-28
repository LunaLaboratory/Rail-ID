# NanoID / UUIDv4 / RailID OS-only multi-thread scaling

Generated: 2026-11-28T13:06:25.918Z

| Item | Value |
|---|---|
| OS | Windows_NT 10.0.26200 (win32 x64) |
| CPU | AMD Ryzen 5 8500G w/ Radeon 740M Graphics       |
| Logical CPUs | 12 |
| Node.js | v24.19.0 |
| IDs per sample | 1,000,000 |
| Samples / warmups | 5 / 2 |

| Workload | Workers | Median/ID | Total throughput | Scaling vs 1 worker |
|---|---:|---:|---:|---:|
| NanoID 21 | 1 | 164.73 ns | 6.07 Mops/s | 1.00x |
| NanoID 21 | 2 | 84.80 ns | 11.79 Mops/s | 1.94x |
| NanoID 21 | 4 | 45.94 ns | 21.77 Mops/s | 3.59x |
| NanoID 21 | 6 | 35.01 ns | 28.57 Mops/s | 4.71x |
| NanoID 21 | 8 | 29.94 ns | 33.40 Mops/s | 5.50x |
| NanoID 21 | 12 | 28.93 ns | 34.57 Mops/s | 5.69x |
| UUIDv4 (uuid) | 1 | 704.22 ns | 1.42 Mops/s | 1.00x |
| UUIDv4 (uuid) | 2 | 424.04 ns | 2.36 Mops/s | 1.66x |
| UUIDv4 (uuid) | 4 | 261.15 ns | 3.83 Mops/s | 2.70x |
| UUIDv4 (uuid) | 6 | 178.08 ns | 5.62 Mops/s | 3.95x |
| UUIDv4 (uuid) | 8 | 145.19 ns | 6.89 Mops/s | 4.85x |
| UUIDv4 (uuid) | 12 | 134.41 ns | 7.44 Mops/s | 5.24x |
| RailID OS-only | 1 | 266.66 ns | 3.75 Mops/s | 1.00x |
| RailID OS-only | 2 | 117.39 ns | 8.52 Mops/s | 2.27x |
| RailID OS-only | 4 | 67.06 ns | 14.91 Mops/s | 3.98x |
| RailID OS-only | 6 | 54.48 ns | 18.35 Mops/s | 4.89x |
| RailID OS-only | 8 | 38.96 ns | 25.67 Mops/s | 6.84x |
| RailID OS-only | 12 | 37.79 ns | 26.46 Mops/s | 7.06x |
| RailID v2 B192 | 1 | 502.54 ns | 1.99 Mops/s | 1.00x |
| RailID v2 B192 | 2 | 254.81 ns | 3.92 Mops/s | 1.97x |
| RailID v2 B192 | 4 | 140.27 ns | 7.13 Mops/s | 3.58x |
| RailID v2 B192 | 6 | 104.77 ns | 9.54 Mops/s | 4.80x |
| RailID v2 B192 | 8 | 85.09 ns | 11.75 Mops/s | 5.91x |
| RailID v2 B192 | 12 | 67.83 ns | 14.74 Mops/s | 7.41x |

## Notes

- Each worker uses an independent NanoID pool, UUID call path, or RailID OS-only native call.
- Worker startup and teardown are excluded from the timed rounds.
- Round time includes worker message dispatch and result collection.
- RailID OS-only is the explicitly degraded profile; TPM is not included because the device is serialized.
- Checksum: 92352491470
