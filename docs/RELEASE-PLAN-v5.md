# RailID v5 release split (Phase 5)

This document fixes the version boundaries for the v5 work. All code is
currently merged on `main`; the split defines what each published version
contains and in what order the artifacts are published.

## Version map

| Version | Theme | Contents | Codename in this repo |
|---|---|---|---|
| **5.0.0** | Main v5 implementation | `v5::Id192` / `v5::Id126`, generation (TPM hybrid + explicit OS-only), batch APIs, CLI `--v5-*`, C ABI revision 5 generators and decode entry points, Node/Python/Go bindings, frozen conformance vectors, fork regression test, shared scalar Base64URL codec | "v5 core" |
| **5.1.0** | Decode acceleration | AVX2/NEON SIMD decode for the 192-bit (32-character) path, runtime dispatch with scalar fallback, differential tests. Scalar 126-bit path unchanged | "decode SIMD" |
| **5.2.0** | 126-bit acceleration | Dedicated five-group AVX2 kernel for the 21-character form (20 chars SIMD + 1 scalar, two storage padding bits), NEON 126-bit path if measured, benchmark results | "126 SIMD" |
| **5.3.0** (optional) | Encode acceleration / portability | SIMD encode only if it beats the scalar pair table (AVX2 encode was measured 1-3% slower and is excluded); aarch64 NEON runtime verification | "encode SIMD" |

The pair-table codec (`src/base64url.rs`, 12-bit pairs) belongs to **5.0.0** as
the scalar baseline; it is not a SIMD change. The rejected AVX2 encoder and the
rejected 21-character single-vector kernel are not shipped in any version.

## Publish order (each version)

1. `cargo publish --manifest-path railid-tpm/Cargo.toml` (dependency first)
2. `cargo publish` from the repository root (`railid`)
3. Node: `@neko-makura/railid@<version>` plus all 10 platform packages, in lockstep
4. Python: `railid-native` wheel + sdist to PyPI
5. Go module tag (`go/vX.Y.Z` if API surface changed; otherwise no tag)
6. GitHub release `<version>` with attested assets, SBOM and checksums

`scripts/check-versions.sh --tag` must pass before any publish: Cargo manifests,
Cargo locks, Node package/lock, Python `pyproject.toml` / `__init__.py` and the
tag must all carry the same version.

## How to realize the split from the merged tree

Two mechanisms were considered:

- **Feature gates (recommended)**: add Cargo features `simd-decode` (5.1+) and
  `simd-126` (5.2+), default-off in 5.0.0 and default-on in later versions.
  Publish each version from `main` with the appropriate defaults. Keeps one
  source of truth and makes the scalar fallback explicitly testable.
- **Release branches**: cut `release/5.0.0`, `5.1.0`, `5.2.0` at the historical
  commits listed in the git log and cherry-pick the cross-cutting fixes. More
  faithful to the original commit order but requires branch maintenance.

The mechanism below was chosen before bumping versions or creating tags.

**Decision (2026-12-05, superseded 2026-12-05):** the split is implemented with
Cargo feature gates, not release branches. `simd-decode` gates the 192-bit
AVX2/NEON decode kernel, `simd-126` gates the dedicated 21-character kernel and
implies `simd-decode`, and `simd-encode` is a reserved no-op (no SIMD encoder
ships: AVX2 measured slower than the pair table, aarch64 NEON encode remains
unconditionally available). Defaults change per release: 5.0.0 `[]`, 5.1.0
`["simd-decode"]`, 5.2.0 `["simd-decode", "simd-126"]`, 5.3.0
`["simd-decode", "simd-126", "simd-encode"]`. 5.3.0 is a version-only release
with no code change. aarch64 NEON was runtime-verified on a Raspberry Pi 4
with Rust 1.85 before the first v5 publish; that verification found and fixed
a `vqtbl4q_u8` table-splitting bug in the NEON encoder. CI explicitly tests both `--no-default-features` and all
SIMD features so either configuration is verifiable at every version.

## Notes

- Manifests said `4.4.0` before the v5 bump; `railid` / `railid-tpm` 4.4.0 are
  already on crates.io. The first v5 publish bumped to 5.0.0 everywhere.
- C ABI revision 4 remains available; v5 is additive as revision 5.
- The 4.x line is not being yanked; the old `nekomakura-nyan/rail-id` upstream
  stays frozen at 4.3.2.

## Published (2026-12-05)

All four versions are live on every registry. Each version was built and
verified by GitHub Actions on a signed `v*` tag before publication.

| Version | crates.io (`railid` / `railid-tpm`) | npm (main + 10 platform packages) | PyPI (`railid-native`) | GitHub release |
|---|---|---|---|---|
| 5.0.0 | published | published | published | published |
| 5.1.0 | published | published | published | published |
| 5.2.0 | published | published | published | published |
| 5.3.0 | published | published | published | published |
| 5.4.0 | published | published | published | published |
| 5.5.0 | published | published | published | published |
| 5.5.1 | published | published | published | published |
| 5.6.0 | published | published | published | published |

Notes:

- crates.io: `railid-tpm` was published first and awaited indexing before
  `railid` at each version.
- npm: OIDC Trusted Publishing with `ci.yml` and the `npm-release` environment.
  Expired or stage-only publisher configurations were replaced with direct
  `npm publish` permission; npm's 429 rate limit required spaced retries.
- PyPI: Trusted Publishing via `python.yml`; `python.yml` now also triggers on
  `v*` tags and supports `workflow_dispatch` with a `tag` input.
- GitHub: signed annotated tags, attested C ABI tarballs, CycloneDX SBOM,
  `SHA256SUMS-v*`, SPEC/benchmark assets; releases published (not drafts).
- aarch64 NEON kernels were runtime-verified on a Raspberry Pi 4 before the
  first v5 publish (`benches/results/20261205-rpi4-arm64-v5.md`).

5.4.0 adds the pair-table encoder, lazy v2 `force` warnings, vector-store
192-bit decode, and the tight-slice v2 decode path. Its signed tag ran the
full release gate and all npm publisher jobs successfully; npm registry
propagation took a few minutes after the publish step.

5.5.0 adds an opt-in `asm` feature for the 192-bit AVX2 decoder; the default
build path is unchanged. The hand-written kernel is experimental and is at
parity or slightly slower than the intrinsic version
(`benches/results/20261207-handwritten-asm-evaluation.md`). 5.5.0 also updates
`serde_json` to 1.0.157 for RUSTSEC-2026-0649.

5.5.1 contains the asm audit fixes (NEON callee-saved registers, macOS gating,
`vzeroupper`, read-only constants), the NEON asm kernel verified on a Raspberry
Pi 4, the AVX2 error-path zeroing fix, the 32-instruction AVX-512 kernel, and
the CRLF normalization of `ci.yml`/`BUILD.md` that required re-tagging before
publication.

5.6.0 is a performance release with no wire-format or API change: lazy v2
`Format::force` warnings (the mask is derived on first `warnings()` use and
`Format` shrinks to 32 bytes), `#[inline]` propagation to non-LTO downstream
callers (encode 1.9-3.9x and decode 1.9-5.2x in downstream-like pairs; the
fat-LTO bench shows layout-sensitive regressions on v2 decode and v5
generate+encode that do not reproduce downstream), direct batch segment
encoding, and a shared scoped-worker runner for v4/v5 batches. The tag CI
(CI, Python, release artifacts) passed; `railid`/`railid-tpm` were published
to crates.io in dependency order, npm main and all ten platform packages
(including both darwin slices) and PyPI `railid-native` are live, and the
GitHub release was published from the attested draft assets.
