# RailID v3.1.0 リリース候補 セキュリティレビュー

- 対象: `d9ccfec..72d2bc5` の v3.1.0 RC 差分、および `72d2bc5..4eab702` の version bump
- レビュー日: 2026-11-30
- レビュー種別: リリース前 hostile review（コード、テスト、CI、証跡、公開手順）
- 判定: **SHIP WITH FIXES**
- レビュアー: release-security reviewer（実装者とは独立）

> 前提の訂正: 依頼時点では「HEAD `72d2bc5`、working tree clean」とされていたが、レビュー中に別アクターが
> `4eab702 release: 3.1.0` を作成し、現在の HEAD は `4eab702`（clean、`v3.0.0-4-g4eab702`）である。
> 本レビューは `72d2bc5` の RC 内容と `4eab702` の bump 内容の両方を対象とする。私はコミット・プッシュ・
> タグ作成を行っていない。なお検証ビルドで `fuzz/Cargo.lock` が一時的に 3.1.0 に書き換わったため、
> `git checkout -- fuzz/Cargo.lock` で復元した。最終的な本レポート以外の差分はない。

## 1. 結論

コード本体（serde、v1/v2 decoder、`repr(transparent)`、ABI）に **Critical/High の脆弱性は見つからなかった**。
v1/v2 の wire format、C ABI revision 3、既存の公開 API の意味は変わっていない。serde の追加実装も
canonical 32 文字以外を拒否し、panic や無制限の処理を誘発しない。

ただし、**現行の公開手順のままでは `railid 3.1.0` を crates.io に公開できない**（F-01）。
また、arm64 検証レポートのテスト件数がリポジトリの実測と一致せず（F-02）、cross-architecture の
主張を裏付ける生データが保存されていない（F-06）。fuzz smoke は tag publish の必須ゲートではなく（F-03）、
v2 の「valid」seed は実際には invalid である（F-04）。これらはコード修正ではなく、公開順序・証跡・
CI ゲート・seed の修正で解消できるため **BLOCK ではなく SHIP WITH FIXES** とする。

「v3.1.0 を今すぐ公開してよい」という判定ではない。F-01〜F-06 を解消するまで公開完了とは扱わないこと。

## 2. レビュー方法と実行結果

### 2.1 読んだ範囲

- `src/serde_impl.rs`、`src/id.rs`、`src/v2/id.rs`、`src/v2/format.rs`
- `tests/serde.rs`、`tests/proptest.rs`、`fuzz/`
- `Cargo.toml`、`Cargo.lock`、各 crate の manifest / lock
- `.github/workflows/ci.yml`、`scripts/check-versions.sh`
- `benches/native.rs`、`benches/results/20261130-rpi4-arm64-v3.md`、
  `benches/results/20261130-windows-amd64-native-post-hardening.md`
- `CHANGELOG.md`、`README.md`、`README.crate.md`、`docs/BUILD.md`、`docs/TESTING.md`
- `git diff d9ccfec..72d2bc5`、`git show 4eab702`

### 2.2 実行コマンドと結果

