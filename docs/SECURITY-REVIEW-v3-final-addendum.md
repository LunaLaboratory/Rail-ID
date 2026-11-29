# RailID v3 N-10 最終ゲート 追加監査（ffc57dc）

- 対象: `F:\rail-id` / HEAD `ffc57dc` / working tree clean
- 前回: `docs/SECURITY-REVIEW-v3-final.md`（N-10 TOCTOU）
- 最終判定: **SHIP**
- Critical / High: **残存なし**
- N-10 の slow-generation FIFO swap は **Fixed**。追加の unit tests 3 件も pass。通常の regular / symlink / FIFO / device / nonexistent も期待どおり。
- 残るのは narrow な check-to-rename race、Windows の dev/ino 不在、inode reuse、symlink の mode、既知の CI / ACL / docs の residual。v3 を block するものではない。

---

## 1. 判定

**SHIP。** N-10 の gate は通過した。

- 既存 regular target を生成中に FIFO に差し替える slow PoC は **exit 2**、FIFO は残り、error は `refusing to replace ...: it is no longer a regular file`。
- `commit_refuses_a_fifo_replacement` / `commit_refuses_a_target_that_appeared` / `commit_refuses_a_replaced_regular_target` は pass。
- 通常の regular overwrite、存在しない target の作成、generation failure 時の既存 target 保持、`/dev/null` / FIFO の direct write は維持。
- N-01 も再確認: Linux `SONAME=librailid.so`、`-lrailid` link/load に symlink 不要、C smoke は 32 chars。

残存する check-to-rename window などは **Low residual** として記録する。Windows C link/run と 32-bit runtime は未検証の known gap。Critical/High はないため **BLOCK ではない**。

---

## 2. N-10 の検証結果

### 2.1 Slow-generation FIFO swap（再実行）

`src/bin/railid.rs:76-178` の新しい `existed` / `original` / type check を使い、20M IDs 生成中に regular target を FIFO に差し替えた:

```text
exit=2
target_type=fifo
prw-r--r-- ... out
warning: degraded profile: OS CSPRNG only, TPM not used
refusing to replace /tmp/railid-toctou-XXXX/out: it is no longer a regular file
```

- CLI は **non-zero**。
- FIFO は **残存**。
- error は要求どおり「no longer a regular file」。
- temp file は Drop で削除され、leftover なし。

### 2.2 新 unit tests

WSL（Unix）:

```text
running 3 tests
test tests::commit_refuses_a_replaced_regular_target ... ok
test tests::commit_refuses_a_target_that_appeared ... ok
test tests::commit_refuses_a_fifo_replacement ... ok

test result: ok. 3 passed; 0 failed
```

Windows:

```text
running 1 test
test tests::commit_refuses_a_target_that_appeared ... ok
```

`commit_refuses_a_fifo_replacement` と `commit_refuses_a_replaced_regular_target` は `#[cfg(unix)]`。Windows では `commit_refuses_a_replaced_regular_target` 相当が走らない（N-17）。

### 2.3 `TempOutput::create` / `commit` の確認

- `src/bin/railid.rs:77-87`: `symlink_metadata` で `existed` を取り、regular / symlink 以外（FIFO、char/block device、socket、directory）は create 時点で error。
- `src/bin/railid.rs:88-94`: Unix では `(dev, ino)` を `original` に保存。Windows は `None`。
- `src/bin/railid.rs:96-136`: `.name.PID.nanosecond.attempt.tmp` を `create_new`、8 attempts。regular target の mode は `set_permissions` でコピー（失敗は無視）。
- `src/bin/railid.rs:138-178`: commit 時に `symlink_metadata` を再取得。
  - regular / symlink 以外 -> `it is no longer a regular file`
  - `existed == false` で target が出現 -> `the target appeared during generation`
  - Unix で `(dev, ino)` が `original` と不一致 -> `the target changed during generation`
  - `existed == true` で target が消えた -> `the target disappeared during generation`
  - 問題なし -> `rename`。
- directory は `is_special_file`（`:55-64`）で true になり、`run` の direct open が早期に `EISDIR` で失敗。以前の「全生成後に rename fail」は解消（N-12 fixed）。

### 2.4 通常 path の再確認

