# RailID v5 format comparison (native benchmark)

<!-- Four full `cargo bench --bench native` runs on the same host
     (Windows x86_64, 12 logical CPUs, release + fat LTO). Absolute numbers
     vary with host load; ratios are computed per run and shown as a range.
     Raw output of the last run is included below. -->

## Summary (baseline ns/ID ÷ v5 ns/ID; >1 means v5 is faster)

| Workload | v5 ns/ID (run3 / run4) | Baseline ns/ID (run3 / run4) | Baseline ÷ v5 |
|---|---|---|---|
| v5-192 generate + encode vs generate_os_only + encode_into | 31.0 / 28.7 | 34.9 / 31.1 | 1.09x – 1.12x |
| v5-126 generate + encode vs v4 generate_os_only + encode | 34.8 / 33.8 | 73.2 / 59.4 | 1.75x – 2.11x |
| v5-126 generate + encode vs v2 B126 generate + encode | 34.8 / 33.8 | 80.6 / 93.4 | 2.32x – 2.76x |
| v5-192 encode only vs encode_into (varied input) | 19.6 / 18.5 | 18.7 / 17.7 | 0.95x – 0.96x |
| v5-126 encode only vs v4 encode_into (varied input) | 31.4 / 27.2 | 46.2 / 56.5 | 1.47x – 2.07x |
| v5-126 encode only vs v2 B126 encode (varied input) | 31.4 / 27.2 | 37.5 / 31.9 | 1.17x – 1.20x |
| v5-192 decode vs decode (v1) | 88.4 / 103.5 | 136.7 / 99.7 | 0.96x – 1.55x |
| v5-126 decode vs v4 decode | 68.1 / 91.5 | 72.0 / 69.5 | 0.76x – 1.06x |
| v5-126 decode vs v2 B126 decode | 68.1 / 91.5 | 395.6 / 457.3 | 5.00x – 5.81x |
| v5-192 batch into vs generate_many_encoded_into | 31.1 | 32.6 | 1.05x – 1.05x |
| v5-126 batch into vs generate_many_encoded_into | 29.6 | 32.6 | 1.10x – 1.10x |

## Numbers (ns/ID; three full runs)

| Workload | run2 | run3 | run4 | median ns/ID | run4 Mops/s |
|---|---:|---:|---:|---:|---:|
| generate_os_only | 12.81 | 13.07 | 11.97 | 12.81 | 83.53 |
| generate_os_only + encode_into | 37.29 | 34.85 | 31.15 | 34.85 | 32.10 |
| encode_into (varied input) | 17.87 | 18.74 | 17.67 | 17.87 | 56.59 |
| v5-192 generate_os_only + encode | 31.45 | 31.00 | 28.69 | 31.00 | 34.86 |
| v5-126 generate_os_only + encode | 38.99 | 34.76 | 33.84 | 34.76 | 29.55 |
| v5-192 encode_into | 18.35 | 19.65 | 18.46 | 18.46 | 54.17 |
| v5-126 encode_into | 26.35 | 31.35 | 27.23 | 27.23 | 36.73 |
| v5-192 decode | 100.44 | 88.36 | 103.54 | 100.44 | 9.66 |
| v5-126 decode | 76.24 | 68.13 | 91.54 | 76.24 | 10.92 |
| decode (v1) | 114.02 | 136.70 | 99.66 | 114.02 | 10.03 |
| v4 generate_os_only + encode | 55.90 | 73.25 | 59.36 | 59.36 | 16.85 |
| v4 encode_into (varied input) | 40.84 | 46.21 | 56.49 | 46.21 | 17.70 |
| v4 decode | 71.44 | 72.04 | 69.45 | 71.44 | 14.40 |
| v2 B126 generate + encode | 119.63 | 80.58 | 93.40 | 93.40 | 10.71 |
| v2 B126 encode (varied input) | 47.66 | 37.53 | 31.90 | 37.53 | 31.34 |
| v2 B126 decode | 486.19 | 395.57 | 457.26 | 457.26 | 2.19 |
| generate_many_encoded_batch | 68.05 | 38.51 | 66.35 | 66.35 | 15.07 |
| generate_many_encoded_into | 61.70 | 27.37 | 32.64 | 32.64 | 30.63 |
| v5-192 generate_many_encoded_into | - | - | 31.12 | 31.12 | 32.14 |
| v5-126 generate_many_encoded_into | - | - | 29.59 | 29.59 | 33.79 |

## Interpretation

- v5-192 generation + encoding is modestly faster than v1 (no clock read);
  encode-only throughput is essentially the same because both use the shared codec.
- v5-126 is faster than v4 and v2 `B126` because it needs no timestamp or format
  object and uses the same shared codec.
- Decoding is allocation-free in every format after the Phase 2 codec change.
  Differences among v1/v4/v5 decodes are within run-to-run noise; v2 remains
  5-6x slower because it validates the format and padding on every decode.
- Batch rows compare v5 caller-owned buffers with the v1 batch path on the same host.
- Thread-scaling rows below are v1-only and are not v5 measurements.

## Raw output (run 4)

