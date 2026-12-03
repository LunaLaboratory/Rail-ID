# railid

Rust implementation of RailID (crate `4.4.0`). This repository is MIT-licensed.

- **v1** ([`docs/SPEC-v1.md`](docs/SPEC-v1.md), specification `1.0.0-draft`): a
  192-bit, timestamp-first, URL-safe identifier with cryptographically secure
  randomness.
- **v2** ([`docs/SPEC-v2.md`](docs/SPEC-v2.md)): a separate format generation
  with 16 E024-bit values and an optional timestamp. The v1 API and wire format
  are unchanged.

The v1 layout is:

```text
42-bit timestamp (100 ms ticks, Unix Epoch)
+ 150-bit random (TPM 2.0 GetRandom XOR OS CSPRNG)
= 192 bits = 24 bytes = 32 unpadded Base64URL characters
```

The authoritative format descriptions are
[`docs/SPEC-v1.md`](docs/SPEC-v1.md) and [`docs/SPEC-v2.md`](docs/SPEC-v2.md).

## Install

From crates.io:

```bash
cargo add railid                 # core, no TPM dependency
cargo add railid --features tpm  # standard TPM 2.0 profile
cargo add railid --features serde # canonical string serde support
```

The optional `serde` feature serializes `RailId` and `EncodedRailId` as their
canonical 32-character string and rejects malformed values on deserialization.

## Documentation

| Document | Contents |
|---|---|
| [`docs/SPEC-v1.md`](docs/SPEC-v1.md) | Normative format and implementation appendix |
| [`docs/SPEC-v2.md`](docs/SPEC-v2.md) | v2 format: variable length and optional timestamp |
| [`docs/SPEC-v4.md`](docs/SPEC-v4.md) | v4 126-bit native format: day timestamp, encoding, vectors |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Module map, pipelines, concurrency, safety |
| [`docs/BUILD.md`](docs/BUILD.md) | Platform prerequisites, feature matrix, scripts |
| [`docs/TESTING.md`](docs/TESTING.md) | Test layers, hardware checks, conformance coverage |
| [`docs/SECURITY.md`](docs/SECURITY.md) | Guarantees, non-goals, threat model, operational guidance |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Architecture decision records |
| [`docs/README.md`](docs/README.md) | Documentation index and reading paths |

## Quick build

The default build has no TPM dependency and supports OS-only generation:

```bash
cargo build --release
cargo test
```

The standard TPM 2.0 profile is an opt-in feature:

```bash
cargo build --release --features tpm
cargo test --features tpm
```

On Linux, `--features tpm` needs `pkg-config` and `libtss2-dev`. On Windows it
uses the system TBS service. Without the feature, `generate()` returns
`TpmUnavailable` and never falls back silently.

Windows helper:

```powershell
.\scripts\build.ps1          # core, no TPM
.\scripts\build.ps1 -Tpm     # core + TPM backend
```

Linux/macOS helper:

```bash
./scripts/build.sh           # core, no TPM
./scripts/build.sh --tpm     # core + TPM backend
```

See [`docs/BUILD.md`](docs/BUILD.md) for details.

## Source layout

| Path | Contents |
|---|---|
| `src/lib.rs` | Public single-ID API and profile selection |
| `src/id.rs` | v1 bit layout, Base64URL, `RailId`, encoded types |
| `src/clock.rs` | 100 ms tick cache |
| `src/fork.rs` | Fork-generation counter and cache invalidation |
| `src/rand.rs` | Random sources and hybrid XOR/reduction |
| `src/tpm.rs` | Feature gate over the optional `railid-tpm` backend |
| `railid-tpm/src/lib.rs` | Platform TPM 2.0 backend (TSS / TBS) |
| `src/os_random.rs` | Bounded OS buffer and exact 150-bit extraction |
| `src/bulk.rs` | Supervisor bulk generation, streaming, encoded batches |
| `src/v2/` | v2 formats, bit packing, generation, warnings |
| `src/bin/railid.rs` | CLI |
| `benches/native.rs` | Dependency-free native benchmark and recorded results |
| `railid-capi/` | C ABI (`cdylib`), header, and tests |
| `node/` | N-API addon and npm package |
| `python/` | ctypes Python binding (`railid-native`) over the C ABI |
| `go/` | cgo Go binding over the C ABI |
| `tests/conformance.rs` | Public-API conformance tests |
| `tests/v2.rs` | v2 public-API conformance tests |
| `tests/cli.rs` | CLI subcommand and exit-code tests |
| `docs/` | Spec, architecture, build, testing |
| `scripts/` | Build/check helpers |

