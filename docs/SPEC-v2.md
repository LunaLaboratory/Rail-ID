# RailID v2 specification

**Version:** 2.0.0  
**Status:** Proposed  
**Date:** 2026-11-28  
**Encoding:** Base64URL alphabet (RFC 4648, Section 5) with 6-bit bit-string packing; this is not octet-oriented RFC 4648 encoding.

---

## 1. Scope

This document specifies RailID v2, a generalized identifier format with a
configurable total length and an optional timestamp field.

RailID v1 remains specified by [SPEC-v1.md](SPEC-v1.md). This document does not
change v1, its API, or its wire format.

## 2. Relationship to RailID v1

- v2 is a **separate format generation**. v2 does not preserve v1 field
  semantics.
- The epoch changed from 1970-01-01 to 2020-01-01, and the default timestamp
  width changed from 42 to 44 bits.
- A `B192` v2 string has the same length and alphabet as a v1 token. A v2
  decoder given `B192` accepts a v1 token as structurally valid and interprets
  it as a 44-bit timestamp with the 2020 epoch. The reverse is also true: a v1
  decoder accepts a `B192` token and interprets it as a 42-bit timestamp with
  the 1970 epoch. Neither rejects the other on length or alphabet alone.
- Applications that store both MUST tag the format externally. Length and
  alphabet alone cannot distinguish them.
- The v1 public API is unchanged by this specification.

## 3. Conventions

The key words "MUST", "MUST NOT", "SHOULD", "SHOULD NOT", and "MAY" are to be
interpreted as described in RFC 2119.

- Bit positions are numbered from the most significant bit (0) to the least
  significant bit (`total_bits - 1`).
- Multi-bit integers are unsigned and big-endian unless stated otherwise.
- `ceil(a / b)` is integer ceiling division.
- "Tick" is the timestamp resolution of a format.
- "Timestamp field" is the bit field holding a tick count. "Time spec" is the
  pair `(tick, timestamp_bits)`.

## 4. Format model

A v2 format is defined by four parameters:

| Parameter | Meaning |
|---|---|
| `total_bits` | Total length of the bit string, 16 to 1024 |
| `timestamp_bits` | Width of the timestamp field, 0 to 64 |
| `tick` | Timestamp resolution; defined only when `timestamp_bits > 0` |
| `random_bits` | `total_bits - timestamp_bits`; at least 1 |

Constraints:

1. `16 <= total_bits <= 1024` for custom formats. Presets use fixed values
   (Section 6).
2. `0 <= timestamp_bits <= 64`.
3. `timestamp_bits` MUST be divisible by 4 or by 6.
4. `timestamp_bits < total_bits` when `timestamp_bits > 0`.
5. When `timestamp_bits = 0`, the format has no timestamp and `tick` has no
   effect. Generation does not read the clock and sets `value = random`.
6. When `timestamp_bits > 0`, `tick` MUST be one of the seven values in
   Section 5.2.

The format is **not** encoded in the value. Generation and decoding MUST use
the same format.

## 5. Time model

### 5.1 Epoch

All v2 timestamps are measured from:

```
2020-01-01T00:00:00Z
= 1,577,836,800,000 milliseconds after the Unix epoch
= 1,577,836,800,000,000 microseconds after the Unix epoch
```

This is 50 calendar years after 1970-01-01. The epoch is fixed for all v2
formats.

### 5.2 Time profiles

The following tick resolutions are defined. Each has a conventional bit width,
but the width is a format parameter and can be changed with a custom format
(Section 7).

| Profile | Tick | Tick (µs) | Conventional bits |
|---|---:|---:|---:|
| `1d` | 86,400 s | 86,400,000,000 | 24 |
| `1h` | 3,600 s | 3,600,000,000 | 32 |
| `1s` | 1 s | 1,000,000 | 40 |
| `100ms` | 0.1 s | 100,000 | 44 |
| `10ms` | 0.01 s | 10,000 | 48 |
| `1ms` | 0.001 s | 1,000 | 52 |
| `0.1ms` | 0.0001 s | 100 | 64 |