cargo :    Compiling railid v4.4.0 (F:\rail-id)
発生場所 行:1 文字:85
+ ... F:\rail-id; cargo bench --bench native > C:\Users\neko-\AppData\Local ...
+                 ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (   Compiling railid v4.4.0 (F:\rail-id):String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError
 
    Finished `bench` profile [optimized] target(s) in 12.17s
     Running benches\native.rs (target\release\deps\native-1af87c133cab353f.exe)
# RailID native benchmark

## Environment

| Item | Value |
|---|---|
| OS | windows x86_64 |
| CPU | AMD64 Family 25 Model 120 Stepping 0, AuthenticAMD |
| Logical CPUs | 12 |
| railid | 4.4.0 |
| Build | release |

## Single-thread

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_os_only` | 24-byte ID | 11.97 ns | 83.53 Mops/s |
| `generate_os_only` + `encode_into` | 32-byte string | 31.15 ns | 32.10 Mops/s |
| `encode_into` (varied input) | 32-byte string | 17.67 ns | 56.59 Mops/s |
| `v5-192 generate_os_only` + encode | 32-byte string | 28.69 ns | 34.86 Mops/s |
| `v5-126 generate_os_only` + encode | 21-byte string | 33.84 ns | 29.55 Mops/s |
| `v5-192 encode_into` | 32-byte string | 18.46 ns | 54.17 Mops/s |
| `v5-126 encode_into` | 21-byte string | 27.23 ns | 36.73 Mops/s |
| `v5-192 decode` | 24-byte ID | 103.54 ns | 9.66 Mops/s |
| `v5-126 decode` | 16-byte ID | 91.54 ns | 10.92 Mops/s |

### Other formats (same harness)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `decode` (v1) | 24-byte ID | 99.66 ns | 10.03 Mops/s |
| `v4 generate_os_only` + encode | 21-byte string | 59.36 ns | 16.85 Mops/s |
| `v4 encode_into` (varied input) | 21-byte string | 56.49 ns | 17.70 Mops/s |
| `v4 decode` | 16-byte ID | 69.45 ns | 14.40 Mops/s |
| `v2 B126 generate` + encode | 21-byte string | 93.40 ns | 10.71 Mops/s |
| `v2 B126 encode` (varied input) | 21-byte string | 31.90 ns | 31.34 Mops/s |
| `v2 B126 decode` | 16-byte ID | 457.26 ns | 2.19 Mops/s |

## Batch (1,000,000 IDs)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_many_encoded_batch` | 32-byte slice | 66.35 ns | 15.07 Mops/s |
| `generate_many_encoded_into` | 32-byte slice | 32.64 ns | 30.63 Mops/s |
| `v5-192 generate_many_encoded_into` | 32-byte slice | 31.12 ns | 32.14 Mops/s |
| `v5-126 generate_many_encoded_into` | 21-byte slice | 29.59 ns | 33.79 Mops/s |

## Thread scaling (single-ID API, encoded)

| Workers | Median/ID | Throughput | Scaling |
|---:|---:|---:|---:|
| 1 | 89.04 ns | 11.23 Mops/s | 1.00x |
| 2 | 53.12 ns | 18.82 Mops/s | 1.68x |
| 4 | 70.29 ns | 14.23 Mops/s | 1.27x |
| 8 | 34.50 ns | 28.98 Mops/s | 2.58x |
| 12 | 23.14 ns | 43.21 Mops/s | 3.85x |

## Notes

- Single-ID rows call the Rust API directly; they do not include N-API, a JavaScript string allocation, or the Node benchmark's ASCII copy.
- Encoded rows consume every output byte into a checksum so the encoder's stores cannot be eliminated.
- The encode-only row includes a 24-byte `from_bytes` copy and the output checksum.
- The bench profile uses fat LTO and one codegen unit, matching the Node addon.
- `generate_many_encoded_batch` includes the output allocation; `generate_many_encoded_into` writes into a caller-owned buffer.
- Thread scaling uses the single-ID API, with one thread-local 8 KiB OS pool per worker.
- Absolute values are host-dependent. Run on an idle machine and pin the process when comparing.

## Correction (2026-12-04)

The earlier "v2 is 5-6x slower" conclusion was a benchmark artifact: the row
consumed `Id::random_bytes()`, which allocated a `Vec` and extracted 126 bits in
a bit-by-bit loop. `Id::decode` itself does no format validation — the `Format`
accessors are `const` getters — and now uses the same shared codec as the other
formats. With the benchmark consuming borrowed `as_bytes()`, v2 B126 decode is
**18.9-27.2 ns/ID**, comparable to v4 and v5. `random_bytes()` was rewritten to
extract up to 128 bits with a single `u128` load; the accessor costs about
26 ns/ID instead of roughly 140 ns/ID.

## Generation only: clock overhead is negligible (3 runs, ns/ID)

| Workload | run1 | run2 | run3 |
|---|---:|---:|---:|
| v1 `generate_os_only` (reads cached clock) | 6.67 | 7.59 | 6.41 |
| v5-192 `generate_os_only` (no clock) | 11.91 | 11.90 | 12.15 |
| v5-126 `generate_os_only` (no clock) | 3.30 | 3.30 | 3.30 |

The v1 clock is a thread-local cached 100 ms tick with a monotonic floor, so a
single-ID generation pays roughly a cached load and a `max`, not a system call.
v5-192 is actually slower than v1 per generation because it fills 24 OS bytes
instead of v1's 19 bytes plus reduction. v5-126 is faster only because it fills
16 bytes. The earlier format comparison's advantage for v5 therefore comes
mostly from the simpler layout and the absence of a v2 format object, not from
skipping the clock.

## v5-192 generation: inline + skip the redundant copy (2 full runs)

| Workload | before | after 1 | after 2 |
|---|---:|---:|---:|
| v5-192 `generate_os_only` | 11.91 - 12.15 ns/ID | 8.08 ns/ID | 8.02 ns/ID |

The 24-byte `fill_os` itself costs 5.2 - 6.8 ns/ID, so the extra ~6 ns was not
the OS fill: it was a non-inlined wrapper chain plus a 24-byte move through
`from_parts`. Marking the small generation wrappers `#[inline]` and adding an
internal `Id192::from_random` constructor removed it. v5-192 is now roughly at
v1's generation cost (v1: 6.53 - 7.98 ns/ID across the same runs).
