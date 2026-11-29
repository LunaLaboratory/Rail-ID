# RailID v3 セキュリティレビュー（Red Team / 辛口）

- 対象: `F:\rail-id` / HEAD `b413c18` / working tree clean
- レビュー日: 2026-11-30
- レビュー種別: adversarial security review（新規 C ABI、Unix clock fast path、CLI batch streaming、v3 release/versioning）
- 判定: **BLOCK**
- 最高セキュリティ重大度: **High**（F-01: C ABI の `isize::MAX` 未検証による UB / プロセス abort）
- v3 をこのまま publish/tag できるか: **No**

---

## 1. エグゼクティブサマリー

### 1.1 判定

**BLOCK。v3 を現状のまま tag / publish してはならない。**

v3 の目玉である新しい C ABI に、呼び出し側の引数だけで到達できる **未定義動作（UB）** がある。debug/checked build では `catch_unwind` をすり抜ける non-unwinding panic で **プロセス全体が abort** することを実際に再現した（F-01）。release build では同じ入力が silent UB になる。さらに、v3 の version bump がどこにも入っておらず（F-02）、Linux の「monotonic」fast clock は実際には **`CLOCK_REALTIME_COARSE`（wall clock）** を呼んでいる（F-03）。C ABI は CI で一度もビルド・テストされておらず（F-05）、ABI version / SONAME もない（F-06）。npm の version 同期も壊れている（F-07）。

### 1.2 Critical / High の有無

- **Critical: 検出されなかった。** 任意コード実行、秘密情報の漏洩、TPM からの暗黙の OS-only fallback は確認できなかった。
- **High: 2 件（F-01 はセキュリティ、F-02 は release integrity）。**
  - **F-01**: C ABI `railid_generate_many_encoded` の `count * 32 > isize::MAX` を拒否せず、`slice::from_raw_parts_mut` の precondition を破る。debug build で abort を再現。release では UB。
  - **F-02**: v3 version bump が未実施。しかも `Cargo.toml:38` の `railid-tpm = { version = "2.0", ... }` は、`railid-tpm` を 3.0.0 に上げると TPM feature の解決に失敗する「bump の罠」になっている。

### 1.3 主要な release blocker

| 種別 | 内容 |
|---|---|
| セキュリティ | F-01（C ABI UB / abort） |
| リリース整合性 | F-02（v3 bump 未実施、`railid-tpm` の version requirement） |
| 機能正確性 | F-03（Linux clock が `CLOCK_MONOTONIC_COARSE` ではない） |
| C ABI 品質 | F-05（CI に C ABI job がない）、F-06（SONAME/ABI version がない） |
| npm 整合性 | F-07（`package.json` 2.1.0 / `package-lock.json` 2.0.0、tag gate なし） |

### 1.4 監査で「壊せなかった」もの（重要な否定結果）

- **Node の Linux OS-only fallback は、TPM プロファイルの暗黙ダウングレードではない。** `node/index.js:33-56` は TPM addon のロード失敗時に OS-only addon にフォールバックするが、OS-only addon の `generate()` は `railid::generate()`（TPM profile）を呼び、`TpmUnavailable` で失敗する（`node/src/lib.rs:94-98`、`node/scripts/build.js:132`）。`generateOsOnly()` / `no-tpm` だけが明示的な OS-only 経路である。README の「default entry は fail-closed」は成立している。
- **C ABI の TPM fail-closed は成立している。** OS-only build で `railid_generate_encoded` / `railid_generate_many_encoded(TPM)` は `-4` を返し、OS randomness に落ちない（C PoC で確認）。
- **C ABI の通常の境界（NULL、short buffer、count overflow、invalid profile、exact 32 bytes）は正しい status code を返す。**
- **C ABI の OS-only 並行呼び出しは 8 threads × 1000 IDs で失敗 0、重複 0。**
- **fork 後の OS randomness 再利用防止テストは WSL で pass する。**

---

## 2. 監査範囲・方法・環境

### 2.1 範囲

優先順:

1. C ABI / FFI: `railid-capi/src/lib.rs`, `railid-capi/railid.h`, `railid-capi/Cargo.toml`, `railid-capi/README.md`, `src/id.rs`, `src/lib.rs`, `src/rand.rs`, `src/fork.rs`, `node/src/lib.rs` の N-API 境界
2. Unix clock: `src/clock.rs`（`clock_gettime(CLOCK_MONOTONIC_COARSE)`, `mach_continuous_time`, `mach_timebase_info`, `OnceLock`, TLS cache, 100 ms resync, fork generation, suspend, 32-bit fallback）
3. CLI: `src/bin/railid.rs`（`generate-many`, `--raw`, `--output`, chunking, buffered writer, error handling, overwrite/symlink, broken pipe, huge count）
4. Release/versioning/CI: manifests, lockfiles, `CHANGELOG.md`, `README*`, `docs/`, `.github/workflows/`, `scripts/`

### 2.2 方法

- 全対象ファイルの行単位レビュー（`read` / `grep`）
- `cargo test`, `cargo test --manifest-path railid-capi/Cargo.toml [--features tpm]`, `cargo fmt --check`, `cargo clippy --all-targets --features tpm -- -D warnings`
- `cargo build --manifest-path railid-capi/Cargo.toml --release`（Windows / WSL Linux）および `--features tpm`（Windows）
- `nm -D`, `readelf -d`, `readelf -S`, `objdump -p` による symbol / SONAME / export / RELRO の確認
- C PoC を一時ディレクトリに作成し、実 cdylib に link して境界値・並行性・TPM fail-closed を実行
- WSL で `cargo test --lib clock` と `cargo test --test fork -- --ignored`
- Linux の clock ID を C で実測（`clock_gettime(5)` vs `clock_gettime(6)` vs `CLOCK_REALTIME` / `CLOCK_MONOTONIC`）
- Windows SDK `tbs.h` と `windows-sys` bindings の `TBS_CONTEXT_PARAMS2` bitfield を照合

### 2.3 環境

| 項目 | 値 |
|---|---|
| Host | Windows 11 Pro 10.0.26200, x64 |
| Rust (Windows) | rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 |
| WSL | Ubuntu 26.04, kernel 6.18.33.2-microsoft-standard-WSL2, glibc 2.43 |
| Rust (WSL) | rustc 1.100.0, cargo 1.100.0 |
| C (WSL) | gcc 15.2.0 |
| Repo | HEAD `b413c18`, `git status --short` clean（監査開始時・終了時） |

### 2.4 制約（未実行）

- macOS 実機での runtime test は未実施（CI の `node-macos` は addon build のみ）。
- 32-bit target の build/runtime test は未実施（`i686` / `armv7` の core/C ABI）。
- WSL に `pkg-config` / `libtss2-dev` がないため、Linux の `--features tpm` C ABI build は未実施（Windows の TPM build は成功）。
- 実 TPM の故障注入、`panic=abort` の runtime PoC、`pthread_atfork` 競合の再現は未実施（F-04/F-15 は code/semantics ベース）。
- 本レビューは production code / tests / manifests を変更していない。作成したのは本レポートのみ。C PoC は `%TEMP%\opencode` と `/tmp` に置いた。

---

## 3. 脅威モデルと前提

| 脅威 | 前提 | 見るべき点 |
|---|---|---|
| 悪意ある / buggy な C caller | 任意の pointer / length / count / profile を渡せる。並行呼び出し、fork、signal、`panic=abort` build もあり得る | FFI precondition、status code、partial write、abort |
| 信頼できない CLI 入力 | count、path、ID、option を local user / script が渡す。remote service ではない | parse、path、symlink、上書き、SIGPIPE、exit code |
| local attacker | 出力先 directory に symlink を置ける。NTP / CAP_SYS_TIME で clock を動かせる。`LD_PRELOAD` が使える | `--output`、clock の wall-clock 依存、getrandom backend |
| fork / suspend / concurrency | `fork(2)`、`clone(3)`、suspend/resume、multi-thread | TLS cache、generation、TPM mutex、non-decreasing |
| build configuration | no-tpm / tpm、panic=abort、LTO、strip、32-bit、Linux/macOS/Windows | fail-closed、symbol export、ABI、UB check |

非目標（out of scope）: process memory の完全掌握、悪意ある `.node` / DLL の置換、kernel / TPM firmware / boot chain の侵害、暗号 side-channel、remote network（network code はない）。

---

## 4. 所見一覧