```text
FIFO:              exit=0, fifo_exists=yes, read_bytes=33
/dev/null:         exit=0, char_device=yes
regular failure:   exit=2, content=KEEP-REGULAR, hidden temp=0
symlink failure:   exit=2, target=KEEP-TARGET, link=yes, hidden temp=0
regular success:   exit=0, mode=600, bytes=33
symlink success:   exit=0, target2=KEEP2, link2=regular file, bytes=33
directory:         exit=2, dir_exists=yes, hidden temp=0
nonexistent:       exit=0, bytes=33
```

- regular overwrite は成功。
- 存在しない target は作成。
- generation failure は既存 regular / symlink target を保持。
- `/dev/null` は char device のまま、FIFO は FIFO のまま reader が 33 bytes 受信。
- temp leftover は通常 path で 0。

---

## 3. 新規所見

| ID | Severity | Component | Release blocker | Confidence |
|---|---|---|---|---|
| N-16 | Low | commit の check-to-rename window（narrow TOCTOU） | No | High |
| N-17 | Low | Windows は `original=None` で replaced-regular を検出しない | No | High |
| N-18 | Low | Unix の `(dev, ino)` は inode reuse で bypass 可能 | No | Medium |
| N-19 | Low | symlink 置換時に target の mode をコピーしない | No | High |
| N-20 | Info | `commit_refuses_a_fifo_replacement` が external `mkfifo` に依存 | No | High |

### N-16 [Low] check-to-rename window は残る

**説明**

`commit` は `src/bin/railid.rs:139` で `symlink_metadata` を実行し、`:174` で `rename` する。この 2 syscall の間に target を FIFO / device に差し替えられれば、type check を通過した後に rename が special file を置換し得る。slow-generation swap は修正されたが、commit 直前の race はゼロではない。

**根拠**

- `src/bin/railid.rs:139-172`（check）と `:174-175`（rename）。
- 20M IDs の slow swap は check で検出されることを実測。
- check-to-rename の race は未再現（window が非常に狭い）。PoC なし。

**影響**

local の attacker が出力 directory を書き換えられる場合、privileged CLI に special file を置換させ得る。slow swap より遥かに狭いが、厳密な atomic check-and-rename ではない。severity Low。

**修正（任意 / hardening）**

- directory fd + `fstatat` / `renameat2`（`RENAME_NOREPLACE` / `RENAME_EXCHANGE`）で check と rename を原子的に近づける。
- 少なくとも commit 直前の再検査を維持し、docs に「untrusted directory では使わない」を明記。
- 20M slow PoC は回帰 test として維持。

### N-17 [Low] Windows は dev/ino がなく replaced-regular を検出しない

**説明**

`src/bin/railid.rs:93-94` で Windows は `original = None`。commit は type と `existed` だけを見るため、既存 regular target が生成中に **別の regular file** に置き換えられても検出せず、rename で上書きする。Unix の `commit_refuses_a_replaced_regular_target` に相当する Windows test はない。

**根拠**

- `src/bin/railid.rs:93-94`、`:148-163`。
- `src/bin/railid.rs:545-561` は `#[cfg(unix)]`。
- Windows の test は `commit_refuses_a_target_that_appeared` のみ。

**影響**

Windows では「target changed」保証が弱い。ただし regular target の上書きは CLI の通常動作であり、special file の置換は type check で拒否される（NUL は exit 2 で置換されない）。severity Low。

**修正**

- Windows は `GetFileInformationByHandle` の volume serial + file index を `original` として保存し、commit 時に比較する。
- または Windows 用の replaced-regular test を追加し、制約を docs に明記。

### N-18 [Low] inode reuse で Unix の dev/ino check を bypass し得る

**説明**

Unix の `original` は `(dev, ino)` のみ。target を unlink し、同じ inode 番号が再利用されるように新しい file を作ると、dev/ino が一致し、commit は変更を検出できない。inode reuse は filesystem 依存で、attacker が directory を制御できる場合に起こり得る。

**根拠**

- `src/bin/railid.rs:88-92`、`:154-163`。
- inode reuse の PoC は未実施（仮説）。

**影響**

replaced regular target の検出が bypass され得る。ただし attacker は既に出力 directory を制御しており、ID は secret ではない。severity Low。

**修正（任意）**

