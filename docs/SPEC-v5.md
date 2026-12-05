# RailID v5 specification (draft)

**Status:** draft format. Rust core, CLI, batches, C ABI revision 5, Node,
Python, Go, and fuzz targets are implemented. Release 5.0.0 is pending.
See [PLAN-v5.md](PLAN-v5.md) §8.
**Target release:** 5.0.0 (major), with all bindings in the same release.

## 1. Scope

v5 adds two **timestamp-less** formats with first-class APIs:

| Name | Random | Binary | Encoded | Equivalent wire format today |
|---|---:|---:|---:|---|
| `v5-192` | 192 bits | 24 bytes | 32 unpadded Base64URL chars | v2 custom `total_bits=192, timestamp_bits=0` |
| `v5-126` | 126 bits | 16 bytes (low 2 bits zero) | 21 unpadded Base64URL chars | v2 preset `B126` |

v5 does **not** introduce a new wire format. `v5-126` is an optimized alias of
v2 `B126`, and `v5-192` is an optimized alias of the v2 custom format
`total_bits=192, timestamp_bits=0`. Their bytes and encoded strings are
identical to those v2 values. v5 gives them first-class types (`v5::Id192`,
`v5::Id126`) and a fast path, so callers do not need v2's format objects or
warnings to use a plain random identifier.

v5 does **not** change v1, v2, or v4. The C ABI gains additive revision 5
symbols; revision 4 symbols remain unchanged. The new formats are additive.

## 2. Layout

```text
v5-192 (24 bytes, 192 bits)
  bit 191                                                  bit 0
  |                    192 random bits                          |

v5-126 (16 bytes, 126 bits used)
  bit 127                              bit 2 bit 1 bit 0
  |              126 random bits           |   0     0   |
```

- Bits are MSB-first and storage is big-endian, as in v1 and v4.
- For `v5-126`, `from_bytes`/`from_parts` mask off the two trailing bits; encode
  uses the leading 126 bits. This is byte-for-byte the same storage as v2
  `B126`, and differs from v4-126, which right-aligns its 102-bit random field.

## 3. Randomness

- Standard profile: TPM 2.0 `GetRandom` XOR OS CSPRNG, **fail-closed**. A TPM
  failure is an error, never a silent downgrade to OS-only.
- Explicit degraded profile: OS CSPRNG only, selected deliberately
  (`generate_os_only`).
- Per-ID entropy need: 24 bytes (`v5-192`) and 16 bytes (`v5-126`), with the
  bottom two bits of the last byte masked for 126.
- TPM batching must respect the 64-byte response limit. `v5-192` can read up to
  48 bytes per command (2 IDs of 24 bytes); `v5-126` reads 64 bytes
  (4 IDs of 16 bytes), exactly the TPM response limit. This is the
  Phase 1 decision recorded in PLAN-v5.md §8.
- Fork safety reuses `reset_after_fork()` and the existing process generation
  counter; no inherited buffered bytes may be reused.

Collision bounds: approximately `n² / 2^193` for `v5-192` and `n² / 2^127` for
`v5-126`, within a single process/run. There is no day or tick bucket.

## 4. Encoding and decoding

- Alphabet: unpadded Base64URL (`A-Z a-z 0-9 - _`). Length is exactly 32 or 21
  characters. Both widths are multiples of 6 bits, so there are **no padding
  bits** and every alphabet string of the right length is canonical.
- Decode rejects non-ASCII, non-alphabet bytes, padding, and wrong length.
- Canonicality: for these two widths a re-encode comparison is redundant; a
  decode table with invalid sentinels is sufficient. This is an explicit
  optimization item (see PLAN-v5.md).
- **Strings are not self-describing.** A `v5-192` string has the same shape as a
  v1 string; a `v5-126` string has the same shape as v4-126 and v2 `B126`.
  This follows the existing v2 rule ("the format is not encoded in the value").
  Generation and decoding must use the same explicitly named format; CLI
  `decode`/`inspect` require a `--v5-192` / `--v5-126` selector. No auto-detection.

