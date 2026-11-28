# RailID v2 single-ID benchmark (OS-only)

Generated: 2026-11-28T17:01:18.034Z

## Environment

| Item | Value |
|---|---|
| OS | Windows_NT 10.0.26200 (win32 x64) |
| CPU | AMD Ryzen 5 8500G w/ Radeon 740M Graphics       |
| Logical CPUs | 12 |
| Node.js | v24.19.0 |
| RailID | 2.0.0 (OS-only profile) |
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
| v1 OS-only (reference) | 32 | 192 | 150 | 100ms | 110.70 ns | 9.03 Mops/s |
| B32 (no timestamp) | 6 | 32 | 32 | — | 74.21 ns | 13.47 Mops/s |
| B64 (no timestamp) | 11 | 64 | 64 | — | 86.80 ns | 11.52 Mops/s |
| B126 (no timestamp) | 21 | 126 | 126 | — | 96.16 ns | 10.40 Mops/s |
| B192 (100ms / 44) | 32 | 192 | 148 | 100ms | 139.14 ns | 7.19 Mops/s |
| B256 (10ms / 48) | 43 | 256 | 208 | 10ms | 153.42 ns | 6.52 Mops/s |
| B512 (1ms / 52) | 86 | 512 | 460 | 1ms | 189.37 ns | 5.28 Mops/s |
| B192 (no timestamp, force) | 32 | 192 | 192 | — | 485.37 ns | 2.06 Mops/s |
| B128 (no timestamp, force) | 22 | 128 | 128 | — | 472.94 ns | 2.11 Mops/s |
| B192 (1s / 40, force) | 32 | 192 | 152 | 1s | 561.00 ns | 1.78 Mops/s |
| B1024 (0.1ms / 64, force) | 171 | 1024 | 960 | 0.1ms | 649.70 ns | 1.54 Mops/s |

## Notes

- v1 is 192 bits with a 42-bit 100 ms timestamp and 150 random bits.
- v2 presets use the 2020 epoch; B192 is 44-bit timestamp / 148 random bits.
- B192/B128/B1024/B192-1s are custom formats and normally emit warnings.
- Checksum: -1799545686