## Status

- Format, timestamp, encoding, decoding, ordering, and validation: implemented.
- Default build: no TPM dependency; `generate()` returns `TpmUnavailable`.
- TPM 2.0 hybrid profile: opt-in via the `tpm` feature.
- TPM backend on Linux: `tss-esapi` 7.7 in the `railid-tpm` crate. The backend
  uses `/dev/tpmrm0` and `/dev/tpm0`; `TPM2TOOLS_TCTI` / `TCTI` / `TEST_TCTI`
  are honoured only with `RAILID_TPM_ALLOW_TCTI=1`.
- TPM backend on Windows: TPM Base Services (`Tbs.dll`, `Tbsi_Context_Create` +
  `Tbsip_Submit_Command`) with a TPM 2.0 context. No extra SDK or admin rights
  are required for normal `TPM2_GetRandom` use.
- Other targets: the library builds and tests, but the TPM profile returns
  `TpmUnavailable` instead of silently using OS randomness.
- Degraded OS-only generation is available only through an explicit profile or
  `generate_os_only()`.
- Bulk OS-only generation uses supervisor workers, a bounded 8 KiB OS random
  buffer per worker, and exact 150-bit extraction.
- v2 format: presets, custom formats with warnings, Node/CLI APIs: implemented.
  The v1 API and wire format are unchanged.
- Single-ID OS generation uses a thread-local 8 KiB OS byte pool and a cached
  100 ms tick clock. `generateBuffer()` / `generateOsOnlyBuffer()` return the
  32 encoded bytes without a JS string.
- RailID is an identifier generator, not an authentication or one-time-token
  system. Single use, expiry, and revocation belong in the application. See
  [`docs/SECURITY.md`](docs/SECURITY.md).

## Not provided

- Single-use or replay prevention
- Issuer signatures or authenticity proofs
- Revocation or expiry
- Confidentiality of creation time
- Trust in the TPM platform or boot chain
- Constant-time/side-channel guarantees

These are deliberate non-goals. If you need them, implement them at the
application layer or in a separate service.

## v1 layout

| Field | Bits | Position |
|---|---:|---|
| Timestamp | 42 | bits 191..150 |
| Random | 150 | bits 149..0 |

Bits are MSB-first. The timestamp occupies bytes 0..=4 and the top two bits of
byte 5. The random field occupies the low six bits of byte 5 and bytes 6..=23.

The 19-byte random accessor (`RailId::random`, `railid::random`) returns a
right-aligned 150-bit value: the two most significant bits of byte 0 are always
zero. `RailId::from_parts` likewise ignores those two bits.

## Usage

```rust
use railid::{RailId, Profile, RailIdError};

fn main() -> Result<(), RailIdError> {
    // Standard TPM profile. Requires the `tpm` feature; without it this
    // returns TpmUnavailable.
    let id = railid::generate()?;
    println!("{id}");

    // Deterministic construction (for tests, fixtures, or replay).
    let fixture = RailId::from_parts(0, [0u8; 19])?;
    assert_eq!(fixture.to_string(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    assert_eq!(fixture.timestamp(), 0);

    // Decode and inspect.
    let decoded = RailId::decode(&id.encode())?;
    println!(
        "ticks={} unix_ms={} random_prefix={:02x}",
        decoded.timestamp(),
        decoded.timestamp_millis(),
        decoded.random()[0]
    );

    // Explicitly degraded: OS CSPRNG only, no TPM.
    if std::env::var_os("ALLOW_DEGRADED_RAILID").is_some() {
        let degraded = railid::generate_with_profile(Profile::OsOnlyDegraded)?;
        println!("{degraded}");
    }

    Ok(())
}
```

