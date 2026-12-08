# Building and running RailID

## Toolchain

- Rust **1.85+** (edition 2021) for the core crate
- Cargo with `rustfmt` and `clippy` for checks
- Windows or Linux for the TPM backend

Related crate MSRVs: `railid` 1.85, `railid-tpm` 1.85.

Dependencies use caret requirements; `Cargo.lock` records the tested versions.

## Platform prerequisites

The core crate has no platform-specific build dependency. TPM prerequisites
apply only when `--features tpm` is enabled.

### Windows

- TPM 2.0 enabled and available through TBS.
- No Windows SDK, custom driver, or administrator rights are required for
  `TPM2_GetRandom`.
- The TPM profile uses `railid-tpm` / `windows-sys` / `Tbs.dll`.

### Linux

```bash
sudo apt install pkg-config libtss2-dev
```

- TPM access normally needs membership in the `tss` group, or root.
- The backend uses `/dev/tpmrm0`, then `/dev/tpm0`.
- `TPM2TOOLS_TCTI` / `TCTI` / `TEST_TCTI` are ignored unless
  `RAILID_TPM_ALLOW_TCTI=1` is set. This keeps a process environment from
  silently redirecting the TPM transport to a software TPM.
- Without a TPM, build the core without `--features tpm`; `generate()` then
  returns `TpmUnavailable`.

### Linux randomness backend

The repository's `.cargo/config.toml` builds Linux targets with
`--cfg getrandom_backend="linux_raw"`. This uses the `getrandom(2)` syscall
directly instead of libc's interposable `getrandom` symbol. If you override
`RUSTFLAGS`, keep the flag:

```bash
RUSTFLAGS='--cfg getrandom_backend="linux_raw"' cargo build --release
```

The raw backend requires Linux 3.17 or newer. `build-in-docker.sh` preserves
the cfg when it adds `-C target-feature=-crt-static` for musl.

### macOS / other targets

The core crate builds and OS-only generation works. The TPM feature is compiled
as a fail-closed stub and returns `TpmUnavailable`.

## Feature matrix

| Features | TPM backend | Use |
|---|---|---|
| default (none) | no | core format + OS-only generation |
| `--features tpm` | platform | standard TPM 2.0 hybrid profile |
| `--features serde` | no | canonical 32-character string Serialize/Deserialize |
| `--features tpm,serde` | platform | TPM hybrid plus serde |

```bash
cargo build --release
cargo build --release --features tpm
cargo test
cargo test --features tpm
cargo test --manifest-path railid-tpm/Cargo.toml
```

## Build and check scripts

From the crate directory:

```powershell
# Windows
.\scripts\build.ps1
.\scripts\build.ps1 -Tpm
.\scripts\build.ps1 -SkipTests
```

```bash
# Linux / macOS
./scripts/build.sh
./scripts/build.sh --tpm
```

`-NoTpm` / `--no-tpm` remain accepted as compatibility no-ops; the default
build has no TPM dependency.

The scripts run, in order:

```text
cargo fmt --check
cargo clippy --all-targets ... -- -D warnings
cargo test ...
cargo build --release ...
RUSTDOCFLAGS=-D warnings cargo doc --no-deps ...
```

## Manual commands

```bash
cargo fmt --check
cargo clippy --all-targets --features tpm -- -D warnings
cargo test
cargo test --features tpm
cargo test --manifest-path railid-tpm/Cargo.toml
cargo build --release
cargo build --release --features tpm
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --features tpm
```

`--features tpm` and `--features serde` are optional. The TPM feature requires
the TSS development package on Linux; `serde` only adds string
Serialize/Deserialize support.

## CLI

```bash
# Core: OS-only is available without the TPM feature.
cargo run --release -- generate --degraded
cargo run --release -- generate-many 100000 --degraded
cargo run --release -- generate-many 100000 --degraded --raw --output ids.bin

# TPM profile:
cargo run --release --features tpm -- generate
cargo run --release --features tpm -- generate-many 1000

cargo run --release -- decode <id>
cargo run --release -- inspect <id>
cargo run --release -- --version
```

The release binary is `target/release/railid` (`.exe` on Windows). Install the
TPM-enabled CLI with `cargo install railid --features tpm`.

## C ABI

```bash
cargo build --manifest-path railid-capi/Cargo.toml --release
cargo build --manifest-path railid-capi/Cargo.toml --release --features tpm
```

The shared library is `railid-capi/target/release/railid.dll` on Windows,
`librailid.so` on Linux, or `librailid.dylib` on macOS. Include
[`railid-capi/railid.h`](../railid-capi/railid.h) and link with `-lrailid`.
Check `railid_abi_version()` (`RAILID_ABI_VERSION`, currently `4`) at load time.
The Linux/macOS library names are unversioned and match the built SONAME/install
name, so a normal `-lrailid` link loads without a manual symlink. The v1 and v4
TPM profiles are fail-closed; use `railid_generate_os_only_encoded`,
`railid_v4_generate_os_only_encoded`, or build with `--features tpm`.

## Related Rust crate

| Crate | Path | Build |
|---|---|---|
| `railid-tpm` | `railid-tpm/` | `cargo build --manifest-path railid-tpm/Cargo.toml --features linux` (or `windows`) |

`railid-tpm` is the optional backend enabled by `railid`'s `tpm` feature.

## Releasing