| ID | Severity | Component | Release blocker | Confidence |
|---|---|---|---|---|
| F-01 | **High** | C ABI `railid_generate_many_encoded` (`isize::MAX` / UB / abort) | **Yes** | High |
| F-02 | **High** (release) | Release/versioning（v3 bump 未実施、`railid-tpm` requirement） | **Yes** | High |
| F-03 | Medium | Linux clock（`CLOCK_REALTIME_COARSE` を誤用） | **Yes** | High |
| F-04 | Medium | C ABI panic contract（`catch_unwind` の限界） | No | High |
| F-05 | Medium | C ABI tests / CI（未ビルド・未テスト・header 未検証） | **Yes** | High |
| F-06 | Medium | C ABI ABI version / SONAME 不在 | **Yes** | High |
| F-07 | Medium | npm / package version sync / tag gate | **Yes** | High |
| F-08 | Medium | CI の clock / 32-bit / fork coverage 不足 | No | High |
| F-09 | Low | CLI `--output` の generation 前 truncate（data loss） | No | High |
| F-10 | Low | CLI `--output` の symlink follow / 0644 | No | High |
| F-11 | Low | C ABI `NULL + count == 0` が `-1` | No | High |
| F-12 | Low | C ABI batch の partial write が未文書化 | No | High |
| F-13 | Low | Clock の rollback / suspend / freshness の docs 不正確 | No | High |
| F-14 | Low | `fast_ticks` が fork 後も parent の tick を max に使う | No | High |
| F-15 | Info | `pthread_atfork` 登録失敗の無視 / `Once` の fork 競合（仮説） | No | Medium |
| F-16 | Info | CLI `env::args()` が invalid UTF-8 で panic | No | High |
| F-17 | Info | Node N-API `*_into` の共有 Buffer aliasing hazard | No | Medium |

---

## 5. 詳細所見

### F-01 [High / blocker] C ABI `railid_generate_many_encoded` が `isize::MAX` を検証せず UB / abort

**説明**

`railid_generate_many_encoded` は `count.checked_mul(ENCODED_LEN)` で `usize` overflow だけを検査し、その結果をそのまま `slice::from_raw_parts_mut(out, expected)` に渡している。

- `railid-capi/src/lib.rs:137-143`: `expected = count.checked_mul(32)`、`len < expected` の検査のみ。
- `railid-capi/src/lib.rs:147`: `slice::from_raw_parts_mut(out, expected)`。
- Rust の `from_raw_parts_mut` の precondition は「`expected <= isize::MAX`」を含む。`usize` overflow は防いでいるが、`isize::MAX` 超えは防いでいない。

**影響**

- **64-bit**: 呼び出し側が `count = 2^58`, `len = 2^63` を渡すと `expected = 2^63` となり、`isize::MAX = 2^63 - 1` を超える。`out` の実 buffer が 32 bytes でも関数は引数を受け付け、UB になる。debug/checked build では **非 unwinding panic でプロセスが abort** する。`catch_unwind` では捕まらない（F-04）。release build では UB が silent に残る。OS-only profile では `fill_os_encoded_segment` が 32 bytes の実 buffer を超えて書き始めるため、実際には OOB write / segfault に至り得る（release の OOB 自体は「呼び出し側が `len` を偽った」契約違反でもある）。
- **32-bit**: `count = 67,108,864`（`2^26`）で `expected = 2^31 = isize::MAX + 1` となる。2 GiB の buffer を実際に確保した **契約を満たす呼び出し側**でも precondition を破る。32-bit は C ABI の明示的な target ではないが、`size_t` / `usize` API である以上、文書化されていない制約を置くべきではない。
- **DoS**: 悪意ある C caller（plugin / sandbox / 別言語 binding）が 2 つの整数だけで host process を abort させられる。debug build では確認済み。release では UB。

**根拠**

- `railid-capi/src/lib.rs:129-156` 全体。特に:
  - `137-140`: `checked_mul` は `usize` overflow のみ。
  - `141-143`: `len < expected` のみ。
  - `147`: `from_raw_parts_mut(out, expected)`。
- `src/id.rs:14`: `ENCODED_LEN = 32`。
- `src/bulk.rs:230-258`: `generate_many_encoded_into` は `data.len() == expected` を確認するが、`data` はすでに precondition 違反の slice。

**PoC / 再現**

WSL で debug capi を build し、C から呼ぶ:

```bash
cd /mnt/f/rail-id
cargo build --manifest-path railid-capi/Cargo.toml
gcc -Irailid-capi poc.c -o poc \
  -Lrailid-capi/target/debug -lrailid \
  -Wl,-rpath,/mnt/f/rail-id/railid-capi/target/debug
./poc

# 追加確認: optimized release + UB check
CARGO_TARGET_DIR=/tmp/railid-relcheck RUSTFLAGS='-C debug-assertions=yes' \
  cargo build --manifest-path railid-capi/Cargo.toml --release
```

`poc.c` の該当部分:

```c
size_t count = ((size_t)1) << 58;   /* count*32 = 2^63 */
size_t len   = ((size_t)1) << 63;   /* >= expected */
unsigned char out[32];
railid_generate_many_encoded(RAILID_PROFILE_TPM_HYBRID, count, out, len);
```

実測 output:

```text
thread '<unnamed>' panicked at src/lib.rs:147:22:
unsafe precondition(s) violated: slice::from_raw_parts_mut requires the pointer to be aligned and non-null, and the total size of the slice not to exceed `isize::MAX`

This indicates a bug in the program. This Undefined Behavior check is optional,
and cannot be relied on for safety.
...
thread caused non-unwinding panic. aborting.
```

（`src/lib.rs:147:22` は build 中の `railid-capi/src/lib.rs` を指す。）

同じ `--release`（LTO）build に `-C debug-assertions=yes` を付けた場合も、同じ `isize::MAX` UB check で abort することを確認した。つまり debug profile 固有ではなく、release の code path 自体が precondition を破っている。

同じ debug build で、正常系・境界系は以下の通り:

```text
null,count=0          -> -1
count=SIZE_MAX        -> -7
short buffer          -> -2
exact buffer          -> 0
bad profile,count=0   -> -9
null,count=1          -> -1
single null,len=32    -> -1
single len=31         -> -2
```

`count=SIZE_MAX` が `-7` で止まることから、`usize` overflow の検査だけは効いていることも確認した。

**修正**

```rust
let expected = match count.checked_mul(ENCODED_LEN) {
    Some(expected) if expected <= isize::MAX as usize => expected,
    _ => return RAILID_ERROR_CAPACITY_OVERFLOW,
};
```

- `isize::MAX` 超えを `RAILID_ERROR_CAPACITY_OVERFLOW (-7)` として明示的に拒否する。
- 余裕があれば実用的な上限（例: 1M IDs）も設け、header に「`count * 32 <= isize::MAX`」を明記する。
- debug の UB check と release の両方で test する。`count = (isize::MAX as usize / 32) + 1` を通す test を追加。

**確度 / blocker**: High / **Yes**。debug abort は実測。release UB は code 上の precondition 違反として確実。

---

### F-02 [High / release blocker] v3 version bump が未実施。`railid-tpm` の version requirement が bump を壊す

**説明**

v3 の release candidate と称しながら、すべての crate / package が 2.1.0 のままである。さらに、単純に `railid-tpm` を 3.0.0 に上げると、root の requirement が `"2.0"` のため TPM feature の依存解決が失敗する。

**根拠**

- `Cargo.toml:3`: `version = "2.1.0"`
- `Cargo.toml:38`: `railid-tpm = { version = "2.0", path = "railid-tpm", optional = true }`
- `railid-tpm/Cargo.toml:3`: `version = "2.1.0"`
- `railid-capi/Cargo.toml:3`: `version = "2.1.0"`
- `node/Cargo.toml:3`: `version = "2.1.0"`
- `node/package.json:3`: `"version": "2.1.0"`
- `Cargo.lock:213,222`（`railid` / `railid-tpm` 2.1.0）
- `node/Cargo.lock:411,420,430`（`railid` / `railid-node` / `railid-tpm` 2.1.0）
- `railid-capi/Cargo.lock:213,222,229`（`railid` / `railid-capi` / `railid-tpm` 2.1.0）
- `railid-tpm/Cargo.lock:213`（2.1.0）
- `README.md:3`: "crate `2.1.0`"
- `railid-capi/README.md:64`: "The C ABI follows the crate version (`2.1.0`)."
- `README.crate.md:27,34`: `railid = "2.0"` / `railid = { version = "2.0", features = ["tpm"] }`
- `railid-tpm/README.md:9`: `railid = { version = "2.0", features = ["tpm"] }`
- `CHANGELOG.md:3`: `## Unreleased`（3.0.0 header なし）
- `docs/` に v3 の記述なし。