### API summary

| Function | Purpose |
|---|---|
| `generate()` | Generate with TPM hybrid profile |
| `generate_string()` | Generate and encode |
| `generate_with_profile(Profile)` | Select TPM hybrid or explicit degraded mode |
| `generate_os_only()` | Explicit degraded mode |
| `generate_with_profile_and_time(Profile, SystemTime)` | Deterministic clock, system entropy |
| `generate_with_source(Profile, ticks, &mut RandomSource)` | Conformance tests / custom transport |
| `generate_many(count, Profile)` | Bulk generation; OS-only supervisor / TPM 64-byte reads |
| `generate_many_strings(count, Profile)` | Bulk generation plus Base64URL encoding |
| `for_each_many_strings(count, Profile, Fn(String))` | Stream owned strings to an in-worker consumer |
| `for_each_many_encoded(count, Profile, Fn(&str))` | Stream borrowed encoded strings (no allocation) |
| `generate_many_encoded_batch(count, Profile)` | One contiguous encoded batch |
| `EncodedRailId` / `EncodedBatch` | Stack / contiguous Base64URL representations |
| `bulk_worker_count(count)` | Recommended OS-only worker count |
| `RailId::from_parts(ticks, random)` | Assemble from fields |
| `RailId::timestamp()` / `timestamp_millis()` | Extract time |
| `RailId::random()` | Extract the 150-bit random field |
| `RailId::encode()` / `RailId::decode()` | Base64URL round trip |

`RailId` implements `Display`, `FromStr`, `Copy`, `Eq`, `Ord`, and `Hash`.
Binary comparison (`Ord` on `RailId` or `to_bytes()`) is chronological at
100 ms granularity. **Do not sort the encoded strings and assume chronological
order**; standard Base64URL is not order-preserving.

## RailID v2

`railid::v2` is a separate format generation for variable-length IDs with an
optional timestamp. The v1 types above are unchanged.

| Preset | Bits | Timestamp | Random | Characters |
|---|---:|---|---:|---:|
| `B32` | 32 | none | 32 | 6 |
| `B64` | 64 | none | 64 | 11 |
| `B126` | 126 | none | 126 | 21 |
| `B192` (default) | 192 | 100 ms / 44 bit | 148 | 32 |
| `B256` | 256 | 10 ms / 48 bit | 208 | 43 |
| `B512` | 512 | 1 ms / 52 bit | 460 | 86 |

The v2 epoch is `2020-01-01T00:00:00Z`. Tick profiles are `1d/24`, `1h/32`,
`1s/40`, `100ms/44`, `10ms/48`, `1ms/52`, and `0.1ms/64`. Custom lengths from
16 to 1024 bits are available through `Format::force`, which always returns
non-fatal warnings (custom length, timestamp without a default, decoupled
tick/width, short random field, short range, and so on).

```rust
use railid::v2::{decode, generate, Format, Preset};

let format = Format::preset(Preset::B192);
let id = generate(&format)?;              // 32 characters
let parsed = decode(&format, &id.to_string())?;
assert_eq!(parsed.timestamp_ticks(), id.timestamp_ticks());
```

v2 is not wire-compatible with v1. A `B192` v2 value has the same length as a
v1 value but uses the 2020 epoch and a 44-bit timestamp. See
[`docs/SPEC-v2.md`](docs/SPEC-v2.md). Generation uses the same `tpm` feature and
`Profile` semantics as v1.

Batches use one format for every value:

```rust
use railid::v2::{generate_many_encoded, Format, Preset};
use railid::Profile;

let format = Format::preset(Preset::B192);
let batch = generate_many_encoded(&format, 1024, Profile::OsOnlyDegraded)?;
assert_eq!(batch.as_bytes().len(), 1024 * 32);
let first = batch.get(0).unwrap();
```

`generate_many_strings` returns one string per value. The OS-only profile
parallelizes encoded batches across scoped workers; TPM generation remains
serialized.

## RailID v4

`railid::v4` adds a native 126-bit format. The 192-bit format remains the v1
format and API; v4 does not add a second 192-bit API.

