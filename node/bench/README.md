# Node native benchmark

> Rust is the primary optimization target. The Node binding is maintained for
> compatibility, and this harness is retained for cross-runtime comparisons.
> For native numbers, use [`../../benches/native.rs`](../../benches/native.rs)
> (`cargo bench --bench native`).

Compares the native RailID addon with `uuid` v4 and `nanoid` on the same
Node.js process, and measures multi-thread scaling with `worker_threads`.
It also covers the v2 variable-length formats (`v2.mjs`).

## Prerequisites

- Node.js 22+ for the benchmark dependencies (`nanoid` 6 requires Node 22/24)
- A built `railid` addon in `node/` (`npm run build`)
- `npm install` in this directory

## Single-process benchmark

```bash
cd node/bench
npm install
npm run bench
```

### Raspberry Pi 4 (arm64 Linux)

The npm package ships `railid.linux-arm64-gnu.node`, so the Pi needs no Rust
toolchain. `nanoid` 6 requires Node.js 22 or newer.

```bash
# on the Pi, from a checkout or an unpacked npm tarball with bench/ alongside index.js
cd node/bench
npm install
node bench.mjs > results/YYYYMMDD-rpi4-arm64-native-vs-uuid-nanoid.md
node multithread.mjs > results/YYYYMMDD-rpi4-arm64-multithread-scaling.md
```

For comparable numbers, fix the CPU governor and let the board cool down:

```bash
echo performance | sudo tee /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor
vcgencmd measure_temp
```

The multithread harness includes 6, 8 and 12 workers; on a 4-core Pi 4 those
rows measure oversubscription, not additional parallelism.

Write a result file:

```bash
npm run bench > results/YYYYMMDD-host-native-vs-uuid-nanoid.md
```

On Windows PowerShell, `>` writes UTF-16; use `cmd /c "npm run bench > results\..."` or convert the file to UTF-8 afterward.

## v2 format benchmark

```bash
npm run bench:v2 > results/YYYYMMDD-host-v2-presets.md
```

`v2.mjs` generates one ID per iteration through the OS-only profile
(`@neko-makura/railid/no-tpm`) for every preset plus a few forced custom
formats. It times the full public wrapper call, so format-cache lookup and
warning dispatch are included.

The force rows normally emit a warning on every generation. The harness
replaces `process.emitWarning` with a no-op so stderr does not dominate the
measurement. Warning dispatch still runs per call; the native warning list is
built once and cached.

| Format | Bits | Timestamp | Encoded | Random |
|---|---:|---|---:|---:|
| v1 (reference) | 192 | 100 ms / 42 | 32 | 150 |
| B32 | 32 | none | 6 | 32 |
| B64 | 64 | none | 11 | 64 |
| B126 | 126 | none | 21 | 126 |
| B192 | 192 | 100 ms / 44 | 32 | 148 |
| B256 | 256 | 10 ms / 48 | 43 | 208 |
| B512 | 512 | 1 ms / 52 | 86 | 460 |
| B1024 (force) | 1024 | 0.1 ms / 64 | 171 | 960 |

Windows x64 (Ryzen 5 8500G, Node.js 24.19.0, 2026-11-29 after the Tier 2
optimization):

| Workload | Median/ID | Throughput |
|---|---:|---:|
| v1 OS-only | 110.70 ns | 9.03 Mops/s |
| B32 | 74.21 ns | 13.47 Mops/s |
| B64 | 86.80 ns | 11.52 Mops/s |
| B126 | 96.16 ns | 10.40 Mops/s |
| B192 | 139.14 ns | 7.19 Mops/s |
| B256 | 153.42 ns | 6.52 Mops/s |
| B512 | 189.37 ns | 5.28 Mops/s |

An interleaved A/B run put v2 B32 at 1.49x v1 throughput. Tier 1 (zero-argument
entry points and in-place entropy) put B32 at 120.70 ns / 8.28 Mops/s; Tier 2
removes the `Id` and `EncodedId` construction for presets and encodes into a
const-sized stack buffer.

