# RailID v5 implementation plan (draft)

**Status:** planning only. Do not implement until the open questions in §8 are
answered. Normative format draft: [SPEC-v5.md](SPEC-v5.md).

## 1. Goal

1. Ship two first-class timestamp-less identifier formats: `v5-192` (192 random
   bits, 32 characters) and `v5-126` (126 random bits, 21 characters).
2. Make the encode/decode path materially faster, especially string creation and
   batch conversion, without changing existing wire formats.
3. Keep the safety properties of the current code: fail-closed TPM, no silent
   degraded fallback, fork invalidation, canonical decoding, no panics on
   malformed input.

## 2. Non-goals

- No change to v1, v2, or v4 formats, vectors, or public behavior.
- No timestamp or ordering feature in v5; callers needing ordering use v1/v4.
- No authentication, expiry, revocation, or single-use semantics.
- No new randomness backend; reuse TPM hybrid and OS-only.
- No removal of v2's generic/custom formats.

## 3. Proposed decisions

| Topic | Proposal | Rationale |
|---|---|---|
| Format selector | Explicit API/CLI flag; strings are not self-describing | Matches SPEC-v2's existing rule; no entropy lost to a tag nibble; no length change |
| Cross-format storage | Callers must store an external tag covering the full format, not just length | v5 strings are *accepted* by v1/v2/v4 decoders and would be misread; `SPEC-v2.md` §12.3 documents this exact failure |
| `v5-126` storage | 16 bytes, low 2 bits zero (v2 B126 storage), same as v4's buffer | Reuses v4 masking/batch code and equals v2 `B126` values |
| `v5-192` storage | 24 bytes, all bits random | Equals v2 custom 192/no-timestamp values |
| v2 relationship | v5-126/192 are **optimized aliases** of the equivalent v2 values, not distinct wire formats | Existing v2 users migrate without re-encoding; documented in `SPEC-v2.md` §12.3 terms |
| Rust names | `v5::Id192`, `v5::Id126`; functions carry the width (`generate_v5_126`, etc.) | Parallels `v4::Id126`, unambiguous in bindings |
| Randomness | Same hybrid XOR + explicit OS-only, fail-closed | Preserves the security model |
| Module layout | `src/v5/{mod,id,generate,batch,error}.rs`, mirroring `src/v4/` | Keeps formats isolated and reviewable |
| C ABI | Additive revision 5 | Revision 4 stays stable for existing consumers |
| Version | 5.0.0 across crate, `railid-tpm`, C ABI crate, node, Python, Go, locks | `scripts/check-versions.sh` requires exact parity |
| Codec scope | Replace the codec in v1/v2/v4 and use it in v5, with byte-for-byte differential tests before removing the old implementation | One reviewed codec, one set of vectors; user-approved for 5.0.0 |
| Binding scope | All bindings in 5.0.0: Rust, CLI, C ABI rev 5, Node, Python, Go, fuzz | Avoid a split release and version skew |

## 4. Work breakdown

### Phase 0 — Specification and vectors (this document)

- [x] Draft `docs/SPEC-v5.md` and this plan.
- [ ] Resolve open questions §8 with the user.
- [ ] Freeze known vectors, including masked 126-bit edge cases and round trips.
- [ ] Add ADR-015 (timestamp-less native formats) and ADR-016 (codec strategy)
      to `docs/DECISIONS.md` after the decisions are made.

Exit: decisions recorded, vectors agreed, no code changes.

### Phase 1 — Rust core

- Add `src/v5/{mod,id,generate,batch,error}.rs` mirroring `src/v4/`, and
  `tests/v5.rs` mirroring `tests/v4.rs` (vectors, round trips, invalid input,
  zero/all-ones, parts, serde if enabled); extend `tests/proptest.rs`.
- Random acquisition reuses `RandomSource` / `combine_hybrid` (`src/rand.rs`)
  and the fail-closed TPM gate (`src/tpm.rs`). For hybrid, XOR full-width TPM
  and OS bytes before masking the two leading bits for 126; never fall back.
- Extend `src/bin/railid.rs` (`USAGE`, `parse_generate`, `run`, inspection
  helpers) with `--v5-192` / `--v5-126` for `generate`, `decode`, `inspect`;
  extend `tests/cli.rs`.
- Add v5 to `docs/ARCHITECTURE.md`, `docs/TESTING.md`, `docs/SECURITY.md`,
  `README.md`, and the documentation index.

Exit: `cargo test`, `cargo test --features tpm`, clippy `-D warnings`, rustdoc
`-D warnings`, scripted TPM tests and real-TPM opt-in test pass.

### Phase 2 — Codec and string-conversion optimization (implemented)

