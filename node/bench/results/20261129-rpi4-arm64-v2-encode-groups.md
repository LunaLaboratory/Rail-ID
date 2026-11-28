# RailID v2 single-ID benchmark (OS-only)

Generated: 2026-11-28T19:33:54.153Z

## Environment

| Item | Value |
|---|---|
| OS | Linux 7.0.0-1024-raspi (linux arm64) |
| CPU | Cortex-A72 |
| Logical CPUs | 4 |
| Node.js | v22.22.1 |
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
| v1 OS-only (reference) | 32 | 192 | 150 | 100ms | 885.99 ns | 1.13 Mops/s |
| B32 (no timestamp) | 6 | 32 | 32 | — | 652.11 ns | 1.53 Mops/s |
| B64 (no timestamp) | 11 | 64 | 64 | — | 776.26 ns | 1.29 Mops/s |
| B126 (no timestamp) | 21 | 126 | 126 | — | 865.91 ns | 1.15 Mops/s |
| B192 (100ms / 44) | 32 | 192 | 148 | 100ms | 1.05 us | 949.68 kops/s |
| B256 (10ms / 48) | 43 | 256 | 208 | 10ms | 1.16 us | 858.99 kops/s |
| B512 (1ms / 52) | 86 | 512 | 460 | 1ms | 1.64 us | 608.57 kops/s |
| B192 (no timestamp, force) | 32 | 192 | 192 | — | 1.86 us | 536.96 kops/s |
| B128 (no timestamp, force) | 22 | 128 | 128 | — | 1.69 us | 591.88 kops/s |
| B192 (1s / 40, force) | 32 | 192 | 152 | 1s | 2.19 us | 456.79 kops/s |
| B1024 (0.1ms / 64, force) | 171 | 1024 | 960 | 0.1ms | 3.37 us | 297.02 kops/s |

## Notes

- v1 is 192 bits with a 42-bit 100 ms timestamp and 150 random bits.
- v2 presets use the 2020 epoch; B192 is 44-bit timestamp / 148 random bits.
- B192/B128/B1024/B192-1s are custom formats and normally emit warnings.
- Checksum: -1799341908
