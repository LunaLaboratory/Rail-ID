# RailID native vs UUIDv4 / NanoID

> Recorded 2026-11-30 on the reference Windows host. The Node binding is
> maintained for compatibility; Rust is the primary optimization target.
>
> This run uses the scalar pair-table encoder (SSSE3 was measured slower for
> 32-byte IDs) and the final Windows clock. The benchmark process was pinned
> to one physical core with the other processes set to Idle.

Generated: 2026-11-29T19:20:04.558Z

## Environment

| Item | Value |
|---|---|
| OS | Windows_NT 10.0.26200 (win32 x64) |
| CPU | AMD Ryzen 5 8500G w/ Radeon 740M Graphics       |
| Logical CPUs | 12 |
| Node.js | v24.19.0 |
| uuid | 14.0.3 |
| nanoid | 6.0.2 |
| RailID native backend | tpm |
| TPM | available |

## Method

- Single-ID rows: 200,000 iterations per sample, 7 samples, 3 warmups.
- TPM row: 100 iterations per sample, 5 samples, 2 warmups.
- Batch rows: 1,000,000 IDs per sample, 5 samples, 2 warmups.
- Every string result is written into a fixed ASCII buffer before the timer stops, so V8 cannot skip materialization.
- Encoded batch rows also scan every 32-byte ID boundary.
- Throughput is `1 / median per-ID time`; batch rows divide the call by ID count.

## Results

| Workload | Output | Median/ID | Throughput | Relative to UUIDv4 |
|---|---:|---:|---:|---:|
| UUIDv4 (uuid) | string | 309.64 ns | 3.23 Mops/s | 1.00x |
| NanoID 21 | string | 88.2 ns | 11.34 Mops/s | 3.51x faster |
| RailID OS-only single | string | 78.19 ns | 12.79 Mops/s | 3.96x faster |
| RailID OS-only single Buffer | 32-byte Buffer | 643.69 ns | 1.55 Mops/s | 2.08x slower |
| RailID TPM single | string | 4.89 ms | 204.61 ops/s | 15,784.3x slower |
| RailID OS-only encoded batch | 32-byte slice | 10.6 ns | 94.34 Mops/s | 29.21x faster |
| RailID OS-only encoded batch async | 32-byte slice | 14.31 ns | 69.87 Mops/s | 21.63x faster |

## Notes

- UUIDv4 outputs 36 hyphenated characters (122 random bits); NanoID outputs 21 characters (about 126 bits); RailID outputs 32 Base64URL characters (150 random bits).
- `uuid` 14.0.3 uses Node.js `crypto.randomUUID` for the default v4 path on Node.
- RailID OS-only is the explicitly degraded profile; the TPM row is the standard hardware profile.
- The single-ID rows include the native N-API call, string allocation, and a forced ASCII copy.
- The TPM row is hardware-bound and serialized by the TPM device.
- Batch rows use a different API: one native call returns a contiguous encoded Buffer, then every ID boundary is read.
- Checksum: -1314039358
