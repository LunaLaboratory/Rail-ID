# RailID v4-126 format

RailID v4 adds a native 126-bit format. The 192-bit format remains the v1
format and API; v4 does not add a second 192-bit API.

## Layout

A v4 value is exactly 126 bits, encoded as 21 unpadded Base64URL characters:

```text
bit 125                     bit 102 bit 101                       bit 0
| 24-bit UTC days since 2020-01-01 | 102-bit CSPRNG random              |
+----------------------------------+------------------------------------+
```

- Storage is 16 bytes, right-aligned to 126 bits. The two leading bits are
  always zero.
- The random field is represented as 13 bytes; only the low 102 bits are used,
  so the two most significant bits of `random[0]` are zero.
- The value sorts by UTC day when compared as its 16-byte binary
  representation; within a day the order is random. The Base64URL string is not
  ASCII-ordered, so sort the bytes, not the string.

## Timestamp

- Epoch: `2020-01-01T00:00:00Z` (Unix seconds `1_577_836_800`).
- Unit: whole UTC days. `0` is 2020-01-01; the day changes at 00:00 UTC.
- Source: the cached 100 ms wall-clock tick, truncated to whole UTC days. The
  clock keeps a monotonic floor while its process/thread-local cache persists,
  so a backwards clock step does not move the day backwards during that window;
  a fresh process (or the child after a fork) can observe a corrected clock.
  The full 24-bit range is reachable because the 42-bit v1 tick limit is not
  applied to the v4 day path.
- Range: `0..=16_777_215` (`0x00FF_FFFF`), about 45,900 years.
- Generation before the epoch or above the maximum returns
  `TimestampOutOfRange`; the value is never clamped.
- `timestamp_days()` returns the 24-bit day count.
  `timestamp_unix_seconds()` and `timestamp_unix_millis()` return the start of
  that UTC day, not the exact generation instant.

## Entropy and collision

- 102 bits from the selected CSPRNG per value.
- Collision probability for `n` values in one UTC day is approximately
  `n² / 2^103`.
- The standard profile is TPM 2.0 hybrid (TPM XOR OS), fail-closed. The
  explicitly degraded OS-only profile uses the OS CSPRNG only. There is no
  silent fallback. v4 TPM batches read up to 52 bytes per `TPM2_GetRandom`
  command and remain serialized.

## Encoding

- Alphabet: unpadded Base64URL (`A-Z`, `a-z`, `0-9`, `-`, `_`).
- Length: exactly 21 characters. 21 × 6 = 126 bits, so every valid alphabet
  spelling is canonical; wrong length or invalid characters are rejected.
- Decoding rejects non-ASCII and non-alphabet bytes.

## Known vectors

| Day | Random | Encoded |
|---:|---|---|
| 0 | all zero | `AAAAAAAAAAAAAAAAAAAAA` |
| 1 | all zero | `AAABAAAAAAAAAAAAAAAAA` |
| 0 | all `0xFF` (masked) | `AAAA_________________` |
| 16,777,215 | all `0xFF` (masked) | `_____________________` |

## API

Rust:

```rust
use railid::v4::Id126;

let id = Id126::generate_os_only()?;
let text = id.encode();
let decoded = Id126::decode(&text)?;
assert_eq!(decoded.timestamp_days(), id.timestamp_days());
```

Node.js:

```js
const railid = require('@neko-makura/railid');
const text = railid.generateV4();       // 21 characters, 126 bits
const buf = railid.generateV4Buffer();  // 21 encoded bytes
const batch = railid.generateV4ManyEncoded(1000); // 21 * count bytes
```

The `no-tpm` entry maps `generateV4`, `generateV4Buffer`, and
`generateV4ManyEncoded` to the OS-only variants.

C ABI (revision 4): `railid_v4_generate_encoded` and
`railid_v4_generate_os_only_encoded` write 21 bytes.

CLI: `railid generate --v4`, `railid decode --v4 <id>`, and
`railid inspect --v4 <id>`.

Batch limits in Node: 1,024 TPM IDs and 1,000,000 OS-only IDs.

Encoded v4 batches sample the UTC day once, then keep the output contiguous:
`count` 21-byte segments in order. OS-only batches below 65,536 IDs run on the
calling thread. Larger batches use `os_worker_count`: up to one scoped worker
per 16,384 IDs, capped by the host's available parallelism and by the number of
16K chunks. On Windows the process affinity mask also caps the count; on Linux
a cgroup CPU quota does. The opt-in `RAILID_MAX_WORKERS` environment variable
(read once per process) lowers the cap further: `1` forces the serial path, and
unset, empty, or invalid values keep the automatic cap. Values are clamped to
`1..=effective_cpus`. TPM batches stay serialized and fail-closed. A v4 TPM
batch reads up to 52 bytes (four 13-byte random fields) per
`TPM2_GetRandom` command and stages the response before acquiring any OS
bytes, so the TPM read limit of 64 bytes is respected, no bytes are wasted for
a full chunk, and a failed chunk returns the mapped error without an OS-only
fallback. The final chunk reads `remaining * 13` bytes.

`generate_many_encoded_into` may leave partially written output if a worker
fails or panics. Fully written 21-byte segments are well-formed; an unfinished
segment is not meaningful, and no bytes outside the written prefix are
fabricated. `generate_many_encoded` returns no partial result. A worker panic
is returned as `WorkerFailure`, not rethrown (unless the crate is built with
`panic = "abort"`, which cannot unwind).

## Compatibility

- v4-126 is **not** v2 `B126`. v2 `B126` is 126 random bits with no timestamp;
  v4-126 is 24 timestamp bits plus 102 random bits. They are not
  interchangeable.
- v1/v2 wire formats are unchanged. A v4-126 value and a v1-192 value have
  different lengths and layouts.
