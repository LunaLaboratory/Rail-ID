# Windows 11 / Intel i5-1235U ベンチマーク報告

外部ホストから提供された結果のまとめと、`v2` の追加報告に対する検証メモ。

## 環境

| Item | Value |
|---|---|
| OS | Windows 11 |
| CPU | Intel Core i5-1235U（2 P-core + 8 E-core、12 logical CPUs） |
| Node.js | v24.18.0 |
| RailID | 2.1.0 |
| プロファイル | OS-only（`@neko-makura/railid/no-tpm`） |

15 W クラスのモバイル CPU のため、Ryzen 5 8500G の参照ホストとは絶対値を
直接比較できない。以下の表は同一ホスト内の相対比較を重視する。

## 1. 単一プロセス（bench.mjs）

| Workload | Output | Median/ID | Throughput | UUIDv4 比 |
|---|---|---:|---:|---:|
| UUIDv4 (uuid) | string | 1.21 us | 823.5 kops/s | 1.00x |
| NanoID 21 | string | 476.77 ns | 2.10 Mops/s | 2.55x faster |
| RailID OS-only single | string | 507.88 ns | 1.97 Mops/s | 2.39x faster |
| RailID OS-only single Buffer | 32-byte Buffer | 3.44 us | 290.98 kops/s | 2.83x slower |
| RailID TPM single | string | 10.59 ms | 94.43 ops/s | 8,721x slower |
| RailID OS-only encoded batch | 32-byte slice | 57.02 ns | 17.54 Mops/s | 21.3x faster |
| RailID OS-only encoded batch async | 32-byte slice | 46.40 ns | 21.55 Mops/s | 26.17x faster |

所見:

- バッチは単体文字列の約 **8.9 倍**、async バッチは約 **11 倍**高速。
- TPM はデバイス直列化のため 94 ops/s。異常値ではない。
- 単体 Buffer は呼び出しごとの Buffer 割り当てが支配的で、文字列より遅い。
- NanoID の単体行は、同じホストの 1-worker マルチスレッド行（97.99 ns）と
  大きく矛盾する。ホスト負荷・周波数状態・CSPRNG プールの影響を受けている
  可能性が高く、単体 NanoID 行は参考値として扱う。

## 2. マルチスレッド（multithread.mjs）

提供されたのは 1 worker と 12 workers の行のみ。

| Workload | 1 worker | 12 workers | Scaling |
|---|---:|---:|---:|
| NanoID 21 | 97.99 ns | 73.48 ns | 1.33x |
| UUIDv4 (uuid) | 1.27 us | 290.00 ns | 4.38x |
| RailID OS-only | 410.00 ns | 48.65 ns | 8.43x |

所見:

- RailID OS-only は 12 論理コアで **8.43x**。1 ID あたりの処理が比較的重く、
  worker dispatch のオーバーヘッドを償却できている。
- NanoID は 1.33x で頭打ち。1 ID あたりの処理が軽すぎて、worker の
  メッセージ dispatch と P/E コア構成の影響が支配的。
- NanoID の 1-worker 98 ns と単体 476.77 ns の差は大きく、単体側の測定状態を
  疑うべき。両者をまたいだスケーリング比は使わない。

## 3. v2 の追加報告（要再確認）

提供された出力:

```text
generate x100000: 272.88 ms (2728.8 ns/op)
```

これを v2 の生成コストと解釈するのは難しい。

### 期待値

- 参照ホスト（Ryzen 5 8500G）の v1 OS-only は約 110–130 ns。
- 同じホストの v2 B192 単体は約 140 ns、v2 batch は 10–26 ns/ID。
- i5-1235U の v1 OS-only は 507.88 ns。Ryzen 比で約 4–4.6 倍遅い。
- したがって i5 の v2 B192 単体は **約 0.6–0.8 us/op**、batch は
  **約 0.05–0.1 us/ID** が自然な範囲。
- 2.73 us/op は単体の 4–5 倍、batch の 30 倍以上。
- N-API の引数マーシャリングは実測で数十 ns 程度で、2.5 us の差は説明できない。

### 出力形式の不一致

このリポジトリの `node/bench/package.json` では:

```json
"bench:v2": "node v2.mjs"
```

`v2.mjs` は Markdown で環境・方法・プリセット別の表を出力する。
`generate x100000: ...` という形式は出力しない。
別スクリプト、別チェックアウト、または古いバイナリを測っている可能性が高い。

### 疑わしい原因

1. force/custom 形式の警告を毎回 emit している
   - `process.emitWarning` の文字列生成と stderr 出力が支配的になる。
   - 公式 `v2.mjs` はベンチ中だけ `process.emitWarning` を no-op にする。
2. `formatV2` や format オブジェクト構築を毎回行っている
   - 正規化と警告 Vec の構築が毎回入る。
3. `generateV2Many` を count=1 で呼ぶ、または文字列配列を毎回作っている
   - per-ID の配列・文字列割り当てを測っている。
4. `generateV2Buffer` など Buffer 単体 API を測っている
   - 呼び出しごとの Buffer 割り当てが加わる。
5. デバッグビルド、2.0.0 以前のバイナリ、または負荷の高い CPU 状態
   - プリセット高速化・strip 前のバイナリ。

## 4. 参照ホストとの比較

| Workload | i5-1235U | Ryzen 8500G 参考 | 比率 |
|---|---:|---:|---:|
| UUIDv4 | 1.21 us | 約 275 ns | 約 4.4x slower |
| NanoID 21 | 476.77 ns | 約 80–155 ns | 約 3–6x slower |
| RailID OS-only single | 507.88 ns | 約 110–130 ns | 約 4–4.6x slower |
| RailID OS-only batch | 57.02 ns | 約 10.5 ns | 約 5.4x slower |
| RailID async batch | 46.40 ns | 約 15 ns | 約 3x slower |
| RailID TPM | 10.59 ms | 約 4.66 ms | 約 2.3x slower |

i5-1235U の単体性能は 15 W モバイル CPU として妥当な範囲。バッチ効率と
マルチスレッドの傾向は参照ホストと整合している。

## 5. 再測定手順

そのホストでリポジトリの bench ディレクトリから実行し、出力全体を保存する。

```bash
cd node/bench
npm run bench:v2
```

バージョンとスクリプトの確認:

```bash
node -e "console.log(require('../index.js').version())"
node -e "console.log(require('./package.json').scripts['bench:v2'])"
```

`2.1.0` と `node v2.mjs` が出ない場合は、別のスクリプトを測っている。

## 6. 結論

- v1 の単体・マルチスレッド結果は
  [`20261129-windows-i5-1235u-native-vs-uuid-nanoid.md`](20261129-windows-i5-1235u-native-vs-uuid-nanoid.md)
  と
  [`20261129-windows-i5-1235u-multithread-scaling-summary.md`](20261129-windows-i5-1235u-multithread-scaling-summary.md)
  に記録済み。
- v2 の 2.73 us/op は、公式 `v2.mjs` の出力ではないため **未記録**。
  測定対象を確定してから結果ファイルへ追加する。
