# RailID security model

This document states what RailID v1 and v4 guarantee. The normative formats are
in [SPEC-v1.md](SPEC-v1.md) and [SPEC-v4.md](SPEC-v4.md); implementation
structure is in [ARCHITECTURE.md](ARCHITECTURE.md).

## Scope

RailID is an **identifier generator**. It produces fixed-length, time-aware,
URL-safe values with cryptographically secure randomness. It is not an
authentication protocol, an authorization system, or a one-time-token scheme.

The security of a RailID depends on how the application uses it. In particular,
an identifier can be presented more than once unless the application enforces
single use.

## Guarantees

### Unpredictability

The standard `Profile::TpmHybrid` obtains 19 bytes from the TPM 2.0
`TPM2_GetRandom` command and 19 bytes from the OS CSPRNG independently, XORs
them, and keeps the upper 150 bits. If either source is a uniform independent
random source, the XOR is uniform; compromise of one source does not by itself
make the output predictable.

The TPM profile is enabled by the `tpm` feature. Without it, `generate()`
returns `TpmUnavailable`; the default build has no system TPM dependency and
does not pretend to be the standard profile.

The 150-bit random field gives a birthday-bound collision probability of about
`n² / 2^151` for `n` IDs in the same 100 ms tick. This is negligible for normal
use, but it is probabilistic, not a mathematical uniqueness guarantee. This
150-bit model applies to the 192-bit v1 format only; see [v4-126](#v4-126) for
the 102-bit v4 model and [v5](#v5-timestamp-less-formats) for the 192/126-bit
random-only models.

### v5 timestamp-less formats

`v5::Id192` uses all 192 bits for randomness (`n² / 2^193`) and `v5::Id126`
uses 126 bits (`n² / 2^127`). Neither reads a clock, so there is no timestamp
disclosure and no creation-time ordering. They keep the same fail-closed TPM
hybrid and explicit OS-only profiles as the other formats.

### Fail-closed entropy

If the TPM or the OS CSPRNG fails, `generate()` returns an error. The standard
profile never silently falls back to OS-only randomness. `OsOnlyDegraded` is an
explicit opt-in and is distinguishable at the call site.

### Format integrity

`decode()` rejects wrong lengths, non-Base64URL characters, padding, and
non-canonical spellings. This protects parsers from ambiguous encodings. It does
**not** authenticate who created an ID; `from_parts()` is public and can
construct any well-formed value. Encoded strings do not carry a format tag: a
v5-192 value has the same length as v1, and a v5-126 value the same length as
v4/B126. Validate with the expected format and store an external tag covering
the full format when values are mixed.

### Timestamp semantics

The timestamp is the upper 42 bits at 100 ms resolution. It is derived from the
system clock, which can be wrong, adjusted, or rolled back. It is not a trusted
timestamp and must not be used as one. The default path refreshes the cached
tick at most every 100 ms (Windows `GetTickCount64`, Linux
`CLOCK_MONOTONIC_COARSE`, macOS `mach_continuous_time`, or a platform
`Instant`). A backward wall-clock step does not move the emitted timestamp
backwards: the previous tick is kept as a floor until the wall clock catches
up, so the value can be ahead of the wall clock during a rollback. The 100 ms
figure is the refresh interval, not a bound on rollback staleness; the floor can
persist for the whole rollback. Linux
`CLOCK_MONOTONIC_COARSE` excludes suspend time, so a resumed process can reuse
a pre-suspend tick for up to 100 ms of monotonic time. These bounds are within
the format's 100 ms resolution.

## Non-goals

RailID does **not** provide:

- **Single use or replay prevention.** The same ID can be used repeatedly.
- **Issuer authentication.** A RailID is not signed by the issuer.
- **Revocation or expiry.** Those require application state.
- **Confidentiality.** The creation time is visible at 100 ms precision.
- **Trust in the TPM platform.** A TPM being present does not prove that the
  firmware, OS, or TPM itself is uncompromised.
- **Constant-time or side-channel hardening.** The crate is not a general
  cryptography library and makes no such claims.

## Threat model

| Threat | Mitigation | Residual risk |
|---|---|---|
| Predictable IDs | TPM + OS CSPRNG hybrid; 150 random bits (v1), 102 per day (v4) | Both entropy sources compromised |
| Silent entropy failure | Fail-closed errors, no automatic OS-only fallback | Caller explicitly selects degraded mode |
| Duplicate IDs | Random field (150 bits v1, 102 bits/day v4) and timestamp | Probabilistic only; enforce a unique constraint |
| Malformed input | Canonical Base64URL decoder | None for the format layer |
| Forged "issued" ID | None at this layer | Application must sign or register IDs |
| Replay / double spend | None at this layer | Application must keep consumption state |
| Stale timestamp | Caller checks time if needed | Local clock can be wrong or rolled back |
| TPM/firmware compromise | Out of scope | Assess platform and boot chain separately |
| Traffic tampering | Out of scope | Use TLS or an integrity-protected channel |

## Entropy model

```text
TPM2_GetRandom(19 bytes) ─━E
OS CSPRNG(19 bytes) ──────┴─ XOR -> keep upper 150 bits
```

- The two sources are fetched independently for every ID. No byte is reused.
- The hybrid path reduces 152 bits to 150 bits by discarding the two least
  significant bits of the XOR. Discarding bits from a uniform value does not
  introduce bias.
- Bulk OS-only generation consumes exactly 150 bits per ID from a bounded
  8 KiB buffer, including across byte boundaries, so bits are not silently
  reused or skipped.
- The OS-only profile uses only the OS CSPRNG and is explicitly degraded.

### v4-126

The 150-bit model above describes the 192-bit v1 format. v4-126 is a separate
126-bit format: a 24-bit UTC day plus a 102-bit random field.

- Each v4 ID consumes **13 random bytes (104 bits)** and keeps the low
  **102 bits**. The two most significant bits of the first byte are masked and
  are always zero in the stored/encoded value.
- The same-day collision bound is about `n² / 2^103` for `n` IDs. It is
  probabilistic, not a uniqueness guarantee; enforce a unique constraint.
- `Profile::TpmHybrid` remains fail-closed: TPM and OS bytes are XORed, and a
  TPM failure is returned rather than falling back to OS-only. Compromise of
  either source alone does not make the output predictable.
- Bulk v4 TPM batches read up to 52 bytes (four 13-byte fields) per
  `TPM2_GetRandom` command, reducing the command count without changing the
  64-byte TPM response limit. The bytes are staged before the OS CSPRNG is
  consulted, so a failed read never falls back to OS-only entropy.
- Bulk OS-only v4 generation consumes exactly 13 bytes per ID from a bounded
  8 KiB per-worker pool, or directly from the OS when fork-safe registration is
  unavailable.
- The v4 day comes from the cached 100 ms wall-clock tick. The clock keeps a
  monotonic floor, so a backwards clock step does not move the day backwards
  while the process/thread-local cache persists; after a fork or in a fresh
  process the floor is gone. The full 24-bit day range is reachable because the
  42-bit v1 tick limit is not applied to the v4 day path.

## Failure behavior

- TPM errors are returned as `TpmUnavailable` or `TpmRandomFailure`.
- OS randomness errors are returned as `OsRandomFailure`.
- Batch-returning APIs (`generate_many*`) return either a complete result or an
  error; partial batches are not exposed. Streaming APIs may have delivered
  earlier items before a later error.
- TPM access is serialized in-process. Concurrent callers queue rather than
  racing the device.
- A failed Linux TSS context is dropped so a later call can reopen it. TPM
  `RETRY`/`YIELDED`/`TESTING` warnings and transient TBS errors are retried a
  bounded number of times.

## Operational guidance

1. **Enforce uniqueness in the database.** Use a primary key or unique index on
   the encoded ID. A collision is astronomically unlikely, but the database is
   the final authority.
2. **Do not treat a RailID as a bearer token.** If an ID grants access, credit,
   or a one-time action, store its consumption state in the application. No
   stateless signature scheme can prevent replay.
3. **Do not expose creation time if it is sensitive.** A RailID reveals when it
   was created at 100 ms precision (v1) or one-day precision (v4).
4. **Do not log IDs as secrets.** They are identifiers, not passwords. Protect
   them according to their role in the application.
5. **Do not enable OS-only mode silently.** Make degraded mode an explicit
   configuration choice and monitor TPM availability.
6. **Synchronize clocks if timestamp accuracy matters.** NTP improves accuracy
   but does not make the timestamp a trusted or monotonic value.
7. **Transport integrity is the application's job.** Use TLS or another
   integrity-protected channel when IDs cross a trust boundary.

## Trust boundaries

RailID assumes that the process image, its environment, and the loaded
libraries are trusted. The following are outside the cryptographic boundary but
are handled explicitly.

### Buffered OS randomness and fork

The single-ID OS path buffers up to 8 KiB of OS randomness per thread and caches
the current 100 ms tick. `fork(2)` copies these caches. On Unix the library
registers a `pthread_atfork` child handler that advances a process-wide
generation counter; the byte pool, the 100 ms clock, and the v2 tick cache
discard inherited state on their next use. If registration fails, the flag is
not set and the OS byte pool is bypassed entirely, filling directly from the
OS CSPRNG so a child cannot replay inherited bytes.
`railid::reset_after_fork()` performs the same invalidation for embedders that
manage process state themselves. The Linux TPM context also records the owning
process and reopens after a fork.

### Symbol interposition (LD_PRELOAD)

On Linux the default `getrandom` backend calls libc's `getrandom`, which is
interposable with `LD_PRELOAD`. The repository builds with
`--cfg getrandom_backend="linux_raw"`, which performs the `getrandom(2)` syscall
directly and does not fall back to `/dev/urandom`. The cfg is not inherited by
downstream `cargo add` builds; source consumers must pass it in `RUSTFLAGS`.
Distributors must keep this cfg when they override `RUSTFLAGS`. Process-level
code injection remains outside the threat model.

### TPM transport selection

`TPM2TOOLS_TCTI`, `TCTI`, and `TEST_TCTI` are ignored by default. Set
`RAILID_TPM_ALLOW_TCTI=1` to opt in (for example for swtpm or mssim). The TPM
half is XORed with the OS CSPRNG, so a compromised TPM alone cannot predict the
output; it removes the independent hardware source. A forked child drops the
inherited TSS context and reopens it. If the parent was inside a TPM call when
it forked, the child fails closed for the TPM profile instead of blocking on the
inherited lock.

### Windows DLL search order

The addon imports `bcryptprimitives.dll` and `tbs.dll`. Keep the host executable
in a directory that untrusted users cannot write, or call
`SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` before loading the
addon. In a test with Node as the host, app-directory copies of these DLLs were
not loaded.

### C ABI

`railid-capi` writes into caller-owned buffers and returns status codes. A
one-ID buffer needs 32 bytes and a batch needs `count * 32`; requests above
`isize::MAX` are rejected before a slice is created, and short buffers are
rejected before writing. A non-zero-count call with a NULL output pointer is an
error; a zero-count call is a no-op and accepts NULL. After a runtime error,
bytes already written are partial and must be discarded. Check
`railid_abi_version()` (or `RAILID_ABI_VERSION`) against the header at load
time. Linux/macOS builds use unversioned library names that match their
SONAME/install name, so a normal `-lrailid` link loads without a manual
symlink. `catch_unwind`
converts unwinding panics to `RAILID_ERROR_PANIC`; abort, non-unwinding
panics, OOM, and `panic=abort` builds can terminate the process instead. The
TPM profile remains fail-closed.

### Supply chain

`cargo audit` runs in CI over all four lockfiles, GitHub Actions are pinned by
commit SHA, and npm publication uses provenance through Trusted Publishing with
the tag-restricted `npm-release` environment. Publishing from a branch or an
arbitrary workflow run is not supported.

## Supply-chain checks

- **CodeQL** runs for Rust and JavaScript/TypeScript on pushes, pull requests,
  and a weekly schedule, uploading results to code scanning.
- **Dependency review** runs on every pull request and fails high-severity
  dependency changes before merge.
- **OpenSSF Scorecard** runs weekly and on `main`, publishes the result, and
  uploads SARIF to code scanning.
- **Dependabot** opens grouped weekly updates for Cargo, npm, and GitHub
  Actions. Dependabot alerts, security updates, secret scanning, and push
  protection are enabled. `proptest >= 1.9` is ignored because it raises the
  required Rust version above the 1.85 MSRV.
- **Release assets** are built in CI, attested with build provenance, and
  accompanied by a CycloneDX SBOM and versioned `SHA256SUMS`. The
  `attest-release.yml` workflow can re-attest the exact bytes of a migrated
  release via `workflow_dispatch`.
- **Reproducible C ABI**: a scheduled workflow builds `librailid.so` twice with
  clean target directories, `CARGO_INCREMENTAL=0`, `SOURCE_DATE_EPOCH=0`, and
  remapped source paths, then compares SHA-256. The binary is reproducible;
  release archives are not byte-identical because tar/zip metadata carries
  timestamps.

## Verification

The security-relevant behavior is covered by:

- `tests/conformance.rs`: bit layout, known vectors, decode rejection, hybrid
  XOR, failure propagation, no-fallback behavior, bulk uniqueness.
- `tests/cli.rs`: CLI happy paths and error exit codes.
- Windows TBS unit tests: command marshalling and response validation.
- Hardware TPM checks with `cargo test --features tpm` and
  `RAILID_REQUIRE_TPM=1`.

See [TESTING.md](TESTING.md) for commands and known gaps.

## v3 security review

The v3 C ABI and release preparation were reviewed adversarially:

- [Initial review](SECURITY-REVIEW-v3.md): BLOCK (C ABI `isize::MAX` UB, version
  bump, Linux clock id, CI/ABI/npm gaps).
- [Re-audit](SECURITY-REVIEW-v3-reaudit.md): SHIP WITH FIXES (SONAME mismatch,
  special-file output replacement).
- [Final review](SECURITY-REVIEW-v3-final.md) and
  [addendum](SECURITY-REVIEW-v3-final-addendum.md): SHIP after the output
  TOCTOU fix. Remaining items are documented residuals, not release blockers.