Force/custom path (Windows x64, 2026-11-29):

| Workload | Before | After |
|---|---:|---:|
| B192, no timestamp | 485.37 ns | 204.83 ns |
| B128, no timestamp | 472.94 ns | 200.01 ns |
| B192, 1 s / 40 | 561.00 ns | 254.25 ns |
| B1024, 0.1 ms / 64 | 649.70 ns | 391.31 ns |

The custom path now packs the whole descriptor into one N-API integer, uses a
numeric cache key instead of `args.join('|')`, and avoids spreading the
arguments array into the native call. Forced formats still validate the format
and emit their warnings on every call.

Raspberry Pi 4 (Cortex-A72, Node.js 22.22.1, 2026-11-29 after Tier 2 and the
force path, `ondemand` governor, 34.1-39.9 °C):

| Workload | Median/ID | Throughput |
|---|---:|---:|
| v1 OS-only | 967.22 ns | 1.03 Mops/s |
| B32 | 783.19 ns | 1.28 Mops/s |
| B64 | 820.01 ns | 1.22 Mops/s |
| B126 | 977.13 ns | 1.02 Mops/s |
| B192 | 1.28 us | 782.19 kops/s |
| B256 | 1.40 us | 712.86 kops/s |
| B512 | 2.06 us | 485.99 kops/s |
| B192, no timestamp (force) | 1.97 us | 508.09 kops/s |
| B128, no timestamp (force) | 1.80 us | 556.50 kops/s |
| B192, 1 s / 40 (force) | 2.22 us | 450.93 kops/s |
| B1024, 0.1 ms / 64 (force) | 4.16 us | 240.30 kops/s |

B32 is 1.24x v1 in the same run. The pre-Tier-2 Raspberry Pi force rows were
4.66, 4.33, 5.32, and 6.82 us; the v1 baseline was also 17% faster in that
earlier run, so the 2.2x force improvement is well beyond run-to-run drift.

Encode grouping (2.0.2, 2026-11-29):

A native A/B run against the 2.0.1 addon in the same Windows process, with
alternating order:

| Format | Change |
|---|---:|
| B192 | -5.4% |
| B256 | -9.6% |
| B512 | -12.0% |
| B1024 (force) | -20.2% |

B32 and B64 stay on the accumulator path and are unchanged. The full
`v2.mjs` run is in
[`results/20261129-windows-amd64-v2-encode-groups.md`](results/20261129-windows-amd64-v2-encode-groups.md).

Raspberry Pi 4 (32.6-39.9 °C):

| Workload | Before | After |
|---|---:|---:|
| B192 | 1.28 us | 1.05 us |
| B256 | 1.40 us | 1.16 us |
| B512 | 2.06 us | 1.64 us |
| B1024 (force) | 4.16 us | 3.37 us |

The v1 baseline was 8% faster in the new run, so the 18-20% reductions on the
larger formats are beyond run-to-run drift. B32 is 652 ns (1.35x v1) and the
RPi results are in
[`results/20261129-rpi4-arm64-v2-encode-groups.md`](results/20261129-rpi4-arm64-v2-encode-groups.md).

OS-only presets take a zero-argument N-API entry point and a const-sized
encoding path, so no per-ID format object, `Id`, or `EncodedId` is built.
Forced formats still validate the format and dispatch warnings on every call.

## Multi-thread benchmark

```bash
node multithread.mjs > results/YYYYMMDD-host-multithread-scaling.md
```

Worker counts: 1, 2, 4, 6, 8, 12. Worker startup and teardown are excluded
from the timed rounds; message dispatch is included.

The worker binds its generator once at startup and keeps the hot loop outside
the message handler's `try` block. Selecting the generator per iteration inside
a `try`/`catch` cost about 500 ns per native RailID call on arm64 and
understated the multi-thread RailID rows.

Raspberry Pi 4 (arm64):