- `statx` の `stx_mnt_id` / file generation / `fstat` の追加属性、size/mtime も併用する。
- 厳密な保証が必要なら、target を `O_PATH` で開いて fd を保持し、commit 時に `fstatat` と比較する（inode reuse の完全排除は filesystem 依存）。

### N-19 [Low] symlink 置換時に target の mode をコピーしない

**説明**

`TempOutput::create` は `existing`（`symlink_metadata`）が `is_file()` のときだけ `set_permissions` する。target が symlink の場合、`existing.is_file()` は false なので mode をコピーしない。symlink を regular file で置換した結果は default mode（通常 0644）になる。

**根拠**

- `src/bin/railid.rs:111-113`。
- 実測: symlink target が 0600 のとき、置換後の link は **644**、target は 600 のまま。

```text
exit=0 target_mode=600 link_mode=644
```

**影響**

symlink を出力先にした場合、新しい file の mode が target と異なる。ID は secret ではないが、0600 の target を期待した利用者には policy 違反。severity Low。

**修正**

- symlink の場合、`std::fs::metadata(target)` で参照先の mode を取得して temp にコピーする（ただし symlink 自体を置換する仕様は維持）。
- symlink 出力の mode test を追加。
- owner / ACL は N-13 の residual。

### N-20 [Info] FIFO test が external `mkfifo` に依存

**説明**

`src/bin/railid.rs:532-535` は `std::process::Command::new("mkfifo")` を使う。Unix CI では通常存在するが、最小 container / unusual environment では test が失敗し得る。product code の問題ではない。

**修正**

- `libc::mkfifo` を直接使うか、test 前に `mkfifo` の存在を確認する。severity Info。

---

## 4. N-01 と既存 F の再確認

### N-01

```bash
readelf -d railid-capi/target/release/librailid.so | grep SONAME
# SONAME [librailid.so]

gcc ... smoke.c -o smoke -L... -lrailid -Wl,-rpath,...
./smoke
# AQufYcJW5J1svHwbgb0pANURiAln5eOl
```

- `librailid.so` と SONAME が一致し、`.so.3` symlink なしで load / 32 chars。
- `railid_abi_version()` / `RAILID_ABI_VERSION=3`、7 symbols export。
- macOS install name は `@rpath/librailid.dylib` で file と一致。CI は `otool -D` + C smoke。macOS 実機は未実行。

### F-01 / F-03 / F-11 / F-12 / F-14

- **F-01**: C PoC `count=2^58, len=2^63 -> -7`、debug / release で abort なし。
- **F-03**: `src/clock.rs:157` は 6。`cargo test --lib clock` 6 pass、uptime test pass。
- **F-11**: `count=0, NULL, len=0 -> 0`、invalid profile + 0 -> -9。
- **F-12**: header / README / SECURITY が partial write を明記。
- **F-14**: `src/clock.rs:104-110` が generation 不一致時に parent tick を捨てる。専用 regression test は未追加。

---

## 5. 実行したコマンドと結果

### 5.1 環境

- Windows 11 Pro 10.0.26200 x64、rustc 1.98.1、cargo 1.98.1。
- WSL2 Ubuntu 26.04、glibc 2.43、rustc 1.100.0、gcc 15.2.0。
- HEAD `ffc57dc`、working tree clean。
- production / tests / manifests / existing reports は変更していない。作成したのは本 addendum のみ。C / shell PoC は `%TEMP%\opencode` / `/tmp`。

### 5.2 N-10 slow PoC

```text
exit=2
target_type=fifo
prw-r--r-- ... out
refusing to replace /tmp/railid-toctou-XXXX/out: it is no longer a regular file
```

### 5.3 Unit tests

```text
WSL:     running 3 tests; commit_refuses_a_replaced_regular_target ok,
         commit_refuses_a_target_that_appeared ok, commit_refuses_a_fifo_replacement ok
Windows: running 1 test; commit_refuses_a_target_that_appeared ok
```

### 5.4 通常 path

```text
FIFO:        exit=0 fifo_exists=yes read_bytes=33
/dev/null:   exit=0 char_device=yes
regular fail: exit=2 content=KEEP-REGULAR hidden=0
symlink fail: exit=2 target=KEEP-TARGET link=yes hidden=0
regular ok:  exit=0 mode=600 bytes=33
symlink ok:  exit=0 target2=KEEP2 link2=regular file bytes=33
directory:   exit=2 dir_exists=yes hidden=0
nonexistent: exit=0 bytes=33
```