**影響**

- `v3.0.0` tag を打っても、npm は `package.json` の 2.1.0 を publish しようとして失敗する（既に 2.1.0 が存在する場合）か、意図しない version を publish する。
- `railid-tpm` を 3.0.0 に上げた瞬間、`Cargo.toml:38` の `^2.0` が 3.0.0 を拒否し、`--features tpm` の build が失敗する。
- C の `railid_version()` は `railid-capi` の package version（`env!("CARGO_PKG_VERSION")`）を返すため、部分 bump だと C 利用者に誤った version を見せる。
- `README.crate.md` / `railid-tpm/README.md` の `2.0` 例は、v3 後も 2.x を install させる。

**PoC / 再現**

```powershell
Select-String -Path Cargo.toml,railid-tpm\Cargo.toml,railid-capi\Cargo.toml,node\Cargo.toml,node\package.json -Pattern '^version'
# すべて 2.1.0
```

`railid-tpm` を 3.0.0 にした場合の失敗は Cargo の通常の semver 解決（`^2.0` は `>=2.0.0, <3.0.0`）による。実際の bump は未実施なので、ここでは「bump 時に確実に踏む罠」として記録する。

**修正**

- 4 manifests + 4 lockfiles + `package.json` + `package-lock.json` を 3.0.0 に統一する。
- `Cargo.toml:38` を `version = "3.0"` に更新する。
- `README.crate.md:27,34`、`railid-tpm/README.md:9`、`README.md:3`、`railid-capi/README.md:64` を更新する。
- `CHANGELOG.md` に `## 3.0.0` を追加する。
- CI に version consistency check（Cargo.toml / lockfiles / package.json / tag の一致）を追加する。
- `cargo publish --dry-run`（`railid`, `railid-tpm`）を release gate に入れる。

**確度 / blocker**: High（release integrity）/ **Yes**。

---

### F-03 [Medium / blocker] Linux fast clock が `CLOCK_MONOTONIC_COARSE` ではなく `CLOCK_REALTIME_COARSE` を呼ぶ

**説明**

`src/clock.rs:151` は `const CLOCK_MONOTONIC_COARSE: i32 = 5;` と定義しているが、Linux の `CLOCK_MONOTONIC_COARSE` は **6** である。**5 は `CLOCK_REALTIME_COARSE`**（wall clock）である。

**根拠**

- `src/clock.rs:149-151`:
  ```rust
  // Linux: CLOCK_MONOTONIC_COARSE has a 1-4 ms resolution...
  const CLOCK_MONOTONIC_COARSE: i32 = 5;
  ```
- `/usr/include/x86_64-linux-gnu/bits/time.h:58`:
  ```c
  # define CLOCK_MONOTONIC_COARSE 6
  ```
- 実測（WSL, glibc 2.43）:
  ```text
  id5 sec=1795980981 (CLOCK_REALTIME sec=1795980981)
  id6 sec=280479 (CLOCK_MONOTONIC sec=280479)
  ```
  `clock_gettime(5)` は Unix epoch（2026-11-30 相当）、`clock_gettime(6)` は uptime（約 280,479 秒）を返した。
- ドキュメント / release note の主張:
  - `README.md:338-339`: "The single-ID tick cache uses ... `CLOCK_MONOTONIC_COARSE` on 64-bit Linux"
  - `docs/ARCHITECTURE.md:56-59`: "Linux `CLOCK_MONOTONIC_COARSE` ... A wall-clock rollback cannot move the emitted timestamp backwards."
  - `CHANGELOG.md:12-13`: "64-bit Linux uses `CLOCK_MONOTONIC_COARSE`"
  - `src/clock.rs:149`: 同じ主張。

**影響**

- v3 の headline である「Unix clock fast path」は、意図した **wall-clock 非依存の monotonic gate** になっていない。cache の 100 ms 有効性判定が wall clock の delta で行われる。
- `max(previous)` により **backwards は防がれる**ため、ただちに timestamp が逆行するわけではない（この点は誇張しない）。しかし、NTP / `settimeofday` / VM host の clock step が cache の有効性に直接影響し、設計・release note・セキュリティ説明の前提が崩れる。forward step では即座に resync、backward step では clamp という挙動になる。
- CI の `clock::tests::monotonic_millis_is_non_decreasing` は「非減少」しか見ておらず、**clock ID が正しいことを検証していない**ため、このバグは test を通過する（実際に WSL で 5 tests pass）。

**修正**

- まず `CLOCK_MONOTONIC_COARSE = 6` に修正する。
- ただし、`CLOCK_MONOTONIC_COARSE` は **suspend を含まない**。v3 の macOS コメント（`src/clock.rs:199-201`）は `mach_continuous_time` が sleep を含み `GetTickCount64` と一致すると述べており、Windows も sleep を含む。Linux で cross-platform に同じ意味を持たせるなら **`CLOCK_BOOTTIME`（7）** を使う選択肢がある。`CLOCK_MONOTONIC_COARSE` を使うなら、resume 直後の 100 ms は pre-suspend tick を返し得ることを仕様として明記するか、wall-clock delta も併用する。
- `clock_gettime` の戻り値と `tv_nsec` の範囲（`0 <= tv_nsec < 1_000_000_000`）を検証する。
- test を追加: `clock_gettime(CLOCK_MONOTONIC_COARSE)` の `tv_sec` が realtime epoch ではなく uptime であること、または `CLOCK_BOOTTIME` との整合を確認する。少なくとも「5 を使っていない」ことを静的に検証する。

**確度 / blocker**: High / **Yes**（headline feature の実装ミス。1 定数の修正だが、suspend 意味論の決定が必要）。

---

### F-04 [Medium] C ABI の panic contract は `catch_unwind` の限界を無視している

**説明**

`railid-capi/src/lib.rs` は `catch_unwind(AssertUnwindSafe(...))` で panic を捕まえ、`RAILID_ERROR_PANIC (-99)` を返す設計だが、`catch_unwind` は以下を捕まえない。

- `panic = "abort"` build（`catch_unwind` 自体が意味を持たない）
- non-unwinding panic（Rust の UB check、`panic_nounwind`、double panic、stack overflow など）
- abort / `process::abort`

F-01 の debug PoC は、まさに `slice::from_raw_parts_mut` の UB check が **non-unwinding panic** を起こし、`catch_unwind` をすり抜けてプロセスを abort させた。

**根拠**

- `railid-capi/src/lib.rs:94-109`（`generate_encoded` の `catch_unwind`）
- `railid-capi/src/lib.rs:145-155`（`generate_many_encoded` の `catch_unwind`）
- `railid-capi/src/lib.rs:44-45`: `RAILID_ERROR_PANIC = -99`
- `railid-capi/railid.h:27`: `RAILID_ERROR_PANIC (-99)`
- F-01 の実測 output: `thread caused non-unwinding panic. aborting.`
- `railid-capi/Cargo.toml:23-26`: `[profile.release]` に `panic = "unwind"` の明示がない。

**影響**

- C caller が `-99` を「panic を捕捉した」と解釈しても、実際にはプロセスが落ちるケースがある。特に `panic=abort` を選ぶ embedder では、`-99` は事実上返らない。
- `scope.spawn` の thread 生成失敗など、通常のリソース枯渇でも panic し得る（`src/bulk.rs:315,413,474`）。unwind build なら `-99`、abort build ならプロセス終了。
- `AssertUnwindSafe` は「panic 時に caller-owned buffer が partial になる」ことを許容するが、その partial write は文書化されていない（F-12）。

**修正**

- `catch_unwind` の保証範囲を README / header に明記する（「unwind panic のみ。abort / non-unwinding / OOM は捕捉しない」）。
- `[profile.release]` に `panic = "unwind"` を明示する、または `cfg(panic = "abort")` で `RAILID_ERROR_PANIC` を返せないことを文書化する。
- FFI 経路から panic を排除する（`scope.spawn` の失敗を `io::Result` で受けて `TpmUnavailable` / `CapacityOverflow` 等に変換する）。
- `panic=abort` build を CI に追加する。

**確度 / blocker**: High（semantics）/ No（F-01 の修正と同時に対処）。

---

### F-05 [Medium / blocker] C ABI は CI でビルド・テストされておらず、test coverage も不足

**説明**