See §5. Build one shared codec in `src/base64url.rs` and replace the v1/v2/v4
paths in the same change as v5; keep the old codec only as a test-only
differential oracle until all vectors and randomized byte comparisons pass.

Exit: all existing conformance vectors unchanged plus v5 vectors; benchmark
results committed under `benches/results/`; no measured regression for v1/v4.

### Phase 3 — Batch APIs (implemented)

- `generate_many`, `generate_many_strings`, `generate_many_encoded`,
  `generate_many_encoded_into`, `for_each_many_*` for both widths.
- Reuse the existing worker cap (affinity, cgroup quota, `RAILID_MAX_WORKERS`)
  and the 16K/64K batch thresholds; verify v1 worker-cap behavior is unchanged.
- TPM batches stay serialized and chunked within 64 bytes per command.
- Batch limits in bindings: choose 1,024 TPM / 1,000,000 OS-only for both
  widths unless measurements justify a width-specific cap.

Exit: uniqueness, chunking, partial-write semantics, and error propagation
tests pass; throughput results recorded.

### Phase 4 — C ABI and language bindings (implemented)

- `railid-capi`: revision 5 enum/version, new functions, buffer-size/status
  validation, tests, `railid.h` update.
- Node: v5 functions in `src/lib.rs`, `index.js`, `index.d.ts`, `v2.js` only if
  needed, `no-tpm.js`, `test.js`, README; republish platform packages.
- Python (`railid-native`): add explicit ctypes signatures in
  `python/railid/__init__.py::_configure` and expose via `__all__`.
- Go: decide deliberately whether v5 gets batch/decode entry points; Go
  currently omits v4 batch/decode (`go/railid.go:138-139`). Update `ABIVersion`
  consumers.
- Fuzz: add `fuzz/fuzz_targets/decode_v5_192.rs` / `decode_v5_126.rs`,
  `[[bin]]` entries in `fuzz/Cargo.toml`, and seeds under `fuzz/seeds/`.

Exit: all binding tests pass; version check script passes; docs updated.

### Phase 5 — Release (pending)

- Bump all manifests/locks to 5.0.0; update CHANGELOG.
- Publish crates.io (`railid-tpm` first), npm main + platform packages, PyPI,
  GitHub release with assets and attestation.
- Keep the draft/rollback plan for 4.x; do not yank 4.4.0.

## 5. Optimization backlog (string conversion)

Current hot paths, confirmed by code survey:

- `src/id.rs:375-389` `encode_scalar`: 3 bytes → `u32` → two 12-bit lookups in
  `PAIR_TABLE` (`:30-46`) → four stores, eight iterations for 192 bits.
- `src/id.rs:346-348` `encode()` → `encode_array()` (`:322-326`, stack) then
  `as_str().to_owned()` (one `String` per ID). `src/id.rs:357-372` `decode()`
  re-encodes with `encode()`, so **v1 decode allocates once**.
- `src/v2/id.rs:333-411` uses the same triple-byte/accumulator encoder;
  `src/v2/id.rs:258-300` re-encodes with `encode()` → `String` allocation.
- `src/v4/id.rs:195-236` already uses a `u128` shift encoder and a **stack**
  `encode_array()` for canonicality, i.e. no per-decode allocation. v5 should
  copy this pattern, not v1/v2's.
- `src/bulk.rs:97-151` `generate_many_strings` / `for_each_many_strings` create
  one `String` per ID; `src/bulk.rs:166-191` `for_each_many_encoded` already
  passes borrowed `&str` with no per-ID allocation.
- Binding-side conversions that must be preserved: `node/src/lib.rs:109-149`
  Latin-1 N-API strings, `node/src/lib.rs:56-107` V8 external-memory accounting,
  `python/railid/__init__.py:434-453` `bytes.translate`, and C ABI caller-owned
  buffers (`railid-capi/src/lib.rs:105-129,172-196,213-255`).

Candidate optimizations, in order of risk:

1. **Decoder LUT**: one 256-byte table mapping byte → sextet or `0xFF` for
   invalid; accumulate four sextets with shifts; no per-character branch.
   Canonicality for 192/126 bits needs no re-encode (both widths are exact
   multiples of 6 bits); use the v4-style stack check and omit the v1/v2
   `String` allocation.
2. **Encoder word chunking**: process 6 bytes → 8 characters using a `u64`
   load and a wider lookup table, or unroll the existing 12-bit table with
   fixed-size array writes so bounds checks vanish. Keep output byte-identical.
3. **Stack/contiguous buffers**: `encode_into` already exists; make every batch
   API write into a caller buffer or one contiguous `Vec<u8>`, then slice into
   strings only when the caller asks for `Vec<String>`.
