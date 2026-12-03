# @neko-makura/railid (Node.js)

Native N-API bindings for [RailID](https://crates.io/crates/railid).

> Maintenance status: this binding remains supported, but Rust is the primary
> optimization target. For throughput, prefer the batch APIs over per-ID calls.

```bash
npm install @neko-makura/railid
```

The npm install pulls in one of the ten optional `@neko-makura/railid-<target>`
packages, each containing that platform's prebuilt N-API addon. The main
package itself is JavaScript only. Node.js 18 or newer is required.

## Platforms

| Platform | Architecture | libc | Backend |
|---|---|---|---|
| Linux | x64 | glibc | TPM (`libtss2`) + OS-only fallback |
| Linux | x64 | musl | OS-only |
| Linux | arm64 | glibc | OS-only |
| Linux | arm64 | musl | OS-only |
| Linux | armv7 | glibc (hard-float) | OS-only |
| Linux | riscv64 | glibc | OS-only |
| Windows | x64 | MSVC | TPM (TBS) |
| Windows | arm64 | MSVC | TPM (TBS) |
| macOS | x64 | — | OS-only |
| macOS | arm64 | — | OS-only |

`index.js` selects the platform package from `process.platform`, `process.arch`
and, on Linux, whether the Node process runs on glibc or musl. A local `.node`
file in the checkout takes precedence, so `npm run build` still works. When the
addon's version differs from the JavaScript package, loading warns (minor)
or fails (major). The darwin packages may lag a release while a macOS runner
is unavailable; check `railid.version()` before relying on new APIs.

The riscv64 addon targets the `riscv64gc` glibc ABI used by distribution Node
builds (for example Ubuntu 24.04). Node.js does not publish official riscv64
binaries; use a distribution package.



## v5 timestamp-less formats

`generateV5192()` / `generateV5126()` produce 32- / 21-character identifiers
with no timestamp and no time ordering. Their values are identical to the
equivalent v2 formats (custom 192-bit without a timestamp and the `B126`
preset). Buffer variants (`generateV5192Buffer`, `generateV5126Buffer`) and
contiguous batch variants (`generateV5192ManyEncoded`, `generateV5126ManyEncoded`)
avoid JavaScript string allocations. `decodeV5192()` / `decodeV5126()` validate
and return the canonical spelling. The strings are not self-describing: decode
with the intended function and store an external format tag when formats are
mixed. The `no-tpm` entry point maps each v5 generator to its OS-only variant.

## Usage

```js
const railid = require('@neko-makura/railid');

console.log(railid.version());
console.log(railid.backend()); // "tpm" or "os-only"

// Standard TPM hybrid profile. Throws if the backend is OS-only or no TPM
// device is available.
const id = railid.generate();
console.log(id);

// Explicitly degraded OS-only profile.
const osId = railid.generateOsOnly();

// Synchronous batch.
const ids = railid.generateMany(1000, true);
const batch = railid.generateManyEncoded(1000, true);
// batch is a Buffer of 1000 * 32 ASCII bytes.

// Asynchronous batch: runs on the libuv thread pool.
const asyncIds = await railid.generateManyAsync(1000, true);
const asyncBatch = await railid.generateManyEncodedAsync(1000, true);

const decoded = railid.decode(id);
console.log(decoded.timestampMs, decoded.randomHex, decoded.encoded);
```

## TPM-less deployments

The default entry point keeps the fail-closed TPM hybrid profile: `generate()`
throws `TpmUnavailable` when the backend or the device is missing. Hosts that
never have a TPM (for example a Raspberry Pi 4) should import the explicit
TPM-less entry point:

```js
const railid = require('@neko-makura/railid/no-tpm');

railid.backend();   // "os-only"
const id = railid.generate();
const ids = railid.generateMany(1000);
```

It exposes the same functions and output format, but every generator uses the
explicitly degraded OS-only profile and `generateMany(count)` takes no profile
argument. The choice is visible at the import site, and the default entry point
still never falls back implicitly.

## API

| Function | Result | Notes |
|---|---|---|
| `generate()` | `string` | TPM hybrid profile; throws `TpmUnavailable` if unavailable |
| `generateOsOnly()` | `string` | Explicit degraded profile |
| `generateBuffer()` | `Buffer` | TPM profile as 32 ASCII bytes, no JS string |
| `generateOsOnlyBuffer()` | `Buffer` | OS-only as 32 ASCII bytes, no JS string |
| `generateV4()` | `string` | 126-bit v4; TPM hybrid profile, fails closed |
| `generateV4OsOnly()` | `string` | 126-bit v4; explicit degraded OS-only profile |
| `generateV4Buffer()` | `Buffer` | 126-bit v4; TPM profile as 21 ASCII bytes |
| `generateV4BufferOsOnly()` | `Buffer` | 126-bit v4; OS-only as 21 ASCII bytes |
| `generateV4ManyEncoded(count)` | `Buffer` | 126-bit v4; TPM profile; `count * 21` bytes |
| `generateV4ManyEncodedOsOnly(count)` | `Buffer` | 126-bit v4; OS-only; `count * 21` bytes |
| `generateV4ManyEncodedAsync(count)` | `Promise<Buffer>` | 126-bit v4; TPM profile; off the JS thread |
| `generateV4ManyEncodedOsOnlyAsync(count)` | `Promise<Buffer>` | 126-bit v4; OS-only; off the JS thread |
| `generateV4ManyEncodedInto(buffer)` | `void` | 126-bit v4; TPM profile; writes `buffer` (multiple of 21) |
| `generateV4ManyEncodedOsOnlyInto(buffer)` | `void` | 126-bit v4; OS-only; writes `buffer` |
| `generateMany(count, osOnly?)` | `string[]` | Sync; `osOnly` defaults to `false` |
| `generateManyEncoded(count, osOnly?)` | `Buffer` | Sync; `count * 32` bytes |
| `generateManyAsync(count, osOnly?)` | `Promise<string[]>` | Bulk work off the JS thread |
| `generateManyEncodedAsync(count, osOnly?)` | `Promise<Buffer>` | Bulk work off the JS thread |
| `decode(input)` | `{ timestampMs, randomHex, encoded }` | Validates canonical Base64URL |
| `version()` | `string` | RailID crate version |
| `backend()` | `"tpm" \| "os-only"` | Backend compiled into the loaded binary |

v2 adds `generateV2`, `generateV2Buffer`, `generateV2Many`,
`generateV2ManyEncoded`, `generateV2ManyAsync`, `generateV2ManyEncodedAsync`,
`decodeV2`, and `formatV2`; see [RailID v2](#railid-v2) below.

Limits:

- OS-only strings: 100,000 IDs
- OS-only encoded: 1,000,000 IDs
- TPM: 1,024 IDs

Counts above the limit are rejected before allocation. Every batch `count`
must be a safe integer in `0..4294967295`; fractional, negative, `NaN`,
`Infinity`, and out-of-range values throw instead of wrapping. v2 batches use
the same caps (1,024 TPM / 1,000,000 OS-only), as do the v4 async batches. The
v4 `*Into` functions derive their count from the buffer length, require an
exact multiple of 21, and apply the same caps before writing.

## Errors

Native N-API failures are mapped once at the JavaScript boundary to a stable
`error.code`, so callers do not need to parse messages:

| `error.code` | Meaning |
|---|---|
| `TpmUnavailable` | The fail-closed TPM hybrid profile has no usable TPM |
| `TpmRandomFailure` | The TPM was reached but returned no random bytes |
| `OsRandomFailure` | The operating system CSPRNG failed |
| `TimestampOutOfRange` | A timestamp does not fit the requested field |
| `InvalidInput` | Invalid count, format, length, or encoding |
| `CapacityOverflow` | A batch cannot be represented in memory |
| `WorkerFailure` | A libuv worker thread panicked during an async batch |

`generate()` / `generateV4()` and the TPM batch APIs throw `TpmUnavailable`
rather than falling back to OS randomness. The `no-tpm` entry point intentionally
uses the OS-only profile, so it does not produce that error.


`generateBuffer()` avoids the JS string but still allocates a Node Buffer per
call; for throughput use `generateManyEncoded()` or
`generateManyEncodedAsync()`, which allocate one contiguous buffer.

## RailID v4 (126-bit)

v4 is a distinct 126-bit format that encodes to exactly 21 characters of
unpadded Base64URL. It has single-value, Buffer, and contiguous batch APIs:

```js
const railid = require('@neko-makura/railid');

// TPM hybrid profile; throws TpmUnavailable instead of falling back.
const id = railid.generateV4();
console.log(id); // 21 characters

// Explicit degraded OS-only profile.
const osId = railid.generateV4OsOnly();

// The Buffer contains the 21 encoded ASCII bytes, not the raw 16-byte value.
const encoded = railid.generateV4BufferOsOnly();

// One contiguous Buffer with no separators: count * 21 bytes.
const batch = railid.generateV4ManyEncodedOsOnly(1000);
for (let i = 0; i < 1000; i++) {
  const value = batch.toString('ascii', i * 21, (i + 1) * 21);
}

// Off the JS thread: resolves to the same contiguous Buffer.
const asyncBatch = await railid.generateV4ManyEncodedOsOnlyAsync(100_000);

// Caller-owned buffer: no 21 MB allocation per call. The length must be an
// exact multiple of 21 and determines the count.
const target = Buffer.allocUnsafe(100_000 * 21);
railid.generateV4ManyEncodedOsOnlyInto(target);
```

- `generateV4()` and `generateV4ManyEncoded()` use the TPM hybrid profile,
  which is fail-closed: if no TPM or TSS transport is available they throw
  `TpmUnavailable` and never silently use the OS CSPRNG.
- `generateV4OsOnly()`, `generateV4BufferOsOnly()`,
  `generateV4ManyEncodedOsOnly()`, and the corresponding `*Async`/`*Into`
  functions are the explicit OS-only opt-ins. The `no-tpm` entry point maps
  the unsuffixed `generateV4`, `generateV4Buffer`, `generateV4ManyEncoded`,
  `generateV4ManyEncodedAsync`, and `generateV4ManyEncodedInto` to them.
- A v4 batch samples the UTC day once, so every ID in one call carries the
  same day. `count == 0` returns an empty Buffer (or writes nothing).
- v4 batch limits match v1: 1,024 IDs for the TPM profile and 1,000,000 IDs
  for OS-only. Counts above the limit are rejected before allocation and
  before a TPM is touched.
- `generateV4ManyEncodedAsync()` and `generateV4ManyEncodedOsOnlyAsync()` run
  the same batch on a libuv worker thread and resolve to one Buffer. Worker
  panics are converted to an error instead of unwinding across FFI.
- `generateV4ManyEncodedInto(buffer)` and
  `generateV4ManyEncodedOsOnlyInto(buffer)` write into a Buffer the caller
  owns. The length must be an exact multiple of 21; it is validated before
  writing, so a misaligned or over-limit buffer is never partially filled.
  These functions are the recommended high-throughput path: a 1,000,000-ID
  batch avoids a 21 MB external allocation and the associated GC churn.
- Batch Buffers returned by the allocating APIs are registered with V8's
  external-memory accounting, so repeated batches trigger GC instead of
  growing RSS silently. `*Into` avoids that accounting entirely because the
  caller owns the storage.
- Errors from v4 APIs carry the stable `code` values documented under
  [Errors](#errors), including `TpmUnavailable` and `InvalidInput`.
- The v1 192-bit API above is unchanged: `generate()` and `generateOsOnly()`
  still return 32-character v1 IDs. v4 does **not** reuse those names.

## RailID v2

v2 is a separate format generation for variable-length values with an optional
timestamp. The v1 functions above are unchanged.

```js
const railid = require('@neko-makura/railid');

// Preset: 192 bits, 44-bit 100 ms timestamp.
const id = railid.generateV2({ bits: 192 });
const info = railid.decodeV2(id, { bits: 192 });
// { encoded, bits, timestampBits, randomBits, ticks, timestampMs, timestampUs, randomHex }

// No timestamp (a custom format needs force).
const raw = railid.generateV2({ bits: 128, time: null, force: true });

// Decoupled tick and width.
const custom = railid.formatV2({
  bits: 192,
  time: { tick: '1ms', bits: 42 },
  force: true,
});
// custom.warnings: NON_DEFAULT_TIME, DECOUPLED_TIME, SHORT_RANGE

// Batches use one format. The buffer has count * encodedLen bytes.
const ids = railid.generateV2Many({ bits: 192 }, 1000); // string[]
const buffer = railid.generateV2ManyEncoded({ bits: 192 }, 1000); // 32,000 bytes

// Async batches resolve with the same shapes after running off the JS thread.
const asyncIds = await railid.generateV2ManyAsync({ bits: 192 }, 1000);
const asyncBuffer = await railid.generateV2ManyEncodedAsync({ bits: 192 }, 1000);
```

| Preset | Bits | Timestamp | Random | Characters |
|---|---:|---|---:|---:|
| `B32` | 32 | none | 32 | 6 |
| `B64` | 64 | none | 64 | 11 |
| `B126` | 126 | none | 126 | 21 |
| `B192` (default) | 192 | 100 ms / 44 bit | 148 | 32 |
| `B256` | 256 | 10 ms / 48 bit | 208 | 43 |
| `B512` | 512 | 1 ms / 52 bit | 460 | 86 |

- `time` omitted selects the default for `bits`; `time: null` disables the
  timestamp; a profile name such as `'1s'` selects the conventional pair. An
  object `time` requires both `tick` and `bits`.
- `force: true` allows non-preset lengths, timestamps on short lengths, no
  timestamp on long lengths, and decoupled tick/width pairs.
  `generateV2`/`generateV2Buffer` emit the warnings on every call through
  `process.emitWarning`; `formatV2` returns them in `warnings`. Batch calls
  emit the format warnings once per call.
- The v2 epoch is `2020-01-01T00:00:00Z`. Timestamps are returned as decimal
  strings to preserve 64-bit ticks and 128-bit microsecond values.
- `generateV2Many` and `generateV2ManyEncoded` reject counts above 1,024 (TPM)
  or 1,000,000 (OS-only) before allocating. The async variants
  (`generateV2ManyAsync`, `generateV2ManyEncodedAsync`) apply the same caps
  synchronously, before scheduling work on the libuv thread pool; only the
  generation itself is asynchronous. Errors use the stable codes in
  [Errors](#errors); invalid formats and lengths report `InvalidInput`.
- The async v2 batches keep the TPM profile fail-closed: without a usable TPM
  they reject with `TpmUnavailable` instead of falling back to OS randomness.
- v2 is not wire-compatible with v1. See `docs/SPEC-v2.md` in the repository.
- The `no-tpm` entry point exposes `generateV2`, `generateV2Buffer`,
  `generateV2Many`, `generateV2ManyEncoded`, `generateV2ManyAsync`, and
  `generateV2ManyEncodedAsync` with the OS-only profile.
  Batch encoded buffers use `count * formatV2(format).encodedLen` bytes.

## Caller-provided buffer APIs

The shipped batch form is `generateV4ManyEncodedInto(buffer)` (and its
`OsOnly` counterpart): the caller owns the storage, the buffer length must be a
multiple of 21, and nothing is allocated per call. Prefer it for sustained
throughput; see [RailID v4](#railid-v4-126-bit).

A zero-allocation **single-ID** API with an explicit offset is still not
shipped. It would look like:

```ts
generateInto(target: Buffer, offset?: number): number;
generateOsOnlyInto(target: Buffer, offset?: number): number;
```

- `offset` defaults to 0 and must satisfy `offset + 32 <= target.length`.
- The function writes 32 ASCII bytes and returns the end offset.
- It performs no allocation and no JS string creation.
- It is synchronous only.

That single-ID form is **not shipped** because N-API buffers can be shared
with other JS execution contexts, and napi-rs documents mutable `Buffer` access
as an aliasing hazard. Shipping it safely needs an exclusive-ownership
guarantee, a rejection of `SharedArrayBuffer`-backed buffers, or a custom
writer object. Until then, use the batch APIs.

## Linux and TPM

The Linux x64 glibc TPM binary links against `libtss2` (`tss-esapi`). The
package ships two Linux x64 glibc binaries:

- `railid-tpm.linux-x64-gnu.node` — TPM backend; needs `libtss2`
- `railid.linux-x64-gnu.node` — OS-only; no TSS dependency

`index.js` tries the TPM binary first and falls back to the OS-only binary when
the TPM binary cannot be loaded (for example, when `libtss2` is missing). In
that case `generate()` throws `TpmUnavailable`; `generateOsOnly()` still works.
This preserves fail-closed behavior.

Debian/Ubuntu TPM users need:

```bash
sudo apt install libtss2
```

Alpine, arm64, armv7 and riscv64 ship the OS-only backend only. Those
platforms resolve a per-platform `@neko-makura/railid-<target>` package, so
`generate()` throws `TpmUnavailable` and `generateOsOnly()` is the supported
profile.

Windows uses the system TBS service (`Tbs.dll`) and needs no extra DLL. macOS
ships the OS-only backend.

## Build from source

Requirements:

- Rust 1.88+
- Linux TPM build: `pkg-config`, `libtss2-dev`
- Node.js 18+

```bash
npm run build          # host default
npm run build -- --os-only
npm run build -- --target linux-arm64-musl   # cross target, OS-only
npm run verify         # check every .node binary against its target tag
npm test
```

`node scripts/build.js --list` prints the supported targets. On Linux the
default build produces both TPM and OS-only binaries for x64; other targets
produce the OS-only binary. On Windows it produces the TPM binary. On macOS it
produces both OS-only slices.

Cross-compiling without a matching host is easiest in a container. The helper
installs the toolchain for the requested target:

```bash
docker run --rm -v "$PWD:/src" -w /src/node rust:1.88-alpine \
  sh scripts/build-in-docker.sh linux-arm64-musl
```

## Benchmarks

The Node addon benchmark against UUIDv4 and NanoID is in
[`bench/`](bench/README.md). It includes the latest Windows and Raspberry Pi 4
results.

## Security notes

RailID is an identifier generator. This package does not provide single-use
tokens, expiry, or revocation; enforce those in your application. A RailID
discloses its creation time at 100 ms precision. TPM presence does not prove
the firmware or boot chain is trustworthy.

TPM access is serialized inside the process. Use the async batch APIs for
server workloads so the event loop is not blocked by large batches.

## License

MIT. Copyright (c) 2026 Nekomakura. See [LICENSE](LICENSE).