`railid-capi` は root workspace の外にある独立 package で、CI の `test` job は `cargo test` / `cargo test --features tpm` しか実行しない。`railid-capi` の build、C header の compile/link、symbol export、release LTO/strip、`--features tpm` は CI で一度も検証されていない。

**根拠**

- `.github/workflows/ci.yml:10-53`（`test` job）: `cargo test`, `cargo test --features tpm`, `cargo test --manifest-path railid-tpm/...`, `clippy`, `doc`。`railid-capi` の記述なし。
- `.github/workflows/ci.yml:411-415`: `cargo audit` は root / node / railid-tpm の 3 lockfile のみ。`railid-capi/Cargo.lock` は監査されない（`docs/SECURITY.md:175-179` の "all three lockfiles" も同じ）。
- `railid-capi/src/lib.rs:207-276`: test は 5 件のみ。
  - `os_only_encoded_round_trips`
  - `short_and_null_buffers_are_rejected`（single のみ）
  - `batch_writes_count_ids`
  - `invalid_profile_is_rejected`
  - `metadata_is_nul_terminated`
- 未テスト: batch の NULL、`count == 0`、`count * 32` overflow、`isize::MAX`、short/exact batch、TPM fail-closed、`railid_reset_after_fork`、全 status code の message、並行呼び出し、partial write、C header の compile/link、release/strip の export。
- `docs/TESTING.md:9` は "C ABI | buffer validation, status codes, batch layout, static metadata" と書くが、上記の境界は実際には未テスト。
- `docs/TESTING.md:24` の `cargo test --manifest-path railid-capi/Cargo.toml` は CI にない。
- `railid-capi` は別 package のため、root の `cargo fmt --check` / `cargo clippy --all-targets` の対象にもならない（`cargo fmt --check` は root package のみ）。

**影響**

F-01 / F-04 / F-06 のような C ABI の欠陥が、CI で検出されずに release される。C header と Rust ABI の drift、`strip="symbols"` による export 消失、`--features tpm` の build 破壊も検出できない。

**修正**

- CI に `capi` job を追加:
  - Linux / Windows / macOS × no-tpm / `--features tpm` の `cargo build --manifest-path railid-capi/Cargo.toml --release`
  - `cargo test --manifest-path railid-capi/Cargo.toml`（debug と `--features tpm`）
  - `nm -D` / `objdump -p` で 6 symbols の export を検査
  - `readelf -d` で SONAME（F-06 修正後）を検査
  - C の compile/link/run test（`railid.h` を使う）
- F-01 の `isize::MAX`、F-11 の `NULL+0`、F-12 の partial write、並行呼び出し、TPM fail-closed を test に追加。
- `cargo audit --file railid-capi/Cargo.lock` を追加。
- `cargo fmt --check` / `cargo clippy` を `--manifest-path railid-capi/Cargo.toml` でも実行。

**確度 / blocker**: High / **Yes**（v3 の C ABI を「stable」と称するなら必須）。

---

### F-06 [Medium / blocker] C ABI に ABI version / SONAME がない

**説明**

`librailid.so` には SONAME がなく、header にも `RAILID_ABI_VERSION` がない。`railid_version()` は `railid-capi` の package version 文字列を返すだけで、機械可読な ABI version ではない。

**根拠**

- `railid-capi/Cargo.toml:9`: `publish = false`
- `railid-capi/Cargo.toml:11-13`: `[lib] name = "railid"`, `crate-type = ["cdylib"]`
- `railid-capi/railid.h:49-51`: `railid_version` / `railid_error_message` のみ。ABI version macro なし。
- `railid-capi/src/lib.rs:167-172`: `concat!(env!("CARGO_PKG_VERSION"), "\0")`（capi の package version）。
- 実測 `readelf -d railid-capi/target/release/librailid.so`:
  ```text
  0x0000000000000001 (NEEDED) Shared library: [libgcc_s.so.1]
  0x0000000000000001 (NEEDED) Shared library: [libc.so.6]
  0x0000000000000001 (NEEDED) Shared library: [ld-linux-x86-64.so.2]
  ```
  SONAME 行なし。
- `railid-capi/README.md:62-64`: "The C ABI follows the crate version (`2.1.0`). Status codes are stable."
- `docs/BUILD.md:139-150`: build 手順のみ。ABI version / SONAME の記述なし。

**影響**

- v4 で ABI 互換性が壊れても、`librailid.so` を置き換えるだけで古い C binary が silent にロードされる。SONAME / versioned install name がないため、side-by-side install もできない。
- C 利用者は `railid_version()` の文字列を parse するしかなく、互換性判定を機械的に行えない。
- Windows の DLL にも `railid_abi_version` のような ABI export がなく、version resource も未確認。macOS の install name も未検証（CI に capi macOS job がない）。

**修正**

- `railid.h` に `#define RAILID_ABI_VERSION 3u` を追加し、`uint32_t railid_abi_version(void)` を export する。
- Linux は `-Wl,-soname,librailid.so.3` を `build.rs` の `cargo:rustc-link-arg` で設定し、成果物を `librailid.so.3` にする（または cargo の出力を post-process する）。
- macOS は `-Wl,-install_name,@rpath/librailid.3.dylib` と compatibility/current version を設定する。
- Windows は DLL の version resource と、必要なら `railid_abi_version` で判定する。
- `railid_version()` を core の `railid::VERSION` と capi の version のどちらにするか明確化する（少なくとも ABI version は別関数）。
- CI で `readelf -d` / `otool -D` / `objdump -p` を検査する。

**確度 / blocker**: High / **Yes**（「v3 の stable C ABI」を名乗るなら）。

---

### F-07 [Medium / blocker] npm / package version sync と tag gate がない

**説明**

`node/package.json` は 2.1.0 だが `node/package-lock.json` は 2.0.0 のまま。`npm-publish` は任意の `v*` tag で起動し、tag と package version の一致を検査しない。

**根拠**

- `node/package.json:3`: `"version": "2.1.0"`
- `node/package-lock.json:3`: `"version": "2.0.0"`
- `node/package-lock.json:9`: `"version": "2.0.0"`
- `node/Cargo.toml:3`: `version = "2.1.0"`
- `.github/workflows/ci.yml:420-447`: `npm-publish` は `if: startsWith(github.ref, 'refs/tags/v')` で起動し、`npm publish ./pkg/*.tgz --access public --provenance` を実行。tag と `package.json` の比較なし。
- `.github/workflows/ci.yml:366-393`: `npm pack` は `package.json` の version を使う。
- `.github/workflows/ci.yml:411-415`: `cargo audit` に `node/package-lock.json` の npm audit はない（npm の脆弱性監査は別途）。

**影響**

- v3 tag を打っても、npm は 2.1.0 を publish しようとして失敗する（既存 version の場合）か、意図しない version を publish する。
- `package-lock.json` が 2.0.0 のままなので、`npm ci` や再現 build の version が package と一致しない。
- `node/Cargo.toml` / `node/Cargo.lock` / `package.json` / `package-lock.json` のいずれかを bump し忘れると、addon の `version()` と npm package version が食い違う。
- provenance 付き publish でも、tag と artifact の version が一致していなければ supply-chain の意味が薄れる。

**修正**

- `node/package.json` / `node/package-lock.json` / `node/Cargo.toml` / `node/Cargo.lock` を 3.0.0 に統一する（`npm install --package-lock-only` で lock を再生成）。
- `npm-publish` の前に、`git tag` の version と `package.json` / `Cargo.toml` の version を比較する script を追加する。
- `npm pack` 後に tarball 内の `package.json` version を検査する。
- `node/Cargo.lock` の `railid` / `railid-tpm` version も bump 後に更新する。

**確度 / blocker**: High / **Yes**。

---

### F-08 [Medium] CI が Linux / macOS clock、32-bit、fork をカバーしていない

**説明**

clock の test は「非減少」しか見ておらず、Linux の clock ID が正しいことを検証していない。macOS は addon の build/test のみで core の `cargo test` がなく、32-bit は core / C ABI の test が皆無、fork test は `#[ignore]` で CI から実行されない。

**根拠**

- `src/clock.rs:236-269`: `cached_clock_does_not_go_backwards_within_a_tick`, `current_tick_is_non_decreasing`, `fork_generation_refreshes_the_clock`, `monotonic_millis_is_non_decreasing`。clock ID の検証なし。
- WSL で `cargo test --lib clock` は 5 tests pass（F-03 のバグがあっても pass することを確認）。
- `tests/fork.rs:41`: `#[ignore = "manual: forks the test process"]`
- `.github/workflows/ci.yml:10-53`: `cargo test` に `--ignored` なし。macOS は `node-macos` の addon build/test のみで core の `cargo test` なし。32-bit の core / C ABI target なし。
- `.github/workflows/ci.yml:200-204`: armv7 / riscv64 は Node addon の QEMU test のみで、core / C ABI の 32-bit test ではない。
- `docs/TESTING.md:121-126`: "Known gaps" に fuzzing なしと書くが、clock ID / 32-bit / fork の CI gap は明記されていない。

