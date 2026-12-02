# Large-scale v1/v4 benchmarks: 100M, 1B, and 10B IDs (2026-12-02)

OS-only workloads. TPM is excluded. The `railid` tree is 4.3.3; no version
bump or release work is included. Tests ran one at a time (strictly serial),
one process and one sample per test, using a native Rust binary built with
`--release`, full LTO (`lto = "fat"`), and one codegen unit.

## Method

- v1-192 and v4-126, both with `Profile::OsOnlyDegraded`.
- Parallel worker policy is the library's effective CPU cap: process
  affinity, Linux cgroup quota, and `RAILID_MAX_WORKERS` when set. It was
  unset here; the host exposes 12 logical CPUs.
- All generation uses caller-owned buffers through
  `generate_many_encoded_into` (v1) or `v4::generate_many_encoded_into`.
  The buffer is reused for 8,000,000 IDs per chunk. This bounds resident
  memory and gives a per-chunk time series.
- 100M: output is decoded immediately into compact exact keys (21 bytes for
  v4, 24 bytes for v1), then sorted in memory.
- 1B: compact keys are written to 64 hash buckets on the E: NVMe SSD and
  each bucket is sorted and de-duplicated independently.
- 10B: raw encoded IDs are written to 64 hash buckets on the G: 2 TB HDD.
  Each bucket is read back, sorted in place, and checked for adjacent
  duplicates. Bucketing uses the last 8 bytes of the ID, so duplicate IDs
  always land in the same bucket; the check is exact, not probabilistic.
- "Generation" is only the `_into` call. "Pipeline" adds decode and bucket
  writes. "End-to-end" adds the final sort/de-duplication and, for 10B, the
  bucket read-back.
- CPU% is process CPU time divided by wall time and by 12 logical CPUs
  (100% = all 12 logical CPUs). "Cores" is CPU seconds per wall second.
  Generation CPU% uses only CPU time accumulated inside `_into`.
- Peak memory is `PeakWorkingSetSize` and `PeakPagefileUsage` from
  `GetProcessMemoryInfo`.

Host: AMD Ryzen 5 8500G (6 cores / 12 threads, 16 MiB L3), 32 GB RAM,
Windows 11 Pro 26200, Rust 1.98.1.

## Summary

| Format | IDs | Generation | Gen M IDs/s | Pipeline s | Pipeline M IDs/s | Verify s | Total s | End-to-end M IDs/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| v4 | 100M | 0.228 | 439.0 | 10.141 | 9.86 | 10.049 | 20.191 | 4.95 |
| v1 | 100M | 0.319 | 313.1 | 14.988 | 6.67 | 8.043 | 23.031 | 4.34 |
| v4 | 1B | 2.311 | 432.7 | 130.131 | 7.68 | 138.566 | 268.729 | 3.72 |
| v1 | 1B | 3.113 | 321.3 | 221.242 | 4.52 | 92.246 | 313.532 | 3.19 |
| v4 | 10B | 21.858 | 457.5 | 1857.101 | 5.38 | 3201.701 | 5059.278 | 1.98 |
| v1 | 10B | 103.564 | 96.6* | 3877.817 | 2.58 | 3355.249 | 7233.949 | 1.38 |

`*` The 10B v1 generation window in the disk run was not clean: it
interleaved 320 GB of HDD writes and per-chunk generation rose from 43.5M/s
to 197.4M/s. A separate generation-only run without decode, disk, or
verification measured 257.5M/s for v1 and 367.3M/s for v4 on 10B. Treat the
96.6M/s figure as the observed in-run rate, not the intrinsic v1 rate.

### Generation-only cross-check

The same binary shape with no decode, bucket writes, or verification:

| IDs | v4 M IDs/s | v1 M IDs/s |
|---:|---:|---:|
| 100M | 370.7 | 254.4 |
| 1B | 378.4 | 257.9 |
| 10B | 367.3 | 257.5 |

These are stable across all three sizes. They are lower than the generation
windows in some full tests (for example 457.5M/s v4 at 10B), which shows that
the host's CPU frequency/background load moves the absolute number. The
generation-only column is the better intrinsic comparison; the full-test
column is the actual test's observed time.

## CPU and memory

| Format | IDs | CPU s | CPU % (12 logical) | Cores used | Gen CPU % | Peak WS GB | Peak pagefile GB | Gen peak WS GB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| v4 | 100M | 22.031 | 9.09 | 1.091 | 81.17 | 2.273 | 2.274 | 2.273 |
| v1 | 100M | 25.375 | 9.18 | 1.102 | 71.35 | 2.661 | 2.663 | 2.661 |
| v4 | 1B | 283.422 | 8.79 | 1.055 | 73.07 | 0.830 | 0.828 | 0.332 |
| v1 | 1B | 334.188 | 8.88 | 1.066 | 76.76 | 0.637 | 0.634 | 0.457 |
| v4 | 10B | 2702.938 | 4.45 | 0.534 | 75.55 | 6.736 | 6.747 | 0.345 |
| v1 | 10B | 4308.938 | 4.96 | 0.596 | 21.42 | 10.019 | 10.280 | 0.523 |

The total CPU percentage is low for the large runs because verification is
mostly single-threaded and the 10B runs wait on the HDD. The generation-phase
percentage is the meaningful CPU utilization number for `_into`: v4 used
about 9.1 cores (75.6% of 12), while the contaminated 10B v1 disk window used
about 2.6 cores (21.4%). The clean generation-only run is CPU-bound and
parallel.

## Validation

