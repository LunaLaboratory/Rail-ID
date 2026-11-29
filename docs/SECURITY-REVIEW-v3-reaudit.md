# RailID v3 セキュリティ再監査（fix commit 2574273）

- 対象: `F:\rail-id` / HEAD `2574273` / working tree clean
- 前回レビュー: `docs/SECURITY-REVIEW-v3.md`（F-01..F-17）
- 再監査日: 2026-11-30
- 判定: **SHIP WITH FIXES**
- Critical / High: **残存なし**
- ただし N-01 / N-02 は **release blocker**。v3 を tag する前に修正すること。

---

## 1. エグゼクティブサマリー

前回の High 2 件（F-01 C ABI の `isize::MAX` UB、F-02 v3 version bump）は修正済み。F-03 の Linux clock ID も `CLOCK_MONOTONIC_COARSE = 6` に修正され、WSL の実測と新しい uptime test で確認できた。F-07 / F-11 / F-12 も修正済み。F-04 は docs と `panic="unwind"` で **Mitigated**、F-14 は code で fixed。F-09 / F-10 は通常 file / symlink について fixed。

一方で、**fix が新たに持ち込んだ release-blocking な問題が 2 件**ある。

1. **N-01**: C ABI の Linux SONAME は `librailid.so.3` になったが、Cargo の出力 file は `librailid.so` のまま。`readelf` は正しいが、通常の `-lrailid` link + `LD_LIBRARY_PATH` 実行は `librailid.so.3` を要求して **ロードに失敗する**。CI の C smoke test は `ln -sf` を手動で作るため、この out-of-box failure を隠している。macOS の `@rpath/librailid.3.dylib` も同じ問題を持つが、CI は `otool -D` だけを見て link/run しない。
2. **N-02**: CLI の `--output` は temp file + `rename` を無条件に使うため、**FIFO / device を通常 file に置き換える**。Linux で FIFO を渡すと exit 0 で FIFO が 33-byte の regular file になった。root で `--output /dev/null` を実行すると `/dev/null` を置き換え得る。通常 file の truncate 問題は直っているが、special file の挙動は退行している。

このほか、CLI temp name の予測可能性（N-03）、temp file の mode/ACL 非保存（N-04）、`check-versions.sh` が lockfile の中身を見ないこと（N-05）、Windows/macOS の C ABI smoke/export 不足（N-06）、docs の rollback 表現（N-07）が残る。F-05 / F-06 / F-08 / F-13 は **Partially fixed**。F-15 / F-16 / F-17 は **Open (Info)** のまま。

**結論**: セキュリティ上の Critical/High は解消。ただし N-01 / N-02 を直し、N-03 / N-05 / N-06 / N-07 を release gate に通すまで tag しない。判定は **SHIP WITH FIXES**（現状のままの publish は不可）。

---

## 2. F-01..F-17 の状態