**影響**

F-03 のような clock ID の誤り、32-bit の `usize` / `isize` 境界、fork 後の replay が regression しても CI で検出できない。

**修正**

- Linux の clock test に `clock_gettime(CLOCK_MONOTONIC_COARSE)` の epoch / `CLOCK_BOOTTIME` との比較を追加する。
- macOS の core test（`cargo test`）を CI に追加する（TPM は stub で可）。
- 32-bit Linux / Windows の `cargo check --target ...` と、可能なら QEMU で core test を追加する。
- `cargo test --test fork -- --ignored` を専用 job で実行する（flaky なら別 harness に切り出す）。
- `panic=abort` build を追加する。

**確度 / blocker**: High / No（ただし release gate 推奨）。

---

### F-09 [Low] CLI `--output` が generation 前に file を truncate し、失敗時に空 file を残す

**説明**

`generate-many --output PATH` は `File::create(path)` を **generation の前**に実行する。`File::create` は `O_TRUNC` で既存 file を切り詰めるため、その後の生成が失敗すると 0-byte の file が残る。default build は TPM feature なしなので、`--degraded` を付け忘れるとこの経路に入りやすい。

**根拠**

- `src/bin/railid.rs:129-135`: `File::create(path)`（`O_CREAT|O_WRONLY|O_TRUNC`、symlink follow）。
- `src/bin/railid.rs:141-144`: `generate_many_encoded_batch` は `File::create` の後に実行。
- `src/bin/railid.rs:155`: `flush`。

**PoC / 再現**

default（no-tpm）build の `railid.exe` で:

```powershell
$p = Join-Path $env:TEMP 'railid-trunc-test.txt'
Set-Content -Path $p -Value 'IMPORTANT-EXISTING-CONTENT'
Write-Output ("before=" + (Get-Item $p).Length)
& .\target\debug\railid.exe generate-many 3 --output $p
Write-Output ("exit=" + $LASTEXITCODE)
Write-Output ("after=" + (Get-Item $p).Length)
```

実測:

```text
before=28
railid.exe : generation failed: TPM 2.0 is unavailable
exit=2
after=0
```

**影響**

既存 file の data loss。partial file（chunk の途中で write error / generation error）も残る。local CLI なので severity は Low。

**修正**

- 同一 directory の temp file に生成し、成功時だけ `rename` で置き換える（atomic replace）。
- あるいは、最初の chunk を生成してから file を truncate する（ただし 32 MB の buffer を持つ）。
- 失敗時に temp file を削除し、既存 file を保持する。
- `--output` の上書きを明示する option（例: `--force`）を検討する。

**確度 / blocker**: High / No。

---

### F-10 [Low] CLI `--output` が symlink を follow し、default 0644 で作成する

**説明**

`File::create` は symlink を follow し、`O_NOFOLLOW` / `O_EXCL` を使わない。新規 file は umask 依存（通常 0644）で作成される。local attacker が出力先 directory に symlink を置ける場合、victim（特に root）が任意 file を truncate する可能性がある。

**根拠**

- `src/bin/railid.rs:130-132`: `File::create(path)`。
- Rust の `File::create` は `O_CREAT|O_WRONLY|O_TRUNC`、Unix では symlink を follow。
- permission / `O_NOFOLLOW` / `O_EXCL` の指定なし。

**影響**

local symlink attack / 意図しない file の上書き。ID 自体は secret ではないため、情報漏洩より data loss / integrity が主。severity は Low（local、victim の操作が必要）。

**修正**

- `OpenOptions::new().write(true).create_new(true)` を default にし、既存 file の上書きは明示 option にする。
- 既存 file を許す場合も `O_NOFOLLOW`（Unix）を使い、symlink を拒否する。
- 敏感でない ID でも、必要なら 0600 で作成する。
- `--output` の path を canonicalize し、symlink を検出したら error にする。

**確度 / blocker**: High（behavior）/ No（severity Low）。

---

### F-11 [Low] C ABI の `NULL + count == 0` が `RAILID_ERROR_NULL_POINTER` を返す

**説明**

`railid_generate_many_encoded` は `out.is_null()` を最初に検査するため、`count == 0` で `out == NULL, len == 0` の no-op batch でも `-1` を返す。zero-length batch に output pointer は不要なので、`RAILID_OK` が自然である。

**根拠**

- `railid-capi/src/lib.rs:129-136`: null check が count より先。
- `railid-capi/railid.h:18`: `RAILID_ERROR_NULL_POINTER (-1)`。
- PoC: `railid_generate_many_encoded(RAILID_PROFILE_OS_ONLY, 0, NULL, 0) -> -1`。

**影響**

C caller が `malloc(0)`（NULL を返し得る）や `NULL` を空 batch に渡すと、成功すべき no-op が error になる。security 影響はない。

**修正**

```rust
if count == 0 {
    return RAILID_OK;
}
if out.is_null() { return RAILID_ERROR_NULL_POINTER; }
```

または `out.is_null() && count != 0` の条件にする。header / test に明記する。

**確度 / blocker**: High / No。

---

### F-12 [Low] C ABI batch は error 時に partial write し得るが、その契約が未文書化

**説明**

`railid_generate_many_encoded` は caller buffer に ID を 1 個ずつ書き込む。TPM / OS randomness / timestamp の失敗が途中で起きると、先頭 N 個は書き込まれ、関数は error を返す。header は「short buffer は書き込み前に `BUFFER_TOO_SMALL`」としか約束していない。

**根拠**

- `railid-capi/src/lib.rs:145-155`: `generate_many_encoded_into` の結果をそのまま返す。
- `src/bulk.rs:230-258`: `generate_many_encoded_into` は TPM / OS-only の各 ID を順次書き込む。
- `src/bulk.rs:398-448`: `fill_os_encoded_segment` は ID ごとに `encode_into`。
- `railid-capi/README.md:49-52`: "Short buffers return ... before writing." partial write の記述なし。
- `docs/SECURITY.md:103-105`: Rust の `generate_many*` は complete or error と書くが、C ABI の caller buffer は別。

**影響**

C caller が non-OK を「buffer は未使用」と解釈して別の data を書いたり、partial を valid と誤認したりする可能性。security 影響は Low（caller の error handling 依存）。

**修正**

- header / README に「error 時、buffer の先頭 `N * 32` bytes は partial であり得る。使用してはならない」と明記する。
- あるいは最初に全 ID を temp buffer に生成し、成功時だけ caller buffer に copy する（C ABI の allocation-free 方針と trade-off）。
- test で partial write の挙動を固定する。

**確度 / blocker**: High / No。

---

### F-13 [Low] Clock の rollback / suspend / "at most 100 ms" の docs が不正確

**説明**

`FastClock` / `TickClock` は `max(previous)` で tick を単調非減少に保つが、wall clock が backward に step された場合、`ticks_from_system_time` が低い値を返しても `max` が古い（未来の）tick を保持し続ける。`docs/SECURITY.md:50-54` の「caches the current tick for at most 100 ms」は、cache の **更新間隔** が 100 ms であることしか意味せず、clock step 後は値が最大で rollback の全期間にわたり古い/未来のままになり得る。

**根拠**

- `src/clock.rs:38-60`（`TickClock::now`）: `self.ticks = self.ticks.max(ticks)`。
- `src/clock.rs:92-117`（`fast_ticks`）: `ticks.max(previous)`。
- `docs/SECURITY.md:50-54`: "The default path caches the current tick for at most 100 ms and never moves backwards within a thread."
- `docs/ARCHITECTURE.md:56-59`: "A wall-clock rollback cannot move the emitted timestamp backwards."
- `docs/SPEC-v1.md:638-641`: "refresh it at most once per tick. A wall-clock rollback cannot move the emitted timestamp backwards."

**影響**

