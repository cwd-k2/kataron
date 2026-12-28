# 静的な型演算

`.pl`、`.pm`、静的モジュール `.pt` で同じ `def` を使います。解析時には Perl の関数を呼び出しません。以下はインラインで完結します。

```perl
use v5.40;
use Kataron;
use Kataron::Meta::Seq qw(sequence take at);
use Kataron::Meta::Row qw(field);

def Item = +{ id: Int, label?: Str };
def Id = field(Item, 'id');
def Name = field<Item, 'label'>;
def Items = sequence(TupleRef<Int, Str>);
def First = at(take(Items, 1), -1);
def Maybe = at(sequence(ArrayRef<Int>), 0);
def Wrapped<T: Type> = HashRef<T>;
def collect_first($xs: Seq<Type>): Type = ArrayRef(Wrapped<at($xs, 0)>);
def FirstRow = collect_first(Items);
my $x: First = 42;
say $x;
```

`Id` と `First` は `Int`、`Name` は `Str | Undef`、`Maybe` は `Int | Undef` です。`FirstRow` は `ArrayRef<HashRef<Int>>` です。列の項を取り出して、閉じた制約なしの型関数に渡せます。有限列では位置ごとの型を保持します。長さ不明の同種列では、添字が既知でも要素の存在を仮定しません。

| モジュール | 公開演算 |
|---|---|
| `Kataron::Meta::Type` | `Optional`、`defined_type`、`nullable`、`read_slot`、`join_types`、`open_code` |
| `Kataron::Meta::Row` | `field` |
| `Kataron::Meta::Seq` | `sequence`、`singleton`、`take`、`drop`、`concat`、`reverse_seq`、`at`、`elements`、`size`、`map_types`、`map_defined`、`map_nullable`、`range`、`replace`、`final_item` |
| `Kataron::Meta::Effect` | `union_effects`、`common_effects`、`without_effects` |
| `Kataron::Meta::Rule` | `fact`、`binary_fact`、`result_for` |
| `Kataron::Meta::Theory` | `unary_goal`、`binary_goal` |

`Seq<Type>` は型の列を表します。負の位置は末尾から数えます。列の分割位置は両端に収め、有限列の範囲外の読み出しは `Undef` とします。長さを確定できない列の `size` を既知の整数定数として公開することはできません。添字には `Int`、既知のキーには `Str` を使います。

`singleton(T)` は項を一つだけ含む列です。`sequence(ArrayRef<T>)` は長さが不明な同種列です。

`map_types` は `Type -> Type` を受け取ります。例えば `map_types(ArrayRef, Items)` は上の有限列の各要素を `ArrayRef` で包みます。匿名の `def` や名前付きの静的関数も渡せます。

`without_effects<IO | State, State>` は `IO` です。エフェクトの演算は、型の和や積と独立に作用行の上で行います。`Rule` と `Goal` を返す関数の利用例は[規則の記述](../rules/providers.md)にあります。

組み込みの静的モジュールに対する `use` は、コード生成時に消去します。[静的な公開名だけを持つ独立した .pt](extensions.md#standalone-static-libraries) でも、静的な名前の読み込みはコンパイル時に完了します。解析対象に同名の `.pm` があれば、Perl 側の初期化を保ちます。

## 標準の演算

[Meta/Seq.pt](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Meta/Seq.pt) は列の取り出しと置換を定義します。両方の結果が必要なときは、同じ引数から組を返せます。

```kataron
def range($xs: Seq<Type>, $offset: Int, $count: Int): Seq<Type> {
    take(drop($xs, $offset), $count)
}
def replace($xs: Seq<Type>, $offset: Int, $count: Int, $new: Seq<Type>): Seq<Type> {
    my $left = take($xs, $offset);
    my $right = drop(drop($xs, $offset), $count);
    concat(concat($left, $new), $right)
}
```

内部の `intrinsic::lookup_field` と `intrinsic::lookup_index` は値の型と欠ける可能性を組で返します。`Meta::Type` の `read_slot` が後者に応じて `Undef` を加えます。任意キーと一般のハッシュ、長さ不明の列は欠ける可能性があります。有限列の範囲外では値の候補が `Never` なので読み出しは `Undef` です。宣言にないレコードのキーは従来どおりエラーです。利用者向けの操作は `field` と `at` です。

`Perl/Sequence.pt` は `append`、`prepend`、`splice_result`、`remove_first`、`remove_last` で更新後の列と戻り値、最小長をまとめて計算します。`Perl/Layout.pt` の `fixed` と `counted` は次のバイト位置と出力に必要な入力長を返します。これらの関数自体には、Perl の変数を更新したり証明を登録したりする権限がありません。

```mermaid
flowchart TD
  M["Meta の静的定義"] --> L["静的モジュールの名前解決"]
  O["Perl の静的定義"] --> L
  L --> F["検査済みの静的関数"]
  P["組み込み呼び出し規則"] --> A["引数の評価と観測"]
  A --> R["純粋な簡約"]
  F --> R
  R --> V["戻り値の型"]
  R --> W["規則が許可した書き戻し"]
```

静的関数の記法と簡約の範囲は[構文リファレンス](syntax.md#static-values)、Perl の文脈と書き戻しは[組み込み規則](perl-builtins.md)を参照してください。
