# パッケージで定義する型演算と呼び出し規則

このページは現行の試験 API を扱います。[移行方針](../decisions/static-language-ja.md)と[記法案](../decisions/notation-ja.md)では、型演算を Kataron の静的定義に集約します。

型規則を提供するモジュールでだけ DSL を読み込みます。どちらも Perl 5.40 の通常の関数呼び出しで書けます。`use Kataron` に新しいキーワードや暗黙のインポートはありません。以下の API は試験提供です。

| モジュール | パッケージの役割 | 提供する関数 |
| --- | --- | --- |
| `Kataron::Rules::For 'Local'` | `Local` の関数の戻り値を定める | `result`, `Type`, `Seq`, `Index`, `Key` |
| `Kataron::TypeLibrary` | 複数の規則で使う型演算を公開する | `operator` と同じ4種類の Kind |
| `Kataron::Rules::Types` | 引数の選択や並べ替えを明示する | 指定した関数だけ |

## 戻り値を一か所で定義する

[Rules.pm](https://github.com/cwd-k2/kataron/blob/main/tests/fixtures/typeops/Local/Rules.pm) は `Local` を読み込まずに規則を作ります。対象パッケージに関数を追加することもありません。

```perl
package Local::Rules;
use v5.40;
use Local::Types ();
use Kataron::Rules::For 'Local';

result 'lookup', [Type, Key], sub ($row, $key) {
    return $row->field($key)->nullable;
};
result 'at', \&Local::Types::maybe_item;
1;
```

`result` の第1引数は対象関数の短い名前です。`lookup` は `Local::lookup` に対して、第1引数の型と第2引数のキーから戻り値を計算します。`at` は別のモジュールで公開済みの演算を使い、その入力の種類も引き継ぎます。対象関数の実行時実装は別途用意します。

```perl
my $record = +{id => 1, tag => 'item'};
my $id  = Local::lookup($record, 'id');    # Int | Undef
my $tag = Local::lookup($record, 'tag');   # Str | Undef
```

通常の補助関数も `result 'lookup', [Type, Key], \&helper;` の形で渡せます。入力を省けるのは、登録済みの演算への参照だけです。同名の別のコード参照には登録内容を引き継ぎません。

## 演算を共有する

[Types.pm](https://github.com/cwd-k2/kataron/blob/main/tests/fixtures/typeops/Local/Types.pm) は呼び出し対象に依存しません。演算を先に宣言すると、後続の演算からその名前で呼べます。

```perl
package Local::Types;
use v5.40;
use Kataron::TypeLibrary;

operator 'item', [Seq, Index], sub ($xs, $i) {
    return $xs->at($i);
};

operator 'maybe_item', [Seq, Index], sub ($xs, $i) {
    return item($xs, $i)->nullable;
};
1;
```

`item` の本体は登録時に一度だけ実行します。`maybe_item` の生成時には `item` への呼び出しを記録します。たとえば `item($xs, 0)` のように引数の一部をリテラルで固定することもできます。

```kataron
my $items: TupleRef<Int, Str> = [1, 'item'];
my $first   = Local::at($items, 0);   # Int | Undef
my $last    = Local::at($items, -1);  # Str | Undef
my $missing = Local::at($items, 2);   # Undef
```

## 規則が適用される条件

`result` は入力の個数と呼び出し引数の個数が一致し、各位置で次の情報が得られたときに適用します。余分な引数がある呼び出しには一致しません。

| Kind | 呼び出しから受け取る情報 | 演算例 |
| --- | --- | --- |
| `Type` | 引数の型 | `$row->field('id')->nullable` |
| `Seq` | 位置別または要素型で表した列 | `$xs->take(3)`, `$xs->at(-1)` |
| `Index` | 符号付き十進整数リテラル | `$n->ceil_div(8)` |
| `Key` | 静的な文字列キー | `$row->field($key)` |

`Index` には数値の `1` が一致します。文字列の `'1'` は `Key` の情報であり、先頭にゼロがある `01` も十進整数とは仮定しません。動的なキーや展開数が不明な配列は、この規則に必要な証拠を提供しません。ほかの根拠がなければ `Unchecked` です。

引数の一部だけを観測する場合は低水準の `operator` と `result_for` を使います。`type_at(0)`、`integer_at(1)`、`literal_at(2)` はそれぞれ0始まりの位置を指定します。この形式では呼び出し全体の引数個数を限定しません。[組み込み規則](perl-builtins.md)の位置は1始まりです。

## 生成と名前の範囲

宣言用関数は `use` した Perl パッケージに入ります。ブロック終了時に自動で消えるレキシカルな名前ではありません。既存の関数と衝突した場合はインポート前に失敗します。対象ごとに規則用パッケージを分け、通常のアプリケーションに DSL を読み込ませずに使えます。

リポジトリのルートで、信頼できるプロバイダから規則を生成して試せます。

```sh
perl -Iperl/lib -Itests/fixtures/typeops tests/fixtures/typeops/provider.pl > /tmp/local.rules.json
target/debug/kataron check --strict --types --rules /tmp/local.rules.json tests/fixtures/typeops/client.pl
```

生成スクリプトは `use Local::Rules;` でモジュールを読みます。これにより登録は Perl のコンパイル中（`START`）に行われ、利用側に明示的な `BEGIN` は要りません。スクリプトの実行フェーズに登録を書いても収集されません。生成は任意の Perl を実行するので、信頼できるソースだけを使います。CLI と LSP の通常の解析は保存済みのデータを読みます。

## Kind と記法の判断

ここでの Kind は演算の入出力を照合する分類です。`Key` と `Index` は値の証拠であり、Perl の値に注釈する新しい型ではありません。`Type` 自体を演算対象にする機能はなく、`Type : Type` も宇宙の階層も仮定しません。型構築子を引数に取る規則や命題の量化が必要になったとき、専用モジュールで必要な区別を導入する方針です。

| 記法 | 判断 |
| --- | --- |
| `result 'lookup', [Type, Key], sub ...` | 一つの規則に入力と本体をまとめられ、Perl 単体で生成できます。 |
| `result 'at', \&Local::Types::maybe_item` | 複数の対象が同じ型演算を共有できます。 |
| `sub ($row: Type, $key: Key): Type` | 将来の候補です。既存の型注釈は値の型を表すため、Kind の解釈と生成時の引き渡しを分けて設計する必要があります。現行 DSL では使えません。 |

## 標準ライブラリでの合成

[Operations.pm](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Operations.pm) の抜粋です。

```perl
package Kataron::Operations;
use v5.40;
use Kataron::TypeLibrary;

operator 'range', [Seq, Index, Index], sub ($xs, $offset, $count) {
    return $xs->drop($offset)->take($count);
};

operator 'replace', [Seq, Index, Index, Seq], sub ($xs, $offset, $count, $new) {
    my $left = $xs->take($offset);
    my $right = $xs->drop($offset)->drop($count);
    return $left->concat($new)->concat($right);
};
```

`splice` の参照先を保持する処理、引数の評価、書き戻しは [Rules.pm の手順](perl-builtins.md) が指定します。型演算は保存先を受け取りません。`stat` の成功時には `map_defined`、`caller` の短い形式には `take(3)`、`unpack` のビット列の消費量には `ceil_div` を使います。

```mermaid
flowchart TD
    S["Operations.pm"] --> G["明示的な生成"]
    P["プロジェクトのモジュール"] --> G
    G --> M["標準またはプロジェクトの規則データ"]
    M --> K["演算の種類と依存関係を検査"]
    K --> T["純粋な型演算"]
    B["標準の宣言と Rules.pm"] --> C["呼び出しと効果の処理"]
    C -->|"型と値の証拠"| T
    T -->|"計算結果"| C
    C --> F["推論結果と保存先の更新"]
    F --> O["証明義務"]
    O --> V["証明書の検証"]
```

固定長の列で `take` と `drop` は同じ境界で前後に分けます。負の位置は末尾から数え、範囲外なら端に寄せます。`at` は範囲外なら `Undef` を返します。たとえば3項の列に対する `drop(1)->take(-4)` は空列です。型演算は列の形を計算するため、実行時のオフセット例外の有無までは保証しません。

標準の演算を編集したら `perl tools/bin/kataron-dev operators` で `ext/models/type-operators.json` を更新し、再ビルドします。`--check` は生成結果の一致を検査します。

## 検査の境界

- 生成時に記号的な引数で関数を呼び、メソッド呼び出しを記録します。固定値による分岐や補助関数の呼び出しは Perl が処理します。記号値を真偽値に変換するとエラーになります。`defined($x)` や `ref($x)` は Perl のオブジェクトを調べるため、解析対象の値の判定には使えません。`$x->defined` は型から `Undef` を除きます。
- 読み込み時に引数の種類、参照先、重複、循環と展開量を検査します。上限は定義256個、引数16個、本体32行（返却を含む）、展開コスト128です。連結結果が256項を超えると要素型を結合します。
- プロジェクトの戻り値には `Type` または `Seq` を使います。演算の追加だけで書き込み、制御フロー、実行時検査の省略を認めることはありません。
- 現在の Rust 側には型演算の検査・実行、引数の評価、参照先や分岐の追跡、書式の走査などが残ります。証明書の選言と含意は提出された枝と前提の範囲を検査します。原子的な判定の証拠生成処理は探索側と共有しています。