- timestamp は「current」ではなく、rollback 中は未来の値を返し続ける。timestamp は `docs/SECURITY.md` 自身が untrusted と明記しているため severity は Low。
- suspend 時、`CLOCK_MONOTONIC_COARSE`（F-03 修正後）は suspend を含まないため、resume 直後の最大 100 ms は pre-suspend tick を返し得る。Windows `GetTickCount64` / macOS `mach_continuous_time` は sleep を含むため、cross-platform で意味が異なる。
- 実際の code は F-03 により `CLOCK_REALTIME_COARSE` なので suspend を含むが、これは偶然であり、修正すると表面化する。

**修正**

- docs を「cache の更新間隔は 100 ms。backward step 時は直前の tick を下限として保持するため、clock が追いつくまで未来の tick を返し得る」と修正する。
- suspend を含めたいなら `CLOCK_BOOTTIME`（Linux）を使う。含めないなら resume 後の staleness を仕様化する。
- timestamp を expiry / ordering の根拠にしないことを再強調する。

**確度 / blocker**: High / No。

---

### F-14 [Low] `fast_ticks` は fork 後も parent の cached tick を `max` に使う

**説明**

`fast_ticks` は generation が変わると fast return を skip して wall clock を読み直すが、`previous = cell.get().map_or(0, |clock| clock.ticks)` をそのまま `ticks.max(previous)` に使う。したがって fork した child は、parent が cache していた tick を下限として再利用する。`clock.rs:39-40` の「child never reuses a value cached by the parent」は `TickClock` には当てはまるが、`fast_ticks` には当てはまらない。

**根拠**

- `src/clock.rs:92-101`: generation 不一致で fast path を skip。
- `src/clock.rs:103-115`: `previous` を generation に関係なく `max` に使用。
- `src/clock.rs:38-48`（`TickClock::now`）: generation 変更時は `self.ticks = ticks`（max なし）で return。
- `tests/fork.rs`: randomness の replay のみ検証。tick の一致は検証しない。

**影響**

- child が parent の tick（最大 100 ms、rollback 中はそれ以上）を再利用し得る。randomness は fork generation で無効化されるため、**ID の重複は起きない**。timestamp の freshness / ordering の問題として Low。
- F-13 の「parent の値を再利用しない」という docs の主張と矛盾する。

**修正**

- generation が変わった場合は `let ticks = ticks_from_system_time(...)` をそのまま使い、`previous` を無視する（`TickClock` と揃える）。
- fork test で parent / child の timestamp が parent の cache に引きずられないことを確認する。

**確度 / blocker**: High / No。

---

### F-15 [Info] `pthread_atfork` 登録失敗の無視と `Once` の fork 競合（仮説）

**説明**

`ensure_registered` は `pthread_atfork` の戻り値を `let _ =` で捨て、`Once` で一度だけ実行する。登録が `ENOMEM` 等で失敗しても再試行せず、child は parent の OS byte pool を replay し得る。また、parent が `Once::call_once` 実行中に `fork` すると、child の `Once` が in-progress のまま残り、次の `generation()` が deadlock する可能性がある（Rust `Once` は fork-safe を保証しない）。

**根拠**

- `src/fork.rs:40-49`: `REGISTER.call_once(|| { let _ = unsafe { pthread_atfork(...) }; });`
- `src/fork.rs:53-57`: すべての `generation()` が `ensure_registered()` を呼ぶ。
- `src/rand.rs:42-47`: pool は generation で invalidate。
- `tests/fork.rs` は登録成功後のみ検証。

**影響**

- 登録失敗時は fork 後の replay（重複 ID）リスク。`reset_after_fork` を呼べば回避できるが、自動とは言えない。
- `Once` 競合の deadlock は狭い window だが、multithreaded C host で fork する場合に理論上可能。再現は未実施（仮説）。

**修正**

- 登録を library constructor / 初期化時に一度行い、失敗を log / error にする。
- `pthread_atfork` の戻り値を検査し、失敗時は `reset_after_fork` を必須とする documentation を出す。
- `Once` ではなく fork-safe な仕組み（登録を fork 前に完了させる、`pthread_atfork` を最初の生成前に必ず呼ぶ等）を検討する。

**確度 / blocker**: Medium（failure path）/ No。

---

### F-16 [Info] CLI `env::args()` が invalid UTF-8 で panic する

**説明**

`main` は `std::env::args()` を使う。Unix で invalid UTF-8 の argument（特に `--output` の path）を渡すと、`args()` は panic する。`args_os()` + `OsString` / `PathBuf` なら error handling できる。

**根拠**

- `src/bin/railid.rs:39`: `let args: Vec<String> = env::args().skip(1).collect();`
- `--output` は `&str` として path に使う（`src/bin/railid.rs:111-114, 130-132`）。

**影響**

local CLI の panic / exit 101。security 影響は Info。path traversal / injection ではない。

**修正**

- `env::args_os()` を使い、flag は `to_str()` で比較、path は `PathBuf` のまま扱う。
- 無効な UTF-8 の flag は明示的な error にする。

**確度 / blocker**: High / No。

---

### F-17 [Info] Node N-API `*_into` の共有 Buffer aliasing hazard

**説明**

Node addon は `generate_many_encoded_into(mut buffer: Buffer, ...)` と `v2_generate_many_encoded_into(..., mut buffer: Buffer)` を export している。napi-rs の `Buffer` から `&mut [u8]` を作るため、`SharedArrayBuffer` 由来の Buffer を別 worker と共有して渡すと、Rust の `&mut` 排他性が破られる。`node/README.md:171-189` はこの hazard を認識し、single-ID の `generateInto` を「not shipped」としているが、batch の `*_into` は native export として残っている。

**根拠**

- `node/src/lib.rs:149-162`: `generate_many_encoded_into(mut buffer: Buffer, ...)`。
- `node/src/lib.rs:570-599`: `v2_generate_many_encoded_into(..., mut buffer: Buffer)`。
- `node/README.md:171-189`: "napi-rs documents mutable `Buffer` access as an aliasing hazard."
- `node/index.js:74-88`: `generateManyEncodedInto` / `v2GenerateManyEncodedInto` を public binding から削除。public wrapper は `Buffer.allocUnsafe` の private buffer を使う（`node/index.js:102-104`, `node/v2.js:205-211`）ため、**documented API 経由では現在のところ hazard はない**。

**影響**

package の `.node` を直接 require して shared buffer を渡す上級ユーザのみ。Node は maintenance-only。severity は Info。C ABI の caller-owned buffer と同様、呼び出し側の責務でもある。

**修正**

- raw native export を隠す（`#[napi]` を外して JS wrapper 経由のみにする）、または `SharedArrayBuffer` を検出して拒否する。
- README の「not shipped」記述と batch `*_into` の実態を一致させる。

**確度 / blocker**: Medium / No。

---

## 6. 確認できた防御（positive controls）

実際に成立しているものを、確認方法とともに列挙する。ここを「設計上の主張」ではなく「実行して確認した事実」として扱った。

### 6.1 TPM fail-closed（Rust / C ABI / no-tpm build）

- OS-only build の C ABI で:
  ```text
  single tpm -> -4
  batch tpm  -> -4
  batch os   -> 0
  ```
  `railid_generate_encoded` / `railid_generate_many_encoded(TPM)` は `RAILID_ERROR_TPM_UNAVAILABLE` を返し、OS randomness に落ちない。
- `src/tpm.rs:29-36`: no-tpm の stub は `TpmUnavailable`。
- `src/lib.rs:205-221`: TPM profile は `fill_tpm` 失敗で即 error。OS-only は明示的な `OsOnlyDegraded` のみ。
- `railid-capi/src/lib.rs:95-98`: profile ごとに `generate()` / `generate_os_only()` を明示的に選択。

### 6.2 Node の「暗黙 OS-only fallback」は成立しない（否定結果）

- `node/index.js:33-42`: Linux の candidates は `railid-tpm.*.node` → `railid.*.node` の順。
- `node/index.js:48-56`: `require` 失敗時に次の candidate へ。
- `node/scripts/build.js:132`: OS-only addon は `--no-default-features` で build。
- `node/src/lib.rs:94-98`: OS-only addon の `generate()` は `railid::generate()`（TPM profile）を呼び、`TpmUnavailable` を返す。
- `node/README.md:68-84`: default entry は fail-closed、`no-tpm` だけが明示的 OS-only。
- したがって、TPM addon のロード失敗は **OS randomness への silent downgrade ではない**。`generate()` は失敗し、`generateOsOnly()` / `no-tpm` のみが動く。これは重要な否定結果。

### 6.3 C ABI の symbol / header / calling convention

- Linux `nm -D --defined-only librailid.so` で 6 symbols:
  ```text
  railid_error_message
  railid_generate_encoded
  railid_generate_many_encoded
  railid_generate_os_only_encoded
  railid_reset_after_fork
  railid_version
  ```