| コマンド | 結果 |
|---|---|
| `cargo +1.85 test --features tpm,serde` | **PASS**（45 lib、5 proptest、3 serde、7 v2、doc 2、CLI/conformance を含む） |
| `cargo test --features serde` | **PASS** |
| `cargo +1.85 clippy --all-targets --features tpm,serde -- -D warnings` | **PASS** |
| `RUSTDOCFLAGS="-D warnings" cargo +1.85 doc --no-deps --features tpm,serde` | **PASS** |
| `cargo fmt --check` | **PASS** |
| `cargo test --manifest-path railid-capi/Cargo.toml` | **PASS**（9/9） |
| `cargo test --manifest-path railid-capi/Cargo.toml --features tpm` | **PASS**（9/9） |
| `cargo test --manifest-path railid-tpm/Cargo.toml` | **PASS**（stub） |
| `cargo audit`（root） | **PASS**（1590 advisories、74 deps、脆弱性 0） |
| `cargo audit --file node/Cargo.lock` | **PASS**（70 deps、0） |
| `cargo audit --file railid-capi/Cargo.lock` | **PASS**（45 deps、0） |
| `cargo audit --file railid-tpm/Cargo.lock` | **PASS**（43 deps、0） |
| `cargo audit --file fuzz/Cargo.lock` | **PASS**（14 deps、0。ただし CI では未実行。F-08） |
| `cargo package --list --allow-dirty` | **PASS**。`fuzz/`、`node/`、`railid-capi/`、`railid-tpm/` は package に含まれない |
| `cargo publish --dry-run --allow-dirty`（root） | **FAIL**。未公開の `railid-tpm 3.1.0` を要求（F-01） |
| `cargo publish --dry-run --allow-dirty --manifest-path railid-tpm/Cargo.toml` | **PASS**（package/verify 成功） |
| `cargo tree -e normal` | `serde` なし。`--features serde` でのみ `serde 1.0.229` が追加 |
| `cargo +nightly build --manifest-path fuzz/Cargo.toml --bin decode_v2` | 型検査は成功。Windows の通常 build は `main` 不在で LNK1561（`cargo fuzz` 前提のため想定内） |
| `bash scripts/check-versions.sh` | 実行不可（この環境の Git Bash が fork 失敗）。同等チェックは手動で実施し全て 3.1.0 を確認（§4.7） |

`cargo fuzz` はこの Windows 環境に未インストールのため、実 fuzz 実行は行っていない。CI の fuzz job は
静的レビュー（§3.3）であり、「20 秒 fuzz が実際に走ってクラッシュなし」という主張の独立再現はしていない。

### 2.3 バージョン状態

- `v3.0.0` tag は `d9ccfec` を指す。
- 現在の HEAD は `4eab702`（`release: 3.1.0`）で、まだ tag はない。
- 4 manifests（root / railid-tpm / railid-capi / node）、root の `railid-tpm` requirement、
  npm package / package-lock、root・node・capi・tpm の 4 lockfiles はすべて 3.1.0。
- `fuzz/Cargo.lock` だけが `railid 3.0.0` のまま（F-08）。
- C ABI は `RAILID_ABI_VERSION 3`、`railid.h` も 3 で不変（`railid-capi/railid.h:18`、
  `railid-capi/src/lib.rs:54`、テスト `:305-307`）。

## 3. 所見一覧

| ID | 重大度 | コンポーネント | ブロッカー | 確度 | 概要 |
|---|---|---|---|---|---|
| F-01 | High | crates.io 公開順序 | **Yes** | 高 | `railid 3.1.0` が未公開の `railid-tpm 3.1.0` に依存し、現行順序では `cargo publish` が失敗する |
| F-02 | Medium | arm64 検証証跡 | No | 高 | RPi4 レポートのテスト件数（26 unit 等）が実測（45 lib 等）と一致しない |
| F-03 | Medium | CI / release gate | No | 高 | fuzz smoke job が `npm-publish` の `needs` に入っておらず、失敗しても tag publish が進む |
| F-04 | Medium | fuzz corpus | No | 高 | `fuzz/seeds/decode_v2/valid` は B32 の padding 不正で、成功パスに到達しない |
| F-05 | Low | fuzz target | No | 高 | decode 結果を捨てるだけで、canonical 再エンコード不変条件を検査しない |
| F-06 | Medium | cross-arch 証跡 | No | 中 | SHA-256 の元データ・5 ID・200k 一意性・4096 並行の生ログがリポジトリにない |
| F-07 | Low | docs | No | 高 | `docs/BUILD.md` が serde 追加後も「tpm が唯一の optional feature」と記述 |
| F-08 | Low | CI / supply chain | No | 高 | `cargo install cargo-fuzz` の版未固定、nightly 浮動、fuzz lock が stale かつ CI audit 対象外 |
| F-09 | Low | proptest | No | 高 | v2 プロパティが定数 strategy + OS RNG で、実質ループ・再現不能 |
| F-10 | Low | serde / binary format | No | 中 | `deserialize_str` は binary format では length-prefixed。固定 32 バイト表現ではない |
| F-11 | Low | benchmark docs | No | 高 | Windows post-hardening レポート内で A/B の数値と表の数値が矛盾、参照もない |
| F-12 | Low | 情報公開 | No | 高 | 公開ベンチ文書に LAN IP `192.168.0.15` を記載 |

