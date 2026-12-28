# Kataron の機能別サンプル

初めてなら [普通の Perl](first/show.pl) と [隣に置いた契約](first/lib/Ticket.pt) を開いてください。次に [関数の中でだけ有効な型](static/scope.pl) を見ると、`.pt` を用意せずに注釈を足す方法が分かります。

[推論](#inference) · [型と関数](#language) · [静的計算](#static) · [モジュール](#modules) · [証明と規則](#proofs) · [実行時検査](#runtime) · [CLI と LSP](#tools) · [実用例](#apps) · [全例の検証](#verify)

## 最初の実行

リポジトリのルートで実行します。既に `kataron` があれば最初の2行は省略できます。ビルドには Rust 1.88 以降、Cargo、C コンパイラ、実行には Perl 5.40 以降を使います。

```sh
cargo build --locked --bin kataron
export PATH="$PWD/target/debug:$PATH"
perl -Iexample/first/lib example/first/show.pl
kataron check --strict --types --root example/first
kataron run --strict example/static/scope.pl
```

最初の出力は `job-42` です。[Ticket.pm](first/lib/Ticket.pm) は普通の Perl のままです。`show.pl` の `42` を一時的に `'oops'` に変えると、Perl は `job-oops` を出力し、検査では第2引数の型が合わなくなります。[自動で試す手順](cli/workflow.sh) は一時コピーを使います。

- `check` は対象の Perl を実行しません。`--types` で推論結果を、`--explain` で根拠を確認できます。
- `run --strict` は検査後に契約付きで Perl を実行します。信頼できるファイルにだけ使ってください。以下の短い例では上の最後の行のパスを差し替えます。追加の引数が必要な例には個別のコマンドがあります。
- 表の `↵` は改行です。`--strict` で診断が0件でも、すべての入力に完全な型が付くとは限りません。

<a id="inference"></a>
## 素の Perl から推論を追う

```sh
kataron check --strict --types --explain example/inference
perl example/inference/context.pl
```

| 例 | 確認すること | 出力 |
| --- | --- | --- |
| [context.pl](inference/context.pl) | `keys` の個数と列、`push`・`unshift`・`splice`・`shift` の返り値と更新後の配列。空になった後の `pop` は `Undef` | `2 blue red ↵ old 1 2 3 ↵ empty` |
| [calls.pl](inference/calls.pl) | 必要なメソッドと呼び出しごとの戻り型。`$cost` は `Int`、`$note` は `Str`。正規表現による絞り込み | `1200 ask ↵ 42 ↵ blue` |
| [guards.pl](inference/guards.pl) | `exists` と `defined`、別名経由の更新後の再確認、`stat` のキャッシュ、数値の絞り込みと参照の比較 | `pending ↵ 16 ↵ directory ↵ 42 ↵ same` |
| [shared.pl](inference/shared.pl) | ループで書き込み先を切り替え、例外の前に保存した参照を別のレコードから更新する | `1 ↵ retry` |
| [binary.pl](inference/binary.pl) | `pack` と `unpack` の書式から分かる要素数と型 | `A 42 ↵ 01011000 89` |
| [exceptions.pl](inference/exceptions.pl) | `die` で抜ける経路と `try/catch` で処理を続ける経路 | `42 ↵ skipped` |

<a id="language"></a>
## 型と関数

| 例 | 確認すること | 出力 |
| --- | --- | --- |
| [values.pl](language/values.pl) | `Array`、`Hash`、`ScalarRef`、レコードの交差、欠けてもよいキーと `Undef` を許す必須キー | `blue 42` |
| [ports.pl](ports.pl) | 和型と既定値。`0` は定義済み | `0 ↵ 8080` |
| [tuples.pl](language/tuples.pl) | 複数値の `Tuple` を受け取り、1個の `TupleRef` にまとめる | `42 job-42` |
| [types.pl](types.pl) | 構造的なレコード、入れ子の参照、コールバックに合わせた型とエフェクトの推論 | `3` |
| [callbacks.pl](language/callbacks.pl) | `Pure` なクロージャの生成と `IO` を伴う呼び出し、`Meta::Type` の `open_code` | `info: ready` |
| [kinds.pl](language/kinds.pl) | `Kind` で型引数を数値型に制限し、具体的な `Int` を保つ | `42` |
| [generics.pl](generics.pl) | 2つの型引数の入れ替え、`Result` の構築と `match` の網羅性 | `42 ↵ 0` |
| [result.pl](result.pl) | 名目的な ID とパッケージの和型を `isa` で絞り込む | `user 42 ↵ no user` |
| [receivers.pl](language/receivers.pl) | 継承したコンストラクタの `__CLASS__` と宣言元に固定する `__PACKAGE__` | `Demo::Admin ↵ Demo::User ↵ 42` |
| [fold.pl](fold.pl) | 再帰データ型とエフェクト多相。1本の木を3種類の関数で畳み込む | `42 ↵ 12 ↵ 2:3:7` |
| [refinements.pl](language/refinements.pl) | `decide` で得た事実、`where` で要求する前提、引数に依存する戻り値の範囲 | `35 ↵ 100` |
| [dictionary.pl](language/dictionary.pl) | `impl` で値を登録し `resolve` で辞書を取り出す。実行時のメソッドは匿名 `sub` | `n=42` |

<a id="static"></a>
## 静的計算と Meta 標準ライブラリ

`def` が作る静的な値は検査時に使われます。`my` や `sub` は実行時の Perl に残ります。`kataron emit example/static/groups.pl` で生成結果も比較できます。

| 例 | 確認すること | 出力 |
| --- | --- | --- |
| [scope.pl](static/scope.pl) | ローカルな `def` が外側の型引数を捕捉する。同名の外側の型はブロックを出ると再び見える | `blue 21` |
| [functions.pl](static/functions.pl) | 名前付きと匿名の `def`、分類推論、別名、`Type -> Type` に型構築子と型演算を渡す | `42 ↵ no note` |
| [groups.pl](static/groups.pl) | `<>` と `()` の併用。引数群を分けて部分適用し、最初の整数を保持する | `42:ready` |
| [products.pl](static/products.pl) | 整数の商と余りを積にまとめ、局所 `my` で分解し、比較と `if` で型を選ぶ | `18 / 1h35` |
| [records.pl](static/records.pl) | `Meta::Row` と `Meta::Type`。型に応じたフィールドの計算、任意キー、定義済み部分、結合 | `7 seven ↵ none` |
| [sequences.pl](static/sequences.pl) | `Meta::Seq`。有限列と長さ不明の列、結合・反転・切り出し・置換・負の添字と範囲外・長さ・要素への写像 | `Lin done` |
| [effects.pl](static/effects.pl) | `Meta::Effect`。和・共通部分・差を高階関数で合成し、包含関係を証明する | `saved` |

たとえば `products.pl` で `95` を `59` に変えると `duration` は `Int` を選びます。右辺を文字列のままにすると `TypeMismatch` になります。検査だけで試せます。

<a id="modules"></a>
## モジュールと既存ライブラリ

```sh
kataron check --strict --types --root example/modules
kataron run --strict --root example/modules example/modules/client.pl
kataron check --strict --types -Iexample/ext/lib example/ext/angles.pl
perl example/ext/angles.pl
```

`modules/` の各例は2行目のファイル名を差し替えて実行できます。静的な公開名だけを使う `use` は生成時に取り除かれます。対応する `.pm` がある場合は Perl 側の初期化が残ります。

| 呼び出し側 | 宣言と実装 | 確認すること・出力 |
| --- | --- | --- |
| [client.pl](modules/client.pl) | [Schema.pt](modules/lib/Demo/Schema.pt) | `.pm` のない静的ライブラリ。公開した型と関数が非公開のキーを利用。`42 ship` |
| [policy.pl](modules/policy.pl) | [Policy.pt](modules/lib/Demo/Policy.pt) | 静的な `impl` と証明を含むモジュール。`21,42` |
| [lookup.pl](modules/lookup.pl) | [Model.pt](modules/lib/Demo/Model.pt) · [Lookup.pm](modules/lib/Demo/Lookup.pm) | `Rule` の固定結果と、自作の型演算でキーごとに計算する結果。`2 ↵ 42 ↵ Lin` |
| [context.pl](modules/context.pl) | [Stockroom.pt](modules/lib/Demo/Stockroom.pt) · [Stockroom.pm](modules/lib/Demo/Stockroom.pm) | `Context` と `wantarray`、残りの引数を型付き配列で受け取る契約。`MUG 84` |
| [readonly.pl](modules/readonly.pl) | [Prices.pt](modules/lib/Demo/Prices.pt) · [Prices.pm](modules/lib/Demo/Prices.pm) | `readonly [Str]` の読み取り。書き込みは静的に拒否される。`42 ↵ missing` |
| [angles.pl](ext/angles.pl) | [Math/Trig.pt](ext/lib/Math/Trig.pt) | 編集できない外部モジュールに `-I` で宣言を追加。`90` |

<a id="proofs"></a>
## 証明と推論規則

```sh
kataron run --strict example/language/premises.pl
kataron run --strict --root example/extension example/extension/settings.pl
kataron check --strict --explain --root example/extension
kataron prove --strict example/proofs/logic.pl > target/logic.json
kataron verify --strict target/logic.json example/proofs/logic.pl
```

`prove` の例では `target/` が必要です。ビルドを省いた場合は `mkdir -p target` で作成してください。拡張例は2行目のファイル名を差し替えます。`--root` により [プロジェクトの規則](extension/kataron.rules.pt) が読み込まれます。

| 例 | 確認すること | 結果 |
| --- | --- | --- |
| [premises.pl](language/premises.pl) | `axiom` で信頼する前提、前置 `where` で共有する規則、後置 `where` を要求する関数、`auto_prove` | `42` |
| [logic.pl](proofs/logic.pl) | 匿名 `def` による証明項、含意と仮定のスコープ、連言・選言、部分型の変性 | 証明書5件を再検査 |
| [integers.pl](proofs/integers.pl) | 負数の剰余と八進リテラルを証明し、実行時の判定と比較 | 証明書2件、実行時は `ok` |
| [Theory.pt](modules/lib/Demo/Theory.pt) | `Meta::Rule` と `Meta::Theory`。都市と列車の事実から訪問可能な都市を導出 | 目標2件 |
| [Connection.pt](modules/lib/Demo/Connection.pt) | 別パッケージで同じ規則名 `train` を使い、大阪から神戸への列車を追加 | `Theory.pt` と合わせて目標3件 |
| [adder.json](proofs/adder.json) · [river.json](proofs/river.json) | 既存の配布形式で NAND から4ビット加算器を組み立て、川渡りを7手で解く | 目標2件と1件 |
| [server.pl](extension/server.pl) · [NetworkTypes.pm](extension/NetworkTypes.pm) | 通常の `.pm` で公開した絞り込み型と包含関係 | `443 ↵ 8080` |
| [constraints.pl](extension/constraints.pl) | 再帰的な型制約、関数の変性、呼び出し先への前提の引き渡し | `value: 42 ↵ 42` |
| [effects.pl](extension/effects.pl) | 独自エフェクト、オフライン制約、未知のフィールドを残す開いた行 | `42` |
| [settings.pl](extension/settings.pl) · [Settings.pm](extension/Local/Settings.pm) | 名前付きの呼び出し、文字列リテラル別のシグネチャ、ジェネリックな結果 | `localhost:8080 ↵ 8080` |
| [nested.pl](extension/nested.pl) · [Nested.pm](extension/Local/Nested.pm) | 規則を再帰適用し、入れ子の配列から末端の型を推論 | `42 ↵ ok` |

プロジェクトの目標を検証するときは、ソースの代わりに `--rules` で規則を渡します。[workflow.sh](cli/workflow.sh) は上の証明書と全規則ファイルを順に生成・再検査します。

```sh
first=example/modules/lib/Demo/Theory.pt
second=example/modules/lib/Demo/Connection.pt
kataron prove --no-project-rules --rules "$first" --rules "$second" > target/trains.json
kataron verify --no-project-rules --rules "$second" --rules "$first" target/trains.json
```

証明書には京都発の規則が `Demo::Theory::train`、大阪発の規則が `Demo::Connection::train` と記録されます。`verify` に渡す順序を逆にしても `{"verified":3}` が返ります。

<a id="runtime"></a>
## 実行時検査とオブジェクト

`perl file.pl` で直接実行するには [Perl 拡張](../README.md#install-and-run) が必要です。`use Kataron;` は構文を有効にします。`:check` は静的検査、`:runtime` は実行時検査、`qw(:check :runtime)` は両方を有効にします。以下の4例は `kataron run --strict` でも試せます。

| 例 | 確認すること | 出力 |
| --- | --- | --- |
| [validation.pl](runtime/validation.pl) | `validate` の結果を `Ok` と `Err` のコンストラクタで作り、`match` で両経路を処理 | `bad ↵ ok` |
| [fields.pl](runtime/fields.pl) | Perl の `class`、型付き `field` の初期化と代入、`method` | `42` |
| [writes.pl](runtime/writes.pl) | 字句変数への再代入、レコード要素への書き込み、引数と戻り値の契約 | `42` |
| [magic.pl](magic.pl) | 名目的な値、射影、ジェネリクス、明示的な `return` と匿名関数 | `42` |

`kataron runtime-proofs example/magic.pl` で `Example::Magic::positive` に対する証拠を確認できます。[native.sh](runtime/native.sh) は Magic v2 用の `run` と `emit` を実行し、実際にコンパイルした Perl の命令列を `--perl-ops` で再検査します。さらにテスト用の `--runtime-only` で不正な引数を渡し、実行時に拒否されることを確認します。検査の省略には実装に対応する有効な証拠が必要です。`perl -c` もコンパイル時ブロックを実行するので、信頼できるソースに限ってください。

次の例では実行環境にも Moo、Mouse、Type::Tiny が必要です。`perl -Iexample/extension example/extension/roles.pl` の末尾のパスを差し替えます。

| 例 | 確認すること | 出力 |
| --- | --- | --- |
| [packages.pl](packages.pl) | Mouse と Perl ネイティブクラスの和型、読み取りメソッド、`isa` | `id=42 ↵ missing` |
| [roles.pl](extension/roles.pl) | Moo ロールの要求メソッドを属性で満たし、合成したメソッドを呼ぶ | `item:MUG` |
| [inventory.pl](extension/inventory.pl) · [LineItem.pm](extension/LineItem.pm) | Type::Tiny、[入力変換](extension/Local/Quantity.pm)、既定値、遅延ビルダー、更新 | `MUG 3 0 stock 5` |
| [objects.pl](extension/objects.pl) | [Moo](extension/Endpoint.pm) と [Mouse](extension/Service.pm) で同じポート番号の[検査](extension/Local/Validators.pm)を利用 | `8443` |

<a id="tools"></a>
## CLI とエディタ

| 実行コマンド | 内容 |
| --- | --- |
| `sh example/cli/workflow.sh` | [段階的な検査](cli/workflow.sh)。`--strict-sub` と `--strict-path`、JSON、`--baseline` と `--baseline-moves`。既存の診断を残したまま新しい誤りを検出 |
| `sh example/cli/diagnostics.sh` | [診断の比較](cli/diagnostics.sh)。スコープ外参照、ゼロ除算、型とエフェクトの不一致、未証明、`Unchecked` と実行時の契約違反。`CORE::dump` と `CORE::lock` は静的検査のみ |
| `kataron materialize example/cli/generate.pl.in` | 信頼する [BEGIN による宣言生成](cli/generate.pl.in) を固定化。上のスクリプトで `fmt`、`emit`、`run` の結果も確認 |
| `sh example/cli/vendor.sh` | [ローカルカタログ](cli/vendor.sh) から [ハッシュで固定した宣言](cli/kataron.interfaces.lock.in) を `vendor-interfaces` で導入 |
| `perl example/editor/session` | [小型の LSP クライアント](editor/session) が `kataron lsp` を標準入出力で起動。未保存の変更、診断、修正、整形などを確認 |

Perl Navigator と併用する場合は `perl example/editor/session companion` で、診断・型ヒント・意味に基づく色分け・修正候補に限定した接続を試せます。

[price.pl](editor/price.pl) を [VS Code 拡張](../editors/vscode/README.md) で開くと、次の操作を手元でも試せます。

1. `$cost` の型ヒントと `double_price` のホバー、引数ヘルプを確認します。関数名から定義、参照、名前の変更を試します。
2. `$item->{price}` のキーを `p` まで消して補完します。`prcie` と入力して修正候補から `price` に戻すと、診断が消えます。
3. `$price: Int` の空白を消し、ドキュメントの整形で戻します。シンボル一覧と意味に基づく色分けも確認できます。上のクライアントはディスク上のファイルを書き換えません。

<a id="apps"></a>
## 日常のスクリプトと実用例

`daily/` は入力を変えて試す短い例です。`kataron run --strict example/daily/config.pl` の末尾を差し替えます。引数付きの例は下のコマンドを参照してください。

| 例 | 入力と結果 |
| --- | --- |
| [config.pl](daily/config.pl) · [path.pl](daily/path.pl) | JSON をレコードとして読み合計 `5`。File::Spec でログのパスを構築 |
| [count.pl](daily/count.pl) · [squares.pl](daily/squares.pl) | ハッシュの更新とソートで `blue 1 ↵ red 2`、`grep` と `map` で `4,16` |
| [sum.pl](daily/sum.pl) · [lines.pl](daily/lines.pl) | 標準入力の不正な行を読み飛ばして合計 `5`。ファイルの空行を除いて `4` 行 |
| [date.pl](daily/date.pl) · [port.pl](daily/port.pl) | 正規表現のキャプチャから `2027-12-25`。数値と上限の検査後に `8081` |
| [options.pl](daily/options.pl) | Getopt::Long が参照先に書き込んだ `21` から `22` |

```sh
printf 'a\t2\nb\tbad\nc\t3\n' | kataron run --strict example/daily/sum.pl
kataron run --strict example/daily/lines.pl -- example/tools/access/sample.log
kataron run --strict example/daily/options.pl -- --limit 21
git diff --numstat HEAD~1 HEAD | perl example/tools/review.pl
perl -Iexample/tools/access/lib example/tools/access/summary.pl < example/tools/access/sample.log
```

| 用途 | 入口と検証内容 |
| --- | --- |
| [手元のデータを処理する](tools/) | [Git の差分予算](tools/review.pl)、[アクセスログ](tools/access/summary.pl) と [隣接契約](tools/access/lib/AccessLog.pt)、[PNG の寸法](tools/png/budget.pl)、[分割入金の照合](tools/reconcile/check.pl)。付属の不一致データでは照合の終了コードは1 |
| [請求処理の移行](migration/) | Data::Validator と Function::Return から Type::Tiny アダプタを経て単独の契約へ移す。同じ注文を4実装で比較 |
| [テストの分割](prove/) | App::Prove の[プラグイン](prove/lib/App/Prove/Plugin/KataronShard.pm)と[ホストの宣言](prove/lib/App/Prove.pt)で実行対象を分配 |
| [Checkout](checkout/) | [レシート](checkout/receipt.pl)、[見積もり CGI](checkout/quote.pl)、[注文 CGI](checkout/orders.pl)。引数検査、送料、在庫不足、HTTP の応答を確認 |
| [Parcel desk](parcel/) | [メモリ上の PSGI](parcel/app.psgi)、[SQLite 永続化](parcel/service.psgi)、[配送ワーカー](parcel/bin/relay.pl)。隣接宣言による Plack、DBI、HTTP::Tiny の検査と実行 |
| [Depot](depot/) | 倉庫を[初期化](depot/bin/init.pl)し、[入出庫と決済を記録](depot/bin/post.pl)し、[帳票と監査](depot/bin/report.pl)で返品後の残高を照合 |

<a id="verify"></a>
## 全例の検証

[verify.sh](verify.sh) は依存ごとに分かれています。リポジトリのルートで次の順に実行します。3グループで全入口を扱います。`.pm` と `.pt` は呼び出し側やテストから読み込みます。

```sh
# Perl 5.40+ と Rust。短い例の出力、CLI、証明、LSP、全ディレクトリの静的検査
sh example/verify.sh core

# 固定バージョンの Perl、Magic v2、XS とテスト用 CPAN 依存
perl tools/bin/kataron-dev test-deps
perl tools/bin/kataron-dev test-native
sh example/verify.sh native

# Plack、DBI、DBD::SQLite と HTTP のテスト用モジュールがある Perl
sh example/verify.sh parcel
```

`native` は通常版と同じ期待出力を使い、さらに直接実行、アダプタ、日常のスクリプト、各アプリのテストを行います。`parcel` はループバック通信と一時データベースを使います。[依存の構築方法](../docs/development/verification.md)と [Parcel の環境](parcel/)も参照してください。

静的検査だけを再実行する場合は `kataron check --strict --json --rules example/extension/kataron.rules.pt example` を使います。`errors` と `unchecked` はともに0が期待値です。生成用の `.pl.in` は `core` 内で展開してから検査します。

個別の演算や組み込み関数の全シグネチャは [Meta](../ext/stdlib/Kataron/Meta/) と [Perl](../ext/stdlib/Kataron/Perl/) にあります。実装済みの機能を試す入口をここに集め、境界条件や拒否例の組み合わせは[テスト一覧](../tests/README.md)で管理しています。
