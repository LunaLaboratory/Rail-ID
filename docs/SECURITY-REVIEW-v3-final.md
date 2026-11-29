# RailID v3 最終セキュリティゲート（a6255a8）

- 対象: `F:\rail-id` / HEAD `a6255a8` / working tree clean
- 前回: `docs/SECURITY-REVIEW-v3-reaudit.md`（N-01..N-07）
- 最終判定: **SHIP WITH FIXES**
- Critical / High: **残存なし**
- N-01 は fixed。N-02..N-04 / N-06 / N-07 は **部分的修正**。N-05 は fixed。
- ただし N-02 の **TOCTOU**（N-10）は release gate。N-06 の Windows C link/run と 32-bit runtime は未検証。

---

## 1. 最終判定

**SHIP WITH FIXES。Critical/High は残っていない。** N-01 の loadability、N-05 の version gate、F-01 / F-03 / F-11 / F-12 / F-14 は確認できた。N-02 の静的な FIFO/device  regression も直っている。

しかし、**N-02 の修正は TOCTOU を塞いでいない**。`is_special_file` は生成開始前に一度だけ検査され、`commit` は無条件に `rename` する。20M IDs の生成中に target を regular file から FIFO に差し替えると、CLI は exit 0 で FIFO を regular file に置換した（N-10、再現済み）。これは local の攻撃者が出力 directory を制御できる場合の Medium な残存リスクで、特権 CLI が untrusted directory に書く運用では release gate にすべき。

また、N-03 の temp name は nanosecond 非ce + PID + attempt に改善されたが、暗号学的 random ではなく、target swap の TOCTOU は別途残る。N-04 は regular file の **mode** を保持するが、owner / ACL は保持せず、`set_permissions` の失敗も無視する。N-06 は Linux/macOS の C smoke と batch call、Rust 側 concurrency test を追加したが、**Windows の C compile/link/run** と **32-bit runtime** は未実施。N-07 は rollback/suspend の説明を改善したが、最後の「These bounds are within the format's 100ms resolution」がまだ誤読を招く。

**v3 を tag する前に N-10（TOCTOU）を直し、N-06 の Windows / 32-bit runtime gap と N-04 / N-07 の残りを release note / checklist に明記すること。** N-01 / N-05 は gate を通過。

---

## 2. N-01..N-07 の状態

| ID | 状態 | 根拠（実際に確認したこと） |
|---|---|---|
| N-01 | **Fixed** | Linux release の `readelf -d` は `SONAME [librailid.so]`。`librailid.so.3` symlink なしで `-lrailid` link + rpath 実行が **32 chars** で成功。`build.rs:7` / `:10` は unversioned 名。macOS install name は `@rpath/librailid.dylib` で produced file と一致し、CI に `otool -D` と C smoke を追加。ABI は `RAILID_ABI_VERSION=3` / `railid_abi_version()`、C smoke が照合。 |
| N-02 | **Partially fixed** | FIFO は reader が 33 bytes を受信し、FIFO のまま。`/dev/null` は char device のまま。regular / symlink は temp+rename、失敗時は旧 target 保持、成功時は置換。mode 0600 も保持。**ただし TOCTOU で target を FIFO に差し替えると rename が FIFO を置換（N-10）**。 |
| N-03 | **Partially fixed / Mitigated** | temp name は `.name.PID.nanosecond.attempt.tmp`、`create_new` + 8 retry。旧 PID-only の pre-create collision は容易ではなくなった。ただし nonce は時刻ベースで暗号学的 random ではなく、TOCTOU は残る。通常の失敗で temp leftover は 0。 |
| N-04 | **Partially fixed** | regular target の mode は `set_permissions` で保持（0600 test pass）。owner / ACL は保持せず、`set_permissions` の error は `let _ =` で無視。symlink target は symlink 自体を置換し、target の内容は不変。 |
| N-05 | **Fixed** | `scripts/check-versions.sh:13-62` は 4 manifests、4 lockfiles の package version（railid / railid-tpm / railid-capi / railid-node）、`Cargo.toml:38` の `railid-tpm` requirement、npm package/lock、tag を検査。`--tag v3.0.0` pass、`v2.1.0` fail。temp copy で stale `Cargo.lock` を 2.9.9 にすると fail。missing lockfile は awk fatal で fail、lockfile 内の package 欠落は `locked_version` 空で `fail`（silent skip なし）。 |
| N-06 | **Partially fixed** | CI は Linux/macOS の C smoke（batch call 含む）、Linux の symbol/SONAME 検査、macOS `otool -D` + C smoke、Rust 側 9 tests（C ABI 関数を 8 threads × 512 で呼ぶ concurrency 含む）、`cross-check` の i686/armv7、fork regression、4 lockfiles の cargo audit、npm audit、tag gate を持つ。**C 側 pthread concurrency、Windows の C compile/link/run、Windows export 検査、32-bit runtime は未実施**。 |
| N-07 | **Partially fixed** | `docs/SECURITY.md:57-59` は「100ms は refresh interval で rollback staleness の bound ではない。floor は rollback 全体に残り得る」と明確化。ただし `:61-62` の「These bounds are within the format's 100ms resolution」は rollback floor には当てはまらず、まだ誤読を招く。 |

