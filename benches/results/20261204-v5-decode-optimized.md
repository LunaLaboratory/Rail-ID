# v5 decoder optimization: before / after

<!-- Phase 5 perf work: `src/base64url.rs::decode_into` now consumes four
     characters per iteration using two 12-bit pair-decode table lookups
     instead of one lookup and accumulator step per character. All
     conformance, differential and property tests still pass. -->

## ns/ID (before = run4 of the earlier comparison, after = two full runs)

| Workload | before | after 1 | after 2 |
|---|---:|---:|---:|
| generate_os_only | 11.97 | 6.52 | 7.01 |
| generate_os_only + encode_into | 31.15 | 16.43 | 19.48 |
| encode_into (varied input) | 17.67 | 8.77 | 11.69 |
| v5-192 generate_os_only + encode | 28.69 | 16.75 | 15.52 |
| v5-126 generate_os_only + encode | 33.84 | 21.21 | 17.32 |
| v5-192 encode_into | 18.46 | 10.49 | 9.02 |
| v5-126 encode_into | 27.23 | 14.97 | 13.58 |
| v5-192 decode | 103.54 | 22.11 | 24.52 |
| v5-126 decode | 91.54 | 17.63 | 17.43 |
| decode (v1) | 99.66 | 22.87 | 24.98 |
| v4 generate_os_only + encode | 59.36 | 23.33 | 23.71 |
| v4 encode_into (varied input) | 56.49 | 15.83 | 16.68 |
| v4 decode | 69.45 | 21.14 | 17.91 |
| v2 B126 generate + encode | 93.40 | 41.33 | 37.05 |
| v2 B126 encode (varied input) | 31.90 | 26.09 | 22.24 |
| v2 B126 decode | 457.26 | 185.80 | 167.18 |
| generate_many_encoded_into | 32.64 | 7.19 | 6.64 |
| v5-192 generate_many_encoded_into | 31.12 | 7.61 | 6.39 |
| v5-126 generate_many_encoded_into | 29.59 | 5.43 | 5.00 |

## Decode cost relative to encode (same run; cancels host-load drift)

| Format | before decode/encode | after decode/encode |
|---|---:|---:|
| v5-192 | 5.61x | 2.72x |
| v5-126 | 3.36x | 1.28x |
| v1 | 5.64x | 2.14x |
| v2 B126 | 14.33x | 7.52x |

## Notes

- Absolute numbers dropped across the board between the two sessions; the
  host was much less loaded during the after-runs. Use the decode/encode
  ratio to isolate the codec change: it roughly halved for v5-192, v5-126
  and v1, and fell from ~14x to ~7.5x for v2 B126.
- v2 remains the slowest decoder because it still validates a format
  descriptor and padding on every call; that is the next obvious target.

## Raw output (after run 2)

cargo :     Finished `bench` profile [optimized] target(s) in 0.06s
発生場所 行:1 文字:246
+ ... -Width 180; cargo bench --bench native > C:\Users\neko-\AppData\Local ...
+                 ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (    Finished `b...get(s) in 0.06s:String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError
 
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
| `generate_os_only` | 24-byte ID | 7.01 ns | 142.58 Mops/s |
| `generate_os_only` + `encode_into` | 32-byte string | 19.48 ns | 51.33 Mops/s |
| `encode_into` (varied input) | 32-byte string | 11.69 ns | 85.54 Mops/s |
| `v5-192 generate_os_only` + encode | 32-byte string | 15.52 ns | 64.45 Mops/s |
| `v5-126 generate_os_only` + encode | 21-byte string | 17.32 ns | 57.73 Mops/s |
| `v5-192 encode_into` | 32-byte string | 9.02 ns | 110.85 Mops/s |
| `v5-126 encode_into` | 21-byte string | 13.58 ns | 73.66 Mops/s |
| `v5-192 decode` | 24-byte ID | 24.52 ns | 40.79 Mops/s |
| `v5-126 decode` | 16-byte ID | 17.43 ns | 57.37 Mops/s |

### Other formats (same harness)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `decode` (v1) | 24-byte ID | 24.98 ns | 40.04 Mops/s |
| `v4 generate_os_only` + encode | 21-byte string | 23.71 ns | 42.17 Mops/s |
| `v4 encode_into` (varied input) | 21-byte string | 16.68 ns | 59.93 Mops/s |
| `v4 decode` | 16-byte ID | 17.91 ns | 55.82 Mops/s |
| `v2 B126 generate` + encode | 21-byte string | 37.05 ns | 26.99 Mops/s |
| `v2 B126 encode` (varied input) | 21-byte string | 22.24 ns | 44.97 Mops/s |
| `v2 B126 decode` | 16-byte ID | 167.18 ns | 5.98 Mops/s |

## Batch (1,000,000 IDs)

| Workload | Output | Median/ID | Throughput |
|---|---:|---:|---:|
| `generate_many_encoded_batch` | 32-byte slice | 10.41 ns | 96.02 Mops/s |
| `generate_many_encoded_into` | 32-byte slice | 6.64 ns | 150.68 Mops/s |
| `v5-192 generate_many_encoded_into` | 32-byte slice | 6.39 ns | 156.54 Mops/s |
| `v5-126 generate_many_encoded_into` | 21-byte slice | 5.00 ns | 200.07 Mops/s |

## Thread scaling (single-ID API, encoded)

| Workers | Median/ID | Throughput | Scaling |
|---:|---:|---:|---:|
| 1 | 32.93 ns | 30.36 Mops/s | 1.00x |
| 2 | 20.73 ns | 48.24 Mops/s | 1.59x |
| 4 | 11.12 ns | 89.91 Mops/s | 2.96x |
| 8 | 7.82 ns | 127.85 Mops/s | 4.21x |
| 12 | 6.88 ns | 145.37 Mops/s | 4.79x |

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