Critical は 0 件。High は F-01 のみで、コード脆弱性ではなくリリース操作の不整合である。

## 4. 詳細所見

### F-01 [High / Blocker: Yes] 未公開の `railid-tpm 3.1.0` に依存し、root の publish が失敗する

- 箇所: `Cargo.toml:40`（`railid-tpm = { version = "3.1.0", ... }`）、
  `railid-tpm/Cargo.toml:3`、`scripts/check-versions.sh:44-46`
- 事実:

```text
$ cargo publish --dry-run --allow-dirty
    Packaging railid v3.1.0 (F:\rail-id)
error: failed to prepare local package for uploading
Caused by:
  failed to select a version for the requirement `railid-tpm = "^3.1.0"`
  candidate versions found which didn't match: 3.0.0, 2.1.0, 2.0.2, ...
```

- 影響: `railid 3.1.0` の crates.io 公開が失敗する。tag だけ先に打つと npm 3.1.0 と crates.io 3.0.0 が
  併存し、リリース版が一致しない。`railid-tpm 3.1.0` は今回コード変更がない（version bump のみ）ため、
  「不要な再公開」を避けたいなら requirement を `"3.0.0"` に戻す選択肢もある。ただし
  `scripts/check-versions.sh` は requirement と version の完全一致を強制しているため、その場合は
  script も「同一 minor を許容」に変更する必要がある。
- 修正: **`railid-tpm 3.1.0` を先に publish し、その後 `railid 3.1.0` を publish する**。
  `railid-tpm` の dry-run は成功済み（§2.2）。`railid-capi` は `publish = false` なので対象外。
- 再確認: 上記の順序で `cargo publish --dry-run --allow-dirty` が成功すること。

### F-02 [Medium] arm64 レポートのテスト件数がリポジトリの実測と一致しない

- 箇所: `benches/results/20261130-rpi4-arm64-v3.md:86`
- 主張: 「26 unit + 9 CLI + 7 integration + 2 doc/other tests」
- 実測（HEAD `4eab702`。`src` のテストコードは `d9ccfec..72d2bc5` で不変で、差分は
  `#[repr(transparent)]` と const assert のみ）:

```text
$ cargo test --lib -- --list          # 45 tests
$ cargo test --test conformance -- --list  # 28 tests
$ cargo test --test cli -- --list          # 9 tests
$ cargo test --test v2 -- --list           # 7 tests
```

- `cargo +1.85 test --features tpm,serde` の実測も lib 45 で、レポートの 26 とは一致しない。
  `tests/conformance.rs` の 28 件も「7 integration」には含まれていない。
- 影響: 「arm64 で cargo test が全件 pass」という主張の再現性・証跡として不十分。数値の誤記か、
  別 commit / 別条件の結果の流用かを区別できない。セキュリティ判定を直接変えるものではないが、
  「no fabricated numbers」の観点で修正必須。
- 修正: Pi 上で `cargo test` を再実行し、生ログを保存して件数を修正する。実行した commit、
  toolchain、feature（`--features tpm` の有無）も併記する。可能ならログを `benches/results/` に添付する。

### F-03 [Medium] fuzz smoke が tag publish の必須ゲートになっていない

- 箇所: `.github/workflows/ci.yml:66-87`（fuzz job）、`:594-600`（`npm-publish` の `needs`）
- 事実: `npm-publish` の `needs` は `test`, `security`, `capi`, `cross-check`, `node-node-versions`,
  `node-package` であり、`fuzz` が含まれない。fuzz job が失敗しても tag push 時の npm publish は実行される。