---

## 3. 新規所見

| ID | Severity | Component | Release gate | Confidence |
|---|---|---|---|---|
| N-10 | **Medium** | CLI special-file 検査の TOCTOU（N-02 の bypass） | **Yes** | High |
| N-11 | Low | 無 version SONAME による linker-level ABI 検査の欠如 | No | High |
| N-12 | Low | `is_special_file` が directory を special 扱いしない（生成後に rename fail） | No | High |
| N-13 | Low | `set_permissions` 失敗の無視 / owner・ACL 非保存（N-04 残り） | No | High |
| N-14 | Medium | C ABI CI の Windows C link/run と 32-bit runtime 不在（N-06 残り） | No | High |
| N-15 | Low | docs の rollback 最終文がまだ過大（N-07 残り） | No | High |

### N-10 [Medium / release gate] CLI の special-file 検査が TOCTOU

**説明**

`src/bin/railid.rs:209` は `is_special_file(target)` を **生成開始前** に一度だけ呼ぶ。`TempOutput::commit` は `src/bin/railid.rs:114-117` で無条件に `std::fs::rename` する。生成中に target を regular file から FIFO / device に差し替えると、commit は special file を regular file で置換する。N-02 の静的ケースは直っているが、時間窓のある race は残る。

**PoC / 実測**

WSL で regular file を target にし、20M IDs を `--raw` で生成中に target を削除して FIFO に差し替えた:

```text
exit=0
target_type=regular
-rw-r--r-- ... out   640000000
```

CLI は FIFO を検出せず、rename で regular file に置換した。`--output /dev/null` 等を privileged で untrusted directory に向ける運用では、同様に special file を置換し得る。

**影響**

- N-02 の「FIFO/device を置換しない」保証は、生成中の target swap で破れる。
- local attacker が出力 directory を書き換えられる場合、privileged CLI に special file を置換させられる。特権昇格そのものではないが、local の data integrity / DoS。
- ID は secret ではないが、device node を壊すと system impact。

**修正**

- commit 直前に `symlink_metadata(&self.target)` を再検査し、special file になっていれば abort して temp を削除する。
- 検査と rename の間の race を狭めるだけなら再検査で足りるが、厳密には directory fd + `fstatat` / `renameat2`（`RENAME_NOREPLACE` / `RENAME_EXCHANGE`）や `openat2` を使う。
- target が symlink の場合は現状どおり symlink を置換する。FIFO/device/socket は direct write のまま。
- TOCTOU regression test（大きな count + target swap）を追加。
- docs に「untrusted directory では使わない」を明記。

**確度 / release gate**: High / **Yes**（N-02 の hard guarantee を破る）。

### N-11 [Low] 無 version SONAME により linker-level ABI 検査がない

**説明**

N-01 の修正で SONAME は `librailid.so`、macOS install name は `@rpath/librailid.dylib` になった。これは out-of-box load を直すが、**versioned SONAME ではない**。将来 ABI 4 の `librailid.so` を ABI 3 の binary に置いても dynamic linker は区別できない。`railid_abi_version()` / `RAILID_ABI_VERSION` を呼ぶ consumer だけが検出できる。

**根拠**

- `railid-capi/build.rs:7` / `:10`。
- `railid-capi/README.md:70-77` は ABI version の load-time check を指示。
- `README.md:460-462` / `docs/SECURITY.md:191-193` も同様。
- C smoke は `railid_abi_version() == RAILID_ABI_VERSION` を検査。

**影響**

ABI check をしない C consumer は future ABI を silent に load し得る。docs は check を要求しているため、severity は Low。versioned SONAME を復活させるなら packaging で versioned file + symlink が必要（N-01 の tradeoff）。

**修正**

- 当面は docs の「必ず `railid_abi_version()` を確認」を維持。
- versioned SONAME を提供するなら、build/package で `librailid.so.3` を作り、`librailid.so` symlink を併設する。今回の N-01 は loadability 優先で unversioned を選択している。

**確度 / release gate**: High / No。