| Item | v4-126 |
|---|---|
| Layout | 24-bit UTC day + 102-bit random |
| Epoch | 2020-01-01T00:00:00Z |
| Day source | Cached 100 ms wall-clock tick with a monotonic floor |
| Range | `0..=16_777_215` days, all reachable; out of range is an error |
| Encoding | 21 unpadded Base64URL characters |
| Collision | `n² / 2^103` per UTC day |

```rust
use railid::v4::Id126;

let id = Id126::generate_os_only()?;  // TPM hybrid via Id126::generate(Profile::TpmHybrid)
let text = id.encode();               // 21 characters
let parsed = Id126::decode(&text)?;
assert_eq!(parsed.timestamp_days(), id.timestamp_days());
```

Node uses `generateV4()` for one 21-character string,
`generateV4Buffer()` for 21 encoded bytes, and `generateV4ManyEncoded(count)`
for a contiguous batch. OS-only batches below 64K IDs run serially; larger
batches use up to one scoped worker per 16K IDs, capped by the effective CPU
count (`os_worker_count`). That cap is the smaller of
`available_parallelism`, the Windows process affinity mask, and a Linux cgroup
CPU quota. `RAILID_MAX_WORKERS` (read once at first use) can lower it further:
`1` forces the serial path, while unset, empty, or invalid values keep the
automatic cap. TPM batches stay serialized and fail-closed: each
`TPM2_GetRandom` command supplies up to 52 bytes (four 13-byte random fields),
so a 1,024-ID batch issues 256 TPM commands instead of one per ID.
A worker panic is returned as `WorkerFailure` instead of unwinding into the
host. The `no-tpm` entry maps those names to the OS-only
variants. C ABI revision 4 exposes `railid_v4_generate_encoded` and
`railid_v4_generate_os_only_encoded`; the CLI uses `--v4`. Revision 5 adds
the v5 entry points below. See
[`docs/SPEC-v4.md`](docs/SPEC-v4.md). v4-126 is not v2 `B126` (v2 B126 has no
timestamp).

## RailID v5 (draft)

`railid::v5` provides timestamp-less identifiers in two widths. They are
wire-identical to the equivalent v2 values (custom 192-bit with no timestamp,
and the `B126` preset) but use dedicated types instead of v2 format objects.

| Item | `v5-192` | `v5-126` |
|---|---|---|
| Random | 192 bits | 126 bits |
| Binary | 24 bytes | 16 bytes (two trailing bits zero) |
| Encoded | 32 unpadded Base64URL characters | 21 unpadded Base64URL characters |
| Clock | not read | not read |
| Ordering | none | none |
| Collision | `n² / 2^193` | `n² / 2^127` |

```rust
use railid::v5::{Id126, Id192};

let id = Id192::generate_os_only()?;   // or Id192::generate(Profile::TpmHybrid)
let text = id.encode();                // 32 characters
let parsed = Id192::decode(&text)?;

let id = Id126::generate_os_only()?;   // 21 characters, no timestamp
```

CLI: `railid generate --v5-192 [--degraded]`, `--v5-126`, and
`decode` / `inspect` with the matching flag. Batch APIs are
`generate_many_192_encoded` / `generate_many_126_encoded` (plus `_into`,
`_strings`, and `for_each_many_*`); large OS-only batches use the shared worker
cap, while TPM batches stay serialized. Encoded strings are **not**
self-describing: a 32-character v5 value looks like v1, and a 21-character v5
value looks like v4/B126. Always decode with the intended type and store an
external format tag when values are mixed. C ABI revision 5 adds `railid_v5_192_generate_encoded`,
`railid_v5_126_generate_encoded`, and their `*_os_only_encoded` variants;
Node exposes `generateV5192` / `generateV5126` (plus Buffer, batch and
decode forms), Python `generate_v5_192` / `generate_v5_126`, and Go
`GenerateV5_192` / `GenerateV5_126`. In the native benchmark, v5-126
generation plus encoding is roughly 1.4x faster than v4 and 2.1x faster than
v2 `B126`; v5-192 is about 1.25x faster than v1 (no clock read). Decoding
is now about 17-25 ns/ID for v5 and 1.02-1.03x the speed of v1/v4, with v2
comparable to v4/v5 after correcting a benchmark artifact (the old row
measured a bit-by-bit `random_bytes()` accessor, not decoding). See
[`benches/results/20261204-v5-format-comparison.md`](benches/results/20261204-v5-format-comparison.md)
and [`benches/results/20261204-v5-decode-optimized.md`](benches/results/20261204-v5-decode-optimized.md)
for the full comparison and the decoder optimization. See [`docs/SPEC-v5.md`](docs/SPEC-v5.md).

