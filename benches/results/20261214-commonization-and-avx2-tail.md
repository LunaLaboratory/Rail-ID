# Codec helper commonization and AVX2 store-tail experiment (2026-12-14)

## Commonization

`base64url` gained two fixed-size helpers used by v1, v4 and both v5 types:

- `encode_fixed::<BITS, BYTES, CHARS>(&[u8; BYTES]) -> [u8; CHARS]`
- `decode_fixed::<BITS, BYTES>(input, encoded_len) -> Result<[u8; BYTES], Error>`
  (length check first, then the shared `decode_into`; callers map
  `Error::Length` to their own `InvalidLength` and everything else to
  `InvalidEncoding`, exactly as before)

v1 `RailId`, v4 `Id126` (keeping its shift-into-place representation) and the
v5 `Id192`/`Id126` types now share these paths, deleting the duplicated
length-check/decode boilerplate. v2 keeps its own decode because its byte
length is runtime-variable and it maps alphabet/padding errors distinctly.

As part of this, v5 `encode_into` no longer round-trips through
`encode_array()` plus a 32-byte copy; it calls `base64url::encode_into`
directly on the caller's buffer (as v1 already did). All tests pass
unchanged; the generated code for these wrappers is identical in size, so no
benchmark claim is made.

## AVX2 store-tail experiment

The AVX2 asm kernel's output tail (load shuffle vector, shuffle, then four
stores: `vmovq`, `vpextrd`, `vextracti128`, `vmovq`, `vpextrd`) was replaced
with the two-store sequence used by the AVX-512 kernel (folded shuffle load,
`vextracti128`, `vpslldq 12`, `vpblendd 8`, one 16-byte store, `vpsrldq 4`,
one 8-byte store). Instruction count is unchanged (39); stores drop from four
to two.

Measured with dispatch temporarily forced to the AVX2 kernel, three
interleaved old/new pairs, pinned to one CPU at High priority:

| Workload | Pair ratios new/old | Median |
|---|---|---:|
| `v5-192 decode` | 1.37, 1.16, 0.76 | 1.16x |
| `decode` (v1) | 1.00, 1.28, 0.95 | 1.00x |
| `v5-126 decode` (control) | 1.09, 0.97, 0.70 | 0.97x |

No reliable improvement (best runs: old 6.64 ns vs new 6.90 ns on
`v5-192 decode`), so the change was reverted. The AVX2 kernel remains the
39-instruction version; the already-shipped AVX-512 kernel keeps its
two-store tail.