All six full runs passed generation, decoding, exact duplicate detection,
and the format-specific timestamp/day check.

| Format | IDs | Generated | Decoded | Unique | Duplicates | Day / timestamp check | Exact duplicate |
|---|---:|---:|---:|---:|---:|---|---|
| v4 | 100M | 100,000,000 | 100,000,000 | 100,000,000 | 0 | day 2527, changes 0, bad 0 | pass |
| v1 | 100M | 100,000,000 | 100,000,000 | 100,000,000 | 0 | ticks 17,962,078,580–17,962,078,724; expected 17,962,078,580–17,962,078,732 | pass |
| v4 | 1B | 1,000,000,000 | 1,000,000,000 | 1,000,000,000 | 0 | day 2527, changes 0, bad 0 | pass |
| v1 | 1B | 1,000,000,000 | 1,000,000,000 | 1,000,000,000 | 0 | ticks 17,962,081,500–17,962,083,695; expected 17,962,081,500–17,962,083,714 | pass |
| v4 | 10B | 10,000,000,000 | 10,000,000,000 | 10,000,000,000 | 0 | day 2527, changes 0, bad 0 | pass |
| v1 | 10B | 10,000,000,000 | 10,000,000,000 | 10,000,000,000 | 0 | ticks 17,962,136,000–17,962,174,756; expected 17,962,135,999–17,962,174,780 | pass |

v1 timestamps are 100 ms ticks since the Unix epoch. The measured range
matches the wall-clock window in which the chunks were generated, with no
outlier ticks. v4 samples one UTC day per batch call; every generated ID was
day 2527 and no day transition occurred. The v4 epoch-day 2527 corresponds
to the current UTC day.

### Exact duplicate details

- 100M: compact exact keys sorted in memory.
- 1B: 64 key buckets on E: SSD; each bucket sorted and adjacent duplicates
  counted.
- 10B: 64 raw-ID buckets on G: HDD; each bucket read back, sorted, and
  adjacent duplicates counted. The 10B check reads the actual disk output,
  not a reconstructed value.

## Generation speed over time

Five equal bins per run, generation-only throughput. For 10B the first row is
the disk run (contaminated by writeback); the clean row has no disk.

| Run | 0–20% | 20–40% | 40–60% | 60–80% | 80–100% |
|---|---:|---:|---:|---:|---:|
| 100M v4 | 439.6 | 456.6 | 432.7 | 428.5 | 441.2 |
| 100M v1 | 324.0 | 298.1 | 311.9 | 344.7 | 293.0 |
| 1B v4 | 420.8 | 425.2 | 457.8 | 431.4 | 430.1 |
| 1B v1 | 318.7 | 327.8 | 322.8 | 319.3 | 317.9 |
| 10B v4 (disk) | 449.8 | 460.9 | 447.3 | 473.2 | 457.2 |
| 10B v1 (disk) | 43.5 | 94.4 | 142.0 | 164.7 | 197.4 |
| 10B v4 (clean) | 357.9 | 363.4 | 360.4 | 375.0 | 381.0 |
| 10B v1 (clean) | 256.8 | 255.4 | 257.0 | 256.6 | 261.9 |

The clean runs are flat. The 10B v1 disk run warms up from 43.5M/s to
197.4M/s because the generation loop is competing with OS writeback of the
previous 256 MB chunks. The pipeline throughput also improves over that run
from 1.95M/s to 3.14M/s as the writeback backlog drains. The 10B v4 disk run
stays flat at about 5.3–5.4M IDs/s pipeline.

## Observations

- Clean generation-only throughput is about **370M IDs/s v4** and
  **255M IDs/s v1**, roughly 1.44x in favor of v4. It is stable across
  100M, 1B, and 10B.
- The pipeline is dominated by decode and output I/O, not generation:
  100M 9.86/6.67M IDs/s, 1B 7.68/4.52M IDs/s, 10B 5.38/2.58M IDs/s.
- End-to-end verification is expensive at 10B: 3,202s (v4) and 3,355s (v1),
  and peak memory reaches 6.7GB and 10.0GB. Exact sorting of 64 buckets is
  what makes the check exact; it is not free.
- The 10B v4 disk run wrote 210GB and completed in 84m19s. The v1 run wrote
  320GB and completed in 120m34s.
- Effective pipeline rate for the 10B disk runs (decode + flush, not just
  `_into`) is about 114MB/s for v4 and 85MB/s for v1. The HDD is the
  bottleneck; the generation window is short relative to the I/O and
  verification windows.
- The 1B v4 end-to-end rate falls from about 9.0M/s to 6.4M/s in the last
  two bins while generation stays flat. That is key-bucket writeback on E:,
  not a generation slowdown.
- 100M and 1B generation CPU use is 71–81% of the 12-logical-CPU machine.
  The total CPU percentage is lower because validation is mostly one core
  and the 10B tests wait on the HDD.

## Caveats

- This is a shared desktop host. One process and one sample per test was used
  per the shortened plan, so these are not confidence intervals. Re-running
  on an idle host can move absolute throughput by tens of percent.
- 10B v1's generation number from the disk run is contaminated by HDD
  writeback; use the clean generation-only table for the intrinsic rate.
- The 1B key buckets were on E: NVMe; the 10B raw buckets were on G: HDD.
  Do not compare their end-to-end rates as if they used the same storage.
- Raw bucket files and compact key files were deleted after verification;
  only summaries and per-chunk CSVs remain.
- `RAILID_MAX_WORKERS` was unset. The library used its affinity/cgroup cap;
  the host exposed 12 logical CPUs.