| ID | 状態 | 根拠（再監査で確認したこと） |
|---|---|---|
| F-01 | **Fixed** | `railid-capi/src/lib.rs:144-147` が `expected <= isize::MAX as usize` を検査。`count=2^58, len=2^63` の C PoC は debug / release+`debug-assertions` の両方で `-7`、abort なし。 |
| F-02 | **Fixed** | root / railid-tpm / railid-capi / node の manifests、4 lockfiles、package.json、package-lock がすべて 3.0.0。`Cargo.toml:38` は `version = "3.0"`。`cargo test --features tpm` と `scripts/check-versions.sh` が pass。 |
| F-03 | **Fixed** | `src/clock.rs:157` は `CLOCK_MONOTONIC_COARSE = 6`。WSL の C 実測で id 5 = realtime、id 6 = uptime。`cargo test --lib clock` の新 uptime test が pass。 |
| F-04 | **Mitigated** | `railid-capi/Cargo.toml:27-29` に `panic = "unwind"`。header / README / SECURITY が abort / non-unwinding / OOM を捕捉しないと明記。`catch_unwind` の限界自体は残るが、contract は honest。 |
| F-05 | **Partially fixed** | `.github/workflows/ci.yml:63-132` に `capi` job、8 unit tests、Linux の C smoke / `nm` / `readelf` を追加。Windows / macOS の C smoke・export 検査、batch の C 境界、並行 test は仍未追加（N-06）。 |
| F-06 | **Partially fixed** | `RAILID_ABI_VERSION=3` が Rust / header で一致し、`railid_abi_version` を含む 7 symbols が Linux / Windows で export。Linux SONAME は `librailid.so.3`。ただし出力 file 名との不一致で out-of-box の C link/run が失敗（N-01）。macOS は `otool -D` のみ。 |
| F-07 | **Fixed** | `node/package.json` / `package-lock.json` / `node/Cargo.toml` / `node/Cargo.lock` が 3.0.0。`npm-publish` が `scripts/check-versions.sh --tag` を実行（`.github/workflows/ci.yml:546-547`）。`--tag v3.0.0` pass、`--tag v2.1.0` fail。 |
| F-08 | **Partially fixed** | `test` matrix に macOS、`Fork regression`、`cross-check` の i686/armv7 check を追加。32-bit runtime、Windows/macOS の C ABI runtime、`panic=abort` build は未実施（N-06）。 |
| F-09 | **Fixed** | `src/bin/railid.rs:55-97,174-209` の temp + rename。Windows で「既存 file + 失敗生成」は元内容を保持し、成功時は置換。Linux FIFO / device は N-02 の退行。 |
| F-10 | **Fixed** | `tests/cli.rs:94-123` の symlink test が pass。target は不変、symlink 自体が置換。temp name の予測可能性 / mode は N-03 / N-04。 |
| F-11 | **Fixed** | `railid-capi/src/lib.rs:138-140` が `count == 0` を最初に OK。`count=0, NULL, len=0 -> 0`、`count=0, invalid profile -> -9` を C で確認。 |
| F-12 | **Fixed** | `railid.h:48-50` / `railid-capi/README.md:54-55` / `docs/SECURITY.md` が partial write を明記。C ABI の contract は明確化。 |
| F-13 | **Partially fixed** | `docs/SECURITY.md:50-60` が rollback floor と suspend を説明。ただし「These bounds are within the format's 100ms resolution」は rollback の staleness には当てはまらない（N-07）。 |
| F-14 | **Fixed** | `src/clock.rs:104-110` が generation 不一致時に `previous` を捨てる。`fast_ticks` の fork 後 parent tick 再利用は code 上解消。専用 regression test は未追加。 |
| F-15 | **Open (Info)** | `src/fork.rs:40-49` は `pthread_atfork` の戻り値を無視し、`Once` も fork-safe ではない。`reset_after_fork` は残る。v3 blocker ではないが、docs の「automatic」表現は条件付き。 |
| F-16 | **Open (Info)** | `src/bin/railid.rs:40` は `env::args()` のまま。invalid UTF-8 の `--output` path で panic し得る。local CLI の Info。 |
| F-17 | **Open (Info)** | Node の raw `*_into` export は `Buffer` aliasing hazard のまま（`node/src/lib.rs:149-162,570-599`、`node/README.md:171-189`）。public wrapper は private buffer なので documented API は安全。 |

---

## 3. 新規所見（fix commit 由来）

| ID | Severity | Component | Release blocker | Confidence |
|---|---|---|---|---|
| N-01 | **Medium** | C ABI SONAME と出力 file 名の不一致 / CI が symlink で隠す | **Yes** | High |
| N-02 | **Medium** | CLI `--output` が FIFO / device を regular file に置換 | **Yes** | High |
| N-03 | Low | CLI temp name が予測可能（collision / TOCTOU） | No | High |
| N-04 | Low | CLI temp file が target の mode / ACL / owner を保存しない | No | High |
| N-05 | Low | `check-versions.sh` が lockfile の version を検査しない | No | High |
| N-06 | Medium | C ABI CI が Windows / macOS / batch / 32-bit runtime をカバーしない | No | High |
| N-07 | Low | rollback の docs が「100ms 以内」と過大に表現 | No | High |
| N-08 | Info | crates.io publish order の自動化・検査がない | No | High |
| N-09 | Info | ABI version 3 が 3 箇所に重複し、整合 check がない | No | High |