- 2026-11-29, encode grouping (2.0.2):
  - [`results/20261129-rpi4-arm64-v2-encode-groups.md`](results/20261129-rpi4-arm64-v2-encode-groups.md)
  - [`results/20261129-rpi4-arm64-native-vs-uuid-nanoid-encode-groups.md`](results/20261129-rpi4-arm64-native-vs-uuid-nanoid-encode-groups.md)
- 2026-11-29, Tier 2 + force:
  - [`results/20261129-rpi4-arm64-v2-presets-t2-force.md`](results/20261129-rpi4-arm64-v2-presets-t2-force.md)
  - [`results/20261129-rpi4-arm64-native-vs-uuid-nanoid-t2-force.md`](results/20261129-rpi4-arm64-native-vs-uuid-nanoid-t2-force.md)
- 2026-11-28, v2:
  - [`results/20261128-rpi4-arm64-v2-presets.md`](results/20261128-rpi4-arm64-v2-presets.md)
  - [`results/20261128-rpi4-arm64-multithread-scaling-v2.md`](results/20261128-rpi4-arm64-multithread-scaling-v2.md)
  - [`results/20261128-rpi4-arm64-native-vs-uuid-nanoid-after-hardening.md`](results/20261128-rpi4-arm64-native-vs-uuid-nanoid-after-hardening.md)
- 2026-11-27:
  - [`results/20261127-rpi4-arm64-native-vs-uuid-nanoid.md`](results/20261127-rpi4-arm64-native-vs-uuid-nanoid.md)
  - [`results/20261127-rpi4-arm64-multithread-scaling.md`](results/20261127-rpi4-arm64-multithread-scaling.md)

Raspberry Pi 4 Model B Rev 1.5 (4 GB), Ubuntu 26.04.1, Cortex-A72 at 1.8 GHz,
Node.js 22.22.1, `ondemand` governor, 34-40 °C during the 2026-11-29 run.

Reported external host (Windows 11, Intel Core i5-1235U, Node.js 24.18.0):

- [`results/20261129-windows-i5-1235u-report.md`](results/20261129-windows-i5-1235u-report.md)  Econsolidated report and v2 caveats
- [`results/20261129-windows-i5-1235u-native-vs-uuid-nanoid.md`](results/20261129-windows-i5-1235u-native-vs-uuid-nanoid.md)
- [`results/20261129-windows-i5-1235u-multithread-scaling-summary.md`](results/20261129-windows-i5-1235u-multithread-scaling-summary.md)

This is a 15 W mobile CPU (2 P-cores + 8 E-cores). RailID OS-only measured
507.88 ns single and 57.02 ns in the encoded batch (async: 46.40 ns); the
TPM row was 10.59 ms. OS-only multi-thread scaling was 8.43x at 12 workers.
The NanoID single-process row (476.77 ns) is much slower than its 1-worker
multi-thread row (97.99 ns), so treat that single row as load-sensitive.

Latest local results (v2, Windows x64):

- [`results/20261129-windows-amd64-v2-encode-groups.md`](results/20261129-windows-amd64-v2-encode-groups.md)  E2.0.2 encode grouping
- [`results/20261129-windows-amd64-v2-presets-force.md`](results/20261129-windows-amd64-v2-presets-force.md)  Eforce path
- [`results/20261129-windows-amd64-v2-presets-t2.md`](results/20261129-windows-amd64-v2-presets-t2.md)  Eafter Tier 2
- [`results/20261129-windows-amd64-v2-presets-t1.md`](results/20261129-windows-amd64-v2-presets-t1.md)  Eafter Tier 1
- [`results/20261128-windows-amd64-v2-presets.md`](results/20261128-windows-amd64-v2-presets.md)
- [`results/20261128-windows-amd64-multithread-scaling-v2.md`](results/20261128-windows-amd64-multithread-scaling-v2.md)
- [`results/20261128-windows-amd64-native-vs-uuid-nanoid-after-hardening.md`](results/20261128-windows-amd64-native-vs-uuid-nanoid-after-hardening.md)

Latest v1 results (2026-11-27):