### N-12 [Low] directory target が special 扱いされず、生成後に rename fail

**説明**

`is_special_file` は `!is_file && !is_symlink && !is_dir` を special とする。directory は `is_dir()` なので false になり、temp+rename path に入る。CLI は directory を target として受け付け、**全 batch を生成した後** に `rename` が `EISDIR` で失敗する。

**根拠 / PoC**

- `src/bin/railid.rs:57-63`。
- WSL: `--output existing_dir` は `exit=2`、directory は残り、temp は 0。`cannot replace ... Is a directory`。

**影響**

- 破壊はないが、巨大 count では無駄な生成 / 一時 file 書き込みが発生する。
- directory を明示的に拒否すれば早期 error にできる。

**修正**

- `is_special_file` とは別に `metadata.is_dir()` を早期に error とする。
- あるいは `is_special_file` を「regular file / symlink / nonexistent 以外は direct または error」に再設計。

**確度 / release gate**: High / No。

### N-13 [Low] `set_permissions` 失敗の無視 / owner・ACL 非保存

**説明**

`TempOutput::create` は target が regular file のとき `std::fs::set_permissions(&temp, metadata.permissions())` を呼ぶが、結果を `let _ =` で捨てる。owner / ACL はコピーしない。rename 後の file は temp の owner / ACL を持つ。

**根拠**

- `src/bin/railid.rs:88-91`。
- 0600 target の mode は保持されることを実測（`mode=600`）。
- owner / ACL の test は未実施。

**影響**

mode は改善したが、ACL / owner が変わり得る。`set_permissions` 失敗時は 0644 のまま silent に置換され得る。ID は secret ではないが、作成時刻の露出 / policy 違反。severity Low。

**修正**

- 0600 / ACL 付き target の test を追加。
- `set_permissions` の error を report する（少なくとも stderr warning）。
- owner / ACL を保持する必要があるなら platform API / `fchown` / `SetNamedSecurityInfo` を使う。

**確度 / release gate**: High / No。

### N-14 [Medium] CI の Windows C link/run と 32-bit runtime 不在

**説明**

N-06 の CI は Linux/macOS の C smoke を追加したが、Windows は `cargo build` のみで、C からの compile/link/run と export 検査がない。32-bit は `cargo check` のみで runtime がない。

**根拠**

- `.github/workflows/ci.yml:98-168`（Linux/macOS smoke）。
- `capi` job の Windows step は `Build release (C ABI)` のみ。
- `cross-check` は `cargo check`（`:182-189`）。
- `tests` は Rust 側 9 tests。C の pthread / Windows C caller はない。

**影響**

Windows の `strip` / export / calling convention、32-bit の `isize::MAX` / `usize` 分岐が CI で実行されない。C ABI を cross-platform で名乗る release gate の残余。

**修正**

- Windows: `dumpbin /exports` / `llvm-objdump` で 7 symbols、C smoke を `cl` または MinGW で link/run。
- 32-bit: i686 / armv7 の QEMU or cross container で C smoke / batch / isize boundary を実行。
- macOS C smoke は既にあるが、`otool -D` の install name と actual load を併用。

**確度 / release gate**: High / No（known gap; release note / follow-up）。

### N-15 [Low] docs の rollback 最終文がまだ過大

**説明**

`docs/SECURITY.md:57-59` は「100ms は refresh interval で rollback staleness の bound ではない」と正しく書くが、`:61-62` で「These bounds are within the format's 100ms resolution」と続く。rollback floor は wall clock が追いつくまで残り得るため、この文は誤読を招く。

**修正**

- 「These bounds」を「The refresh interval and the suspend reuse window are within 100 ms; rollback staleness is not」に置き換える。
- `src/clock.rs:7` の「cache is bounded to 100 ms」も「refresh interval」と明記。

**確度 / release gate**: High / No。

---

## 4. F-01 / F-03 / F-11 / F-12 / F-14 の再確認

| ID | 状態 | 確認 |
|---|---|---|
| F-01 | **Fixed** | `railid-capi/src/lib.rs:144-147` の isize check。debug / release の C PoC で `count=2^58, len=2^63 -> -7`、abort なし。 |
| F-03 | **Fixed** | `src/clock.rs:157` は 6。`cargo test --lib clock` 6 pass、`linux_coarse_clock_is_uptime_not_wall_time` pass。WSL C 実測: id 5 = realtime、id 6 = uptime。 |
| F-11 | **Fixed** | `count=0, NULL, len=0 -> 0`、`count=0, invalid profile -> -9`。 |
| F-12 | **Fixed** | header `:48-50`、README、SECURITY が partial write を明記。C ABI contract は明確。 |
| F-14 | **Fixed（code）** | `src/clock.rs:104-110` が generation 不一致時に parent の `previous` を捨てる。専用 regression test は未追加。 |