### N-01 [Medium / blocker] C ABI の SONAME は正しいが、Cargo 出力が unversioned のまま

**説明**

`railid-capi/build.rs:7` は Linux の SONAME を `librailid.so.3` に設定し、`readelf -d` でも確認できる。しかし Cargo が書く file は `librailid.so` のままである。`-lrailid` で link した C binary は NEEDED に `librailid.so.3` を記録するため、`librailid.so.3` が存在しない build 直後の directory では **実行時にロードできない**。

`railid-capi/README.md:72-75` は「versioned name で package し、通常の symlink を用意する」と書いているが、`railid-capi/README.md:22` の Outputs table と `README.md:449-450` の build 例は unversioned file のままで、`railid-capi/README.md:25` は `-lrailid` とだけ書く。CI の smoke test は `.github/workflows/ci.yml:107` で `ln -sf librailid.so librailid.so.3` を **手動で**作るため、この out-of-box failure を検出しない。

**根拠 / PoC**

```bash
# release build
cargo build --manifest-path railid-capi/Cargo.toml --release
readelf -d railid-capi/target/release/librailid.so | grep SONAME
# => SONAME [librailid.so.3]

gcc .../smoke.c -o /tmp/smoke \
  -Lrailid-capi/target/release -lrailid \
  -Wl,-rpath,/mnt/f/rail-id/railid-capi/target/release
readelf -d /tmp/smoke | grep NEEDED
# => NEEDED librailid.so.3
/tmp/smoke
# => librailid.so.3: cannot open shared object file
```

symlink を作ると動く:

```bash
ln -sf librailid.so railid-capi/target/release/librailid.so.3
/tmp/smoke
# => 32-byte ID
```

macOS も `install_name=@rpath/librailid.3.dylib` に対し file は `librailid.dylib`。CI は `.github/workflows/ci.yml:130-132` の `otool -D` だけを見て、C link/run をしない。Windows は SONAME がないため N/A。

**影響**

新 C ABI の build 直後の library が、README の最初の手順どおりでは動かない。CI は symlink を作るため、release artifact の packaging 不備が CI を通過する。セキュリティ脆弱性ではないが、**C ABI を headline にした v3 の release blocker**。

**修正**

- build / package の一部で `librailid.so.3` を作り、`librailid.so` を symlink にする（または install script を追加）。macOS も `librailid.3.dylib` + `librailid.dylib` symlink。
- `railid-capi/README.md` の Outputs table / quick example / `README.md` の C ABI 例を versioned file + symlink に合わせる。
- CI の C smoke test は symlink を **手動で作らず**、build/package 手順が生成した layout で link/run する。macOS / Windows にも C smoke を追加する。
- `cargo:rustc-cdylib-link-arg` で `-soname` を付けるだけでは file 名は変わらないため、packaging script が必要。

**確度 / blocker**: High / **Yes**。

---

### N-02 [Medium / blocker] CLI `--output` が FIFO / device を regular file に置換する

**説明**

`TempOutput` は `target` の種類を見ずに、同一 directory に `.name.PID.tmp` を作り、成功後に `std::fs::rename(temp, target)` する。`target` が FIFO / device の場合、rename はその special file を **regular file で置換**する。`File::create` だった旧実装は special file に直接書き込んだため、これは fix による退行。

**根拠 / PoC**

`src/bin/railid.rs:55-88`（create / rename）、`:174-209`（利用）。

WSL:

```bash
d=$(mktemp -d); mkfifo "$d/out"
railid generate-many 1 --degraded --output "$d/out"
echo $?                 # 0
test -p "$d/out"        # false
ls -l "$d/out"          # -rw-r--r-- ... 33 bytes
```

実測: `fifo_exit=0`, `fifo_type=not-fifo`, `out` は 33-byte の regular file。`--output /dev/null` を root で実行すれば `/dev/null` を置換し得る。`--output NUL` は Windows では rename が失敗して exit 2（device は置換されない）が、Linux の FIFO は成功してしまう。