- [`results/20261130-windows-amd64-v1-baseline.md`](results/20261130-windows-amd64-v1-baseline.md)  Ecurrent v1 baseline before the next optimization round
- [`results/20261127-windows-amd64-native-vs-uuid-nanoid-final.md`](results/20261127-windows-amd64-native-vs-uuid-nanoid-final.md)
- [`results/20261127-windows-amd64-multithread-scaling-final.md`](results/20261127-windows-amd64-multithread-scaling-final.md)
- [`results/20261127-windows-amd64-batch-comparison-final.md`](results/20261127-windows-amd64-batch-comparison-final.md)
- [`results/20261127-windows-amd64-nanoid-analysis.md`](results/20261127-windows-amd64-nanoid-analysis.md)  Ecomponent cost breakdown

Previous run after Latin-1 N-API strings:

- [`results/20261127-windows-amd64-native-vs-uuid-nanoid-latin1.md`](results/20261127-windows-amd64-native-vs-uuid-nanoid-latin1.md)
- [`results/20261127-windows-amd64-multithread-scaling-latin1.md`](results/20261127-windows-amd64-multithread-scaling-latin1.md)
- [`results/20261127-windows-amd64-batch-comparison-latin1.md`](results/20261127-windows-amd64-batch-comparison-latin1.md)

Previous run after OS pool / timestamp cache / Buffer API:

- [`results/20261127-windows-amd64-native-vs-uuid-nanoid-optimized.md`](results/20261127-windows-amd64-native-vs-uuid-nanoid-optimized.md)
- [`results/20261127-windows-amd64-multithread-scaling-optimized.md`](results/20261127-windows-amd64-multithread-scaling-optimized.md)
- [`results/20261127-windows-amd64-batch-comparison-optimized.md`](results/20261127-windows-amd64-batch-comparison-optimized.md)
- [`results/20261127-windows-amd64-nanoid-analysis.md`](results/20261127-windows-amd64-nanoid-analysis.md)  Ecomponent cost breakdown

Previous clean run before these optimizations:

- [`results/20261127-windows-amd64-native-vs-uuid-nanoid-clean.md`](results/20261127-windows-amd64-native-vs-uuid-nanoid-clean.md)
- [`results/20261127-windows-amd64-multithread-scaling-clean.md`](results/20261127-windows-amd64-multithread-scaling-clean.md)
- [`results/20261127-windows-amd64-batch-comparison.md`](results/20261127-windows-amd64-batch-comparison.md)

Earlier runs under background load are kept for comparison:

- [`results/20261127-windows-amd64-native-vs-uuid-nanoid.md`](results/20261127-windows-amd64-native-vs-uuid-nanoid.md)
- [`results/20261127-windows-amd64-multithread-scaling.md`](results/20261127-windows-amd64-multithread-scaling.md)

## Method

- Every string result is written into a fixed ASCII buffer before the timer
  stops, so V8 cannot skip materialization.
- Single-ID rows use 200,000 iterations per sample, 7 samples, and 3 warmups.
- The TPM row uses 100 iterations per sample, 5 samples, and 2 warmups.
- Batch rows generate 1,000,000 IDs per sample and scan every 32-byte boundary.
- v2 rows use the same single-ID loop through the public wrapper and the OS-only
  profile; format-cache lookup is included.
- Multi-thread rows use 1,000,000 IDs per round, 5 samples, and 2 warmups.
- Throughput is `1 / median per-ID time`.

## Why NanoID is fast single-threaded

NanoID 6 amortizes randomness:

- `crypto.getRandomValues` fills a pool of up to 32 KiB, not one call per ID.
- The default 64-character alphabet is a power of two, so it uses a bitmask and
  needs no rejection sampling.
- It pre-converts the pool to a Latin-1 string and returns IDs with
  `substring`, avoiding per-character concatenation.
- It has no timestamp, TPM round-trip, XOR, or bit-packing step.
- It outputs 21 characters (about 126 random bits), versus RailID's 32.

`uuid` 14.0.3 uses Node's `crypto.randomUUID` per call, which is fast but not
pooled; that explains much of the UUID/NanoID gap in this benchmark.