Ranges at the conventional widths (approximate, using 365.2422 days per year;
the end year is 2020 plus the rounded span):

| Profile | Bits | Ticks | Span | End year |
|---|---:|---:|---:|---:|
| `1d` | 24 | 16,777,216 | 45,935 years | ~47,955 |
| `1h` | 32 | 4,294,967,296 | 489,968 years | ~491,988 |
| `1s` | 40 | 1,099,511,627,776 | 34,842 years | ~36,862 |
| `100ms` | 44 | 17,592,186,044,416 | 55,748 years | ~57,768 |
| `10ms` | 48 | 281,474,976,710,656 | 89,196 years | ~91,216 |
| `1ms` | 52 | 4,503,599,627,370,496 | 142,714 years | ~144,734 |
| `0.1ms` | 64 | 18,446,744,073,709,551,616 | ~58,455,453 years | ~58,457,473 |

### 5.3 Timestamp conversion

All timestamp arithmetic MUST be performed in at least 128-bit unsigned
integers. A 64-bit `timestamp_bits` with a coarse tick exceeds 64 bits.

Generation, given the current time `now_us` in microseconds since the Unix
epoch:

```
ticks = floor((now_us - epoch_us) / tick_us)
```

If `now_us < epoch_us`, generation MUST fail with `TimestampOutOfRange`.
If `ticks > 2^timestamp_bits - 1`, generation MUST fail with
`TimestampOutOfRange`.

Decoding, given a timestamp field value `ticks`:

```
unix_us = epoch_us + ticks * tick_us          (u128 or wider)
unix_ms = unix_us / 1000                      (exact integer division)
```

The decoded timestamp is returned as an exact microsecond and millisecond
count. Conversion to a host date type is out of scope; an implementation that
performs it MUST detect values outside the host range and MUST NOT wrap or
truncate them.

The timestamp discloses the creation time at the precision of the tick. Values
within one tick are indistinguishable.

## 6. Presets

Presets are the only formats available without the custom (force) path.

| Preset | `total_bits` | Timestamp | `timestamp_bits` | Tick | `random_bits` | Chars | Char pad | Byte pad |
|---|---:|---|---:|---|---:|---:|---:|---:|
| `B32` | 32 | none | 0 | — | 32 | 6 | 4 | 0 |
| `B64` | 64 | none | 0 | — | 64 | 11 | 2 | 0 |
| `B126` | 126 | none | 0 | — | 126 | 21 | 0 | 2 |
| `B192` | 192 | `100ms` | 44 | 0.1 s | 148 | 32 | 0 | 0 |
| `B256` | 256 | `10ms` | 48 | 0.01 s | 208 | 43 | 2 | 0 |
| `B512` | 512 | `1ms` | 52 | 0.001 s | 460 | 86 | 4 | 0 |

`B192` is the default preset. `B32`, `B64`, and `B126` have no timestamp.
`B192`, `B256`, and `B512` include a timestamp.

"Char pad" is `ceil(total_bits / 6) * 6 - total_bits`. "Byte pad" is
`ceil(total_bits / 8) * 8 - total_bits`. Both padding regions MUST be zero.

The presets `B128` and `B1024` do not exist. Lengths 128 and 1024 are available
only through the custom format.

## 7. Custom formats (force)

A custom format removes the preset restrictions. It is the only path for:

- a length outside the preset list;
- a timestamp on a length of 191 bits or less;
- no timestamp on a length of 192 bits or more;
- a timestamp profile different from the preset or length default;
- a tick and bit width that are not a conventional pair.

### 7.1 Time selection

A custom format carries one of three time selections:

| Selection | Meaning |
|---|---|
| `Default` | Use the default from Section 7.2 |
| `None` | Explicitly no timestamp; overrides Section 7.2 |
| `Specified` | An explicit `(tick, timestamp_bits)` pair |

`Specified` always contains both a tick and a bit width. A caller that supplies
only one of them is invalid (`InvalidFormat`). A profile name such as `1s` is a
convenience that expands to `Specified { tick: Second, bits: 40 }`.

### 7.2 Constraints