The release path is intentionally narrow. Publishing requires a `v*` tag and
the `npm-release` GitHub environment, which is restricted to tag deployments.

1. Bump `railid`, `railid-tpm`, `railid-capi`, `railid-node`, and the npm
   package together.
2. Run `bash scripts/check-versions.sh` and the test/clippy/Node/C ABI checks.
3. Create and push the annotated tag (`git tag -a vX.Y.Z -m ...`). The tag
   workflow verifies the tag/version match and signature, runs the Linux
   all-targets build gate, builds the C ABI, and publishes npm with provenance
   through the `npm-release` environment.
4. **Wait for the tag CI to pass before publishing crates.** The Linux
   `package (Linux, tag)` job exists because a Windows-only `cargo publish`
   missed the Linux-gated `i64::div_ceil` error in 4.3.0; it compiles every
   target on Linux before publishing. Publish the backend
   first: `cargo publish --manifest-path railid-tpm/Cargo.toml`, wait for it to
   be indexed, then `cargo publish` at the repository root.
5. The `release artifacts` workflow builds the C ABI bundles on Linux x64,
   Linux arm64, and Windows, attests each archive with
   `actions/attest-build-provenance`, generates `SHA256SUMS-vX.Y.Z`, and
   uploads them to the tag's **draft** release (creating a draft if necessary).
   Attach `SPEC-v4.md` and the benchmark result, then publish the release.
   Do not publish it before the artifact workflow finishes: immutable releases
   freeze assets once published.
6. Verify a downloaded artifact:
   `gh attestation verify railid-capi-windows-x64-vX.Y.Z.zip --repo LunaLaboratory/Rail-ID`
   and `sha256sum -c SHA256SUMS-vX.Y.Z`.
7. If a job fails for infrastructure reasons (for example a macOS runner
   shortage), rerun the failed tag workflow and the artifact workflow while
   the release is still a draft. npm publishing is idempotent and skips a
   version that already exists. Do not publish from a branch or an arbitrary
   run. After an immutable release is published, bump the version instead of
   replacing its assets.

`main` and `v*` tags are protected by repository rulesets: deletion and
force-updates are blocked, and tag creation is limited to administrators.
The `npm-release` environment allows only `v*` tags, so a workflow edited on a
branch cannot deploy to npm.

### Tag signing

Release tags must be annotated **and signed**. The repository uses SSH signing
with the `id_ed25519_railid` key registered as a signing key on the
`nekomakura-nyan` GitHub account. The private key is not in this repository;
back it up securely and prefer a passphrase-protected or hardware-backed key for
long-term use.

```bash
git config gpg.format ssh
git config user.signingkey "C:/Users/neko-/.ssh/id_ed25519_railid.pub"
git config tag.gpgsign true

git tag -s vX.Y.Z -m "RailID X.Y.Z"
git tag -v vX.Y.Z
git push origin vX.Y.Z
```

The tag workflow and the release-artifact publisher both call the GitHub API
and require `verification.verified == true` on the annotated tag object. A
lightweight or unsigned tag therefore fails before npm publishing or artifact
upload. GitHub repository rulesets do not enforce tag signatures by
themselves, so this CI check is the release gate. Tags created before this
policy (including `v4.3.1`) are a legacy exception; 4.3.2 onward must be
signed.

## Troubleshooting

| Symptom | Check |
|---|---|
| `TPM 2.0 is unavailable` on Windows | TPM enabled in firmware/Windows; TBS accessible |
| `TPM 2.0 is unavailable` on Linux | `/dev/tpmrm0`, `tss` group; TCTI needs `RAILID_TPM_ALLOW_TCTI=1` |
| `tss-esapi` build fails on Linux | `pkg-config` and `libtss2-dev` installed |
| TPM calls fail under concurrency | Expected: the device is serialized; use bulk APIs |
| TPM batch is slow | Hardware-bound; 64-byte reads are already used |
| String throughput low | Avoid `Vec<String>`; use encoded stream/batch |

Do not silently switch to OS-only on TPM failure. The standard profile is
fail-closed by design.

## Experimental asm mode (v5.5+)

The crate has an opt-in `asm` Cargo feature. When enabled on x86_64 Linux or
Windows, the 192-bit Base64URL decode kernel is loaded from
`src/base64url/decode_192_asm_{sysv,win64}.s` with `global_asm!`; every other
platform and every build without the feature uses the LLVM-generated intrinsic
kernel. Two assembly files are needed because the SysV and Win64 ABIs pass the
input/output pointers in different registers.

```sh
cargo test --features asm
cargo bench --bench native --features asm
```

On CPUs with `avx512f`/`avx512bw`/`avx512dq`/`avx512vl` the feature selects a
second kernel (`decode_192_avx512_{sysv,win64}.s`) that uses mask-register
comparisons; older x86_64 CPUs use the AVX2 assembly kernel. Both are covered
by the same differential tests.

On aarch64 Linux and Windows the same feature uses a hand-written NEON kernel
(`decode_192_asm_neon.s`), verified on a Raspberry Pi 4 with Rust 1.85.

This is an experiment, not a recommended default: the kernels are correct but
perform at roughly the same speed or slightly slower than the intrinsic
version. See `benches/results/20261207-handwritten-asm-evaluation.md`,
`20261208-instruction-count-comparison.md` and
`20261208-avx512-asm-experiment.md` for measurements and disassembly analysis.