4. **Batch streaming**: `for_each_many_encoded` / `for_each_many_strings` avoid
   retaining all results; keep workers writing disjoint segments.
5. **SIMD later**: assess `std::simd`/portable SIMD only after 1–4; require
   measured gain on both x86_64 and aarch64 and no MSRV surprise.

Measurement plan:

- Extend `benches/native.rs` (registration in `Cargo.toml:26-32`) with
  `v5-192`/`v5-126` single, encode-only, decode-only,
  `generate_many_encoded_into`, `generate_many_strings`, and thread-scaling
  cases; keep v1/v4 cases as controls. Add micro rows to `benches/v4.rs` where
  widths are compared.
- Record before/after on the same host into `benches/results/`, including
  ns/op, MB/s, allocations/op, and CPU. Use the existing release+LTO profile.
- Publish a comparison against UUIDv4/NanoID only with the same harness; do
  not mix historical cross-machine numbers.

Acceptance targets (proposed, revisit after baseline measurement):

- Every existing conformance vector and fuzz seed still passes.
- Decode no longer allocates a temporary `String`.
- No v1/v4 throughput regression above measurement noise; v5 is faster than
  the equivalent v2 custom-format path.

## 6. Risk register

| Risk | Mitigation |
|---|---|
| v5-192 string confused with v1; v5-126 with v4/B126 | Explicit decode API/CLI flag everywhere; callers store an external format tag; docs warn; no auto-detect (`SPEC-v2.md` §12.3) |
| Codec change breaks canonical vectors | Byte-for-byte differential test old vs new across random inputs and vectors before removing old code |
| TPM batch > 64-byte response | Chunk-size tests with scripted TPM; fail-closed on partial/empty responses (`railid-tpm/src/lib.rs:59-85`) |
| Worker cap drift | Reuse `src/workers.rs` (`RAILID_MAX_WORKERS`, affinity, cgroup); do not use v2's `available_parallelism` path (`src/v2/bulk.rs:167-176`) |
| Binding version skew | `scripts/check-versions.sh --tag` in release gate; bump `RAILID_ABI_VERSION` in `railid.h:25` **and** `railid-capi/src/lib.rs:57`, Python `ABI_VERSION` (`python/railid/__init__.py:80`), Go `ABIVersion`; extend the header/constant consistency test (`railid-capi/src/lib.rs:537-599`); republish all platform packages |
| Node binding omissions | Add new `#[napi]` functions **and** `node/index.js:118-136` denylist, `node/errors.js` caps/codes, `index.d.ts`, `no-tpm.js/.d.ts`, and v2-style cache/stride handling; release JS and native together |
| Fork replay | Reuse generation counter and `reset_after_fork`; add v5 fork regression test |
| macOS runner shortage | Per-platform npm publish from 4.4.0; v5 native releases do not depend on one runner for all platforms |

## 7. Rough sizing

Planning estimates only; split across turns as usual:

- Phase 1: 1–2 weeks (core + tests + CLI).
- Phase 2: 1–2 weeks (codec + benchmarks + differential tests).
- Phase 3: ~1 week (batch + worker reuse).
- Phase 4: 1–2 weeks (C ABI + bindings + fuzz).
- Phase 5: ~2–3 days (release engineering).

## 8. Decisions and remaining question

The Phase 5 release split is fixed in [RELEASE-PLAN-v5.md](RELEASE-PLAN-v5.md).
- TPM batch chunks: Phase 1 chose 48 bytes (2 IDs) for v5-192 and 64 bytes (4 IDs) for v5-126, both within the 64-byte TPM response limit.
- Scope note: the v2 `random_bytes`/`random_field` u128 fast path was added later while investigating the decode benchmark; it is a correctness-preserving fix, not a v5 format change.
- v5 property tests live in `tests/v5.rs` (dedicated file) rather than being appended to `tests/proptest.rs`.


Resolved (2026-12-03):

1. **Format discriminator:** explicit API/CLI selector only. No prefix or tag;
   strings stay 32/21 characters and callers keep an external format tag.
2. **Codec scope:** replace v1/v2/v4 codecs together with v5's, gated by
   byte-for-byte differential tests and unchanged conformance vectors.
3. **Binding scope for 5.0.0:** all bindings (Rust, CLI, C ABI, Node, Python,
   Go, fuzz) ship together.
4. **v2 relationship:** optimized aliases of the equivalent v2 values, not a new
   wire format.
5. **Rust names:** `v5::Id192` / `v5::Id126`; width-bearing function names.

Remaining:

6. **MSRV:** keep 1.85 by default. Only revisit if measured SIMD gains justify a
   bump; portable SIMD is explicitly last in the optimization backlog.

This document is still a plan. Implementation starts only after the user says
so, one phase at a time.
