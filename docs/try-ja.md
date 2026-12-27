# 既存の Perl に関数1つから型を付ける

Kataron は開発版です。既存の Perl ファイルをそのまま解析できます。ここでは実装を変更できない場合を想定し、モジュールの横に型定義を置きます。手元のコードなら [同じファイルに直接書く方法](guide-ja.md) も選べます。Perl の拡張やシステムへのインストールは不要です。

[目的別ガイド](guide-ja.md) では、ADT、欠損値、ID の取り違え、ジェネリクス、エフェクトの使い分けを説明します。

Perl Navigator や Perl::Critic を導入済みなら、[既存ツールとの併用](ecosystem-ja.md)も参照してください。

## 手元で試す

Git、Rust 1.88 以降、Cargo、C コンパイラ、Perl を用意します。初回ビルドでは依存パッケージを取得します。以下はリポジトリを新しく取得する場合の手順です。

```sh
git clone https://github.com/cwd-k2/kataron.git
cd kataron
cargo build --release --locked --bin kataron
perl -Iexample/first/lib example/first/show.pl
./target/release/kataron check --strict --types --root example/first
```

Perl は `job-42` を表示します。最後のコマンドはアプリケーションを実行せずに3ファイルを調べます。`Ticket::label` の引数は文字列と整数、戻り値は文字列です。

## 間違いを検出する

`example/first/show.pl` の `Ticket::label("job", 42)` を `Ticket::label("job", 'oops')` に変更し、最後の2つのコマンドを再実行してください。Perl は `job-oops` を表示します。Kataron は呼び出し側の第2引数に `TypeMismatch` を報告し、終了コード1を返します。`42` に戻すと診断が消えます。

契約は `example/first/lib/Ticket.pt` にあります。

```kataron
package Ticket;

sub label($project: Str, $id: Int): Str;
```

このファイルを一時的に対象ディレクトリの外へ移すと、戻り値は文字列と推論されますが、引数は `Unchecked` になります。文字列に埋め込むだけの処理から「ID は整数に限る」という仕様は分かりません。確認後はファイルを戻してください。診断が0件でも、公開型に未知の部分が残ることがあります。

## 自分のプロジェクトで使う

まず `kataron check --types --root .` で現在の推論結果を確認します。既存の呼び出し元を含めたまま、`--strict-sub Ticket::label` で関数単位、`--strict-path lib/Billing` でディレクトリ単位の厳格な検査を試せます。コマンド名はインストール済みの場合の表記です。

### 既存の診断が多い場合

型を付ける前に、呼び出し元を含む範囲で診断を記録します。既存のエラーで終了コードが 1 になる場合も、JSON の内容を確認してから比較に使ってください。

```sh
kataron check --root . --baseline-moves --json > before.json || test "$?" = 1
# ここで Ticket::label の型定義を追加する
kataron check --root . --baseline-moves --baseline before.json --strict-sub Ticket::label
```

対象関数では既存の未検証箇所も失敗になります。対象外でも、新しい診断があれば失敗します。`--baseline-moves` を記録時と比較時の両方に指定すると、同じファイル、同じパッケージ内で一意に判別できる文は、行がずれても照合できます。編集した文の診断は再確認してください。比較するときは解析範囲、規則、Kataron の版を揃えます。

[Sqitch の導入試験](audit/sqitch.md#typing-one-application-module)では、まず件数を返す関数だけに型を付けました。コンストラクタまで対象を広げると、既存の呼び出し元で配列の中身を確認できないことが分かりました。そこで呼び出し元に入力検査を追加してから、読み取りと更新を含む7メソッドに広げました。

動的なメソッド生成や可変長リストでは推論が不完全な場合があります。既存のテストも引き続き実行してください。実行時の契約検査やソースへの型の直接記述には別途 [Perl 拡張](index.md) が必要です。

[Issue で不具合を報告する](https://github.com/cwd-k2/kataron/issues/new/choose)際は、機密情報を取り除いた最小例、期待する型、実際の診断、実行コマンドと `git rev-parse HEAD` の結果があると再現に役立ちます。開発期間中のバージョンは 0.1.0 に固定しています。

[コマンドとエディタ設定](reference/tools.md) · [対応範囲](current/status.md) · [ロードマップ](roadmap/overview.md)

## CLI と VS Code 拡張をまとめて用意する

Git の作業ディレクトリで Perl 5.36 以降、Node.js、npm と上記のビルド環境を用意します。出力先にはまだ存在しないディレクトリを指定します。

```sh
perl tools/bin/kataron-dev preview --vscode --output ../kataron-preview
code --install-extension ../kataron-preview/kataron.vsix
code ../kataron-preview/example/first
```

コマンドパレットの「Kataron: Choose Executable」で出力先の実行ファイルを選び、上の編集と復元を試してください。CLI だけなら `--vscode` と Node.js、npm は不要です。[動作確認した環境と制限](reviews/preview.md) も参照してください。
