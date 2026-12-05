# Format cost analysis: v1 / v2 / v4 / v5, 192-bit and 126-bit (2026-12-06)

## Scope

There are only six real formats: v1 is 192-bit only, v4 is 126-bit only, and
v2 and v5 each provide both. v2's 192-bit entry is the custom no-timestamp
format (`Format::force(192, TimeSelection::None)`), which is wire-identical to
`v5::Id192`; v2's 126-bit entry is the B126 preset. The missing v1-126 and
v4-192 combinations do not exist in the API.

## Method

`cargo bench --bench native`, release profile with fat LTO, two full runs per
configuration, median of the two medians. Host: Windows x86_64, Rust 1.98,
single codegen unit. The host was noisy; treat differences below ~15% as
indicative rather than exact. "SIMD" is the default feature set
(`simd-decode`, `simd-126`, `simd-encode`); "scalar" is
`--no-default-features`. The shared `base64url::decode_into` is used by every
format, so the SIMD decode kernels benefit v1/v2/v4 as well as v5.

## Decode cost (ns/ID)

| Format | SIMD | scalar | SIMD gain |
|---|---:|---:|---:|
| v1 192 | 15.58 | 56.92 | 3.65x |
| v2 192 (custom, no timestamp) | 33.02 | 58.00 | 1.76x |
| v2 B126 | 32.97 | 47.58 | 1.44x |
| v4 126 | 22.13 | 48.07 | 2.17x |
| v5 192 | 20.07 | 60.15 | 3.00x |
| v5 126 | 18.34 | 51.74 | 2.82x |

## Full per-stage cost (ns/ID, SIMD configuration)

| Format | generation | encode | generation + encode | decode |
|---|---:|---:|---:|---:|
| v1 192 (`generate_os_only`) | 13.98 | 23.45 | 37.57 | 15.58 |
| v2 192 | ~51.5 (derived) | 42.76 | 94.22 | 33.02 |
| v2 B126 | ~41.2 (derived) | 39.87 | 81.08 | 32.97 |
| v4 126 | ~14.3 (derived) | 34.23 | 48.54 | 22.13 |
| v5 192 | 16.82 | 20.22 | 31.37 | 20.07 |
| v5 126 | 7.28 | 30.77 | 39.51 | 18.34 |

Derived generation = (generation + encode) - standalone encode; those rows
include a copy and a checksum sink, so the subtraction is approximate.

## Where the cost sits

- **Entropy / assembly.** v1 and v5-192 pay ~14-17 ns; v4 ~14 ns; v5-126 is
  ~7 ns because it assembles 16 random bytes. v2 is by far the most expensive
  (~41-52 ns): its bit-field extraction and format validation dominate, and
  `v2 B126 random_bytes` alone measured 68.29 ns.
- **Encode.** The pair-table encoder is ~20-23 ns for 192-bit forms and
  ~31-35 ns for 126-bit forms. Despite fewer characters, 126-bit encoding is
  slower: 16 bytes produce 21 characters with a remainder path, and `Id126`
  masks through a `u128` before `to_be_bytes`. v2 adds ~8-10 ns of format
  handling on top.
- **Decode.** The SIMD kernels reduce the shared codec from ~48-60 ns to
  ~15-22 ns for v1/v4/v5. v2 remains ~33 ns because per-format validation and
  field extraction dominate after the codec is done. For v5-126 the remaining
  gap to v5-192 is inside host noise; both are essentially codec-bound.
- **Round trip.** For v5-192 decode and encode are about equal (~20 ns each).
  For v5-126 encode (~31 ns) is clearly the dominant stage, almost twice the
  decode cost. Any further optimization of the 126-bit form should therefore
  target `Id126::from_parts` / `encode_into`, not the decoder.

## 192-bit store optimization

`pack_groups` now compacts the eight packed lanes with `vpshufb` and writes
them with two 128-bit stores plus two 12-byte copies instead of 24 scalar
stores. Correctness is covered by the existing differential and conformance
tests. In the full benchmark the change is within host noise; it is kept as a
reduction in store instructions, not as a proven speedup.

## Encode optimization (2026-12-06)

`Format::force` no longer allocates a `Vec<Warning>`: warning codes are stored
as a bitmask and the strings are materialized lazily in `warnings()`, which
keeps the public API and exact messages.

The shared encoder now uses a 4096-entry pair table: two lookups produce four
characters instead of four lookups. `Id126::from_parts` clears the two trailing
bits directly instead of round-tripping through `u128`.

Single-ID encode, before -> after (ns/ID, median of two full runs):

| Workload | Before | After | Speedup |
|---|---:|---:|---:|
| `v5-126 encode_into` | 30.77 | 7.44 | 4.1x |
| `v5-192 encode_into` | 20.22 | 10.12 | 2.0x |
| `v1 encode_into` | 23.45 | 14.30 | 1.6x |
| `v2 B126 encode` | 39.87 | 26.88 | 1.5x |
| `v2 192 encode` | 42.76 | 32.74 | 1.3x |
| `v4 encode_into` | 34.23 | 24.96 | 1.4x |

Generation + encode drops accordingly: v5-126 39.51 -> 10.72 ns/ID, v5-192
31.37 -> 16.83 ns/ID, v2 B126 81.08 -> 60.39 ns/ID, v2 192 94.22 ->
75.34 ns/ID.

After this change the 126-bit form is no longer encode-bound: encode (~7.4 ns)
is now cheaper than decode (~15 ns). The bottleneck moved back to the shared
decode path for all formats.

## Common decode path (2026-12-06)

`v2::Id::decode` used to hand the codec its full 128-byte storage array. The
SIMD kernels correctly zero the unused tail of an oversized output buffer, so
this cleared 104 bytes (192-bit) or 112 bytes (126-bit) that were already zero
from the array initializer, and the scalar path did the same. It now passes a
tight slice of `format.byte_len()` bytes; the `Id` storage is still zeroed once.

Controlled A/B (two full runs each, v2/v5 ratio removes host drift):

| Workload | wide buffer | tight slice | v2/v5 ratio before -> after |
|---|---:|---:|---:|
| `v2 192 decode` | 10.91 / 14.94 ns | 7.38 / 7.21 ns | 1.73-1.96 -> 1.04-1.11 |
| `v2 B126 decode` | 10.62 / 20.50 ns | 8.23 / 8.63 ns | 1.22-2.64 -> 1.18-1.21 |

The 126-bit scalar tail was investigated again: absorbing the 21st sextet into
a sixth AVX2 group requires an `'A'` padding blend (zero maps to sextet `0xBF`)
and measured 14.2-15.4 ns/ID, slower than the 5-group + scalar-tail kernel.
The tail stays.