## Single-process results

Latest run (2026-11-30):

| Workload | Median/ID | Throughput |
|---|---:|---:|
| UUIDv4 (uuid) | 309.64 ns | 3.23 Mops/s |
| NanoID 21 | 88.20 ns | 11.34 Mops/s |
| RailID OS-only string | 78.19 ns | 12.79 Mops/s |
| RailID OS-only Buffer | 643.69 ns | 1.55 Mops/s |
| RailID TPM string | 4.89 ms | 204.61 ops/s |
| RailID OS-only encoded batch | 10.60 ns | 94.34 Mops/s |
| RailID OS-only encoded batch async | 14.31 ns | 69.87 Mops/s |

The single-ID Buffer call allocates a Node Buffer per call and is therefore
slower than the string path; use the batch APIs for throughput.

The v1 fast path and the core-isolation measurement method are documented in
[`results/20261130-windows-amd64-v1-optimized.md`](results/20261130-windows-amd64-v1-optimized.md).
The final Node run after the encoder and clock work is
[`results/20261130-windows-amd64-node-final.md`](results/20261130-windows-amd64-node-final.md).

## Multi-thread results

On the reference 6-core / 12-thread Ryzen 5 8500G (latest run):

| Workload | 1 worker | 12 workers | Scaling |
|---|---:|---:|---:|
| NanoID 21 | 6.07 Mops/s | 34.57 Mops/s | 5.69x |
| UUIDv4 (uuid) | 1.42 Mops/s | 7.44 Mops/s | 5.24x |
| RailID OS-only (v1) | 3.75 Mops/s | 26.46 Mops/s | 7.06x |
| RailID v2 B192 | 1.99 Mops/s | 14.74 Mops/s | 7.41x |

On the 4-core Raspberry Pi 4:

| Workload | 1 worker | 4 workers | Scaling |
|---|---:|---:|---:|
| NanoID 21 | 1.29 Mops/s | 4.33 Mops/s | 3.36x |
| UUIDv4 (uuid) | 428 kops/s | 1.27 Mops/s | 2.95x |
| RailID OS-only (v1) | 1.26 Mops/s | 4.86 Mops/s | 3.87x |
| RailID v2 B192 | 562 kops/s | 2.20 Mops/s | 3.91x |

NanoID scales to about 5.7x on this 6-core / 12-thread host; the remaining
gap is scheduler, message dispatch, and GC overhead. Each worker has its own NanoID
pool. RailID OS-only parallel throughput is lower than NanoID's because the
single-ID API reads the OS CSPRNG per ID and includes the v2 timestamp,
monotonic floor, and bit-packing work; use RailID's bulk APIs for higher
throughput. The v1 and v2 single-ID rows scale slightly better than NanoID here
because each call spends more time outside the shared JS heap.

## Cost breakdown

`nanoid-analysis.mjs` isolates the expensive parts:

| Operation | Median |
|---|---:|
| `crypto.randomUUID` `.length` only | 37.83 ns |
| `crypto.randomUUID` forced copy | 249.99 ns |
| `uuid.v4` `.length` only | 56.09 ns |
| `uuid.v4` forced copy | 302.85 ns |
| `nanoid` `.length` only | 34.80 ns |
| `nanoid` forced copy | 93.40 ns |
| RailID OS-only `.length` only | 179.41 ns |
| RailID OS-only forced copy | 213.25 ns |
| `crypto.getRandomValues(21)` per call | 1,132.27 ns |
| prebuilt pool substring + copy | 53.89 ns |
| 32 KiB pool refill | 39,500 ns (25.32 ns/ID at 1,560 IDs) |

This shows the two NanoID advantages:

1. **RNG call amortization.** A per-call `getRandomValues(21)` is ~1.1 us on this
   host, while a 32 KiB pool refill costs ~39.5 us and covers ~1,560 IDs
   (25.3 ns/ID).
