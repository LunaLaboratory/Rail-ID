# Randomness, encoding, parallelism, cache, and duplicate checks (2026-12-02)

OS-only. TPM excluded. Host: Ryzen 5 8500G, Windows 11 (Rust/Node native),
WSL2 (Go/WASI where noted). `ns/ID` is per ID. `MB/s` is encoded bytes per
second (21 for v4, 32 for v1). Measurements are medians of 5 runs after two
warmups. Rust and Node use full LTO (`lto = "fat"`, one codegen unit) so the
core comparison matches the Node addon; the default-release notes appear at
the end.

## 1. Randomness vs encoding (1M, serial)

The component benchmarks call `SystemRandomSource::fill_os` for 13 bytes (v4)
or 19 bytes (v1), and separately construct and encode precomputed random
fields without touching the CSPRNG. The full row is the real batch API with
`RAILID_MAX_WORKERS=1`.

| Component | v4-126 ns/ID | v4 MB/s | v1-192 ns/ID | v1 MB/s |
|---|---:|---:|---:|---:|
| Random acquisition only | 2.68 | 4845 | 3.58 | 5300 |
| `from_parts` + encode only | 7.82 | 2685 | 5.83 | 5491 |
| Full batch, serial | 7.55 | 2783 | 13.43 | 2384 |

The rows are not strictly additive: the encode-only loop writes a large
buffer and includes extra bounds/copy work, while the full batch samples the
day once and inlines the per-ID path. The useful conclusion is that OS
randomness is a material but minority cost: roughly **2.7 ns/ID for v4** and
**3.6 ns/ID for v1** in the fat-LTO build. For v4 serial generation, randomness
is around a third of the total per-ID cost; encoding and packing dominate.
The v1 full path is higher than random+encode because it also performs the
150-bit extraction and tick check per ID.

On the default (non-LTO) profile the same components are about 5.0 ns (v4
random), 15.9 ns (v4 encode), 21.3 ns (v4 serial full); 5.9 ns (v1 random),
22.5 ns (v1 encode), 18.1 ns (v1 serial full). The full-batch API remains the
only fair end-to-end number.

## 2. Parallel vs single-thread (1M IDs and sizes)

Single-thread baseline was forced with `RAILID_MAX_WORKERS=1` in a separate
process; this now applies to both v1 and v4. Parallel rows use the default
worker policy (64K gate for v4; v1 uses `bulk_worker_count`).

### v4-126, Rust fat LTO (`_into`)

| IDs | Serial ns/ID | Parallel ns/ID | Speedup | Parallel MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 11.11 | 7.32 | 1.52x | 2867 |
| 32,768 | 7.60 | 7.41 | 1.03x | 2834 |
| 65,536 | 7.49 | 6.31 | 1.19x | 3330 |
| 131,072 | 7.57 | 4.81 | 1.57x | 4368 |
| 1,000,000 | 7.55 | 2.52 | **3.00x** | 8342 |

The 4K/32K rows are below the 64K parallel gate; their small differences are
call-overhead noise. The real gains begin at 64K and reach 3x at 1M.

### v4-126, Node.js (`*Into`)

| IDs | Serial ns/ID | Parallel ns/ID | Speedup | Parallel MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 14.67 | 10.21 | 1.44x | 2058 |
| 32,768 | 7.99 | 10.17 | 0.79x | 2066 |
| 65,536 | 7.59 | 8.14 | 0.93x | 2579 |
| 131,072 | 8.86 | 5.83 | 1.52x | 3605 |
| 1,000,000 | 7.62 | 2.98 | **2.56x** | 7041 |

Node's 32K/64K rows are at the threshold; the worker start cost cancels the
gain. At 128K and 1M the parallel path wins clearly. Node's 1M `*Into` is
slightly faster than Rust's in this run because the addon is already fat-LTO
and the Buffer is external.

### v1-192, Rust fat LTO (`_into`)

