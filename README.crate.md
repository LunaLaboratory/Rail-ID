# railid

RailID: a timestamp-first, URL-safe identifier with cryptographically secure
randomness. The crate provides two format generations:

- **v1**: 192 bits  Ea 42-bit timestamp, a 150-bit random field, and 32
  unpadded Base64URL characters.
- **v2**: 16 E024-bit values with an optional timestamp (see the v2 section).

The v1 layout is:

```text
42-bit timestamp (100 ms ticks, Unix Epoch)
+ 150-bit random (TPM 2.0 GetRandom XOR OS CSPRNG)
= 192 bits = 24 bytes = 32 unpadded Base64URL characters
```

The crate is an identifier generator. It does not provide authentication,
single-use tokens, revocation, or expiry; those belong in the application.

## Install

Core (OS CSPRNG only; `generate()` returns `TpmUnavailable`):

```toml
[dependencies]
railid = "5.5.1"
```

Standard TPM 2.0 profile:

```toml
[dependencies]
railid = { version = "5.5.1", features = ["tpm"] }
```

The `tpm` feature on Linux requires `pkg-config` and `libtss2-dev`; Windows uses
the system TBS service and needs no SDK.

## Usage

```rust
use railid::RailId;

fn main() -> Result<(), railid::RailIdError> {
    // Standard profile (requires the `tpm` feature).
    let id = railid::generate()?;
    println!("{id}");

    // Explicitly degraded OS-only profile.
    let os_id = railid::generate_os_only()?;

    // Deterministic construction for fixtures and tests.
    let fixture = RailId::from_parts(0, [0u8; 19])?;
    assert_eq!(fixture.to_string(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");

    // Decode and inspect.
    let decoded = RailId::decode(&id.encode())?;
    println!(
        "ticks={} unix_ms={} random_prefix={:02x}",
        decoded.timestamp(),
        decoded.timestamp_millis(),
        decoded.random()[0]
    );

    let _ = os_id;
    Ok(())
}
```

## Features

| Feature | Default | Effect |
|---|---|---|
| `tpm` | no | Enables the `railid-tpm` backend for the TPM 2.0 hybrid profile |
| `serde` | no | Serializes `RailId`/`EncodedRailId` as canonical 32-character strings |

Without `tpm`, `generate()` returns `TpmUnavailable` and never silently falls
back to OS randomness. `generate_os_only()` is the explicit degraded profile.

## Bulk generation

- `generate_many` / `generate_many_strings`
- `for_each_many_strings` / `for_each_many_encoded`
- `generate_many_encoded_batch`

OS-only bulk generation uses scoped supervisor workers and a bounded 8 KiB OS
randomness buffer per worker. TPM bulk generation reads 64 bytes per
`TPM2_GetRandom` and slices them into 19-byte chunks.

## RailID v2

`railid::v2` adds a separate format generation with variable length and an
optional timestamp. v1 is unchanged and v2 is not wire-compatible with v1.

```rust
use railid::v2::{generate, Format, Preset};

let format = Format::preset(Preset::B192); // 192 bits, 100 ms / 44-bit timestamp
let id = generate(&format)?;
```

Presets: `B32`, `B64`, `B126`, `B192` (default), `B256`, `B512`. Custom
formats from 16 to 1024 bits use `Format::force` with a `TimeSelection`
(`Default`, `None`, or `Specified(tick, bits)`). The tick profiles are `1d/24`,
`1h/32`, `1s/40`, `100ms/44`, `10ms/48`, `1ms/52`, and `0.1ms/64`. Every custom
format returns warnings describing the deviation. The v2 epoch is
2020-01-01T00:00:00Z.

## Security notes

- A RailID discloses its creation time at 100 ms precision.
- Uniqueness is probabilistic; enforce a unique constraint in persistence.
- A RailID is not a bearer token. Replay prevention requires application state.
- TPM presence does not prove the firmware or boot chain is trustworthy.
- The OS-only profile is degraded and is never selected automatically.
- The single-ID OS path buffers randomness and caches the 100 ms tick. Unix
  children invalidate both after `fork`; `railid::reset_after_fork()` is
  available for explicit resets.
- Linux builds from this repository and the prebuilt npm addons use the raw
  `getrandom(2)` syscall. Downstream source builds must set
  `RUSTFLAGS='--cfg getrandom_backend="linux_raw"'` for the same hardening.
  TPM TCTI environment variables require `RAILID_TPM_ALLOW_TCTI=1`.

Full documentation: <https://docs.rs/railid>.

## Source

<https://github.com/LunaLaboratory/Rail-ID>

## License

MIT. Copyright (c) 2026 Nekomakura.
