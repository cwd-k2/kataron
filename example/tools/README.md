# 手元のデータで試す Perl ツール

リポジトリのルートで実行します。最初の3本は Perl 5.36 以降で動きます。Kataron をインストールしていなくても、自分のファイルを入力できます。4本とも入力ファイルを書き換えません。

| やりたいこと | 入力 | 型の付け方 |
| --- | --- | --- |
| 変更量を確認し、レビュー上限を超えたら終了コードで知らせる | Git の差分 | [注釈なし](review.pl) |
| HTTP ステータス別に件数とバイト数を調べる | Plack のアクセスログ | [パーサーだけに外部宣言](access/lib/AccessLog.pt) |
| PNG の画素数が上限を超えたファイルを探す | 画像ファイル | [バイナリ入力と和型](png/PNGHeader.pt) |
| 未入金、過不足、請求先不明の入金を見つける | 2つの TSV | [型注釈とエフェクト](reconcile/check.pl) |

型検査は実行とは独立しています。ビルド済みの CLI があれば次のコマンドで4本をまとめて検査できます。

```sh
cargo build --locked --bin kataron
./target/debug/kataron check --strict --types --no-project-rules example/tools
```

## Git の変更量を確認する

```sh
git diff --numstat HEAD~1 HEAD | perl example/tools/review.pl
git diff --cached --numstat | perl example/tools/review.pl 300
```

2行目はステージした差分を調べます。追加行と削除行の合計が300を超えると、集計結果を出して終了コード1を返します。上限と同じなら0です。自動化する場合は Bash の `set -o pipefail` などで Git 自身の失敗も拾ってください。

たとえば、テキストとバイナリが混ざった入力を試せます。

```sh
printf '7\t3\tlib/new name.pm\n-\t-\tphoto.png\n' | perl example/tools/review.pl 10
```

```text
files=2 binary=1 added=7 removed=3 changed=10
largest=10	lib/new name.pm
```

バイナリはファイル数に含め、変更行数から除外します。最大のファイルが複数ある場合は最初の1件を表示します。パスは Git の表示形式を保ちます。改名の表示も1件です。NUL 区切りの `-z` は対象外です。

**壊してみる**　`$plus + $minus` を `$plus + $name` に変えます。名前を足そうとした箇所で `TypeMismatch` が出ます。整数同士の足し間違いは出力テストで確かめます。

## Plack のアクセスログを集計する

```sh
perl -Iexample/tools/access/lib example/tools/access/summary.pl < example/tools/access/sample.log
```

```text
status	requests	known_bytes	missing_sizes
200	2	512	0
503	2	12	1
```

`sample.log` を自分のログに置き換えられます。Plack の common と combined 形式から応答コードとサイズを読みます。503 の2件はサイズが12と `-` です。実際に0と記録された応答と、サイズが分からない応答を区別します。集計値はログに記録されたサイズで、転送完了の保証はありません。

末尾の引用符付きヘッダーは検査せずに読み飛ばします。標準出力にもエラーにも IP、URL、ヘッダー、元の行を出しません。読み取れない行がある場合は、読めた分を出力し、除外件数を標準エラーに書いて終了コード1を返します。ログ形式全体の検証には使えません。

**壊してみる**　[AccessLog.pt](access/lib/AccessLog.pt) の `bytes: Int | Undef` を `bytes: Int` に変えると、欠損を返す [実装](access/lib/AccessLog.pm) と宣言の矛盾を検出します。次に元に戻し、[集計側](access/summary.pl) で `->{status}` を `->{stats}` に変えると `UnknownField` が出ます。

## PNG の画素数をまとめて調べる

```sh
perl example/tools/png/budget.pl 2073600 assets/*.png
./target/debug/kataron check --strict --types --no-project-rules example/tools/png
```

`assets/*.png` は手元の画像に置き換えてください。上限はファイルごとの幅と高さの積です。この例では 1920×1080 は上限内、2048×2048 は超過です。ファイルのバイト数や縦横それぞれの上限とは独立しています。

```text
status	width	height	pixels	path
ok	1920	1080	2073600	assets/cover.png
over	2048	2048	4194304	assets/sheet.png
short	-	-	-	assets/broken.png
```

先頭33バイトだけを読み、PNG 識別子と IHDR の寸法、色形式、ビット深度などを確認します。上限超過や読めないファイルがあっても残りを調べ、最後に終了コード1を返します。CRC、後続チャンク、画像の復号可否は検証しません。表示時にパス内の制御文字を `?` に置き換えます。

**壊してみる**　[PNGHeader.pm](png/PNGHeader.pm) の `length($header) == 33` を `== 16` に変えると、幅や高さを読むバイト数が保証されず `TypeMismatch` になります。[budget.pl](png/budget.pl) の `!ref $result` を逆にするとエラー文字列をハッシュとして読む箇所が指摘されます。元に戻してから再検査できます。

## 請求と入金を照合する

Perl 5.40 以降で [Perl 拡張](../../README.md#install-and-run) をビルドします。拡張のビルドと実行には同じ Perl を使用します。

```sh
(cd perl && perl Makefile.PL && make)
d=example/tools/reconcile
perl -Mblib=perl "$d/check.pl" "$d/invoices.tsv" "$d/payments.tsv"
```

```text
invoice	issue	due	paid	paid_minus_due
A102	short	810	700	-110
A103	over	900	930	30
A104	short	600	0	-600
A105	unknown	-	100	-
```

A101 は2回の入金で請求額に達したため、一覧に出ません。A104 は請求があり、入金が0です。A105 は請求が見つからず、差額を計算できません。差異があれば終了コード1、すべて一致すれば見出しだけを出して0です。

- [請求](reconcile/invoices.tsv) は請求 ID、請求額の順です。[入金](reconcile/payments.tsv) は入金 ID、請求 ID、入金額の順です。どちらもヘッダーなしのタブ区切りです。
- ID は先頭が英数字、続きが英数字か `.`、`_`、`-` の ASCII 1〜64文字です。`001` と `1` は別の ID です。
- 同じ通貨の最小単位で、各金額は正の整数です。各入力金額と請求ごとの入金合計は12桁までです。返金や通貨換算は扱いません。
- 同じ請求 ID の重複登録、同じ入金 ID の再利用、列数違いなどはファイル名と行番号を添えて失敗します。入力をすべて読み終えるまで集計結果は出しません。

**壊してみる**　入金を読む箇所の `@fields == 3` を `@fields == 2` に変えます。3列目が存在する保証を失い、`amount` への引数で型エラーが出ます。`difference[Pure]` に `say $paid;` を追加すると `EffectMismatch` が出ます。

[Depot の実行手順](../depot/README.md#review-and-post-incoming-transfers) では、確定した注文の未収額を取り出し、このツールで照合し、同じ明細を台帳へ取り込みます。取込には Depot 独自の ID・金額・行末の条件があります。

## 検証を再現する

編集した箇所を戻して実行します。Rust のテストはメモリ上で各例を壊して修復し、差分解析と全体解析を比較します。Perl のテストは終了コード、標準出力、標準エラーを検査します。Plack などの依存があれば実際のミドルウェアが生成したログも使用します。

```sh
cargo test --locked --test field_tools
(cd perl && perl -Mblib t/integration/applications/field-tools.t)
```