| IDs | Serial ns/ID | Parallel ns/ID | Speedup | Parallel MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 19.80 | 13.18 | 1.50x | 2427 |
| 32,768 | 13.06 | 13.91 | 0.94x | 2300 |
| 65,536 | 13.48 | 10.18 | 1.32x | 3145 |
| 131,072 | 12.99 | 6.58 | 1.97x | 4862 |
| 1,000,000 | 13.43 | 3.91 | **3.43x** | 8180 |

### v1-192, Node.js (`generateManyEncoded`)

| IDs | Serial ns/ID | Parallel ns/ID | Speedup | Parallel MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 31.86 | 23.19 | 1.37x | 1380 |
| 32,768 | 32.09 | 21.00 | 1.53x | 1524 |
| 65,536 | 22.74 | 14.90 | 1.53x | 2147 |
| 131,072 | 22.65 | 9.28 | 2.44x | 3449 |
| 1,000,000 | 24.03 | 6.00 | **4.01x** | 5333 |

Node v1 has more per-ID N-API/batch overhead than Rust, but parallel scaling
is stronger at 1M. The v1 worker count now also honors
`RAILID_MAX_WORKERS`, affinity, and cgroup limits.

WASI remains serial (`available_parallelism == 1`); its 1M results were
33.95 ns/ID (`_into`, v4) and 55.18 ns/ID (`_into`, v1) in the multi-language
run, so no parallel comparison applies.

## 3. Batch size and cache/memory effects

Output sizes: 4K = 84 KiB (v4), 32K = 672 KiB, 64K = 1.34 MiB, 128K = 2.75 MiB,
1M = 21 MiB (32 MiB for v1). The 1M buffers exceed the 16 MiB L3 on this host.

| IDs | v4 Rust ns/ID | v4 Node ns/ID | v4 Rust MB/s | v4 Node MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 7.32 | 10.21 | 2867 | 2058 |
| 32,768 | 7.41 | 10.17 | 2834 | 2066 |
| 65,536 | 6.31 | 8.14 | 3330 | 2579 |
| 131,072 | 4.81 | 5.83 | 4368 | 3605 |
| 1,000,000 | 2.52 | 2.98 | 8342 | 7041 |

Parallel throughput improves as the batch grows even beyond L3, because the
fixed thread-start cost is amortized and the workers spread the write traffic.
The 1M path is memory-write bound (8.3 GB/s payload for Rust v4, 7.0 GB/s for
Node v4), not cache-resident. The 4K–128K rows fit in L2/L3 individually but
are dominated by per-call/thread overhead. For v1 the same trend applies:
Rust 4K 13.18 → 1M 3.91 ns/ID; Node 23.19 → 6.00 ns/ID.

## 4. Duplicate check (1,000,000 IDs)

Generated with the parallel OS-only `_into` paths in Rust, then decoded every
21/32-byte segment and inserted into a `HashSet`.

| Format | Unique | Duplicates | Wrong day |
|---|---:|---:|---:|
| v4-126 | 1,000,000 | **0** | 0 |
| v1-192 | 1,000,000 | **0** | — |

v4 used 102 random bits per day; v1 used 150 random bits per 100 ms tick. The
observed zero duplicates is expected (birthday probability is negligible).
The test also confirms all v4 segments in the batch carry the same sampled UTC
day.

## 5. Does `_into` include randomness?

Yes.

- v4: `generate_many_encoded_into` → `fill_encoded` → `fill_os_encoded`/
  `fill_os_segment` → `SystemRandomSource::fill_os(&mut [u8; 13])` per ID →
  `Id126::from_parts` → `encode_array`.
- v1: `generate_many_encoded_into` → `fill_os_encoded_batch` →
  `OsBitReader::next_150()` (bounded `getrandom` buffer) per ID →
  `RailId::from_parts` → `encode_into`.

The 222M IDs/s (v4) and 187M IDs/s (v1) rows in the multi-language report are
**default-release parallel** results, so they include RNG acquisition,
packing, encoding, and writing the output. The fat-LTO parallel numbers here
are 397M IDs/s (v4) and 256M IDs/s (v1); the difference is the build profile.
The component table shows the RNG contribution directly.