- 影響: 新規に追加した fuzz 回帰がリリースを止めない。「fuzz smoke が release gate である」という
  期待と実装が一致しない。
- 修正: `needs` に `fuzz` を追加する。コスト等の理由で必須にしないなら、その旨を `docs/TESTING.md` に明記し、
  「fuzz は informational」と扱う。

### F-04 [Medium] v2 fuzz の「valid」seed が実際には invalid

- 箇所: `fuzz/seeds/decode_v2/valid:1`（内容 `0000000`）、`fuzz/fuzz_targets/decode_v2.rs:10`、
  `src/v2/format.rs:240-247`、`src/v2/id.rs:277-280`
- 説明: 先頭バイト `'0'`（48）を selector として `48 % 6 = 0` → `Preset::B32`（32 bits、encoded_len 6）。
  残り `000000` は長さは合うが、最後の `'0'`（digit 52 = `0b110100`）の下位 4 bit が `0100` で
  非ゼロのため `InvalidPadding` になる。つまりこの seed は成功パスに到達しない。
- PoC（fuzz target が decoder に渡す payload は selector を除いた 6 文字）:

```text
$ cargo run -q --bin railid -- decode 000000 --bits 32
decode failed: non-zero padding bits

$ cargo run -q --bin railid -- decode AAAAAA --bits 32
AAAAAA
```

- 影響: corpus の「valid」seed が valid でなく、fuzz の初期カバレッジが低下する。seed の妥当性を
  主張する文書・レビュー判断を誤らせる。
- 修正: 例えば `0AAAAAA`（selector `0` + payload `AAAAAA`）にする。他の preset についても
  「selector + その preset の canonical 文字列」の valid seed を追加する。

### F-05 [Low] fuzz target は decode 結果を捨てるだけで、canonical 不変条件を検査しない

- 箇所: `fuzz/fuzz_targets/decode_v1.rs:7`、`fuzz/fuzz_targets/decode_v2.rs:13`
- 事実: どちらも `let _ = decode(...)` で結果を無視する。panic は検出できるが、
  「成功した decode が `encode()` で元の文字列に戻る」「非 canonical を受理しない」といった
  意味的バグは検出できない。20 秒の smoke では特に検出力が低い。
- 修正: 成功時に `assert_eq!(id.encode(), input)`（v2 は format を保持）を追加する。
  v1 は全 32 文字が有効ビットなので実質冗長だが、v2 では有効。クラッシュ artifact を CI に保存する。

### F-06 [Medium] RPi4 の cross-arch 証跡がファイルに残っていない

- 箇所: `benches/results/20261130-rpi4-arm64-v3.md:63-69`、`:86-91`
- 事実: 「Five fixed v1 IDs ... byte-identical」と SHA-256
  `C7495CFF2B9065A5921DBC30A72C9D796D5D8D60720BF08B4E87B9DFC3DAD158` が記載されているが、
  元の 5 ID、比較スクリプト、生出力はリポジトリに存在しない（`rg` でも md 以外にヒットしない）。
  「200,000 unique」「4,096 IDs across 8 threads, zero duplicates」の生ログもない。
- 影響: cross-arch の byte-identical 主張と一意性主張は、第三者が再計算できない。ハッシュだけでは
  「何を比較したか」が不明で、証跡として弱い。ベンチの算術（ns → Mops/s、scaling）自体は再計算して
  一致を確認したが（例: 240.91 ns → 4.15 Mops/s、291.58/73.48 = 3.97x、706.54/184.53 = 3.83x）、
  テスト件数と証跡は別問題である。
- 修正: 5 ID と期待出力、比較コマンド、SHA-256 の計算方法を md に記載するか、結果ファイルを追加する。
  一意性は「何件を、どの検査で、どの乱数プロファイルで」確認したかを明記する。

### F-07 [Low] `docs/BUILD.md` が serde 追加後も「tpm が唯一の optional feature」