- `16 <= total_bits <= 1024`.
- `timestamp_bits` follows Section 4.
- The random field is `total_bits - timestamp_bits` and MUST be at least 1 bit.

### 7.3 Default timestamp

When the selection is `Default`, the timestamp is chosen by `total_bits`:

| `total_bits` | Default |
|---|---|
| 16–191 | no timestamp |
| 192–255 | `100ms`, 44 bits |
| 256–511 | `10ms`, 48 bits |
| 512–1023 | `1ms`, 52 bits |
| 1024 | `0.1ms`, 64 bits |

### 7.4 Warnings

Every custom format MUST produce at least one warning. A warning identifies a
deviation from the presets and carries a human-readable reason.

| Code | Condition |
|---|---|
| `CUSTOM_LENGTH` | `total_bits` is not 32, 64, 126, 192, 256, or 512 |
| `TIME_WITHOUT_DEFAULT` | a timestamp is present and `total_bits <= 191` |
| `NO_TIME_ON_LONG` | no timestamp and `total_bits >= 192` |
| `NON_DEFAULT_TIME` | a default timestamp exists (`total_bits >= 192`) and the specified `(tick, timestamp_bits)` differs from it |
| `DECOUPLED_TIME` | a timestamp is present and `(tick, timestamp_bits)` is not a conventional pair from Section 5.2 |
| `SHORT_RANDOM_FIELD` | `random_bits < 64` |
| `SHORT_RANGE` | a timestamp is present and the end of its range is before 2200-01-01T00:00:00Z |
| `UNNECESSARY_FORCE` | the custom format is exactly a preset default |

Rules:

- `NON_DEFAULT_TIME` applies to every length with a default timestamp
  (192–1024), not only to the presets `B192`, `B256`, and `B512`.
- `DECOUPLED_TIME` applies to any `(tick, timestamp_bits)` pair outside the
  seven conventional pairs, including a conventional bit width with a
  different tick.
- `SHORT_RANGE` compares the maximum representable timestamp
  `epoch_us + (2^timestamp_bits - 1) * tick_us` with `7_258_118_400_000_000`
  microseconds (2200-01-01T00:00:00Z).
- `UNNECESSARY_FORCE` is emitted when no other warning applies and the format
  equals a preset default. It guarantees that a custom format is never silent.
- A single custom format MAY produce several warnings. All of them MUST be
  available to the caller.

### 7.5 Warning contract

A warning is a value:

```
Warning { code: WarningCode, reason: String }
```

- Warnings are determined when the format is constructed, before generation.
- Warnings are non-fatal. They do not change the generated bytes, the decoded
  fields, or the exit status of a successful operation.
- The warning list is ordered by code and contains at most one entry per code.
- The library exposes the list to the caller. Adapters MUST surface it:
  the CLI writes `warning: CODE: reason` to stderr and still exits 0 on a
  successful operation; Node.js `formatV2` returns the list, and
  `generateV2`/`generateV2Buffer` emit every warning through
  `process.emitWarning` on each call.

## 8. Generation

### 8.1 Bit assembly

Given `ticks` and a random value `r` with `random_bits` bits:

```
value = (ticks << random_bits) | r
```

`value` is an unsigned integer of `total_bits` bits. When `timestamp_bits` is 0,
`value = r` and no clock is read.

### 8.2 Randomness

The random field MUST be produced by a cryptographically secure source:

- `TpmHybrid`: the v1 XOR construction applied to independent reads of
  `ceil(random_bits / 8)` bytes from TPM 2.0 `GetRandom` and the OS CSPRNG,
  reduced to the `random_bits` most significant bits. If either source fails,
  generation MUST fail; there is no silent fallback.
- `OsOnlyDegraded`: the OS CSPRNG only. This is an explicit, degraded profile.

An implementation acquires `ceil(random_bits / 8)` bytes from each source,
interprets them as a big-endian integer, and keeps the **most significant**
`random_bits` bits. The remaining low bits of the last byte are discarded. This
matches the v1 reduction, which retains the 150 most significant bits of a
152-bit value.

Each source MUST supply exactly `ceil(random_bits / 8)` bytes:

- A short OS read is retried until the requested length is available. A
  persistent failure is `OsRandomFailure`.
- A short TPM `GetRandom` response is retried. Up to 64 consecutive empty
  responses are tolerated; an empty response after that, a transport error, or
  an oversized response is `TpmRandomFailure`.
- The two sources are read independently before the XOR. If either fails,
  generation fails with the corresponding error.

### 8.3 Clock

- The clock supplies `now_us`. A clock read failure is `ClockError`.
- Within a thread, an implementation MUST NOT emit a timestamp earlier than the
  previously emitted one for the same tick: `emitted = max(now_ticks, last)`.
- Caching the current tick for at most one tick interval is allowed. A cached
  value MUST NOT be reused beyond one tick interval.
- Across threads and processes, no monotonicity guarantee is made.

## 9. Encoding

### 9.1 Alphabet

```
ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_
```

This is the RFC 4648 Base64URL alphabet with `-` and `_`, without `=` padding.

### 9.2 Length

The encoded length is `ceil(total_bits / 6)` characters.

### 9.3 Bit packing

- The bit string is consumed in 6-bit groups from the most significant bit.
- Each group is encoded as one alphabet character; the first character holds
  bits 0–5.
- When `total_bits` is not a multiple of 6, the final group is padded on the
  right with zero bits.
- The unused low bits of the final character MUST be zero.
- For `total_bits` that is not a multiple of 8, the encoded length differs from
  standard Base64 applied to the binary form. `B126` is 21 characters;
  standard Base64 of its 16-byte binary form is 22 characters. Implementations
  MUST NOT use a standard Base64 encoder on the byte array.

### 9.4 Binary form

The bit string MAY be stored left-aligned in `ceil(total_bits / 8)` bytes. The
unused low bits of the last byte MUST be zero. The binary form is an internal
representation, not an interchange format; the canonical interchange form is
the Base64URL string.

## 10. Decoding and validation

A decoder MUST be given the expected format. Normative decoding applies to the
Base64URL string form.

A `decode_string` operation MUST reject an input unless all of the following
hold:

1. The input length equals `ceil(total_bits / 6)` (`InvalidLength`).
2. Every character is in the alphabet; `=` is invalid (`InvalidAlphabet`).
3. The unused low bits of the final character are zero (`InvalidPadding`).
4. Re-encoding the decoded bit string produces exactly the input
   (`NonCanonical`).

An implementation MAY provide a `decode_binary` operation for the internal byte
form. If provided, it MUST check the length `ceil(total_bits / 8)` and the byte
padding from Section 9.4 (`InvalidLength`, `InvalidPadding`). It is not part of
the interchange contract.

After validation:

```
ticks = value >> random_bits
r     = value & (2^random_bits - 1)
```

If `timestamp_bits` is 0, there is no timestamp and `r = value`.

Error mapping:

| Failure | Error |
|---|---|
| format parameters violate Section 4 | `InvalidFormat` |
| wrong encoded length | `InvalidLength` |
| non-alphabet character or `=` | `InvalidAlphabet` |
| non-zero char or byte padding | `InvalidPadding` |
| re-encoding mismatch | `NonCanonical` |
| timestamp before the epoch or above the field range | `TimestampOutOfRange` |
| clock failure | `ClockError` (reserved) |
| TPM unavailable | `TpmUnavailable` |
| TPM read failure | `TpmRandomFailure` |
| OS CSPRNG failure | `OsRandomFailure` |
| batch size overflow | `CapacityOverflow` (reserved for batch APIs) |
| time arithmetic outside the supported width | `Overflow` (reserved) |

`ClockError`, `CapacityOverflow`, and `Overflow` are reserved variants in the
public error enum. The current single-ID implementation does not return them; a
clock before the epoch is reported as `TimestampOutOfRange`.

## 11. Ordering and comparison

- With a timestamp, unsigned integer comparison of the bit string (or of the
  binary form) is chronological at tick granularity, because the timestamp is
  the most significant field.
- Without a timestamp, comparison has no chronological meaning.
- Comparing the Base64URL strings is not a valid substitute for comparing the
  bit strings; standard Base64 is not order-preserving across all boundaries.

