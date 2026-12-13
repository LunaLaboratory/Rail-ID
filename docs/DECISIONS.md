# RailID design decisions

Short architecture decision records for the Rust implementation. Each record
states the context, the decision, and the consequences. The normative wire
format remains [SPEC-v1.md](SPEC-v1.md).

## ADR-001: 192-bit timestamp-first layout

**Status:** Accepted

**Context:** IDs must be URL-safe, fixed length, sort approximately by creation
time, and carry enough randomness to avoid coordination.

**Decision:** Use 42 bits of 100 ms Unix ticks followed by 150 random bits,
MSB-first, encoded as 32 unpadded Base64URL characters. Binary comparison is
chronological because the timestamp is the most significant field.

**Consequences:** The format is compact and sortable, but the creation time is
disclosed at 100 ms precision. Encoded strings are not order-preserving, so sort
the binary value or `RailId`, not the Base64URL text.

## ADR-002: TPM 2.0 + OS CSPRNG hybrid, fail-closed

**Status:** Accepted

**Context:** A hardware RNG is desirable, but a single entropy source is a
single point of failure.

**Decision:** Fetch 19 bytes from `TPM2_GetRandom` and 19 bytes from the OS
CSPRNG independently, XOR them, and keep the upper 150 bits. If either source
fails, return an error.

**Consequences:** The output remains uniform if either source is uniform. The
standard profile is available through the `tpm` feature and then requires a
working TPM on supported platforms. Without the feature, `generate()` returns
`TpmUnavailable`; there is no silent degraded path.

## ADR-003: OS-only is explicit and degraded

**Status:** Accepted

**Context:** Some systems intentionally have no TPM, and tests need a
software-only path.

**Decision:** Expose `Profile::OsOnlyDegraded` and `generate_os_only()` as
explicit opt-ins. The standard `generate()` never selects them.

**Consequences:** Callers must make the trade-off visible in configuration and
logs. The OS-only profile is not equivalent to the standard profile.

## ADR-004: Bulk generation uses scoped supervisor workers

**Status:** Accepted

**Context:** Bulk OS-only generation can use multiple CPUs, but a long-lived
thread pool or an ID inventory would add lifecycle and memory complexity.

**Decision:** Split the request into contiguous chunks, create scoped workers
for the duration of the call, and give each worker a bounded 8 KiB OS CSPRNG
buffer with exact 150-bit extraction. TPM bulk reads 64 bytes per command and
slices them into 19-byte chunks.

**Consequences:** No global worker or ID pool is retained. Results are complete
or an error; partial batches are not exposed. OS-only chunk order is preserved,
but global chronological order is not guaranteed across workers.

## ADR-005: Remove signed, expiring ID pools

**Status:** Accepted (2026-11-25)

**Context:** An optional pool feature provided pre-generated IDs with an Ed25519
manifest, expiry, and a "single-use" contract. Audit found that a serialized
pool can be loaded twice and reissue the same IDs. This is not a bug that a
signature can fix: a stateless verifier cannot distinguish a first use from a
replay. Preventing double spend requires durable consumption state, a trusted
monotonic counter, or a shared ledger. The feature therefore conflated ID
generation with inventory and entitlement management.

**Decision:** Remove the pool module, the `pool` feature, the `ed25519-dalek`
and `sha2` dependencies, and all pool documentation. Keep RailID focused on
generation, decoding, and format validation. If an application needs single use,
expiry, or revocation, it must keep that state in its own database or
consumption service.

**Consequences:** The public API and dependency graph are smaller, and there is
no misleading "single-use" guarantee. Applications that need pre-generated
batches can still call `generate_many` and store the results themselves. A
future pool-like feature, if required, must take an explicit consumption store
and document its trust assumptions rather than claiming stateless replay
protection.

## ADR-006: Do not use a TPM-seeded DRBG for bulk throughput

**Status:** Accepted (2026-11-25)

**Context:** Per-ID `TPM2_GetRandom` is hardware-bound (roughly hundreds of
operations per second). Seeding a CSPRNG/DRBG once from the TPM and generating
many IDs from it would increase throughput.

**Decision:** Do not add a TPM-seeded DRBG. Keep the per-ID TPM + OS hybrid and
the existing 64-byte TPM bulk batching.

**Consequences:** TPM throughput remains device-bound. The implementation avoids
a weaker long-lived DRBG state and keeps the documented per-ID entropy model.
Applications that need higher throughput can use the explicitly degraded
OS-only profile or pre-generate IDs with `generate_many` and manage them
themselves.