- 箇所: `docs/BUILD.md:118`（「`--features tpm` is the only optional feature.」）、
  `docs/BUILD.md:107-115`（手動コマンドが tpm のみ）
- 影響: 利用者が serde の存在を見落とす。機能追加のドキュメント整合性の問題。
- 修正: 「`tpm` と `serde` が optional feature」に直し、手動コマンドに
  `cargo test --features serde`、`clippy --features tpm,serde`、`doc --features tpm,serde` を追加する。

### F-08 [Low] fuzz CI の再現性・supply chain・stale lock

- 箇所: `.github/workflows/ci.yml:75`（`toolchain: nightly` が浮動）、`:78`
  （`cargo install cargo-fuzz --locked` は cargo-fuzz 自体の版を固定しない）、
  `fuzz/Cargo.lock:79-80`（`railid 3.0.0` のまま）
- 事実: ローカルで `cargo +nightly build --manifest-path fuzz/Cargo.toml` を実行すると
  `fuzz/Cargo.lock` が 3.1.0 に書き換わる（確認後に revert）。CI の `security` job は root / node /
  capi / tpm の lock は audit するが、`fuzz/Cargo.lock` は audit しない。
- 影響: 再現性の低下、未固定の第三者コード（cargo-fuzz とその依存）を CI で実行する supply-chain
  リスク、fuzz 依存の監査漏れ。fuzz は release 成果物には含まれないため、公開コードへの影響はない。
- 修正: cargo-fuzz を版指定（例 `cargo install cargo-fuzz --version 0.13.x --locked`）または
  `taiki-e/install-action` で固定、nightly を日付付きで固定、`fuzz/Cargo.lock` を 3.1.0 に更新し、
  `cargo audit --file fuzz/Cargo.lock` を CI に追加する。

### F-09 [Low] proptest の v2 プロパティが実質ループで、OS RNG のため再現不能

- 箇所: `tests/proptest.rs:21`（`with_cases(64)`）、`:50-60`
  （`v2_presets_roundtrip(_ in 0u8..1)`、`generate_with_profile(..., Profile::OsOnlyDegraded)`）
- 説明: `0u8..1` は値が 0 だけの定数 strategy で、64 回同じループを実行する。ループ内の ID は
  OS RNG で毎回異なるため、失敗時の proptest seed から入力列を再現できない。また v2 の
  malformed decode / canonical 性はプロパティ化されていない（`tests/v2.rs` の表テストのみ）。
- 影響: テスト名が示すほどの property coverage はなく、false confidence になり得る。ただし
  round-trip 自体は実行されており、v1 側の property は有意義である。
- 修正: `generate_with_source` と決定的な `RandomSource` test double を使う、または format/tick を
  strategy 化する。v2 decode の no-panic を全 preset で実行する。OS RNG を使うなら seed をログ出力する。

### F-10 [Low] serde の binary format 挙動と「32-character」表現

- 箇所: `src/serde_impl.rs:20`、`:38`（`deserialize_str`）、`README.crate.md:76`、
  `docs/BUILD.md:64`
- 説明: human-readable format（JSON/TOML/YAML 等）では canonical 32 文字列として扱われるが、
  bincode 等の length-prefixed binary format では「長さ + 32 bytes」の表現になる。長さは
  deserializer が 32 文字チェックより先に読むため、信頼できない binary 入力を下流が渡すと
  巨大 allocation を誘発し得る。`RailId::decode` 自体は 32 文字長を最初に確認するので O(1) で安全。
- 影響: API 契約の誤解と、下流の binary format 利用時の DoS。この crate の公開コードに
  脆弱性があるわけではない。
- 修正: docs に「human-readable は canonical 32 文字、binary は format 依存」と明記する。
  binary 利用者には固定長 wrapper を推奨する。可能なら `serde` のテストに binary format を追加する。

### F-11 [Low] Windows post-hardening レポートの数値が同一ファイル内で矛盾、参照もない