## Bulk generation

`generate_many(count, profile)` avoids an ID pool and creates workers only for
the duration of the call:

- **OS-only profile:** the caller is the supervisor. The request is split into
  contiguous chunks and generated by scoped worker threads. Each worker keeps a
  bounded 8 KiB OS CSPRNG buffer (`OS_RANDOM_BUFFER_BYTES`) and consumes exactly
  150 bits per ID across byte boundaries, so the two excess bits are not wasted
  and `getrandom` is called once per buffer rather than once per ID. Workers are
  capped so each chunk is around `BULK_MIN_IDS_PER_WORKER` IDs; small batches
  stay sequential to avoid thread-startup overhead. The worker cap also honors
  the process affinity mask, a Linux cgroup CPU quota, and `RAILID_MAX_WORKERS`.
  `generate_many_strings` also performs Base64URL encoding inside the workers.
- **TPM profile:** the TPM is a single device, so commands remain serialized.
  The bulk path requests `TPM_BULK_READ_BYTES` (64) bytes per
  `TPM2_GetRandom`, slices them into fresh 19-byte chunks, and retains leftover
  bytes for the next ID. Each RailID still receives 19 distinct TPM bytes. With
  a 64-byte read, a single TPM command can supply up to three RailIDs.

The timestamp is captured per ID when it is assembled. Parallel OS-only output
preserves chunk order but does not guarantee globally chronological order across
chunks; sort by `RailId` if needed.

Measured on the reference Windows host (real TPM 2.0, 12 logical CPUs, IDs only):

| Path | ops/sec | Note |
|---|---:|---|
| OS-only sequential loop | 16.49M | one thread |
| OS-only `generate_many` supervisor | 83.15M | 12 workers, 1M IDs, 8 KiB OS buffer per worker |
| TPM loop, 19-byte reads | 210.68 | one thread |
| TPM `generate_many`, 64-byte reads | 360.81 | 1.71x; TPM command latency grows with byte count |

Returning a materialized `Vec<String>` moves string ownership to the caller and
makes one million independent allocations and cross-thread deallocations. For
bulk string output, prefer:

- `for_each_many_encoded`: borrowed `&str` callback, no per-ID allocation,
  ~66.6M ops/s.
- `generate_many_encoded_batch`: one contiguous encoded buffer, ~56.5M ops/s.
- `for_each_many_strings`: owned `String` per ID, ~45.8M ops/s.

For comparison, `Vec<String>` reached ~15.6M ops/s and IDs-only generation
~83.2M ops/s. Node.js `crypto.randomUUID` reached ~105.0M ops/s across 12
threads when only reading `.length`; that path does not force V8 to flatten the
cons string. When the string content is actually copied into a buffer, Node
measured ~3.32M ops/s single-threaded and ~11.63M ops/s across 12 threads, while
RailID's sequential owned-string path reached ~9.25M and its encoded batch
~56.5M. Compare content-consuming modes, not `.length`-only. Base64 arithmetic
is cheap (`encode_array` ~11-17 ns); per-ID `String` allocation is the dominant
string cost.

The OS buffer is intentionally bounded: 8 KiB per worker, so twelve workers use
about 96 KiB of transient buffer memory. It is not an ID pool and is not
retained between calls.

Benchmark figures are from the development workspace. The native benchmark is
[`benches/native.rs`](benches/native.rs) (`cargo bench --bench native`); the
Node harness and result files are in [`node/bench/`](node/bench/README.md).
The numbers are machine-dependent. Rust is the primary optimization target.