## ADR-007: Minimal dependencies and caret requirements

**Status:** Accepted (2026-11-25)

**Context:** The wire format and entropy behavior must not drift with
uncontrolled dependency updates.

**Decision:** Keep the dependency surface as small as possible. The core crate
uses only `getrandom`; Base64URL encoding and decoding are implemented locally
for the fixed 32-character form. Use caret requirements in the published
manifests and commit a lockfile for the tested resolution.

**Consequences:** Reproducible local builds without forcing exact versions on
downstream consumers. Dependency updates are deliberate changes that require
re-running the conformance suite.

## ADR-008: Split the TPM backend and keep the core dependency-free

**Status:** Accepted (2026-11-25)

**Context:** The TPM backend needs platform system libraries (`libtss2-dev` on
Linux). If that backend is a default feature of the core crate, `cargo add
railid` fails on machines without TSS, and docs.rs needs a TPM build
environment. The backend is also the only part that needs unsafe Windows FFI.

**Decision:** Move the TPM transport into the separate `railid-tpm` crate.
`railid` is the facade: `default = []`, and `tpm = ["dep:railid-tpm",
"railid-tpm/linux", "railid-tpm/windows"]`. The core crate keeps the format,
OS-only generation, bulk generation, and a `TpmUnavailable` stub.

**Consequences:** `cargo add railid` builds anywhere. The standard profile is
explicit (`--features tpm`). Publishing requires `railid-tpm` to be released
before `railid`. The core crate has no `tss-esapi` or `windows-sys` dependency.

## ADR-009: Thread-local OS pool and cached 100 ms clock

**Status:** Accepted (2026-11-27)

**Context:** The single-ID OS-only path called `getrandom` once per ID and called
`SystemTime::now` for every timestamp. Benchmarking showed this dominated
`generate_os_only`, while the bulk path already amortized both costs.

**Decision:** Keep a thread-local 8 KiB OS byte pool for the single-ID and
hybrid OS half, and a thread-local 100 ms `TickClock` that refreshes once per
tick and never moves backwards. Bulk OS-only workers refresh the clock every
4,096 IDs. Explicit-time APIs bypass both caches. The bulk worker count remains
`available_parallelism()`; tuning on the reference 12-thread host showed 12
workers was fastest.

**Consequences:** `generate_os_only` no longer pays a per-ID OS CSPRNG call. The
timestamp remains within its 100 ms resolution. The caches are per thread, so
concurrent generation needs no lock. TPM hardware latency still dominates the
standard profile.

## ADR-010: One npm tarball with per-platform prebuilt addons

**Status:** Accepted (2026-11-27)

**Context:** The Node package must load on Linux glibc and musl, arm64, armv7
and riscv64, on Windows x64 and arm64, and on macOS x64 and arm64. Per-platform
npm packages (the napi-rs default) would require one manual, OTP-protected
`npm publish` per platform and a resolver that downloads optional
dependencies at install time.

**Decision:** Keep a single `@neko-makura/railid` tarball containing every
prebuilt `*.node`. File names use the runtime tag
`<platform>-<arch>[-<libc>]`, and `index.js` selects one from
`process.platform`, `process.arch` and the detected libc. The TPM backend is
built only for Linux x64 glibc and Windows, where it is tested; musl, arm64,
armv7 and riscv64 ship the OS-only backend. `scripts/verify.js` checks every
binary's container format and architecture against its file name, and CI runs
the addon on native arm64 runners and under QEMU for armv7 and riscv64.

**Consequences:** Installation is a single artifact with no post-install
network access or optional-dependency resolution, at the cost of a larger
tarball (about 14 MB before compression). Platforms without a TPM backend fail
closed for `generate()` and use `generateOsOnly()`. Adding a target means
adding one build job, one artifact name and one row in the platform table.

## ADR-011: A TPM-less entry point instead of implicit fallback

**Status:** Accepted (2026-11-27)

**Context:** Devices such as a Raspberry Pi 4 have no TPM 2.0 device. On those
hosts the default `generate()` fails closed, so every call site must remember to
use `generateOsOnly()`. The security model requires the degraded profile to be
an explicit, visible choice rather than a runtime fallback.

**Decision:** Keep the default entry point fail-closed and add
`@neko-makura/railid/no-tpm`. It exports the same functions, maps
`generate`/`generateBuffer`/batch calls to the OS-only profile, and reports
`backend() === "os-only"`. Applications opt in at the import site, so the
degraded profile stays visible in code, configuration and logs.