- Windows `objdump -p railid.dll` の Export table も同じ 6 symbols。
- `strip = "symbols"`（`railid-capi/Cargo.toml:26`）でも dynamic export は残る。
- `railid.h` の `int32_t` / `uint32_t` / `size_t` / `uint8_t *` は Rust の `i32` / `u32` / `usize` / `*mut u8` と一致。
- `RAILID_*` status code / profile value は `railid-capi/src/lib.rs:25-50` と `railid.h:14-27` で一致。
- `#[no_mangle] pub extern "C"` により cdecl / undecorated export。duplicate symbol なし。
- `readelf -d` で `BIND_NOW` + `GNU_RELRO` を確認（Rust の default hardening）。`.eh_frame` / `.gcc_except_table` も存在し、unwind build の枠組みはある。

### 6.4 C ABI の通常境界

- `null,count=0 -> -1`（F-11 の semantic 問題はあるが、null を拒否する点は一貫）
- `count=SIZE_MAX -> -7`（`usize` overflow は拒否）
- `short buffer -> -2`
- `exact 32-byte buffer -> 0`
- `invalid profile -> -9`
- `single null -> -1`, `single len=31 -> -2`
- `batch` の出力は 32-byte 区切りで decode 可能（unit test / C PoC）。

### 6.5 C ABI の並行性

- 8 threads × 1000 `railid_generate_os_only_encoded`:
  ```text
  failures=0 duplicates=0
  ```
- OS byte pool / fast clock は thread-local。TPM は process-wide mutex / TBS per-thread + mutex で serialized。

### 6.6 fork

- WSL で `cargo test --test fork -- --ignored --nocapture`:
  ```text
  test fork_does_not_replay_buffered_randomness ... ok
  ```
- `src/rand.rs:42-47`: generation 不一致で pool を zero + refill。
- `railid-tpm/src/lib.rs:121-151`: Linux TPM context は pid を見て fork 後に再 open。parent が TPM 呼び出し中なら `try_lock` で fail closed。
- `src/fork.rs:36-38`: atfork child handler は atomic increment のみ。

### 6.7 TBS wire format

- `railid-tpm/src/lib.rs:350-354`: `TBS_CONTEXT_PARAMS2` の `includeTpm20` は `1 << 2`。Windows SDK `tbs.h:165-167` の bitfield（`requestRaw` bit0, `includeTpm12` bit1, `includeTpm20` bit2）と一致。
- `parse_get_random_response` は tag / declared size / response code / digest size を検証（`railid-tpm/src/lib.rs:511-541`）。

### 6.8 CLI

- `--raw` は 3 IDs で 96 bytes、区切りなし（`tests/cli.rs:54-66`）。
- `--output` は stdout を使わず file に書く（`tests/cli.rs:68-91`）。
- broken pipe は panic せず `write failed: Broken pipe (os error 32)` を stderr に出して終了（WSL で確認）。
- count は `usize::parse` で overflow / 負数を拒否。
- chunk は 1,000,000 IDs で bounded（`src/bin/railid.rs:139`）。
- `BufWriter` + `flush` で write error を捕捉（`src/bin/railid.rs:135,155`）。
- `--degraded` は stderr に警告（`src/bin/railid.rs:120-122`）。
- 文字列は Base64URL のみで、shell injection / terminal escape の余地はない。

### 6.9 Build / test / supply chain

- `cargo test`（core）: all pass（unit 45, cli 7, conformance 27, v2 7, doc 2）。
- `cargo test --manifest-path railid-capi/Cargo.toml`: 5 passed。
- `cargo test --manifest-path railid-capi/Cargo.toml --features tpm`: 5 passed。
- `cargo test --lib clock`（WSL）: 5 passed。
- `cargo fmt --check`: pass。
- `cargo clippy --all-targets --features tpm -- -D warnings`: pass。
- `cargo build --manifest-path railid-capi/Cargo.toml --release`（Windows / WSL）: success。
- `cargo build --manifest-path railid-capi/Cargo.toml --release --features tpm`（Windows）: success。
- `.github/workflows/ci.yml`: Actions は commit SHA pin、`cargo audit` は 3 lockfile、npm は provenance + Trusted Publishing。secret / force-push は見当たらない。

---

## 7. v3 リリース固有のギャップ

### 7.1 Version bump と依存関係

- すべて 2.1.0 のまま（F-02）。`railid` / `railid-tpm` / `railid-capi` / `railid-node` / npm package。
- `Cargo.toml:38` の `railid-tpm = { version = "2.0", ... }` は、`railid-tpm` 3.0.0 で TPM feature の解決を壊す。bump 時に必ず `"3.0"` へ。
- `README.crate.md:27,34` / `railid-tpm/README.md:9` は `2.0` のまま。v3 後は `3.0`。
- `README.md:3` / `railid-capi/README.md:64` は 2.1.0。
- `Cargo.lock` / `node/Cargo.lock` / `railid-capi/Cargo.lock` / `railid-tpm/Cargo.lock` の version を更新。
- `CHANGELOG.md` の `## Unreleased` に 3.0.0 の section がない。
- `docs/` に v3 / C ABI ABI version の記述がない。

### 7.2 C ABI の ABI version / SONAME / artifact

- `librailid.so` に SONAME なし（実測）。macOS install name / Windows version resource も未検証。
- `RAILID_ABI_VERSION` が header にない。`railid_version()` は capi package version の文字列のみ。
- `publish = false` は妥当だが、C ABI の release artifact（header + versioned library + checksum）を生成する script / CI がない。`docs/BUILD.md` は build 方法のみ。
- `docs/BUILD.md` / `railid-capi/README.md` は `-lrailid` とだけ書き、versioned link / SONAME / ABI compatibility policy を書いていない。

### 7.3 npm / railid-tpm sync

- `node/package.json` 2.1.0 vs `node/package-lock.json` 2.0.0（F-07）。
- `node/Cargo.toml` 2.1.0、`node/Cargo.lock` の `railid` / `railid-tpm` 2.1.0。
- `npm-publish` は任意の `v*` tag で起動し、tag と package version を比較しない（`.github/workflows/ci.yml:420-447`）。
- `node/package.json` の `files` は `*.node` を含む。CI の `node-package` は 11 binaries を検査するが、version / ABI の一致は検査しない。

### 7.4 CI

- C ABI の build / test / header compile / export / SONAME の job がない（F-05）。
- `cargo audit` は root / node / railid-tpm の 3 lockfileのみ。`railid-capi/Cargo.lock` が漏れる。
- macOS の core test がない（addon build のみ）。
- 32-bit core / C ABI の build/test がない。
- `tests/fork.rs` は `#[ignore]` で、CI に `--ignored` がない。
- `panic=abort` build がない。
- `cargo fmt --check` / `clippy` は root package のみで、`railid-capi` / `railid-tpm` の別 package をカバーしない。
- tag / version consistency check がない。
- `cargo publish --dry-run` がない。

### 7.5 docs の主張

- `README.md:338-343`, `docs/ARCHITECTURE.md:56-59`, `CHANGELOG.md:12-15`, `src/clock.rs:149-151` は `CLOCK_MONOTONIC_COARSE` を使うと書くが、実際は `CLOCK_REALTIME_COARSE`（F-03）。
- `docs/SECURITY.md:50-54` の "at most 100 ms" は、rollback 時の値の freshness を保証しない（F-13）。
- `docs/SECURITY.md:175-179` は "all three lockfiles" と書くが、capi の 4 つ目が漏れる（F-05）。
- `docs/TESTING.md:9` は C ABI の buffer validation / status codes をカバーすると書くが、F-01 / F-11 / F-12 の境界は未テスト。
- `railid-capi/README.md:64` は 2.1.0 のまま（F-02/F-06）。

### 7.6 Node は v3 に含まれるか

- `CHANGELOG.md` / `README.md` は Node を「maintenance-only だが shipped」と位置づけ、過去の release は npm package を unified version で出している。v3 でも Node は同梱される前提であり、`node/package.json` / `node/Cargo.toml` の 3.0.0 sync が必要。
- Node の fail-closed は成立している（6.2）。ただし `*_into` の raw export の aliasing hazard（F-17）と v2 の count cap なし（Info）は残る。

---

## 8. 残余リスク / out of scope

