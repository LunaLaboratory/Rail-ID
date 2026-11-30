# Benchmarks

Two dependency-free, `harness = false` benchmarks live here:

| File | Covers |
|---|---|
| `native.rs` | v1 single-ID and bulk paths, thread scaling, optional TPM |
| `v4.rs` | v4 single-ID generation, encoded batches, assembly/encoding microbench |

Recorded runs are in `results/`. Absolute values are host-dependent and are not
a stable contract; compare runs from the same host, profile, and worker count.

## Commands

```bash
cargo bench --bench native
cargo bench --bench native -- --quick
cargo bench --bench native --features tpm -- --tpm

cargo bench --bench v4
cargo bench --bench v4 -- --quick
```

Both print Markdown tables with ns/op and Mops/s, so a run can be redirected
into a result file.

## Profile caveat

`Cargo.toml` sets `[profile.bench]` to fat LTO with one codegen unit so native
numbers are comparable with the Node addon. The first invocation rebuilds the
crate and dependencies for that profile; later runs reuse the cache.

`--quick` reduces iterations and samples. It is suitable for smoke checks and
for catching a large regression, but do not mix quick and full rows in one
comparison. Run benchmarks on an otherwise idle machine; for reproducible
single-thread runs, pin the process to one CPU.

## v4 harness

`v4.rs` measures:

- `Id126::generate_os_only` (single ID, OS CSPRNG).
- `generate_many_encoded_into` at 32K, 65,536, 80K, 128K, and 1M IDs.
- `generate_many_encoded` at 1M IDs, including `Vec` allocation.
- `Id126::from_parts` against the previous u128 formulation and a direct
  byte-assembly formulation, plus each followed by Base64URL encoding.
- `encode_array().as_bytes()` against `encode_array().as_str()`.

The harness verifies on every run that the byte-assembly candidate is
bit-identical to `Id126::to_bytes()` for 1,024 varied `(days, random)` inputs,
and that `as_str()` matches the encoded bytes.

Batches below 65,536 IDs are serial. Larger batches use scoped workers capped
by the effective CPU count. To reproduce the serial baseline at every size,
restrict the process affinity or set the opt-in override:

```bash
RAILID_MAX_WORKERS=1 cargo bench --bench v4
```

On PowerShell:

```powershell
$env:RAILID_MAX_WORKERS = "1"; cargo bench --bench v4
```

The override is read once per process, clamped to `1..=effective_cpus`, and
ignored when empty or invalid. Unset it before recording the parallel numbers.