---

## 5. 実行したコマンドと結果

### 5.1 環境

- Windows 11 Pro 10.0.26200 x64、rustc 1.98.1、cargo 1.98.1。
- WSL2 Ubuntu 26.04、glibc 2.43、rustc 1.100.0、gcc 15.2.0。
- HEAD `a6255a8`、working tree clean。
- production / tests / manifests / existing reports は変更していない。作成したのは本 report のみ。C / shell PoC は `%TEMP%\opencode` / `/tmp`。

### 5.2 N-01: Linux SONAME / C smoke

```bash
rm -f railid-capi/target/release/librailid.so.3
cargo build --manifest-path railid-capi/Cargo.toml --release
readelf -d railid-capi/target/release/librailid.so | grep SONAME
# SONAME [librailid.so]

gcc -Irailid-capi smoke.c -o smoke \
  -Lrailid-capi/target/release -lrailid \
  -Wl,-rpath,/mnt/f/rail-id/railid-capi/target/release
readelf -d smoke | grep NEEDED
# NEEDED librailid.so
./smoke
# AQufW6Kuh4dqpVDPK1C_WVkuDJSeQwZa
```

**symlink なしで load / 32 chars 成功。** `nm -D` / Windows `objdump` は 7 symbols（`railid_abi_version` 含む）。C smoke は `railid_abi_version() == RAILID_ABI_VERSION` と batch 4 IDs を実行。

### 5.3 N-02: FIFO / `/dev/null` / regular / symlink / directory

```text
FIFO:        exit=0, fifo_exists=yes, read_bytes=33
/dev/null:   exit=0, char_device=yes
regular fail: exit=2, content=KEEP-REGULAR, hidden temp=0
symlink fail: exit=2, target=KEEP-TARGET, link=yes, hidden temp=0
regular success 0600: exit=0, mode=600, bytes=33
symlink success: exit=0, target2=KEEP2, link2=regular file, bytes=33
directory:  exit=2, dir_exists=yes, hidden temp=0
nonexistent: exit=0, bytes=33
```

`is_special_file` は FIFO / char / block / socket を special、regular / symlink / directory / nonexistent を非 special とする（code review）。**directory は非 special のため生成後に rename fail（N-12）。**

### 5.4 N-02 TOCTOU（N-10）

```text
20M IDs 生成中に regular target を削除し FIFO に差し替え:
exit=0
target_type=regular
-rw-r--r-- ... out   640000000
```

FIFO が regular file に置換された。**N-02 の静的修正は TOCTOU を塞いでいない。**

### 5.5 N-03 / N-04

- temp name: `.name.PID.nanosecond.attempt.tmp`、`create_new`、8 attempts（`src/bin/railid.rs:77-107`）。
- 旧 PID-only pre-create collision は再現しにくい。通常の失敗で temp leftover 0。
- nonce は `SystemTime::now().as_nanos()` で、暗号学的 random ではない。
- regular target 0600 の mode は保持（`mode=600`）。
- owner / ACL は保持せず、`set_permissions` の error は `let _ =` で無視（N-13）。

### 5.6 N-05: version script

```bash
bash scripts/check-versions.sh
# versions consistent: 3.0.0
bash scripts/check-versions.sh --tag v3.0.0
# versions consistent: 3.0.0
bash scripts/check-versions.sh --tag v2.1.0
# version check failed: tag 2.1.0 does not match version 3.0.0
```

temp copy で `Cargo.lock` の railid を 2.9.9 にすると fail。`railid-capi/Cargo.lock` を削除すると awk fatal で exit 2（silent skip なし）。4 manifests / 4 lockfiles の package versions / `Cargo.toml:38` requirement `3.0.0` / npm package+lock を検査。

### 5.7 N-06: CI YAML / tests

- `.github/workflows/ci.yml` parse 可能。jobs: `test, capi, cross-check, node-*, security, npm-publish`。
- `capi` 11 steps: Linux symbol/SONAME/C smoke + batch、macOS `otool -D` + C smoke、Windows build。
- `capi` Rust tests 9 pass（concurrency `8 threads × 512` 含む）。
- `cross-check`: i686/armv7 `cargo check`、capi i686 check。
- `Fork regression`、`cargo audit` 4 lockfiles、`npm audit`、`check-versions.sh --tag`。
- **Windows C compile/link/run、Windows export、32-bit runtime なし。**

### 5.8 F-01 / F-03 / F-11