- 箇所: `benches/results/20261130-windows-amd64-native-post-hardening.md:8-11` と `:27-29`
- 事実: 冒頭の A/B は「generation ~12-16 ns on both, encoded ~22-29 ns, encode-only ~11-13 ns」と
  書くが、直後の表は `generate_os_only` 9.10 ns、`+ encode_into` 18.57 ns、`encode_into` 10.78 ns。
  同ファイルは `README.md` / `docs` から参照されていない。
- 影響: ベンチ証跡の信頼性。セキュリティ判定には影響しない。
- 修正: 同一条件の数値に統一し、ホスト負荷・A/B の条件を明記する。採用するなら README/docs からリンクする。

### F-12 [Low] 公開ベンチ文書に LAN IP

- 箇所: `benches/results/20261130-rpi4-arm64-v3.md:3`（`192.168.0.15`）
- 影響: 軽微な情報露出。公開リポジトリに内部アドレスを残す必要はない。
- 修正: 削除または伏字化する。

## 5. 確認できた防御（ポジティブ所見）

### 5.1 v1 decoder / serde

- `RailId::decode` は最初に **byte 長 32** を確認し（`src/id.rs:357-360`）、
  `decode_base64url` でも再確認する（`:391-394`）。長さ不一致は `InvalidLength`。
- 文字は Base64URL の 64 文字（`A-Z a-z 0-9 - _`）のみ許可し、`=` padding、`+`、`/`、
  空白、非 ASCII を拒否する（`:413-421`）。
- 24 bytes = 192 bits で未使用 bit がないため、32 文字の Base64URL は一意。それでも
  `id.encode() != input` で非 canonical を明示的に拒否する（`:365-369`）。冗長だが将来の
  フォーマット変更に対する防御として妥当。
- `EncodedRailId` は private field の `[u8; 32]` のみで、公開 API から任意 bytes を注入できない。
  `as_str` の `expect` は encode 由来の ASCII のみなので到達しない（`src/id.rs:59-65`）。
- serde は `serialize_str` / `deserialize_str` のみを実装し、`RailId::decode` を再利用する
  （`src/serde_impl.rs:11-59`）。number/null/array/object は `deserialize_str` の型不一致で拒否。
  malformed 32 文字（`=` padding、31/33 文字、非 alphabet）はテストで拒否を確認
  （`tests/serde.rs:28-40`）。deserialization は入力を 32 文字長で先に弾くため、crate 内に
  無制限処理・panic はない。
- `EncodedRailId` の deserialize は `RailId::decode` → `encode_array` で再構築する
  （`src/serde_impl.rs:76-78`）。v1 では非 canonical 表現が存在しないため実質 no-op だが、
  不正な内部状態を作れないという点で安全。

### 5.2 proptest

- v1 の任意 24 bytes の encode/decode round-trip、`from_parts` の tick/random round-trip、
  任意文字列の decode no-panic を確認（`tests/proptest.rs:26-47`）。
- v2 の 6 preset の generate/decode round-trip を確認（`:50-60`）。
- `cargo +1.85 test --features tpm,serde` と `cargo test --features serde` の両方で 5 件すべて pass。
- 品質上の限界は F-09 のとおり。コードの no-panic 確認としては有効だが、v2 の property としては弱い。

### 5.3 fuzz

- `decode_v1` は `railid::decode` に到達する（`fuzz/fuzz_targets/decode_v1.rs:5-8`）。
- `decode_v2` は先頭 byte で 6 preset を選択し、`railid::v2::decode` に到達する
  （`fuzz/fuzz_targets/decode_v2.rs:6-14`）。`Preset::ALL` は `pub use` されており型検査も通る。
- `String::from_utf8_lossy` により任意 bytes を安全に文字列化し、decoder は panic しない。
- `fuzz/` は root package に含まれない（`cargo package --list`）。`src` に `cfg(fuzzing)` や
  fuzz 専用コードはなく、release 成果物への混入はない。
- CI は seed を corpus にコピーして 20 秒×2 target を実行する（`.github/workflows/ci.yml:80-87`）。
  ただし F-03/F-04/F-05/F-08 の穴がある。

