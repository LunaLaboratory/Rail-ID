# RailID v1 single-ID optimization (Windows x64, 2026-11-30)

The v1 OS-only single-ID row now measures **78.59 ns** in `bench.mjs`, down
from the 109.11 ns baseline recorded in
`20261130-windows-amd64-v1-baseline.md`.

## Environment

| Item | Value |
|---|---|
| OS | Windows_NT 10.0.26200 (win32 x64) |
| CPU | AMD Ryzen 5 8500G |
| Logical CPUs | 12 |
| Node.js | v24.19.0 |
| RailID | 2.1.0 + unreleased v1 fast path |
| Profile | OS-only (`@neko-makura/railid/no-tpm`) |

## Measurement

The host is shared with other build and agent processes, and absolute values
move by more than 30% with load. For the reported run, every other process was
set to `Idle`, the benchmark was run at `Realtime`, and the Node process was
pinned to CPU 2 with its SMT sibling (CPU 3) removed from every other process.
This isolates one physical core for the measurement; the same command without
isolation produced 80-140 ns depending on load.

## Results

| Workload | Output | Median/ID | Throughput | Relative to UUIDv4 |
|---|---|---:|---:|---:|
| UUIDv4 (uuid) | string | 293.20 ns | 3.41 Mops/s | 1.00x |
| NanoID 21 | string | 88.34 ns | 11.32 Mops/s | 3.32x faster |
| RailID OS-only single | string | **78.59 ns** | 12.72 Mops/s | 3.73x faster |
| RailID OS-only single Buffer | 32-byte Buffer | 628.72 ns | 1.59 Mops/s | 2.14x slower |
| RailID TPM single | string | 4.87 ms | 205.38 ops/s | 16,606.6x slower |
| RailID OS-only encoded batch | 32-byte slice | 9.51 ns | 105.11 Mops/s | 30.82x faster |
| RailID OS-only encoded batch async | 32-byte slice | 16.91 ns | 59.12 Mops/s | 17.33x faster |

The same isolated recipe also produced 78.80 ns on CPU 0 and 78.61 ns on
CPU 8, so the result is reproducible across physical cores on this host. A
post-commit confirmation run on CPU 2 measured **76.79 ns** (13.02 Mops/s).

## What changed

- Windows uses `GetTickCount64` with a thread-local tick cache; the wall clock
  is resynchronized once per 100 ms. Component timing: clock 49 ns/op before,
  3-6 ns/op after.
- `RailId::from_os_random` fuses the 152-to-150-bit reduction with timestamp
  packing, so the OS-only path no longer builds a zero TPM buffer, a reduced
  random buffer, and a second packed copy.
- The 150-bit reduction is word-wise: three big-endian loads, two shifts, and
  one masked tail replace the 18-iteration byte loop. The timestamp and random
  fields are assembled as three 64-bit stores.
- The v1 encoder uses a 4096-entry pair table (two characters per load) and
  the Node binding encodes directly into its 32-byte Latin-1 buffer.
- `generate_os_only` skips the profile dispatch and calls the fused packer
  directly.

## Reference points

| Build | v1 single |
|---|---:|
| 2.1.0 baseline | 109.11 ns |
| Fast clock + pair table | 81.76 ns (best unisolated run) |
| Word-wise reduction + fused `generate_os_only` | 78.59 ns (isolated) |

The single-ID row includes the N-API call, V8 string allocation, and the
benchmark's forced ASCII copy; the batch rows use a different API and are not
directly comparable.