**影響**

- FIFO を reader / writer と共有する script が壊れる。
- root が device path を指定すると device node を破壊し得る。
- 既存 file の truncate 問題（F-09）は直ったが、special file の semantics が悪化。

**修正**

- `symlink_metadata` / `metadata` で target の `file_type()` を確認する。
  - 通常 file / 存在しない path / symlink（置換対象）: temp + rename。
  - FIFO / socket / device / directory: 直接 `OpenOptions::new().write(true).open(target)` で書くか、明示的に拒否する。`rename` しない。
- `--output /dev/stdout`, `/dev/null`, FIFO の test を追加。
- README に「special file は直接書く / 拒否する」を明記。

**確度 / blocker**: High / **Yes**（CLI の破壊的退行。修正は容易）。

---

### N-03 [Low] CLI temp name が予測可能（collision / TOCTOU）

**説明**

temp name は `.{target file name}.{pid}.tmp`。PID と file name から予測できる。`create_new(true)` は pre-created file があると失敗するため、attacker は出力 directory に同名 file を置くだけで CLI を失敗させられる。さらに directory が attacker に書き込み可能で sticky でない場合、CLI が temp を作った後に unlink して symlink に差し替える race が理論上可能。rename は symlink 自体を target に移すため、target が attacker の symlink になる。

**根拠 / PoC**

`src/bin/railid.rs:63-72`。

```bash
d=$(mktemp -d); p="$d/out"
( sleep 3; exec railid generate-many 1 --degraded --output "$p" ) &
pid=$!
sleep 0.5
printf 'attacker\n' > "$d/.out.$pid.tmp"
wait "$pid"
# exit 2, target は作られず、attacker file が残る
```

実測: `collision_exit=2`, `target_exists=no`, `temp_exists=yes`。TOCTOU の symlink 差し替えは未再現（仮説）。

**影響**

local attacker が CLI を DoS できる。privileged CLI が attacker-writable directory に書く場合、symlink race の余地。ID は secret ではないため情報漏洩は限定的。

**修正**

- `tempfile` crate などで 128-bit random name を使う。
- Linux なら `O_TMPFILE` + `linkat` / `renameat`、または fd の inode を rename 前に検証する。
- collision 時は別名で retry する。
- 出力 directory が untrusted な場合の注意を docs に書く。

**確度 / blocker**: High（collision）/ Medium（race）/ No。

---

### N-04 [Low] CLI temp file が target の mode / ACL / owner を保存しない

**説明**

`OpenOptions::new().write(true).create_new(true)` は temp file を default mode（umask 依存。通常 0644）で作り、`rename` で target を置換する。既存 target が 0600 / 0600 ACL / 別 owner でも、置換後は temp の mode / owner / ACL になる。旧 `File::create` は既存 inode を truncate したため mode / owner を保持していた。ID は secret ではないが、作成時刻を含むため 0600 file が 0644 になるのは望ましくない。

**根拠**

- `src/bin/railid.rs:68-72`（`OpenOptions` に mode 指定なし）。
- `src/bin/railid.rs:84`（rename）。
- `tests/cli.rs:68-92` は内容のみ検査し、mode を検査しない。

**影響**

既存 file の permission / ownership / ACL が変わる。local の情報露出（作成時刻）と policy 違反。severity Low。

**修正**

- target が存在する場合、`metadata.permissions()` を temp に `set_permissions` する（Unix は mode、Windows は readonly attribute）。
- ACL / owner まで保持する必要があるなら platform API を使う。
- 新規 file は従来どおり umask 依存でよいが、docs に明記する。
- 0600 target の test を追加。

**確度 / blocker**: High / No。

---

### N-05 [Low] `check-versions.sh` が lockfile の version を検査しない

**説明**

`scripts/check-versions.sh:27-29` は 4 つの lockfile の **存在** だけを確認し、`railid` / `railid-tpm` / `railid-capi` / `railid-node` の version を parse しない。今回の tree では 4 lockfiles とも 3.0.0 だが、将来 lockfile だけ stale でも script は pass する。`Cargo.toml:38` の `railid-tpm` requirement も検査しない。

