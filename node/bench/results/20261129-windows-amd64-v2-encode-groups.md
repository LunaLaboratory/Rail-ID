# RailID v2 single-ID benchmark (OS-only)

Generated: 2026-11-28T19:31:07.195Z

## Environment

| Item | Value |
|---|---|
| OS | Windows_NT 10.0.26200 (win32 x64) |
| CPU | AMD Ryzen 5 8500G w/ Radeon 740M Graphics       |
| Logical CPUs | 12 |
| Node.js | v24.19.0 |
| RailID | 2.0.1 (OS-only profile) |
| Epoch | 2020-01-01T00:00:00Z |

## Method

- 200,000 iterations per sample, 7 samples, 3 warmups.
- Every result is written into a fixed buffer before the timer stops.
- All rows use the explicit OS-only profile (`@neko-makura/railid/no-tpm`).
- `process.emitWarning` is a no-op while force formats run; warning dispatch still runs, but the native warning list is cached.
- Throughput is `1 / median per-ID time`.

## Results

| Workload | Chars | Bits | Random | Tick | Median/ID | Throughput |
|---|---:|---:|---:|---|---:|---:|
| v1 OS-only (reference) | 32 | 192 | 150 | 100ms | 117.66 ns | 8.50 Mops/s |
| B32 (no timestamp) | 6 | 32 | 32 | — | 77.61 ns | 12.89 Mops/s |
| B64 (no timestamp) | 11 | 64 | 64 | — | 93.96 ns | 10.64 Mops/s |
| B126 (no timestamp) | 21 | 126 | 126 | — | 143.15 ns | 6.99 Mops/s |
| B192 (100ms / 44) | 32 | 192 | 148 | 100ms | 194.37 ns | 5.14 Mops/s |
| B256 (10ms / 48) | 43 | 256 | 208 | 10ms | 162.90 ns | 6.14 Mops/s |
| B512 (1ms / 52) | 86 | 512 | 460 | 1ms | 190.60 ns | 5.25 Mops/s |
| B192 (no timestamp, force) | 32 | 192 | 192 | — | 220.57 ns | 4.53 Mops/s |
| B128 (no timestamp, force) | 22 | 128 | 128 | — | 233.01 ns | 4.29 Mops/s |
| B192 (1s / 40, force) | 32 | 192 | 152 | 1s | 264.22 ns | 3.78 Mops/s |
| B1024 (0.1ms / 64, force) | 171 | 1024 | 960 | 0.1ms | 323.46 ns | 3.09 Mops/s |

## Notes

- v1 is 192 bits with a 42-bit 100 ms timestamp and 150 random bits.
- v2 presets use the 2020 epoch; B192 is 44-bit timestamp / 148 random bits.
- B192/B128/B1024/B192-1s are custom formats and normally emit warnings.
- Checksum: -1799503549
