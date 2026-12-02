# Randomness, encoding, parallelism, cache, and duplicate checks (2026-12-02)

OS-only. TPM excluded. Host: Ryzen 5 8500G (6C/12T, 16 MiB L3), Windows 11
(Rust/Node native), WSL2 (Go/WASI where noted). `ns/ID` is per ID. `MB/s` is
encoded bytes per second (21 for v4, 32 for v1). Each row is the median of
three separate processes, and each process reports the median of five warmed
samples. Rust and Node use full LTO (`lto = "fat"`, one codegen unit) so the
core comparison matches the Node addon; default-release notes appear at the
end.

## 1. Randomness vs encoding (1M, serial)

The component benchmarks call `SystemRandomSource::fill_os` for 13 bytes (v4)
or 19 bytes (v1), and separately construct and encode precomputed random
fields without touching the CSPRNG. The full row is the real batch API with
`RAILID_MAX_WORKERS=1`.

| Component | v4-126 ns/ID | v4 MB/s | v1-192 ns/ID | v1 MB/s |
|---|---:|---:|---:|---:|
| Random acquisition only | 2.67 | 4869 | 3.58 | 5307 |
| `from_parts` + encode only | 7.68 | 2734 | 5.63 | 5684 |
| Full batch, serial | 7.59 | 2767 | 13.37 | 2393 |

The rows are not strictly additive: the encode-only loop writes a large
buffer and includes extra bounds/copy work, while the full batch samples the
day once and inlines the per-ID path. The useful conclusion is that OS
randomness is a material but minority cost: roughly **2.7 ns/ID for v4** and
**3.6 ns/ID for v1** in the fat-LTO build. For v4 serial generation, randomness
is about 35% of the total per-ID cost (2.67 / 7.59); encoding and packing
dominate. The v1 full path is higher than random+encode because it also
performs the 150-bit extraction and tick check per ID.

On the default (non-LTO) profile the same components were about 5.0 ns (v4
random), 15.9 ns (v4 encode), 21.3 ns (v4 serial full); 5.9 ns (v1 random),
22.5 ns (v1 encode), 18.1 ns (v1 serial full). The full-batch API remains the
only fair end-to-end number.

## 2. Parallel vs single-thread (1M IDs and sizes)

Single-thread baseline was forced with `RAILID_MAX_WORKERS=1` in a separate
process; this now applies to both v1 and v4. The v4 parallel gate is 64K IDs;
v1 splits at `BULK_MIN_IDS_PER_WORKER` (4K IDs per worker), so its 32K row can
already use workers. Rows marked `serial` are below the gate; no parallel
speedup applies there.

### v4-126, Rust fat LTO (`_into`)

| IDs | Serial ns/ID | Worker ns/ID | Speedup | Worker MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 11.01 | serial | — | — |
| 32,768 | 7.71 | serial | — | — |
| 65,536 | 7.51 | 6.07 | 1.24x | 3460 |
| 131,072 | 7.55 | 4.59 | 1.64x | 4575 |
| 1,000,000 | 7.59 | 2.85 | **2.66x** | 7368 |

### v4-126, Node.js (`*Into`)

| IDs | Serial ns/ID | Worker ns/ID | Speedup | Worker MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 10.91 | serial | — | — |
| 32,768 | 8.37 | serial | — | — |
| 65,536 | 9.70 | 8.57 | 1.13x | 2450 |
| 131,072 | 7.64 | 5.76 | 1.33x | 3646 |
| 1,000,000 | 7.77 | 2.71 | **2.87x** | 7749 |

### v1-192, Rust fat LTO (`_into`)

| IDs | Serial ns/ID | Worker ns/ID | Speedup | Worker MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 19.73 | serial | — | — |
| 32,768 | 13.15 | 13.93 | 0.94x | 2297 |
| 65,536 | 13.34 | 9.32 | 1.43x | 3433 |
| 131,072 | 13.17 | 6.05 | 2.18x | 5289 |
| 1,000,000 | 13.37 | 3.79 | **3.53x** | 8443 |

### v1-192, Node.js (`generateManyEncoded`)

| IDs | Serial ns/ID | Worker ns/ID | Speedup | Worker MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 24.98 | serial | — | — |
| 32,768 | 26.38 | 20.87 | 1.26x | 1533 |
| 65,536 | 24.23 | 15.92 | 1.52x | 2010 |
| 131,072 | 24.08 | 9.58 | 2.51x | 3340 |
| 1,000,000 | 24.43 | 5.70 | **4.29x** | 5611 |

The v1 32K Rust row is slower with workers: eight workers start, but the chunk
is small enough that startup and join cost dominate. From 64K upward the
parallel path wins clearly. Node v1 has more per-ID N-API/batch overhead than
Rust, but parallel scaling is stronger at 1M. The v1 worker count now also
honors `RAILID_MAX_WORKERS`, affinity, and cgroup limits.

WASI remains serial (`available_parallelism == 1`); its 1M results were
33.95 ns/ID (`_into`, v4) and 55.18 ns/ID (`_into`, v1) in the multi-language
run, so no parallel comparison applies.

## 3. Batch size and cache/memory effects

Output sizes: 4K = 84 KiB (v4), 32K = 672 KiB, 64K = 1.34 MiB, 128K = 2.75 MiB,
1M = 21 MiB (32 MiB for v1). The 1M buffers exceed the 16 MiB L3 on this host.

| IDs | v4 Rust ns/ID | v4 Node ns/ID | v4 Rust MB/s | v4 Node MB/s |
|---:|---:|---:|---:|---:|
| 4,096 | 11.01 | 10.91 | 1907 | 1925 |
| 32,768 | 7.71 | 8.37 | 2724 | 2509 |
| 65,536 | 6.07 | 8.57 | 3460 | 2450 |
| 131,072 | 4.59 | 5.76 | 4575 | 3646 |
| 1,000,000 | 2.85 | 2.71 | 7368 | 7749 |

The 4K and 32K v4 rows are serial (below the 64K gate), so they mostly measure
call overhead and are the noisiest rows in this table. From 64K upward,
throughput improves as the batch grows even beyond L3, because the fixed
thread-start cost is amortized and the workers spread the write traffic. The
1M path is memory-write bound (about 7.4 GB/s payload for Rust v4 and 7.7 GB/s
for Node v4), not cache-resident. For v1 the same trend applies above its
worker threshold: Rust 64K 9.32 → 1M 3.79 ns/ID; Node 15.92 → 5.70 ns/ID.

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

The 222M IDs/s (v4) and 187M IDs/s (v1) rows in the multi-language report were
**default-release parallel** results, so they include RNG acquisition,
packing, encoding, and writing the output. The fat-LTO parallel medians here
are 351M IDs/s (v4, 2.85 ns) and 264M IDs/s (v1, 3.79 ns); the difference is
the build profile. The component table shows the RNG contribution directly.