## 12. Security considerations

### 12.1 Collision resistance

For formats without a timestamp, the birthday bound applies to the whole ID
space. For formats with a timestamp, it applies within one tick: IDs in
different ticks cannot collide because the timestamp differs.

Without a timestamp:

| Preset | Random bits | 50% collision count (all IDs) |
|---|---:|---:|
| `B32` | 32 | ~77,000 |
| `B64` | 64 | ~5.1 × 10^9 |
| `B126` | 126 | ~1.1 × 10^19 |

With a timestamp (within one tick):

| Preset | Random bits | 50% collision count per tick |
|---|---:|---:|
| `B192` | 148 | ~2.2 × 10^22 |
| `B256` | 208 | ~2.4 × 10^31 |
| `B512` | 460 | ~2 × 10^69 |

The overall collision probability for timestamped formats depends on the number
of IDs generated in the same tick. `B32` is unsuitable where collisions matter.
Custom formats with `random_bits < 64` are flagged by `SHORT_RANDOM_FIELD`.

### 12.2 Timestamp disclosure

Every timestamped format discloses its creation time at tick precision. A
format with a coarse tick (for example `1d`) discloses less; a fine tick
discloses more.

### 12.3 Format confusion

The format is not self-describing. Two formats with the same `total_bits`
produce strings that are structurally identical but decode to different fields.
Applications MUST validate with the expected format and MUST NOT infer the
format from the string.

A v1 token has the same length as a `B192` token (32 characters). A v2 decoder
given `B192` accepts a v1 token and interprets it as a 44-bit timestamp with the
2020 epoch. Cross-format storage requires an external tag that covers the full
format (`total_bits`, `timestamp_bits`, `tick`), not only the length.

### 12.4 Degraded randomness

`OsOnlyDegraded` is the only non-TPM profile. It is explicit and MUST NOT be
selected as a fallback.

### 12.5 Canonicality

The re-encoding check in Section 10 prevents multiple strings for the same bit
string. Implementations MUST NOT skip it.

## 13. Conformance

### 13.1 Positive vectors

All vectors use an all-zero random field unless stated. "Ticks" is the tick
count from the 2020 epoch.

| Format | Ticks | Random | Encoded |
|---|---:|---|---|
| `B32` (32, no timestamp) | — | 0 | `AAAAAA` |
| `B64` (64, no timestamp) | — | 0 | `AAAAAAAAAAA` |
| `B126` (126, no timestamp) | — | 0 | `AAAAAAAAAAAAAAAAAAAAA` |
| `B126` (126, no timestamp) | — | all ones | `_____________________` |
| `B126` (126, no timestamp) | — | `0xFC << 118` | `_AAAAAAAAAAAAAAAAAAAA` |
| `B192` (192, 100ms/44) | 0 | 0 | `AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA` |
| `B192` (192, 100ms/44) | 1 | 0 | `AAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAA` |
| `B192` (192, 100ms/44) | 0 | `0xF0 << 140` | `AAAAAAAPAAAAAAAAAAAAAAAAAAAAAAAA` |
| `B192` (192, 100ms/44) | 0 | all ones | `AAAAAAAP________________________` |
| `B192` (192, 100ms/44) | 2^44−1 | all ones | `________________________________` |
| `B256` (256, 10ms/48) | 0 | 0 | `AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA` |
| `B256` (256, 10ms/48) | 1 | 0 | `AAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA` |
| `B512` (512, 1ms/52) | 0 | 0 | 86 × `A` |
| `B512` (512, 1ms/52) | 1 | 0 | `AAAAAAAAE` + 77 × `A` |
| custom 200, 100ms/44 | 0 | 0 | 34 × `A` |
| custom 128, no timestamp | — | 0 | 22 × `A` |
| custom 1024, 0.1ms/64 | 0 | 0 | 171 × `A` |

For `B192`, ticks 1 is 2020-01-01T00:00:00.100Z.

### 13.2 Random truncation vectors

These vectors fix the direction of the reduction in Section 8.2. They are
stated at the source level because the discarded bits are not observable in the
ID otherwise.

