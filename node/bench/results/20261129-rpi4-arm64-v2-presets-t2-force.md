# RailID v2 single-ID benchmark (OS-only)

Generated: 2026-11-28T17:13:02.903Z

## Environment

| Item | Value |
|---|---|
| OS | Linux 7.0.0-1024-raspi (linux arm64) |
| CPU | Cortex-A72 |
| Logical CPUs | 4 |
| Node.js | v22.22.1 |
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
| v1 OS-only (reference) | 32 | 192 | 150 | 100ms | 967.22 ns | 1.03 Mops/s |
| B32 (no timestamp) | 6 | 32 | 32 | — | 783.19 ns | 1.28 Mops/s |
| B64 (no timestamp) | 11 | 64 | 64 | — | 820.01 ns | 1.22 Mops/s |
| B126 (no timestamp) | 21 | 126 | 126 | — | 977.13 ns | 1.02 Mops/s |
| B192 (100ms / 44) | 32 | 192 | 148 | 100ms | 1.28 us | 782.19 kops/s |
| B256 (10ms / 48) | 43 | 256 | 208 | 10ms | 1.40 us | 712.86 kops/s |
| B512 (1ms / 52) | 86 | 512 | 460 | 1ms | 2.06 us | 485.99 kops/s |
| B192 (no timestamp, force) | 32 | 192 | 192 | — | 1.97 us | 508.09 kops/s |
| B128 (no timestamp, force) | 22 | 128 | 128 | — | 1.80 us | 556.50 kops/s |
| B192 (1s / 40, force) | 32 | 192 | 152 | 1s | 2.22 us | 450.93 kops/s |
| B1024 (0.1ms / 64, force) | 171 | 1024 | 960 | 0.1ms | 4.16 us | 240.30 kops/s |

## Notes

- v1 is 192 bits with a 42-bit 100 ms timestamp and 150 random bits.
- v2 presets use the 2020 epoch; B192 is 44-bit timestamp / 148 random bits.
- B192/B128/B1024/B192-1s are custom formats and normally emit warnings.
- Checksum: -1799530331
