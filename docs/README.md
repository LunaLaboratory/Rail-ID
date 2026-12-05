# RailID documentation

This directory is the entry point for the RailID implementation. The normative
wire format is [SPEC-v1.md](SPEC-v1.md); the code in `../src/` is the reference
implementation.

## Reading paths

| If you want to... | Read |
|---|---|
| Use the crate or CLI | [../README.md](../README.md) → [BUILD.md](BUILD.md) |
| Implement the format independently | [SPEC-v1.md](SPEC-v1.md) |
| Use the v2 format | [SPEC-v2.md](SPEC-v2.md) → [../README.md](../README.md) |
| Use the v4 126-bit format | [SPEC-v4.md](SPEC-v4.md) → [../README.md](../README.md) |
| Plan the timestamp-less v5 formats | [PLAN-v5.md](PLAN-v5.md) → [SPEC-v5.md](SPEC-v5.md) |
| Understand the code | [ARCHITECTURE.md](ARCHITECTURE.md) → [SPEC-v1.md](SPEC-v1.md) |
| Operate or deploy it | [BUILD.md](BUILD.md) → [SECURITY.md](SECURITY.md) |
| Review security assumptions | [SECURITY.md](SECURITY.md) → [DECISIONS.md](DECISIONS.md) |
| Run or extend tests | [TESTING.md](TESTING.md) |
| Use Python or Go bindings | [../python/README.md](../python/README.md) / [../go/README.md](../go/README.md) |

## Document map

| Document | Contents |
|---|---|
| [SPEC-v1.md](SPEC-v1.md) | Normative 192-bit format, encoding, validation, implementation appendix |
| [SPEC-v2.md](SPEC-v2.md) | Normative v2 format: variable length, optional timestamp, presets, custom formats, warnings |
| [SPEC-v4.md](SPEC-v4.md) | Normative v4 126-bit format: layout, day timestamp, encoding, vectors, APIs |
| [SPEC-v5.md](SPEC-v5.md) | **Draft** timestamp-less v5-192 / v5-126 formats (Rust core and CLI implemented in Phase 1) |
| [PLAN-v5.md](PLAN-v5.md) | **Draft** v5 work breakdown, optimization backlog, decisions |
| [RELEASE-PLAN-v5.md](RELEASE-PLAN-v5.md) | Phase 5 version split: 5.0 core / 5.1 decode / 5.2 126-bit / 5.3 optional |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Module map, single-ID/bulk pipelines, TPM backends, concurrency, safety |
| [BUILD.md](BUILD.md) | Toolchain, platform prerequisites, feature matrix, scripts, troubleshooting |
| [TESTING.md](TESTING.md) | Test layers, hardware TPM checks, conformance coverage, known gaps |
| [SECURITY.md](SECURITY.md) | Guarantees, non-goals, threat model, entropy model, operational guidance |
| [DECISIONS.md](DECISIONS.md) | ADRs, including pool removal and the decision not to use a TPM-seeded DRBG |
| [WASM-FEASIBILITY.md](WASM-FEASIBILITY.md) | WASI and browser WASM findings, constraints, recommendation |
| [../python/README.md](../python/README.md) | ctypes Python binding over the C ABI |
| [../go/README.md](../go/README.md) | cgo Go binding over the C ABI |
| [../README.md](../README.md) | Usage, API summary, CLI, license |

## Source of truth

- **Format:** [SPEC-v1.md](SPEC-v1.md).
- **Behavior:** the Rust code plus `../tests/conformance.rs` and
  `../tests/cli.rs`. If documentation and code disagree, treat the tests and
  the public API as the current behavior and file a documentation fix.
- **Performance:** benchmark figures in the README are historical development
  measurements. The Node harness and results are in `../node/bench/`.
- **History:** [../CHANGELOG.md](../CHANGELOG.md) and git history.

## Related projects

- [`../railid-tpm/`](../railid-tpm/) — optional TPM 2.0 backend crate enabled by
  the `tpm` feature.
- [`../node/`](../node/) — native N-API bindings published as
  `@neko-makura/railid`.

## Conventions

- Paths are relative to this directory unless stated otherwise.
- "Must"/"must not" are normative in [SPEC-v1.md](SPEC-v1.md) for v1 and in
  [SPEC-v2.md](SPEC-v2.md) for v2; other documents explain implementation
  choices.
- The crate version and the specification draft version are separate. The crate
  is `2.0.0`; the specification header may still say `1.0.0-draft` for v1. The
  v2 specification is `docs/SPEC-v2.md`. `railid`, `railid-tpm` and the npm
  package share the project version.