| Format | Source bytes from each CSPRNG | Random value | Encoded |
|---|---|---|---|
| `B192` | 19 bytes, last byte `0x0F` | 0 (four low bits discarded) | 32 × `A` |
| `B192` | 19 bytes, first byte `0xF0` | `0xF0 << 140` | `AAAAAAAPAAAAAAAAAAAAAAAAAAAAAAAA` |
| `B126` | 16 bytes, last byte `0x03` | 0 (two low bits discarded) | 21 × `A` |

### 13.3 Warning vectors

| Format | Expected warnings |
|---|---|
| 160 / 44 / 100ms | `CUSTOM_LENGTH`, `TIME_WITHOUT_DEFAULT` |
| 200 / 48 / 10ms | `CUSTOM_LENGTH`, `NON_DEFAULT_TIME` |
| 1024 / 52 / 1ms | `CUSTOM_LENGTH`, `NON_DEFAULT_TIME` |
| 192 / no timestamp | `NO_TIME_ON_LONG` |
| 192 / 40 / 1s | `NON_DEFAULT_TIME` |
| 192 / 42 / 1ms | `NON_DEFAULT_TIME`, `DECOUPLED_TIME`, `SHORT_RANGE` |
| 16 / 12 / 1s | `CUSTOM_LENGTH`, `TIME_WITHOUT_DEFAULT`, `DECOUPLED_TIME`, `SHORT_RANDOM_FIELD`, `SHORT_RANGE` |
| 192 / 44 / 100ms (force) | `UNNECESSARY_FORCE` |

### 13.4 Invalid format vectors

| Parameters | Expected result |
|---|---|
| `total_bits` 15 | `InvalidFormat` |
| `total_bits` 1025 | `InvalidFormat` |
| `timestamp_bits` 5 | `InvalidFormat` (not a multiple of 4 or 6) |
| `timestamp_bits` 7 | `InvalidFormat` (not a multiple of 4 or 6) |
| `timestamp_bits` 65 | `InvalidFormat` |
| `timestamp_bits == total_bits` | `InvalidFormat` (random field would be 0) |
| `tick` not in the seven values | `InvalidFormat` |

### 13.5 Invalid decode vectors

| Input | Expected result |
|---|---|
| `B192`, 31 characters | `InvalidLength` |
| `B192`, 33 characters | `InvalidLength` |
| `B192`, `=` in place of a character | `InvalidAlphabet` |
| `B256`, 42 × `A` followed by `D` | `InvalidPadding` (both pad bits set) |
| `B32`, 5 × `A` followed by `P` | `InvalidPadding` (all four pad bits set) |
| `B64`, 10 × `A` followed by `D` | `InvalidPadding` |
| `B512`, 85 × `A` followed by `P` | `InvalidPadding` |
| `B126`, 22 characters | `InvalidLength` |

## 14. API mapping (informative)

The reference implementation exposes:

- Rust: `railid::v2::{Format, Preset, Tick, TimeSpec, TimeSelection, Warning,
  WarningCode, Id}`, `Format::preset`, `Format::force`, `Format::build`,
  `generate`, `generate_with_profile`, `generate_with_time`,
  `generate_with_source`, and `decode`.
- Node.js: `generateV2(format)`, `generateV2Buffer(format)`,
  `decodeV2(input, format)`, and `formatV2(format)`.
  `time` omitted selects the default; `time: null` disables the timestamp;
  `time: "1s"` selects the conventional pair; `time: { tick, bits }` selects an
  explicit pair; `force: true` allows a custom format. `formatV2` returns the
  warnings and `generateV2`/`generateV2Buffer` emit them.
- CLI: `railid generate --bits N [--time PROFILE] [--time-bits N]
  [--no-time] [--force]` and the same format flags on `railid decode`.

## 15. Versioning

This specification defines format generation 2 and release version 2.0.0.
Changes to the bit layout, epoch, alphabet, character packing, or field
semantics require a new format generation. Warning codes and warning wording
are document-level details and may change without a new format generation.
Implementations of v2 MUST reject formats that violate Section 4 rather than
silently normalizing them.