On the reference Ryzen 5 8500G (bench profile with fat LTO), the native
benchmark measures 7.98 ns per OS-only `RailId`, 12.38 ns including encoding,
7.28 ns/ID for `generate_many_encoded_batch`, and 3.54 ns/ID for
`generate_many_encoded_into` at 1M IDs. See
[`benches/results/20261130-windows-amd64-native-v3.md`](benches/results/20261130-windows-amd64-native-v3.md).

On Raspberry Pi 4 (Cortex-A72, arm64), the same v3.0.0 source measures
240.91 ns per OS-only `RailId`, 278.32 ns including encoding, 63.35 ns/ID for
`generate_many_encoded_into`, and 3.97x scaling at 4 workers. The Node arm64
addon measures 843.86 ns single and 87.28 ns/ID batch. See
[`benches/results/20261130-rpi4-arm64-v3.md`](benches/results/20261130-rpi4-arm64-v3.md).

SSSE3 encoding was evaluated for v1. For 32-byte IDs the target-feature call
and XMM save/restore cost more than the scalar pair-table encoder (30-35 ns vs
about 17.5 ns for generate+encode in the non-LTO harness), so the scalar path
remains the default. The single-ID tick cache uses `GetTickCount64` on Windows,
`CLOCK_MONOTONIC_COARSE` on 64-bit Linux, and `mach_continuous_time` on macOS;
other platforms keep the `Instant`-based clock. A WSL2 Linux run and its
getrandom caveats are in
[`benches/results/20261130-linux-x86_64-wsl-v3.md`](benches/results/20261130-linux-x86_64-wsl-v3.md);
macOS is compile-checked for `aarch64-apple-darwin`.

## TPM requirements

The conforming profile is enabled with the `tpm` feature and needs a working
TPM 2.0 plus the platform backend:

On Linux, the TSS 2.0 libraries are also required:

```bash
# Debian / Ubuntu (development headers and pkg-config)
sudo apt install pkg-config libtss2-dev
```

On Windows, the crate links to the system `Tbs.dll` through `windows-sys`. A
TPM 2.0 device must be present and enabled; no Windows SDK, custom driver, or
elevated privileges are needed for `TPM2_GetRandom`. TPM commands are serialized
within the process because a TPM is a single device.

At runtime the crate:

1. opens the platform TPM transport:
   - Linux: tries `/dev/tpmrm0` (kernel resource manager) and `/dev/tpm0`;
     honours `TPM2TOOLS_TCTI` / `TCTI` / `TEST_TCTI` only when
     `RAILID_TPM_ALLOW_TCTI=1` is set (for software TPM transports);
   - Windows: creates a TBS context with `includeTpm20` and submits commands
     through TBS;
2. calls `TPM2_GetRandom` and continues on partial responses until 19 bytes are
   obtained;
3. obtains 19 bytes from the OS CSPRNG independently;
4. XORs the buffers and retains the upper 150 bits.

If the TPM is unavailable or fails, generation returns an error. There is no
silent OS-only fallback, and no TPM ownership, clearing, or provisioning is
performed.

## CLI

```text
railid generate [--degraded] [--bits N [--time PROFILE] [--time-bits N] [--no-time] [--force]]
railid generate-many <count> [--degraded] [--raw] [--output PATH]
railid decode <id> [--bits N ...]
railid inspect <id>
```

`--degraded` prints a warning to stderr and uses OS randomness only. The
`generate-many` command uses the parallel encoded batch path in chunks of one
million IDs: one ID per line by default, `--raw` writes 32-byte records without
separators, and `--output PATH` writes to a file instead of stdout. Regular
file output is written to a temporary file in the same directory and renamed on
success, so generation/write failures leave the existing target untouched; an
existing target is replaced and a symlink is replaced rather than followed.
FIFOs and device files are written directly instead of being replaced. Before
the rename, the target is re-checked: if it changed type or was replaced during
generation, the command fails and leaves it untouched. The default binary has
no TPM feature, so `generate` (without `--degraded`) returns
`TpmUnavailable`; build with `--features tpm` or install with
`cargo install railid --features tpm` for the standard profile.