**Consequences:** TPM-less deployments use one import and unchanged call sites.
The default entry never silently uses OS randomness, and the TPM hybrid output
format is unchanged. The npm tarball gains two small wrapper files; no native
binary changes.

## ADR-012: RailID v2 is a separate format generation

**Status:** Accepted (2026-11-28)

**Context:** RailID v1 is fixed at 192 bits with a 42-bit timestamp. Some
deployments want shorter or longer values and an optional timestamp, but the v1
wire format and the v1 API must remain stable.

**Decision:** Add `railid::v2` as a separate type and format. v1 is unchanged.
v2 uses the 2020-01-01 epoch, optional 0–64-bit timestamps (multiples of 4 or
6), and six fixed
presets (32/64/126/192/256/512). Custom lengths from 16 to 1024 bits are
available only through an explicit force path that always returns warnings.
The format is not encoded in the value; decoding requires the expected format.
Timestamp arithmetic is 128-bit. v1/v2 wire compatibility is not provided.

**Consequences:** A `B192` v2 string has the same length as a v1 token but a
different epoch and field layout; a v2 decoder accepts a v1 token structurally.
Applications that store both must tag the format externally. Custom formats are
explicit and auditable through warnings. The v1 API and tokens are unaffected.

## ADR-013: Fork invalidation and explicit trust boundaries

**Status:** Accepted (2026-11-28)

**Context:** The single-ID OS path buffers up to 8 KiB of OS randomness per
thread and caches the current 100 ms tick. `fork(2)` copies both, so a child
would replay the parent's buffered bytes and emit duplicate IDs. Separately, on
Linux the default `getrandom` backend calls libc's `getrandom`, which
`LD_PRELOAD` can replace, and the TPM backend honored `TPM2TOOLS_TCTI` from the
environment by default.

**Decision:** On Unix, register a `pthread_atfork` child handler that advances a
process-wide generation counter; the byte pool, the 100 ms clock, and the v2
tick cache discard inherited state when the generation changes. Provide
`railid::reset_after_fork()` for explicit resets. Record the owning process in
the Linux TPM context and reopen it after a fork. Build Linux targets with
getrandom's raw `getrandom(2)` backend so libc interposition does not reach the
RNG. Ignore TCTI environment variables unless `RAILID_TPM_ALLOW_TCTI=1`.

**Consequences:** Forked processes generate fresh IDs without user action. The
generation check costs one atomic load per pool/clock use. The raw backend
requires Linux 3.17+ and no longer falls back to `/dev/urandom`. Software TPM
transports require an explicit opt-in. Process-level code injection and a
compromised environment remain outside the threat model, and the docs state
that boundary.

## ADR-014: Per-platform npm packages instead of one bundled tarball

**Status:** Accepted (2026-12-03)

**Context:** The npm package `@neko-makura/railid` bundled every native slice
(`railid.<target>.node`, plus `railid-tpm.linux-x64-gnu.node`) in a single
tarball. Building the darwin slice needs a macOS runner, and `node-package`
declared `node-macos` in `needs`, so `npm-publish` could not run without it.
GitHub Actions stopped allocating macOS runners for this repository and left the
`v4.4.0` CI run queued for hours with no jobs; 4.4.0 shipped to crates.io but
never reached npm. A missing runner must not be able to hold every platform
hostage, and skipping the darwin slice is not acceptable either, because npm
installs the newest main package and macOS users would lose their addon.

**Decision:** Split the native slices into per-platform packages
`@neko-makura/railid-<target>` for every build script target (`linux-x64-gnu`,
`linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl`, `linux-arm-gnu`,
`linux-riscv64-gnu`, `win32-x64-msvc`, `win32-arm64-msvc`, `darwin-x64`,
`darwin-arm64`). Each carries only its own slice or slices, declares `os`, `cpu`,
and `libc` so npm installs exactly one, and exposes the addon through a small
`index.js` that keeps the existing TPM-then-OS-only selection. The main package
becomes pure JavaScript and declares every platform package in
`optionalDependencies`, so installation succeeds when the matching platform
package exists and fails with an actionable load-time error otherwise. The
loader still prefers `.node` files built into the working tree, so development
and the CI test flows are unchanged.

A release publishes the platform packages that this release built and leaves a
target that could not be built on its previous version. Ranges are therefore
permissive within the major (`>=4.4.0 <5` at the time of the split), and the
loader compares the version reported by the addon with the JavaScript package
version, so a stale platform package produces a clear error instead of missing
entry points.