```text
null,count=0          -> 0
count=SIZE_MAX        -> -7
count=2^58,len=2^63   -> -7
short buffer          -> -2
exact buffer          -> 0
bad profile,count=0   -> -9
```

debug / release の C PoC で abort なし。`cargo test --lib clock` 6 pass。C clock: id 5 = realtime、id 6 = uptime。

### 5.9 全体 test

```text
cargo test: 45 unit + 7 cli + 27 conformance + 7 v2 + 2 doc pass
cargo test --features tpm: pass
cargo test --manifest-path railid-capi/Cargo.toml: 9 pass
cargo test --manifest-path railid-capi/Cargo.toml --features tpm: 9 pass
cargo fmt --check / clippy: pass
cargo check --manifest-path railid-capi/Cargo.toml --target i686-unknown-linux-gnu: pass
```

---

## 6. 残余リスクと最小リリース checklist

### 6.1 残余リスク

- **N-10**: CLI special-file TOCTOU。untrusted directory で privileged に使うと FIFO/device を置換し得る。**release gate**。
- **N-11**: unversioned SONAME。ABI は `railid_abi_version()` でしか検査できない。consumer が check しないと future ABI を silent load。
- **N-12**: directory target は early reject されず、全生成後に fail。
- **N-13**: mode は保持するが owner / ACL は非保存。`set_permissions` 失敗は無視。
- **N-14**: Windows C link/run、Windows export、32-bit runtime が CI にない。
- **N-15**: docs の rollback 最終文。
- **F-15 / F-16 / F-17**（前回 Info）: `pthread_atfork` failure / `Once` fork race、`env::args` invalid UTF-8、Node raw `*_into` aliasing。v3 blocker ではない。
- **N-05 minor**: missing lockfile は awk fatal で fail するが、エラーメッセージが不親切。requirement は exact `3.0.0` 比較なので、将来 `"3.0"` のような valid caret を書くと fail する。

### 6.2 最小リリース checklist

- [ ] N-10: `commit` 直前の target 再検査、または `renameat2` / directory fd で TOCTOU を塞ぐ。大きな count + target swap の test。
- [ ] N-11: `railid_abi_version()` の load-time check を docs / C example で必須化するか、versioned SONAME + symlink を packaging で提供。
- [ ] N-12: directory target を早期拒否。
- [ ] N-13: `set_permissions` error を report、owner / ACL の扱いを docs 化、ACL test。
- [ ] N-14: Windows C link/run + `dumpbin /exports`、32-bit runtime（i686 / armv7）。
- [ ] N-15: docs の「These bounds...」を修正。
- [ ] N-05: missing lockfile を clean な `version check failed` に。requirement を semver で検査（exact 文字列でなく）。
- [ ] 元の C PoC（`2^58/2^63 -> -7`）、clock test、FIFO / `/dev/null` / regular / symlink / mode test、TOCTOU test、version script を再実行。
- [ ] Windows / macOS の C smoke、32-bit runtime、real TPM は未検証として release note に明記。

---

## 7. 検証できなかったこと

- **macOS runtime**: `otool -D` / C smoke は CI の code 上のみ。macOS 実機の install name / dylib load は未実行。
- **Windows C link/run**: DLL の 7 exports は `objdump` で確認したが、C からの compile/link/run は未実施。Windows C compiler が host にない。
- **32-bit runtime**: `cargo check --target i686-unknown-linux-gnu` は pass したが、32-bit binary の実行 / C smoke は未実施。
- **real TPM**: `cargo test --features tpm` は pass したが、TPM 故障注入 / fail-closed runtime は未実施。
- **block device / socket special file**: code review のみ。FIFO / char device / regular / symlink / directory / nonexistent は実測。
- **TOCTOU on macOS / Windows**: Linux のみ実測。
- **`pthread_atfork` failure / `Once` fork race**: 未再現（F-15 Info）。
- **`cargo publish` 実 registry**: 未実行。`railid-tpm` → `railid` の publish order は Cargo の semver 挙動からの推論。
- **owner / ACL 保持**: mode 0600 のみ実測。ACL / owner は未検証。
- **Windows の rename-over-existing / special file**: 以前の audit で regular / NUL は確認したが、a6255a8 の Windows C ABI は未 link。

---

**最終結論: SHIP WITH FIXES。Critical/High は残存しない。** N-01 / N-05 / F-01 / F-03 / F-11 / F-12 / F-14 は gate 通過。N-02 の静的ケースは fixed だが **TOCTOU（N-10）は release gate**。N-03 / N-04 / N-06 / N-07 は部分的修正として release note と follow-up を明記し、N-10 / N-14 を解消してから v3 を tag すること。