`--bits` selects the v2 format. `--time` accepts `1d`, `1h`, `1s`, `100ms`,
`10ms`, `1ms`, or `0.1ms`; `--time-bits` overrides the conventional width;
`--no-time` removes the timestamp; `--force` allows a custom format and prints
its warnings to stderr. Without `--bits`, the CLI keeps the v1 behavior.

## Node.js

Native N-API bindings live in [`node/`](node/README.md). The npm package is
`@neko-makura/railid`; it exposes sync single/batch APIs and async batch APIs.
TPM-less hosts can import `@neko-makura/railid/no-tpm`, where `generate()` uses
the explicit OS-only profile; the default entry remains fail-closed.

The Node binding is maintained for compatibility. Rust is the primary
optimization target; new performance work is measured with the native
benchmark (see below), and Node applications should prefer the batch APIs for
throughput.

v2 is available through `generateV2({ bits, time, force })`,
`generateV2Buffer`, `generateV2Many(format, count)`,
`generateV2ManyEncoded(format, count)`, `decodeV2(input, format)`, and
`formatV2`. The same functions exist on the `no-tpm` entry point.

```bash
cd node
npm run build
npm test
```

Linux TPM builds need `pkg-config` and `libtss2-dev`. Prebuilt addons cover
Linux x64 (glibc TPM + OS-only, musl OS-only), Linux arm64 (glibc + musl),
Linux armv7 and riscv64 (glibc), Windows x64/arm64 (TPM), and macOS x64/arm64
(OS-only). See [`node/README.md`](node/README.md) for the platform matrix, API
and fallback behavior.

The native benchmark against UUIDv4 and NanoID is in
[`node/bench/`](node/bench/README.md). The Rust-only benchmarks are
[`benches/native.rs`](benches/native.rs) and [`benches/v4.rs`](benches/v4.rs):

```bash
cargo bench --bench native
cargo bench --bench native -- --quick
cargo bench --bench native --features tpm -- --tpm
cargo bench --bench v4
cargo bench --bench v4 -- --quick
```

The v4 harness reports ns/ID and Mops/s for single-ID generation, the batch
sizes used by the v4 performance report, the allocating batch API, and the
`from_parts`/`encode_array` microbench. See
[`benches/README.md`](benches/README.md) for method and profile caveats.

## C ABI

[`railid-capi/`](railid-capi/README.md) builds a C shared library with a small,
fail-closed API in [`railid-capi/railid.h`](railid-capi/railid.h):

```bash
cargo build --manifest-path railid-capi/Cargo.toml --release
cargo build --manifest-path railid-capi/Cargo.toml --release --features tpm
```

The functions write into caller-owned buffers and return status codes:
`railid_generate_encoded`, `railid_generate_os_only_encoded`,
`railid_v4_generate_encoded`, `railid_v4_generate_os_only_encoded`,
`railid_generate_many_encoded`, `railid_reset_after_fork`, `railid_version`,
`railid_error_message`, and `railid_abi_version`. The v1 functions produce
32 encoded bytes; the v4 functions produce 21 (`RAILID_V4_ENCODED_LEN`). A
batch needs `count * 32` bytes (`count == 0` accepts `NULL`); requests above
`isize::MAX` and short buffers are rejected before writing. The v4 TPM profile
and the v1 TPM profile never fall back to OS-only randomness. Check
`railid_abi_version()` (`RAILID_ABI_VERSION`, currently `4`) at load time.
Linux/macOS builds use unversioned library names that match their
SONAME/install name, so a normal `-lrailid` link loads without a manual symlink.
Generated buffers contain ASCII Base64URL without a terminator; on a non-OK
return, bytes already written are partial.

## Python and Go bindings

Both bindings call the C ABI and require a built `railid` shared library
(`railid.dll`, `librailid.so`, or `librailid.dylib`).

Python (`railid-native`, import `railid`, standard-library `ctypes` only):

```python
from railid import generate, generate_v4, generate_many_encoded

print(generate(profile="os-only"))
print(generate_v4(profile="os-only"))
print(len(generate_many_encoded(profile="os-only", count=100)))
```

```bash
cargo build --manifest-path railid-capi/Cargo.toml --release
RAILID_LIBRARY=$PWD/railid-capi/target/release/librailid.so \
  python -m pytest python/tests
```