- **Caller が `len` / `out` を偽る場合の buffer overflow** は、FFI の契約上、library 側では検出できない。F-01 の修正は `isize::MAX` の precondition を守るためのもので、実際の allocation size を保証するものではない。
- **timestamp は trusted ではない**。NTP / `settimeofday` / VM host / suspend / resume で値は変わる。expiry / ordering / rate limit の根拠にしないこと（`docs/SECURITY.md` も明記）。
- **TPM / firmware / boot chain の侵害**、**process memory の完全掌握**、**`LD_PRELOAD`**、**悪意ある `.node` / DLL 置換**は out of scope。`getrandom` の `linux_raw` は repo build では有効だが、downstream の `cargo add` では `RUSTFLAGS` が必要（`README.md:508-511`）。
- **v2 の深掘り**は本レビューの主対象外。v2 の count cap / format cache / id packing は Node/C ABI の境界としてのみ確認した。
- **fuzzing / sanitizer / Miri** は未実施。`docs/TESTING.md:121-126` も known gap としている。
- **macOS runtime / 32-bit runtime / 実 TPM 故障注入 / `panic=abort` runtime** は未実施（2.4）。
- **F-15 の `Once` fork deadlock** は仮説。再現には multithreaded host で `Once::call_once` 中に fork する必要があり、未実施。
- **Node の raw `.node` を直接 require する利用**は documented API 外。F-17 は Info。

---

## 9. 推奨修正順序と最小リリースゲート

### 9.1 修正順序

1. **F-01**: `expected > isize::MAX as usize` を `RAILID_ERROR_CAPACITY_OVERFLOW` で拒否。test 追加。これが最優先。
2. **F-02**: 4 manifests + 4 lockfiles + npm package/lock + README/CHANGELOG を 3.0.0 に統一。`Cargo.toml:38` を `"3.0"` に。version consistency CI を追加。
3. **F-03**: Linux の clock ID を `6`（`CLOCK_MONOTONIC_COARSE`）または `7`（`CLOCK_BOOTTIME`）に修正。suspend 意味論を決め、test / docs を更新。
4. **F-05 / F-08**: CI に C ABI job、C header compile/link、macOS core、32-bit、fork、`panic=abort`、export/SONAME 検査を追加。`cargo audit` に capi lockfile を追加。
5. **F-06 / F-07**: `RAILID_ABI_VERSION` / `railid_abi_version()` / SONAME / versioned install name を追加。npm tag/version gate を追加。
6. **F-04**: panic contract を docs に明記し、可能なら `panic = "unwind"` を固定。`scope.spawn` の panic を error に変換。
7. **F-09 / F-10**: CLI `--output` を temp file + rename にし、symlink / 既存 file の扱いを明示。必要なら 0600。
8. **F-11 / F-12 / F-13 / F-14**: C ABI の `NULL+0`、partial write の docs、clock rollback/suspend の docs、`fast_ticks` の generation reset を修正。
9. **F-15 / F-16 / F-17**: fork 登録の失敗処理、`args_os`、Node `*_into` の shared buffer 拒否 / docs 一致。

### 9.2 最小リリースゲート checklist

- [ ] `cargo test` / `cargo test --features tpm`（Linux, Windows, macOS）
- [ ] `cargo test --manifest-path railid-capi/Cargo.toml`（no-tpm / tpm）
- [ ] `cargo fmt --check` / `cargo clippy --all-targets --features tpm -- -D warnings` / `cargo doc -D warnings`
- [ ] `cargo audit`（root / node / railid-tpm / **railid-capi**）
- [ ] C ABI release build（Linux / Windows / macOS、no-tpm / tpm）+ C header compile/link/run
- [ ] C ABI の 6 symbols export、SONAME / ABI version、`strip="symbols"` 後の export を検査
- [ ] C ABI 境界 test: NULL、count 0、short/exact、`SIZE_MAX`、`isize::MAX`、invalid profile、TPM fail-closed、並行、partial write
- [ ] 32-bit build/test（少なくとも `cargo check --target i686-...` / `armv7-...`）
- [ ] `panic=abort` build
- [ ] Linux clock ID test（`CLOCK_MONOTONIC_COARSE` または `CLOCK_BOOTTIME`）、macOS clock runtime
- [ ] `cargo test --test fork -- --ignored`（専用 job）
- [ ] CLI test: `--output` 失敗時の既存 file 保持、symlink、broken pipe、huge count、`--raw`
- [ ] version consistency: 4 manifests / 4 lockfiles / package.json / package-lock / tag / README / CHANGELOG
- [ ] `cargo publish --dry-run`（`railid`, `railid-tpm`）
- [ ] npm tarball の version / binaries / provenance を tag と照合

### 9.3 修正が必要なファイル / 行（要約）

- `railid-capi/src/lib.rs:137-147`（F-01）
- `railid-capi/src/lib.rs:129-136`（F-11）
- `railid-capi/src/lib.rs:145-155`（F-04/F-12）
- `railid-capi/src/lib.rs:167-172` / `railid-capi/railid.h:49-51`（F-06）
- `railid-capi/Cargo.toml:3,9,11-13,23-26`（F-02/F-06）
- `src/clock.rs:151`（F-03）
- `src/clock.rs:103-115`（F-14）
- `src/fork.rs:40-49`（F-15）
- `src/bin/railid.rs:39,129-155`（F-09/F-10/F-16）
- `Cargo.toml:3,38`（F-02）
- `railid-tpm/Cargo.toml:3`（F-02）
- `node/Cargo.toml:3`（F-02/F-07）
- `node/package.json:3` / `node/package-lock.json:3,9`（F-07）
- `Cargo.lock` / `node/Cargo.lock` / `railid-capi/Cargo.lock` / `railid-tpm/Cargo.lock`（F-02/F-07）
- `README.md:3,338-343` / `README.crate.md:27,34` / `railid-capi/README.md:64` / `railid-tpm/README.md:9`（F-02/F-03/F-06）
- `docs/SECURITY.md:50-54,103-105,175-179`（F-05/F-13）
- `docs/ARCHITECTURE.md:56-59`（F-03/F-13）
- `docs/TESTING.md:9,24`（F-05）
- `docs/SPEC-v1.md:638-641`（F-13）
- `.github/workflows/ci.yml:10-53,411-415,420-447`（F-05/F-07/F-08）
- `tests/fork.rs:41`（F-08）
- `CHANGELOG.md:3-15`（F-02/F-03）

---

## 付録 A. 実行した主なコマンド

```bash
git log --oneline -5
git status --short
git rev-parse HEAD

# Windows
cargo test
cargo test --manifest-path railid-capi/Cargo.toml
cargo test --manifest-path railid-capi/Cargo.toml --features tpm
cargo fmt --check
cargo clippy --all-targets --features tpm -- -D warnings
cargo build --manifest-path railid-capi/Cargo.toml --release
cargo build --manifest-path railid-capi/Cargo.toml --release --features tpm

# WSL
cargo build --manifest-path railid-capi/Cargo.toml --release
cargo test --lib clock
cargo test --test fork -- --ignored --nocapture
readelf -d railid-capi/target/release/librailid.so
readelf -S railid-capi/target/release/librailid.so
nm -D --defined-only railid-capi/target/release/librailid.so
objdump -p railid-capi/target/release/railid.dll
gcc ... poc.c -lrailid   # C ABI boundary / TPM fail-closed / concurrency PoC
```

## 付録 B. 主要な実測出力

```text
# C ABI boundary (no-tpm build)
null,count=0          -> -1
count=SIZE_MAX        -> -7
short buffer          -> -2
exact buffer          -> 0
bad profile,count=0   -> -9
null,count=1          -> -1
single null,len=32    -> -1
single len=31         -> -2

# TPM fail-closed
single tpm -> -4
batch tpm  -> -4
batch os   -> 0

# concurrency
failures=0 duplicates=0

# Linux clock
id5 sec=1795980981 (CLOCK_REALTIME sec=1795980981)
id6 sec=280479 (CLOCK_MONOTONIC sec=280479)

# SONAME
readelf -d ... librailid.so
  NEEDED libgcc_s.so.1
  NEEDED libc.so.6
  NEEDED ld-linux-x86-64.so.2
  (SONAME なし)

# CLI truncation
before=28
generation failed: TPM 2.0 is unavailable
exit=2
after=0
```

---

**結論: BLOCK。** F-01 の C ABI UB / abort、F-02 の version bump 未実施、F-03 の Linux clock ID、F-05 の C ABI CI 不在、F-06 の ABI version / SONAME 不在、F-07 の npm sync を修正し、再監査するまで v3 を tag / publish してはならない。
