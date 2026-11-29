# RailID / UUID / NanoID multi-thread summary on Windows 11 (i5-1235U)

Reported from an external Windows 11 host. The method matches
`multithread.mjs`; only the 1-worker and 12-worker rows were provided.

## Environment

| Item | Value |
|---|---|
| OS | Windows 11 |
| CPU | Intel Core i5-1235U (2 P-cores + 8 E-cores, 12 logical CPUs) |
| Node.js | v24.18.0 |
| IDs per round | 1,000,000 |

## Results

| Workload | 1 worker | 12 workers | Scaling |
|---|---:|---:|---:|
| NanoID 21 | 97.99 ns | 73.48 ns | 1.33x |
| UUIDv4 (uuid) | 1.27 us | 290.00 ns | 4.38x |
| RailID OS-only | 410.00 ns | 48.65 ns | 8.43x |

## Notes

- RailID OS-only has the largest workload per ID and scales closest to linear
  on this 2P+8E host.
- NanoID's per-ID work is tiny; worker message dispatch and the hybrid P/E core
  layout cap its scaling at 1.33x in this run.
- The 1-worker NanoID row (98 ns) is much faster than the single-process NanoID
  row in the companion benchmark (476.77 ns); the latter appears to have been
  affected by host load or frequency state.
- Absolute values are not directly comparable to the Ryzen 5 8500G reference
  host.