2. **Cheap string materialization.** NanoID copies in ~93 ns; UUID takes
   ~303 ns when its result is forced into a buffer. `crypto.randomUUID` alone
   is only ~38 ns when V8 can leave it as a lazy/rope string, but forcing the
   content exposes the flattening cost.

NanoID's multi-thread scaling is similarly simple: each worker gets its own
pool and there is no shared state. The workload is CPU-bound after the refill,
so it scales until physical cores and memory bandwidth saturate.

## Batch comparison

NanoID and UUIDv4 do not have a bulk API, so their batch rows are JavaScript
loops. The RailID row is one N-API call returning a contiguous Buffer. All rows
include content consumption inside the timed region.

| Workload | N | Median/ID | Throughput |
|---|---:|---:|---:|
| NanoID 21 string array | 100,000 | 135.83 ns | 7.36 Mops/s |
| NanoID 21 packed Buffer | 1,000,000 | 88.77 ns | 11.26 Mops/s |
| NanoID 32 packed Buffer | 1,000,000 | 114.10 ns | 8.76 Mops/s |
| UUIDv4 string array | 100,000 | 556.72 ns | 1.80 Mops/s |
| UUIDv4 packed Buffer | 1,000,000 | 315.54 ns | 3.17 Mops/s |
| RailID OS-only string array | 100,000 | 129.22 ns | 7.74 Mops/s |
| RailID OS-only encoded batch | 1,000,000 | 11.00 ns | 90.94 Mops/s |

Interpretation:

- For **JS string arrays**, RailID is now about 1.05x faster than NanoID in
  this run, and UUIDv4 is much slower.
- For **flat buffers**, RailID's encoded batch is about 8.1x faster than a
  NanoID 21-byte packed loop, but it is a single native batch call, not a
  per-ID JS API.
- NanoID 32 (192 bits) is slower than NanoID 21 (126 bits), as expected.

Batch encoding (2.1.0, 2026-11-29): the v1 batch path now writes each
32-character ID directly into the destination buffer instead of copying a
stack `EncodedRailId`. A native A/B with 1,000,000 OS-only IDs measured
11.63 -> 10.44 ns/ID on Windows x64 (about 1.13x).

v2 batch (2.1.0, 2026-11-29): `generateV2ManyEncoded` returns one
contiguous Buffer with a `count * encodedLen` stride. A 1,000,000-ID OS-only
run on the same host measured:

| Format | ns/ID |
|---|---:|
| v1 batch (reference) | 7.58 |
| B32 | 4.22 |
| B192 | 10.47 |
| B256 | 10.37 |
| B512 | 25.91 |

The B192 string array (`generateV2Many`) measured about 104 ns/ID at 200,000
IDs. Preset formats use the const-sized generator and encoder directly,
without constructing `Id` or `EncodedId`; custom formats keep the generic path.
Encoded batches are allocated with `Buffer.allocUnsafe` and fully filled by the
native into path, so no zero pass is needed.

Unreleased preset-batch changes write encoded characters directly into the
destination segment and reuse the value scratch buffer. A/B against 2.1.0:
direct encoding measured B32 -15%, B256 -6%, B512 -7%; buffer reuse measured
B32 -7%, B192 -4%, B512 -6%. B256 was within noise for the second step.

## Caveats

- UUIDv4 (36 chars, 122 random bits), NanoID 21 (about 126 bits), and RailID
  (32 chars, 150 bits) have different output sizes and entropy budgets.
- RailID OS-only is the explicitly degraded profile; TPM is the standard
  hardware profile and is serialized by the device.
- Batch rows use a different API: one native call returns a contiguous encoded
  buffer. They are useful as a throughput reference, not as a direct replacement
  for per-ID UUID/NanoID calls.
- The v2 rows measure the Node wrapper (`generateV2`), not the raw N-API call.
  Presets take the `v2GeneratePreset` fast path; custom/forced formats rebuild
  and validate their format every call.
- v1 and v2 IDs are not byte- or string-compatible. A v1 192-bit ID and a v2
  B192 ID have the same encoded length but different field layouts.
- All numbers are machine-, OS-, Node-, and load-dependent.
