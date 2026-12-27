# Perl で書く型演算（試案）

普通の名前付き `sub` を定義し、入力の種類を登録時に指定します。結果の種類は演算から推論します。`operator` も `Type` も選択してインポートする関数です。`use Kataron` を使うだけのファイルに予約語や関数は増えません。

## レコードを読む

[プロバイダ](https://github.com/cwd-k2/kataron/blob/main/tests/fixtures/typeops/Local/Rules.pm)で型演算と呼び出し規則を分けて定義します。

```perl
package Local::Rules;
use v5.40;
use Kataron::Rules::Types qw(operator Type Key result_for type_at literal_at);

sub lookup ($row, $key) {
    return $row->field($key)->nullable;
}

operator \&lookup, Type, Key;
result_for 'Local::lookup', \&lookup, type_at(0), literal_at(1);
1;
```

`Local::Rules::lookup` は型を計算します。`Local::lookup` は解析対象の関数で、その実行時実装は別に用意します。`type_at(0)` は第1引数の型、`literal_at(1)` は第2引数のリテラルを渡します。ここでは既存のプロジェクト規則に合わせて0始まりです。[組み込み規則](perl-builtins.md)の引数位置は1始まりです。リテラルの証拠がなければこの規則は一致しません。

```perl
my $record = +{id => 1, tag => 'item'};
my $id = Local::lookup($record, 'id');    # Int | Undef
my $tag = Local::lookup($record, 'tag');  # Str | Undef
```

リポジトリのルートで、信頼できるプロバイダから規則を生成して試せます。

```sh
perl -Iperl/lib -Itests/fixtures/typeops tests/fixtures/typeops/provider.pl > /tmp/local.rules.json
target/debug/kataron check --strict --types --rules /tmp/local.rules.json tests/fixtures/typeops/client.pl
```

生成スクリプトは `use Local::Rules;` でモジュールを読みます。これにより登録は Perl のコンパイル中（`START`）に行われ、利用側に明示的な `BEGIN` は要りません。スクリプトの実行フェーズに登録を書いても収集されません。生成は任意の Perl を実行するので、信頼できるソースだけを使います。CLI と LSP の通常の解析は保存済みのデータを読みます。

## Kind と宇宙の扱い

| 入力の種類 | 表すもの | 操作例 | 結果 |
| --- | --- | --- | --- |
| `Type` | 一つの型 | `$row->field('id')->nullable` | `Type` |
| `Seq` | 位置別の型列、または要素型が分かる列 | `$xs->take(3)`, `$xs->at(-1)` | `Seq`, `Type` |
| `Index` | 整数または未知の位置・長さ | `$n->ceil_div(8)` | `Index` |
| `Key` | 静的に分かるキー | `$row->field($key)` の第1引数 | 参照先の `Type` |

ここでの Kind は演算の入出力を照合する分類です。`Key` と `Index` は値の証拠であり、Perl の値に注釈する新しい型ではありません。`Type` 自体を演算対象にする機能はなく、`Type : Type` も宇宙の階層も仮定しません。型構築子を引数に取る規則や命題の量化が必要になったとき、専用モジュールで必要な区別を導入する方針です。

| 記法の候補 | 判断 |
| --- | --- |
| 名前付き `sub` と `operator \&lookup, Type, Key` | 今回の試案。引数の束縛、局所変数、戻り値、名前空間は Perl の機能を使えます。登録行との対応は検査が必要です。 |
| `sub lookup :Operator(Type, Key) ...` | 属性の解釈とハンドラの導入が必要です。引数と種類の対応も位置に依存します。 |
| 全式を配列や文字列で記述 | 生成形式には適しますが、中間値の束縛や参照を手で管理する必要があります。 |

## 標準ライブラリでの合成

[Operations.pm](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Operations.pm) の抜粋です。

```perl
use v5.40;
use Kataron::Rules::Types qw(operator Seq Index);

sub range ($xs, $offset, $count) {
    return $xs->drop($offset)->take($count);
}

sub replace ($xs, $offset, $count, $new) {
    my $left = $xs->take($offset);
    my $right = $xs->drop($offset)->drop($count);
    return $left->concat($new)->concat($right);
}

operator \&range, Seq, Index, Index;
operator \&replace, Seq, Index, Index, Seq;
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