**根拠**

- `scripts/check-versions.sh:13-29`。
- 現在の値: `Cargo.lock:213,222`、`railid-capi/Cargo.lock:213,222,229`、`node/Cargo.lock:411,420,430`、`railid-tpm/Cargo.lock:213` はすべて 3.0.0。
- `Cargo.toml:38`: `railid-tpm = { version = "3.0", path = ... }`。`cargo test --features tpm` は pass。

**影響**

release gate が stale lockfile / 不整合 requirement を見逃す。現時点の tree は正しいため、既存 bug ではない。severity Low。

**修正**

- 各 `Cargo.lock` の `[[package]] name = "railid"... version` を parse して root version と比較する。
- `Cargo.toml` の `railid-tpm` requirement が `version` と compatible か検査する。
- `README.crate.md` / `railid-tpm/README.md` の example version も検査対象にする。
- `cargo publish --dry-run` を CI に入れる。

**確度 / blocker**: High / No。

---

### N-06 [Medium] C ABI CI が Windows / macOS / batch / 32-bit runtime をカバーしない

**説明**

`capi` job は Linux / Windows / macOS で build / test するが、C の compile/link/run と symbol/SONAME 検査は **Linux のみ**（`.github/workflows/ci.yml:98-128`）。macOS は `otool -D` だけ（`:130-132`）、Windows は export 検査も C smoke もない。C の batch API、`isize::MAX`、`NULL+0`、並行呼び出し、partial write を C 側で実行する test もない。32-bit は `cargo check` のみ（`:134-153`）で runtime なし。`panic=abort` build もない。

**根拠**

- `.github/workflows/ci.yml:63-132`。
- `railid-capi/src/lib.rs:220-318` の 8 tests は Rust から直接呼ぶ。C header / ABI / export の検証は Linux smoke のみ。
- `cross-check` は `cargo check` で、32-bit の `isize::MAX` 分岐を実行しない。

**影響**

Windows / macOS の export 消失、`strip` による symbol 欠落、C header drift、batch boundary の regression が CI を通過し得る。セキュリティ High ではないが、C ABI を cross-platform で名乗るなら release gate。

**修正**

- Windows: `dumpbin /exports` または `llvm-objdump` で 7 symbols を検査し、C smoke を `cl` / `gcc` で link/run。
- macOS: C smoke を link/run し、`otool -D` の install name と versioned file/symlink を検査。
- Linux: batch の C test（`count=0, NULL`、`count*32 > isize::MAX`、short/exact、invalid profile、並行）を追加。
- 32-bit runtime（QEMU / cross container）と `panic=abort` build を追加（少なくとも check）。

**確度 / blocker**: High / No（ただし N-01 修正後の gate に含める）。

---

### N-07 [Low] docs の rollback 表現が「100ms 以内」と過大

**説明**

`docs/SECURITY.md:50-60` は rollback floor と suspend を説明しているが、最後に「These bounds are within the format's 100ms resolution.」と書く。backward wall-clock step の floor は、wall clock が追いつくまで **rollback の全期間** 保持され得る（数時間もあり得る）。これは 100ms 以内ではない。`src/clock.rs:7` の「cache is bounded to 100 ms」も、値の freshness と誤読され得る。

**根拠**

- `docs/SECURITY.md:50-60`。
- `src/clock.rs:7-8`。
- `src/clock.rs:55-58` の `self.ticks.max(ticks)`。
- `docs/ARCHITECTURE.md:60` は「backwards にはならない」だけで freshness を主張しない（正しい）。

**影響**

timestamp を「100ms 以内に current」と誤解する利用者が、expiry / ordering に使う可能性。timestamp は untrusted と明記されているため severity Low。

**修正**

- 「refresh interval は 100ms。backward step 時は floor が wall clock の追いつきまで残り得る。suspend は Linux では最大 100ms の pre-suspend tick 再利用」と明確化する。
- 「100ms resolution」と「staleness bound」を混同しない。

**確度 / blocker**: High / No。

---

### N-08 [Info] crates.io publish order の自動化・検査がない

**説明**

