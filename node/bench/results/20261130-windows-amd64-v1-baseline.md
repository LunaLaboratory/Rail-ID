# RailID v1 baseline (Windows x64, 2026-11-30)

Current v1 numbers before the next optimization round. Host was shared, so
absolute values are load-sensitive.

## Environment

| Item | Value |
|---|---|
| OS | Windows_NT 10.0.26200 (win32 x64) |
| CPU | AMD Ryzen 5 8500G |
| Logical CPUs | 12 |
| Node.js | v24.19.0 |
| RailID | 2.1.0 |
| Profile | OS-only (`@neko-makura/railid/no-tpm`) |

## Single process (bench.mjs)

| Workload | Output | Median/ID | Throughput | Relative to UUIDv4 |
|---|---|---:|---:|---:|
| UUIDv4 (uuid) | string | 441.20 ns | 2.27 Mops/s | 1.00x |
| NanoID 21 | string | 91.06 ns | 10.98 Mops/s | 4.85x faster |
| RailID OS-only single | string | 109.11 ns | 9.17 Mops/s | 4.04x faster |
| RailID OS-only single Buffer | 32-byte Buffer | 805.54 ns | 1.24 Mops/s | 1.83x slower |
| RailID TPM single | string | 4.57 ms | 218.97 ops/s | 10,351x slower |
| RailID OS-only encoded batch | 32-byte slice | 9.19 ns | 108.81 Mops/s | 48.01x faster |
| RailID OS-only encoded batch async | 32-byte slice | 15.25 ns | 65.60 Mops/s | 28.94x faster |

## Multi-thread (multithread.mjs)

| Workload | Workers | Median/ID | Throughput | Scaling |
|---|---:|---:|---:|---:|
| RailID OS-only | 1 | 123.04 ns | 8.13 Mops/s | 1.00x |
| RailID OS-only | 2 | 63.36 ns | 15.78 Mops/s | 1.94x |
| RailID OS-only | 4 | 36.00 ns | 27.78 Mops/s | 3.42x |
| RailID OS-only | 6 | 29.03 ns | 34.45 Mops/s | 4.24x |
| RailID OS-only | 8 | 23.83 ns | 41.97 Mops/s | 5.16x |
| RailID OS-only | 12 | 25.07 ns | 39.89 Mops/s | 4.91x |

The 12-worker row was slightly below 8 workers in this run; treat the tail as
scheduler/load noise.

## Reference points

| Host | v1 single | v1 batch | v1 multithread |
|---|---:|---:|---|
| Ryzen 8500G (this run) | 109.11 ns | 9.19 ns/ID | 39.89 Mops/s (12 workers) |
| Raspberry Pi 4 | 885.99 ns | 105.27 ns/ID | 4.86 Mops/s (4 workers) |
| Intel i5-1235U | 507.88 ns | 57.02 ns/ID | 48.65 ns/ID (12 workers) |