## 5. Ordering

No timestamp means no creation-time ordering. Binary comparison yields a
random order. Callers that need sortability must use v1 or v4. Document this in
the README and in the API docs to prevent accidental misuse (e.g., databases
that assume an ordered primary key).

## 6. API sketch (Rust, not implemented)

```rust
pub mod v5;

// v5::Id192 and v5::Id126:
//   generate(), generate_os_only(), generate_with_profile(profile)
//   generate_many(count, profile), generate_many_encoded(count, profile)
//   from_parts/from_bytes (deterministic fixtures)
//   encode(), encode_into(), encode_array()
//   decode(&str) -> Result<Self, RailIdError>
//   random() -> &[u8]
//   VERSION constant
```

Construction from arbitrary bytes must validate width and mask/ignore the two
trailing bits for 126. All existing error variants are reused; no new failure
modes are introduced beyond format selection.

## 7. Cross-language sketch (implemented in Phase 4; native republish pending)

- CLI: `railid generate --v5-192` / `--v5-126`, `decode --v5-* <id>`,
  `inspect --v5-* <id>`.
- C ABI: additive revision 5 (implemented), `railid_v5_192_generate_encoded`,
  `railid_v5_126_generate_encoded`, matching `*_os_only_*` entry points, and
  explicit decode functions `railid_v5_192_decode` / `railid_v5_126_decode`
  (validated ASCII in, raw bytes out). Revision 4 symbols remain unchanged.
- Node: `generateV5192()`, `generateV5126()`, buffer and batch variants,
  `decodeV5192()`, `decodeV5126()`, `no-tpm.js` mappings, `index.d.ts`.
  napi-rs camel-cases underscores away in exported names.
  `decodeV5_192()`, `decodeV5_126()`, `no-tpm.js` mappings, `index.d.ts`.
- Python (`railid-native`) and Go (`github.com/LunaLaboratory/Rail-ID/go`):
  expose the C ABI functions after the core and C ABI are stable.
- Fuzz: `decode_v5_192` and `decode_v5_126` targets with seeds.

Native addon changes require republishing all platform packages with a new
native version; the per-platform packaging from 4.4.0 makes that safe to do
without a macOS runner blocking the release.

## 8. Known vectors (to be generated in Phase 1)

| Format | Input | Encoded |
|---|---|---|
| v5-192 | all zero | `AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA` |
| v5-192 | all `0xFF` | `________________________________` |
| v5-126 | all zero | `AAAAAAAAAAAAAAAAAAAAA` |
| v5-126 | all `0xFF` (masked) | `_____________________` |

These are provisional. Phase 1 must add fixed pseudo-random vectors with known
byte arrays and round trips, and freeze them in `tests/conformance.rs`.

## 9. Compatibility

- The 32-character decode path uses AVX2 on x86_64 with runtime feature detection; non-AVX2 x86_64 CPUs and the 21-character v5-126 form uses a dedicated five-group SIMD kernel for
its first 20 characters plus a scalar tail; other 21-character formats use the scalar
pair-table codec. Wire output is identical; only throughput differs. aarch64 NEON decode/encode kernels are verified on a Raspberry Pi 4 with Rust 1.85 (see ADR-017).
- v1/v2/v4 wire formats, conformance vectors, and behaviors are unchanged.
- No cross-format decoding: an explicit API/flag selects the format.
- Existing C ABI revision 4 continues to work; revision 5 is additive.
- The crate version moves to 5.0.0; MSRV changes are a separate decision.

## 10. Decisions

See [PLAN-v5.md](PLAN-v5.md) §8. Summary: explicit selectors only (strings are
not self-describing), unified codec applied to all formats with byte-for-byte
differential tests, all bindings in 5.0.0, v5 values are optimized aliases of
the equivalent v2 values, and the Rust names are `v5::Id192` / `v5::Id126`.
MSRV stays 1.85 unless measured SIMD gains justify a bump.