`Cargo.toml:38` の `railid-tpm = { version = "3.0", path = "railid-tpm", optional = true }` は local build では path 解決、publish 時は registry の `railid-tpm 3.0` を要求する。したがって **railid-tpm を先に publish** する必要がある。CI には crates.io publish job も `cargo publish --dry-run` もなく、`check-versions.sh` も publish order を検査しない。`railid-capi` は `publish=false`、Node は npm。

**影響**

release 手順を誤ると `cargo publish` が dependency 解決で失敗する。security ではないが release risk。

**修正**

- release runbook に `cargo publish -p railid-tpm` → `cargo publish -p railid` の順序を明記。
- `cargo publish --dry-run` を tag 前に実行（railid-tpm が既に公開済みの段階で）。
- `check-versions.sh` に `Cargo.toml:38` の requirement 検査を追加。

**確度 / blocker**: High / No。

---

### N-09 [Info] ABI version 3 が 3 箇所に重複

**説明**

`RAILID_ABI_VERSION` は `railid-capi/src/lib.rs:54`、`railid-capi/railid.h:18`、SONAME / install name は `railid-capi/build.rs:7,10-12` に別々に書かれている。現在はすべて 3 で一致するが、将来の ABI bump で drift し得る。CI の C smoke は Rust と header の一致を検査するが、SONAME の 3 は検査しない（Linux は `librailid.so.3` 固定、macOS は `librailid.3.dylib` 固定）。

**影響**

ABI version と SONAME の不一致。release 時の maintenance risk。severity Info。

**修正**

- build.rs が `RAILID_ABI_VERSION` を単一 source（例: `Cargo.toml` の metadata / generated header）から取る。
- CI で header macro / `railid_abi_version()` / SONAME / install name の一致を検査する。

**確度 / blocker**: High / No。

---

## 4. 検証コマンドと結果

### 4.1 環境

- Windows 11 Pro 10.0.26200 x64、rustc 1.98.1、cargo 1.98.1。
- WSL2 Ubuntu 26.04、glibc 2.43、rustc 1.100.0、gcc 15.2.0。
- HEAD `2574273`、`git status --short` clean（開始時・終了時）。
- 既存 report / production / tests / manifests は変更していない。作成したのは本 report のみ。C PoC と shell test は `%TEMP%\opencode` / `/tmp`。

### 4.2 元の C PoC（F-01 / F-11）

debug capi build に対し、元の `poc.c` を link。まず build 直後は:

```text
./poc-v3: error while loading shared libraries: librailid.so.3
```

これは N-01 の証拠。`ln -sf librailid.so librailid.so.3` 後に:

```text
null,count=0          -> 0
count=SIZE_MAX        -> -7
count=2^58,len=2^63   -> -7
short buffer          -> -2
exact buffer          -> 0
bad profile,count=0   -> -9
```

`count=2^58, len=2^63` は **-7 で abort しない**。`count=0, NULL, len=0` は **0**、invalid profile + count 0 は **-9**。F-01 / F-11 fixed。

release + `-C debug-assertions=yes`（LTO）でも同じ 6 行、abort なし。

### 4.3 32-bit

```bash
rustup target add i686-unknown-linux-gnu
cargo check --manifest-path railid-capi/Cargo.toml --target i686-unknown-linux-gnu
# Finished
```

`(isize::MAX as usize / 32) + 1` は `railid-capi/src/lib.rs:281-294` の unit test で `-7` を確認。32-bit runtime は未実施。

### 4.4 Linux clock（F-03）

```text
id5 sec=1795983282 (CLOCK_REALTIME sec=1795983282)
id6 sec=282781 (CLOCK_MONOTONIC sec=282781)
/proc/uptime: 282781.60 ...
```

id 5 = realtime、id 6 = uptime。`src/clock.rs:157` は 6。

```bash
cargo test --lib clock
# 6 passed; includes linux_coarse_clock_is_uptime_not_wall_time
```

新 test は `wall - monotonic > 1_000_000_000` を要求する。旧 constant 5 では `wall ≈ monotonic` なので **fail する**。id 6 で pass。F-03 fixed。