**Consequences:** macOS can lag a release instead of blocking it, and each
release publishes several packages instead of one. The published surface grows
by ten packages whose versions must stay consistent, and a user on a lagging
platform may see a version mismatch error instead of new APIs. `no-tpm`,
`RAILID_REQUIRE_TPM`, and backend reporting are unchanged.

## ADR-015: Timestamp-less v5 formats as optimized v2 aliases

**Status:** Accepted (2026-12-03); Phase 1 core and CLI implemented, bindings implemented

**Context:** The only timestamp-less random IDs today are v2's `B126` preset
and a v2 custom format (`total_bits=192, timestamp_bits=0`). Both require the
generic v2 format object and its warning machinery. At the same time, a v1
string and a `v5-192` string are both 32 characters, and a v4-126 string and a
`v5-126` string are both 21 characters; existing decoders accept those strings
and would misinterpret them (documented in SPEC-v2 §12.3).

**Decision:** Add first-class `v5::Id192` (192 random bits, 24 bytes, 32
characters) and `v5::Id126` (126 random bits, 16 bytes with two trailing zero
bits, 21 characters). They are wire-identical to the equivalent v2 values and
are documented as optimized aliases, not a new wire format. Formats remain
selected explicitly by the caller through Rust types, CLI flags, and distinct
C/binding function names. No prefix, tag nibble, or length change is added;
callers that mix v5 with other widths must store an external tag covering the
full format. No clock is read and no ordering is provided. Randomness keeps the
TPM+OS XOR, fail-closed profile and the explicit OS-only profile.

**Consequences:** No v1/v2/v4 migration cost and no entropy lost to a tag.
Cross-format confusion is a caller responsibility, mitigated by explicit APIs
and documentation. v5 cannot be used where creation-time ordering is required.

## ADR-016: One Base64URL codec for every format

**Status:** Accepted (2026-12-03); implemented in Phase 2

**Context:** v1 and v2 decode re-encode the input with `String` allocation to
prove canonicality (`src/id.rs:357-372`, `src/v2/id.rs:258-300`), while v4
already uses a stack `encode_array()` (`src/v4/id.rs:218-236`). The triple-byte
scalar encoder and per-character decoder are the hot path for batches once ID
generation is only a few nanoseconds.

**Decision:** Build one shared codec module (`src/base64url.rs`) used by v1,
v2, v4, and v5. Use a 256-byte decode lookup table with invalid sentinels, a
word-oriented encoder, and stack-only canonicality checks (no re-encode
`String`). Replace all existing codec call sites in the same change as v5, with
the old implementation kept as a test-only differential oracle until every
conformance vector and randomized byte comparison passes. Portable SIMD is
deferred until measured and justified; MSRV stays 1.85 by default.

**Consequences:** One codec to review and fuzz, no per-decode allocation, and a
temporary period where two implementations coexist behind tests. Any codec bug
affects every format, so byte-for-byte differential testing and unchanged
conformance vectors are release gates.

## ADR-017: x86_64-only AVX2 decode with a portable fallback

**Status:** Accepted (2026-12-05)

**Context:** A standalone AVX2 kernel decoded 32-character 192-bit values at
~2.8 ns/ID versus ~16-17 ns/ID scalar (about 6x). The repository documents
crate-wide `#![deny(unsafe_code)]` except for small OS FFI shims, targets
several architectures (including aarch64), and ADR-016 calls for one shared
codec with byte-for-byte differential testing.

**Decision:** Adopt the AVX2 kernel only for the 32-character 192-bit decode
path on x86_64, behind `is_x86_feature_detected!("avx2")`. `src/base64url/simd.rs`
is the explicitly allowed unsafe module; the dispatch wrapper is narrowly
allowed too. Every other format and every other CPU/ISA uses the scalar
pair-table path. The kernel validates the alphabet with a movemask and matches
the scalar buffer-clearing contract exactly. Differential tests cover 1024
random vectors, all 256 byte values at all 32 positions, and oversized buffers.

**Consequences:** x86_64 AVX2 hosts get ~6.4-6.7 ns/ID decoding instead of
~23-25 ns/ID; v5-126 (21 characters) now uses the same kernel for its first 20 characters plus a scalar final character; other 21-character formats and non-AVX2 hosts are unchanged. An
aarch64 NEON decode/encode kernel is implemented and now verified on a Raspberry Pi 4 with Rust 1.85 (a table-lookup bug in the first version was found and fixed there); its
runtime throughput is unverified without hardware. AVX2 encoding was evaluated
and rejected (~1-3% slower than the scalar pair table). The unsafe surface is limited to one small module plus one dispatch
wrapper, documented in ARCHITECTURE.md.