### 5.5 Tests / C ABI

```text
cargo test: 45 unit + 7 cli + 27 conformance + 7 v2 + 2 doc pass
cargo test --manifest-path railid-capi/Cargo.toml: 9 pass
cargo test --bin railid: 3 pass (WSL), 1 pass (Windows)
cargo fmt --check / clippy: pass
readelf SONAME librailid.so; C smoke 32 chars
```

---

## 6. 残余リスクと release checklist

### 6.1 残余リスク

- **N-16**: commit の check-to-rename window（narrow TOCTOU）。slow swap は fixed; 最終 2 syscall 間は残る。Low。
- **N-17**: Windows は `original=None`、replaced-regular を検出しない。Windows C link/run も未実施。Low。
- **N-18**: Unix `(dev, ino)` は inode reuse で bypass し得る。Low / 仮説。
- **N-19**: symlink 置換の mode が 644 になる（target 600）。Low。
- **N-20**: FIFO test の external `mkfifo` 依存。Info。
- **N-14**: Windows C compile/link/run、Windows export、32-bit runtime は未実施（known gap）。
- **N-13**: owner / ACL 非保存、`set_permissions` error 無視（mode は保持）。
- **N-15**: docs の rollback 最終文がまだ過大（N-07 residual）。
- **N-11**: unversioned SONAME。ABI は `railid_abi_version()` で検査。
- **F-15 / F-16 / F-17**（前回 Info）: `pthread_atfork` failure / `Once` fork race、`env::args` invalid UTF-8、Node raw `*_into` aliasing。v3 blocker ではない。

### 6.2 最小リリース checklist

- [ ] N-10 slow PoC（20M IDs + target→FIFO）を CI / release 前 check に追加。exit 2、FIFO 残存、error 文言を確認。
- [ ] N-16 を hardening するか、docs に「untrusted directory では使わない」を明記。余力があれば `renameat2` / directory fd。
- [ ] N-17 Windows の file ID (`GetFileInformationByHandle`) 比較、または Windows replaced-regular test と制約 docs。
- [ ] N-18 inode reuse を許容するか、fd/statx/size/mtime を追加。
- [ ] N-19 symlink target の mode コピー、test。
- [ ] N-13 owner / ACL / `set_permissions` error の扱い、ACL test。
- [ ] N-14 Windows C link/run + export、32-bit runtime（i686 / armv7）。
- [ ] N-15 docs の「These bounds...」を修正。
- [ ] N-11 `railid_abi_version()` の load-time check を release note / example で必須化。
- [ ] `cargo test`, capi 9, `cargo test --bin railid`, N-01 C smoke, F-01/F-03/F-11 を再実行。

---

## 7. 検証できなかったこと

- **macOS runtime**: `otool -D` / C smoke は CI code 上のみ。実機の install name / dylib load は未実行。
- **Windows C link/run**: DLL export 7 は確認済みだが、C compile/link/run は未実施（host に C compiler なし）。
- **32-bit runtime**: `cargo check --target i686-unknown-linux-gnu` は pass したが、実行 / C smoke は未実施。
- **real TPM**: `cargo test --features tpm` は pass したが、TPM 故障注入 / fail-closed runtime は未実施。
- **N-16 check-to-rename race**: 未再現（window が非常に狭い）。code inspection のみ。
- **N-18 inode reuse**: 未再現（仮説）。
- **Windows N-17**: code inspection のみ。Windows replaced-regular test なし。
- **ACL / owner**: mode 0600 のみ実測。ACL / owner は未検証。
- **`cargo publish` 実 registry**: 未実行。publish order は Cargo の semver 挙動からの推論。
- **block device / socket**: code review のみ。FIFO / char device / regular / symlink / directory / nonexistent は実測。

---

**最終結論: SHIP。** N-10 の slow-generation FIFO swap は fixed、unit tests 3 件 pass、通常 path も維持。N-01 も再確認済み。Critical/High はない。N-16..N-20 は Low/Info の residual とし、N-14 / N-13 / N-15 / N-11 を release note に明記する。v3 を **SHIP** とする。