### 4.5 C ABI SONAME / symbols / ABI（F-06 / N-01）

```text
readelf -d librailid.so
  SONAME [librailid.so.3]
nm -D --defined-only librailid.so
  railid_abi_version
  railid_error_message
  railid_generate_encoded
  railid_generate_many_encoded
  railid_generate_os_only_encoded
  railid_reset_after_fork
  railid_version
```

Windows `objdump -p railid.dll` も 7 exports。`railid_abi_version()` と header の 3 は一致。C smoke は symlink なしでロード失敗、symlink ありで 32-byte ID。N-01 の証拠。

### 4.6 CLI（F-09 / F-10 / N-02..N-04）

Windows（no-tpm build）:

```text
before=9
generation failed: TPM 2.0 is unavailable
exit=2
after=KEEP-ME
leftover=out.txt        # temp なし
```

既存 file + 失敗生成で元内容保持。成功時は 2 IDs（66 bytes）に置換。`std::fs::rename` は Windows の既存 file を置換する。

Linux symlink test:

```bash
cargo test --test cli
# 8 passed; output_replaces_a_symlink_without_following_it
```

target は `keep` のまま、symlink が ID file に置換。

Linux FIFO:

```text
fifo_exit=0
fifo_type=not-fifo
-rw-r--r-- ... out   # 33 bytes
```

N-02 の証拠。temp collision:

```text
collision_exit=2
target_exists=no
temp_exists=yes
```

N-03 の証拠。

### 4.7 version / tag / dependency（F-02 / F-07）

```bash
bash scripts/check-versions.sh
# versions consistent: 3.0.0
bash scripts/check-versions.sh --tag v3.0.0
# versions consistent: 3.0.0
bash scripts/check-versions.sh --tag v2.1.0
# version check failed: tag 2.1.0 does not match version 3.0.0
```

manifests / 4 lockfiles / package.json / package-lock はすべて 3.0.0。`Cargo.toml:38` は `version = "3.0"`。`cargo test --features tpm` は pass。`--tag v2.1.0` は fail するため、`npm-publish` の tag gate は mismatched tag/package version を通さない。`check-versions.sh` は lockfile の **存在** だけを見る（N-05）。

### 4.8 CI YAML / test suite

- `.github/workflows/ci.yml` は YAML parse 可能。jobs: `test, capi, cross-check, node-*, security, npm-publish`。
- `capi` job は 10 steps。Linux symbol/SONAME/C smoke、macOS `otool -D`、Windows build。
- Linux の C smoke block は `set -euo pipefail`、heredoc（dedent 後 column 0）、`-Irailid-capi`、`-L... -lrailid`、`-Wl,-rpath`、`ln -sf` を確認。equivalent を WSL で実行し 32-byte ID を確認。
- `nm`/`readelf` の検査は `set -e` + `grep -cE` + `test "$count" -eq 7` + `grep -q SONAME` で、symbol/SONAME 欠落時に fail する構造。実際に symbol を削っての破壊試験は未実施（N-06 の coverage 論点とは別）。
- `security` job は `cargo audit` を root / node / railid-tpm / **railid-capi** の 4 lockfile に実行し、`npm audit --omit=dev --audit-level=high` も実行。
- `npm-publish` は `check-versions.sh --tag` を実行（tag gate）。
- `cargo test`: 45 unit + 7 cli + 27 conformance + 7 v2 + 2 doc pass。
- `cargo test --features tpm`: pass。
- `cargo test --manifest-path railid-capi/Cargo.toml`: 8 pass。
- `cargo clippy` / `cargo fmt --check`: pass。
- `cargo build --manifest-path railid-capi/Cargo.toml --release [--features tpm]`: pass（Windows は tpm 含む、Linux は no-tpm。WSL に libtss2-dev がないため Linux tpm は未実行）。

---

## 5. 残余リスクと最小リリース checklist

### 5.1 残余リスク