### 5.4 layout / ABI

- `RailId` は `[u8; 24]`、`EncodedRailId` は `[u8; 32]` で、`#[repr(transparent)]` と
  const assert（`src/id.rs:52-57`、`:171-175`）により size/align をコンパイル時に保証。
  `RailId` の size 24 / align 1、`EncodedRailId` の size 32 / align 1 は正しい。
- どちらも unsafe な transmute や外部からの bytes 注入を公開しておらず、`repr(transparent)` は
  layout の保証を強めるだけで wire/ABI を変えない。v1/v2 の encode/decode テストは全て pass。
- C ABI は byte buffer ベースで、`RAILID_ABI_VERSION 3`、`RAILID_ENCODED_LEN 32` は不変
  （`railid-capi/railid.h:12,18`、`railid-capi/src/lib.rs:54`）。C ABI テスト 9/9、
  `--features tpm` でも 9/9。SONAME/シンボルに変更はない。
- ベンチ A/B（Windows post-hardening）でも generation/encode の退行は報告されておらず、
  `repr(transparent)` による実測退行は見当たらない。

### 5.5 feature isolation / MSRV / dependency

- デフォルトの `cargo tree -e normal` に `serde` は含まれない。`serde` feature を有効にした場合のみ
  `serde 1.0.229` が追加される。`src/lib.rs:50-51` の `#[cfg(feature = "serde")]` で module 自体も分離。
- `cargo +1.85 test --features tpm,serde` が pass。`proptest ~1.8` は 1.8.0 に解決され、
  1.85 で clippy/doc も pass。`serde_json 1.0.154` も 1.85 で動作。
- `cargo audit` は root と 4 lockfiles、参考として fuzz lock も 0 件。ただし CI の audit 対象に
  fuzz は含まれない（F-08）。

### 5.6 version / package

- 4 manifests、root の `railid-tpm` requirement、npm package / package-lock、4 lockfiles が 3.1.0 で一致。
  手動確認の範囲では `scripts/check-versions.sh` の検査条件を満たす。
- `cargo package --list` は `fuzz/`、`node/`、`railid-capi/`、`railid-tpm/` を含まない。
  `src/serde_impl.rs`、`tests/serde.rs`、`tests/proptest.rs` は含まれる。
- `railid-capi` は `publish = false`。`railid-tpm` の dry-run は成功。
- ABI revision 3 と crate version 3.1.0 は独立しており、semver は minor bump として妥当。
  新規の optional feature と additive な trait impl のみで、既存コードの破壊的変更はない。

## 6. 残存リスク

1. **fuzz の深さ**: CI は 20 秒×2 target の smoke のみ。corpus の継続的成長、長時間 fuzz、
   ARM64 上での fuzz は未実施。F-05 の不変条件検査を入れない限り、意味的バグの検出力は限定的。
2. **TPM 実機**: RPi4 には TPM がなく、`TpmUnavailable` の fail-closed のみ確認。Windows TBS は
   Windows CI のみ。今回 TPM コード自体は変更されていない（version bump のみ）ため影響は小さいが、
   「arm64 で TPM 検証済み」とは言えない。
3. **ベンチ証跡**: RPi4 の数値はホスト・電源・SD カード依存で、生ログがない。F-02/F-06 の修正後も、
   数値そのものは再現環境依存である。
4. **serde の binary format**: F-10 のとおり、下流が length-prefixed binary format を信頼できない入力に
   使うと allocation DoS があり得る。crate 内の decode は安全だが、利用ガイドで明確化が必要。
5. **依存の将来変化**: `serde = "1"` / `serde_json = "1"` は caret。MSRV 1.85 は現時点の lock で確認したが、
   `cargo update` で将来の版に上がると MSRV を割る可能性がある。`proptest ~1.8` は pin 済み。
6. **`railid-tpm 3.1.0` の再公開**: コード変更なしの再公開は、crates.io 上の成果物と監査対象を
   増やす。公開後に checksum と内容（tarball 7 files）を確認し、不要な yank を避ける。