Go (`github.com/LunaLaboratory/Rail-ID/go`):

```go
package main

import (
    "fmt"
    railid "github.com/LunaLaboratory/Rail-ID/go"
)

func main() {
    id, err := railid.GenerateV4(railid.OSOnly)
    if err != nil { panic(err) }
    fmt.Println(id)
}
```

See [`python/README.md`](python/README.md), [`go/README.md`](go/README.md),
and [`docs/WASM-FEASIBILITY.md`](docs/WASM-FEASIBILITY.md).

## Testing

```bash
cargo test                                      # core, no TPM
cargo test --features tpm                       # core + TPM backend
cargo test --manifest-path railid-tpm/Cargo.toml # backend unit tests (stub by default)
cargo clippy --all-targets --features tpm -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --features tpm
```

On Linux, the TPM feature requires `pkg-config` and `libtss2-dev`. On Windows,
`cargo test --features tpm` exercises the TBS command marshalling/parsing tests
and the generation test. The generation test accepts a clean `TpmUnavailable` on
machines without a TPM; set `RAILID_REQUIRE_TPM=1` to require real hardware:

```powershell
$env:RAILID_REQUIRE_TPM = "1"
cargo test --features tpm --test conformance windows_tpm_profile_generates_or_fails_closed
```

The test suite covers known vectors, all bit boundaries, round trips, malformed
input, timestamp overflow, binary ordering, hybrid XOR, partial TPM reads, TBS
wire format, and failure propagation (including the no-fallback rule).

A Linux container can compile the TPM backend without changing the host:

```bash
docker run --rm -v "$PWD:/work" -w /work -e CARGO_TARGET_DIR=/tmp/target \
  rust:1.85-bookworm bash -c \
  'apt-get update -qq && apt-get install -y -qq pkg-config libtss2-dev >/dev/null && cargo test --features tpm'
```

See [`docs/TESTING.md`](docs/TESTING.md) for the test matrix, hardware checks,
and known gaps.

## Security notes

See [`docs/SECURITY.md`](docs/SECURITY.md) for the full threat model and
non-goals. Key points:

- In the TPM profile, randomness comes only from the TPM and OS CSPRNG.
  Timestamps, PIDs, and counters are never used as random seeds.
- A RailID discloses its creation time at 100 ms precision. Do not publish one
  where creation time is sensitive.
- Collision probability is negligible but not a mathematical guarantee. Enforce
  uniqueness in the persistence layer.
- TPM presence alone does not make a platform trustworthy; assess the TPM,
  firmware, and boot chain separately.
- The OS-only profile is degraded and is never selected automatically.
- The single-ID OS path buffers randomness and caches the 100 ms tick. Unix
  children invalidate both automatically after `fork`; call
  `railid::reset_after_fork()` if you manage process state yourself.
- Linux builds from this repository and the prebuilt addons use the raw
  `getrandom(2)` syscall so `LD_PRELOAD` cannot replace libc's `getrandom`.
  Downstream `cargo add` builds must set
  `RUSTFLAGS='--cfg getrandom_backend="linux_raw"'` for the same hardening.
  TPM TCTI environment variables are ignored unless
  `RAILID_TPM_ALLOW_TCTI=1` is set.
- A RailID is not a bearer token. If it grants access or credit, enforce single
  use in the application.

## Dependencies

The core `railid` crate has one direct dependency:

| Crate | Version | Role |
|---|---|---|
| `getrandom` | 0.4 | OS CSPRNG |

The optional `railid-tpm` backend adds only platform-specific TPM libraries:

| Crate | Version | Role |
|---|---|---|
| `tss-esapi` | 7.7 (Linux, `linux` feature) | TPM 2.0 `GetRandom` via TSS ESAPI |
| `windows-sys` | 0.61 (Windows, `windows` feature) | TPM 2.0 `GetRandom` via TBS |

Versions are caret requirements; `Cargo.lock` records the tested versions.

## License

This repository is MIT-licensed. Copyright (c) 2026 Nekomakura. See
[`LICENSE`](LICENSE).