- **N-01**: C ABI の versioned file / symlink が build で自動生成されない。CI は symlink を手動で作って通す。macOS は runtime 未検証。
- **N-02**: CLI `--output` が FIFO / device を置換する。root の `/dev/null` などは特に危険。
- **N-03 / N-04**: temp name が予測可能、target の mode / ACL / owner を保存しない。local CLI の範囲。
- **N-05**: version script が lockfile 内容 / `railid-tpm` requirement を検査しない。
- **N-06**: C ABI の Windows / macOS C smoke、batch C test、32-bit runtime、`panic=abort` がない。
- **N-07**: docs の rollback staleness が「100ms 以内」と読める。
- **N-08**: crates.io publish order は手動。`railid-tpm` → `railid`。
- **N-09**: ABI version 3 の重複。
- **F-15**: `pthread_atfork` 失敗 / `Once` fork race は未対処。`reset_after_fork` が逃げ道。v3 blocker ではない。
- **F-16**: invalid UTF-8 の CLI path で panic。local Info。
- **F-17**: Node raw `*_into` の Buffer aliasing。public wrapper は安全。maintenance-only Node の Info。
- **未検証**: macOS runtime / `otool` / C smoke、Windows C link/run、32-bit runtime、real TPM failure、`panic=abort` runtime、`pthread_atfork` failure、NFS/ACL、`cargo publish` 実 registry。

### 5.2 最小リリース checklist

- [ ] N-01: `librailid.so.3` + `librailid.so` symlink、macOS `librailid.3.dylib` + symlink を build/package で生成。README の Outputs / example を更新。CI の C smoke を symlink 手動なしで実行。
- [ ] N-02: `--output` の special file を検出し、直接書き込みまたは拒否。FIFO / `/dev/null` / device の test。
- [ ] N-03: random temp name / `O_TMPFILE` / collision retry。
- [ ] N-04: 既存 target の mode / ACL / owner を保持、または docs で明示。0600 test。
- [ ] N-05: `check-versions.sh` が 4 lockfiles の package version と `Cargo.toml:38` requirement を検査。
- [ ] N-06: Windows / macOS の C smoke + export、Linux batch C test、並行、32-bit runtime、`panic=abort`。
- [ ] N-07: rollback / suspend の docs を修正。
- [ ] N-08: `cargo publish --dry-run` と publish order（`railid-tpm` → `railid`）を release runbook に。
- [ ] N-09: ABI version の単一 source / CI 整合 check。
- [ ] F-15 / F-16 / F-17 は v3 では Info のまま許容するか、release note に明記。
- [ ] 元の C PoC（`2^58/2^63 -> -7`）、clock test、CLI failure/symlink/special-file test を再実行。

---

## 6. 明示的に検証できなかったこと

- **macOS runtime**: `otool -D` は未実行。`build.rs` の `-install_name` / `-compatibility_version` は code と CI の grep のみ。macOS の C link/run は未実施。
- **Windows C link/run**: DLL の 7 exports は `objdump` で確認したが、C からの link/run は未実施（CI もなし）。
- **32-bit runtime**: `cargo check --target i686-unknown-linux-gnu` は pass したが、32-bit binary の実行・test は未実施。
- **real TPM**: `cargo test --features tpm` は pass したが、TPM 故障注入 / fail-closed の runtime は未実施。
- **`panic=abort` runtime**: `[profile.release] panic="unwind"` と docs は確認したが、abort build の実行は未実施。
- **`pthread_atfork` failure / `Once` fork race**: 未再現。F-15 は code と docs のみ。
- **macOS / Linux の ACL / NFS / special file 全般**: FIFO と Windows NUL のみ実測。device node の root 実行は未実施（危険なため）。
- **`cargo publish` 実 registry**: 未実行。publish order は Cargo の semver 挙動からの推論。
- **Node の raw `*_into` を SharedArrayBuffer で race させる PoC**: 未実施。public wrapper は private buffer なので documented API は安全。

---

**最終判定: SHIP WITH FIXES。Critical/High は残存しない。** ただし **N-01（C ABI の versioned file / symlink）と N-02（CLI の special file 置換）は release blocker**。N-03 / N-05 / N-06 / N-07 を直し、N-08 / N-09 を release runbook に反映してから v3 を tag すること。