7. **advisory DB の時点依存**: `cargo audit` は 2026-11-30 時点の 1590 advisories で 0 件。
   将来の advisory 追加で評価が変わり得る。
8. **docs.rs**: `Cargo.toml:51-53` は `no-default-features = true` のみのため、docs.rs に serde の
   trait impl が表示されない。機能追加の可視性の問題（セキュリティではない）。必要なら
   `features = ["serde"]` を docs.rs metadata に追加する（tpm は TSS 依存のため有効化しない）。

## 7. リリースチェックリスト

- [ ] **F-01**: `railid-tpm 3.1.0` を先に publish し、その後 `railid 3.1.0` を publish する。
      または root の requirement を `"3.0.0"` に戻し、`scripts/check-versions.sh` を同一 minor 許容に変更する。
      publish 前に `cargo publish --dry-run --allow-dirty` が root で成功することを確認。
- [ ] **F-02/F-06**: Pi4 で `cargo test` を再実行し、生ログ・件数・commit/toolchain をレポートに反映。
      5 ID の期待出力、比較コマンド、SHA-256 の再計算手順、200k 一意性・4096 並行の検査方法を添付。
- [ ] **F-03/F-08**: `npm-publish` の `needs` に `fuzz` を追加するか、informational と明記。
      cargo-fuzz と nightly を固定し、`fuzz/Cargo.lock` を 3.1.0 に更新、`cargo audit --file fuzz/Cargo.lock` を CI に追加。
- [ ] **F-04/F-05**: v2 seed を `0AAAAAA` 等の有効値に修正。fuzz target に
      `assert_eq!(id.encode(), input)` を追加。クラッシュ artifact を保存。
- [ ] **F-07**: `docs/BUILD.md` の「tpm が唯一の optional feature」を修正し、serde の手動コマンドを追加。
- [ ] **F-09**: v2 proptest を決定的な `RandomSource` または strategy ベースに変更。
- [ ] **F-10/F-11/F-12**: serde の binary format 注記、Windows ベンチの数値統一・リンク、LAN IP の削除。
- [ ] **tag**: `v3.1.0` は `4eab702`（またはその後続の修正 commit）に打つ。`72d2bc5` には打たない。
      `scripts/check-versions.sh --tag v3.1.0` を Linux CI で実行し、tag と version の一致を確認。
- [ ] **CI**: tag 上で test（3 OS、1.85）、serde/tpm、C ABI、32-bit check、node matrix、fuzz、audit を
      すべて green にする。fuzz を必須にする場合は F-03 の修正を先に反映。
- [ ] **公開順序**: `railid-tpm 3.1.0` → `railid 3.1.0` → npm `@neko-makura/railid 3.1.0`。
      `railid-capi` は `publish = false`。crates.io / npm の tarball 内容と checksum を確認。
- [ ] **ABI 確認**: `RAILID_ABI_VERSION 3`、`RAILID_ENCODED_LEN 32`、SONAME、7 exported symbols、
      C smoke test が v3.0.0 と同一であることを確認。
- [ ] **公開後**: `cargo install railid --version 3.1.0 --features serde`、npm からの install、
      docs.rs のビルドを確認。advisory DB の更新を監視。

## 8. 判定の根拠（要約）

- **SHIP としない**: F-01 により現行手順の `cargo publish` は失敗し、F-02/F-06 の arm64 証跡は
  リポジトリと一致しない。F-03 により fuzz 回帰は release を止めない。
- **BLOCK としない**: v1/v2 の wire format、canonical 検証、serde の入力拒否、`repr(transparent)` の
  layout、ABI 3 にコード欠陥は見つかっていない。必要な修正は公開順序・証跡・CI ゲート・seed・
  ドキュメントに限定され、production code の変更を要求しない。
- したがって **SHIP WITH FIXES**。F-01〜F-06 を解消し、tag 上の全 CI が green になった時点で
  v3.1.0 を公開してよい。
