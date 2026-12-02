# Multi-language benchmarks (2026-12-02)

OS-only workloads. TPM is excluded because it is hardware-bound and
serialized. `ns/op` is end-to-end time per ID (generation plus encoding).
`MB/s` is encoded bytes per second (21 bytes per v4 ID, 32 bytes per v1 ID).
`B/op` and `allocs/op` are per ID; for a batch, batch allocations are divided
by the ID count. `IDs/s` is `1e9 / ns/op`. `GC/op` is garbage-collection cycles
per ID.

Host: AMD Ryzen 5 8500G (6C/12T), 32 GB, Windows 11, shared. Rust and Node ran
natively; Go and WASI ran under WSL2. Medians of 5-7 runs; absolute values are
host- and load-sensitive.

| Runtime | Version |
|---|---|
| Rust | 1.100, default release (no LTO override) |
| Node.js | 24.19.0, release N-API addon |
| Python | 3.14.7, ctypes over the 4.3.3 C ABI |
| Go | 1.27.4, cgo over the 4.3.3 C ABI, Linux x64 |
| WASI | Rust 1.100, `wasm32-wasip1`, Wasmtime 51 |

## v4-126 single ID (OS-only, 21 characters)

| Runtime | ns/op | MB/s | B/op | allocs/op | IDs/s | GC/op |
|---|---:|---:|---:|---:|---:|---:|
| Rust | 79.58 | 263.9 | 21.0 | 1.00 | 12.6M | 0 |
| Node.js | 69.95 | 300.2 | 46.9 | 1.00 | 14.3M | 0 |
| Python | 3491.03 | 6.0 | 70.1 | 1.00 | 286K | 0 |
| Go | 140.5 | 149.5 | 48 | 2.00 | 7.1M | 1.3e-5 |
| WASI | 151.09 | 139.0 | 21.0 | 1.00 | 6.6M | 0 |

Rust and WASI rows include `.encode()` so the returned value matches the
string APIs. Rust generation alone is about 11 ns; the allocation is the
difference. Python's ctypes call dominates.

## v1-192 single ID (OS-only, 32 characters)

| Runtime | ns/op | MB/s | B/op | allocs/op | IDs/s | GC/op |
|---|---:|---:|---:|---:|---:|---:|
| Rust | 160.21 | 199.7 | 32.0 | 1.00 | 6.2M | 0 |
| Node.js | 86.30 | 370.8 | 56.2 | 1.00 | 11.6M | 0 |
| Python | 2680.38 | 11.9 | 81.1 | 1.00 | 373K | 0 |
| Go | 163.7 | 195.5 | 64 | 2.00 | 6.1M | 1.7e-5 |
| WASI | 184.01 | 173.9 | 32.0 | 1.00 | 5.4M | 0 |

## v4-126 batch, 1,000,000 IDs

| Runtime / API | ns/op | MB/s | B/op | allocs/op | IDs/s | GC/op |
|---|---:|---:|---:|---:|---:|---:|
| Rust `_into` | 4.51 | 4652 | 0.0 | 3.8e-5 | 222M | 0 |
| Rust allocating | 7.77 | 2703 | 21.0 | 3.9e-5 | 129M | 0 |
| Node.js allocating | 13.21 | 1590 | 21.0 | 1.0e-6 | 75.7M | 2.0e-6 |
| Node.js `*Into` | 5.04 | 4167 | 0.0 | 0 | 198M | 1.0e-6 |
| WASI `_into` | 33.95 | 618.5 | 0.0 | 0 | 29.5M | 0 |
| WASI allocating | 34.23 | 613.5 | 21.0 | 1.0e-6 | 29.2M | 0 |

Python and Go have no v4 batch yet: the C ABI (revision 4) exposes only the v1
batch function. Their v4 rows above are single-ID throughput.

## v1-192 batch, 1,000,000 IDs

| Runtime / API | ns/op | MB/s | B/op | allocs/op | IDs/s | GC/op |
|---|---:|---:|---:|---:|---:|---:|
| Rust `_into` | 5.35 | 5981 | 0.1 | 5.0e-5 | 187M | 0 |
| Rust allocating | 10.06 | 3180 | 32.1 | 5.1e-5 | 99.4M | 0 |
| Node.js | 9.72 | 3291 | 32.0 | 1.0e-6 | 103M | 1.0e-6 |
| Python | 27.06 | 1183 | 32.0 | 1.0e-6 | 37.0M | 0 |
| Go | 34.9 | 917 | 32.0 | 1.0e-6 | 28.7M | 1.0e-6 |
| WASI `_into` | 55.18 | 580 | 0.0 | 1.0e-6 | 18.1M | 0 |
| WASI allocating | 57.06 | 561 | 32.0 | 2.0e-6 | 17.5M | 0 |

## Observations

- Batch generation is the throughput path. Caller-owned buffers (`_into`)
  avoid the output allocation and make the memory cost effectively zero in
  Rust, Node, and WASI.
- Rust is fastest for batch; Node's `*Into` path follows closely. The Node
  allocating API pays a 21 MB external-buffer allocation.
- Python and Go single-ID throughput is dominated by ctypes/cgo overhead
  (microseconds and hundreds of nanoseconds respectively). Their batch paths
  are the practical choice.
- Go's batch validation was changed from a per-ID loop to one table-driven
  pass; this moved the 1M batch from about 140 ms to about 35 ms. Python's
  batch validation was changed to one C-level `bytes.translate` pass, moving
  it from about 1.8 s to about 27 ms.
- Go's `B/op` for the batch is the 32 MB output buffer; the C ABI's internal
  allocations are not visible to the Go allocator. Python's batch `B/op` is
  the returned bytes object. Node's batch `B/op` is external-buffer memory.
- WASI is serial (`available_parallelism == 1`) and has no GC. It is about
  6-7x slower than native Rust for batch.
- Python/Go v4 batch and the ABI gap are the main remaining language-binding
  issue; an ABI 5 v4 batch entry point would remove it.

## Reproduction

The checked-in Rust benchmark is `cargo bench --bench v4` (bench profile).
The Go benchmark is `go/bench_test.go` (`go test -bench . -benchmem` after
building `railid-capi`). The Node, Python, and WASI numbers were taken with
small harnesses against the same 4.3.3 tree; the WASI probe used
`wasm32-wasip1` and Wasmtime 51. These are development measurements, not a
release gate.
