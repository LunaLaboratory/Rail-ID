# RailID OS-only / UUID / NanoID on Windows 11 (i5-1235U)

Reported from an external Windows 11 host. The method matches `bench.mjs`.

## Environment

| Item | Value |
|---|---|
| OS | Windows 11 |
| CPU | Intel Core i5-1235U (2 P-cores + 8 E-cores, 12 logical CPUs) |
| Node.js | v24.18.0 |
| Profile | OS-only (`@neko-makura/railid/no-tpm`) |

## Results

| Workload | Output | Median/ID | Throughput | Relative to UUIDv4 |
|---|---|---:|---:|---:|
| UUIDv4 (uuid) | string | 1.21 us | 823.5 kops/s | 1.00x |
| NanoID 21 | string | 476.77 ns | 2.10 Mops/s | 2.55x faster |
| RailID OS-only single | string | 507.88 ns | 1.97 Mops/s | 2.39x faster |
| RailID OS-only single Buffer | 32-byte Buffer | 3.44 us | 290.98 kops/s | 2.83x slower |
| RailID TPM single | string | 10.59 ms | 94.43 ops/s | 8,721x slower |
| RailID OS-only encoded batch | 32-byte slice | 57.02 ns | 17.54 Mops/s | 21.3x faster |
| RailID OS-only encoded batch async | 32-byte slice | 46.40 ns | 21.55 Mops/s | 26.17x faster |

## Notes

- TPM calls are serialized by the device; 10.59 ms is hardware- and
  firmware-dependent.
- The encoded batch is about 8.9x faster per ID than the single-ID string path
  (async: 11.0x).
- The single-ID Buffer path allocates a Node Buffer per call and is slower than
  the string path.
- The NanoID single-ID row is much slower than its multi-thread worker row on
  this host; treat the single-process NanoID number as load/frequency-sensitive.
- Absolute values are not directly comparable to the Ryzen 5 8500G reference
  host. This is a 15 W mobile CPU.
