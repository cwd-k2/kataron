# Kataron 記法一覧

[設計方針](static-language-ja.md)に基づく、2026-12-28 時点の言語レビュー用草案。Kataron が追加・解釈する記法を対象とする。通常の Perl 文法は Perl に従う。各例は独立した断片であり、同じ名前を再利用している。第1〜3節で全体と名前、第4〜8節で型と関数、第9〜12節で作用・制約・証拠・クラス、第13〜15節で外部宣言・規則・文法を扱う。

| 表示 | 読み方 |
| --- | --- |
| **現行** | 現行の公開記法。条件や制限は[実行例付きの構文リファレンス](../reference/syntax.md)を参照 |
| **提案** | 移行後の記法。現行のチェッカーでの動作は保証しない |
| **検討中** | 意味や API の候補。予約語・組み込み名として確定していない |
| **移行** | 現在使える形式から新しい記法への対応 |

## 1. 全体像

**現行**　[日常の使い方](../guide-ja.md)では、自分の `.pt` を用意せずに始められる。次のように `.pl` や `.pm` に直接書ける。今後の静的定義にもこの原則を適用する。

```kataron
use Kataron;
def User: Type = +{ id: Int, name: Str };
sub user_id($user: User): Int { $user->{id} }
my $id = user_id(+{ id => 42, name => 'Lin' });
```

**提案**　以下は手元の Perl を変更せずに、公開契約と静的な演算を別々に書く場合の選択肢。ここでは `field` を、キーが存在しない可能性も含む**読み出しの型**を返すライブラリ関数と仮定する。公開名と未知キーの扱いは後述する。

```perl
# Local/Types.pt
package Local::Types;
use Kataron::Meta::Row qw(field);
our @EXPORT_OK = qw(Field);

def Field = field;
```

```perl
# Local/Record.pt
package Local::Record;
use Local::Types qw(Field);

sub get<R: Row>($record: +{ ..R }, $key: Str): Field<R, $key>;
```

```perl
# Local/Record.pm
package Local::Record;
use v5.40;

sub get($record, $key) {
    return $record->{$key};
}

1;
```

```perl
# app.pl
use v5.40;
use Local::Record ();

my $user = +{ id => 42, name => 'Lin' };
my $id = Local::Record::get($user, 'id');       # Int
my $name = Local::Record::get($user, 'name');   # Str
```

`R` は呼び出しで推論したフィールド列、`$key` は引数位置で観測した値を指す。`Field<R, $key>` と `field(R, $key)` は同じ静的な関数の適用に解決する。解析時に `get` を呼ばない。実行時に Perl が要求するモジュールは `Local::Record` だけである。

## 2. ファイル・宣言・公開範囲

| 場所 | 現行 | 提案 |
| --- | --- | --- |
| `.pl`、`.pm`、`.t`、`.psgi` | 素の Perl、インライン契約、実装 | 同じファイル内に静的関数も記述できる |
| `.pt` | 1パッケージ、リテラルのインポート・公開名、型別名、静的関数、証明、静的な `impl`、`Rule`、`Goal`、本体のない Perl 関数宣言など | 規則の定義を一般化する。実行可能な Perl 文は置かない |
| `package App::Types;`、`package App::Types { ... }` | Perl の所属パッケージ | 静的な名前の所属にも使う |
| `our @EXPORT = qw(Id);` | デフォルト公開名 | 静的モジュールにも使用 |
| `our @EXPORT_OK = qw(User Box);` | 明示選択できる名前 | 同上 |
| `use App::Types;`、`use App::Types qw(Box);`、`use App::Types ();` | 既定、選択、短い名前を導入しない形式 | 静的な依存は宣言を読み取る。名前衝突は診断する |
| `App::Types::Box<Int>` | 公開名の完全修飾 | 同じ。完全修飾だけではファイル探索の起点を増やさない |

**現行**　素の Perl の解析には `use Kataron` は不要。インライン記法を直接実行する場合の選択肢は以下のとおり。

| 導入 | 直接実行時の処理 |
| --- | --- |
| `use Kataron;` | 構文を有効にする。自動の型検査は行わない |
| `use Kataron ':check';` | 静的検査を要求する |
| `use Kataron ':runtime';` | 実行時契約、検証、辞書を有効にする |
| `use Kataron qw(:check :runtime);` | 両方を要求する |

**提案**　`use Kataron::Meta::Row qw(field);` は静的な名前を選ぶ。評価段階の切り替えは起きない。`.pt` だけを持つモジュールのインポートを Perl 実行時に残さない。通常の Perl の `use` は引き続き Perl のコンパイル時にモジュールを読み込む。静的な名前と実行時の名前が混在する場合の扱いは第15節を参照。

## 3. 記号と名前

宣言キーワードは `def`、`impl`、`where`。既存の `my`、`sub`、`method`、`package`、`class`、`use` の役割を保つ。大文字・小文字による暗黙の変換はしない。

| 記号 | 意味と例 |
| --- | --- |
| `:`、`::` | 分類・結果の注釈 `$x: T`、修飾 `App::User` |
| `=`、`=>` | 定義・初期化・既定値、Perl のキーと値・分岐の対 |
| `<...>` | パラメータ束縛 `<T: Type>`、静的適用 `Box<Int>` |
| `(...)` | 仮引数、実引数、グループ化、Perl のリスト |
| `[...]` | シグネチャの効果上限 `[IO]`、Perl 式の配列参照 `[1, 2]` |
| `->` | 分類の矢印、Perl の関数参照の呼び出しや逆参照 |
| `+{ ... }` | レコード型 `+{ id: Int }`、HashRef 値 `+{ id => 1 }`。空でも `+{}` |
| `{ ... }` | 本体、パッケージの内部構造、精緻化条件 |
| `?`、`..R` | キーの省略可能性、残りのフィールド列 |
| <code>&#124;</code>、`&`、`-` | 型・命題・作用に応じた演算。差集合は現行では作用に使用 |
| `$_` | 精緻化では直近の検査対象。通常の式では Perl の既定変数 |
| `$x`、`@xs`、`%xs`、`\&f` | スカラー、配列、ハッシュ、実行時関数への参照 |

## 4. 値、コンテナ、参照、リスト

**現行**

| 分類・型 | 対象 |
| --- | --- |
| `Int`、`Num`、`Str`、`Bool` | 整数、数、文字列、真偽値。`Int` は `Num` に含まれる |
| `Undef`、`Any`、`Never`、`Void` | 未定義値、値の上限、正常な結果なし、結果を捨てる戻り位置 |
| `Array<T>`、`Hash<T>` | 配列・ハッシュの格納形式 |
| `ArrayRef<T>`、`HashRef<T>`、`ScalarRef<T>` | 1スカラーに収まる参照 |
| `Tuple<A, B>`、`TupleRef<A, B>` | 位置別のリスト・配列、固定長の配列参照 |
| `IO::Handle`、`DirHandle`、`ValidationError` | 標準ライブラリが公開する名目的な型 |
| `Unchecked` | 検査できなかったという診断上の状態。注釈で保証を与える型には使えない |

```kataron
use v5.40;
use Kataron;
my $n: Int = 42;
my $s: Str = '42';
my $ready: Bool = true;
my $none: Undef = undef;
my $id: Int | Str = $n;
my $p: ScalarRef<Int> = \$n;
my @xs: Array<Int> = (1, 2);
my %scores: Hash<Int> = (Lin => 100);
my $xs: ArrayRef<Int> = [1, 2];
my $scores: HashRef<Int> = +{ Lin => 100 };

sub entry(): Tuple<Int, Str> { return (42, 'Lin') }
my @pair: Tuple<Int, Str> = entry();
my $pair: TupleRef<Int, Str> = [entry()];
my ($a, $b) = @pair;
my ($code: Int, $name: Str) = entry();
my ($i, $label): Tuple<Int, Str> = $pair->@*;
my (undef, $second) = entry();
my ($first, @tail) = (42, 'Lin', true);
```

`@pair` のスカラー読み出しは長さになる。リスト結果を一つの値として保持するときは参照にする。リスト代入は余りを捨て、不足は `undef` で埋める。書き換え可能な同一の参照を別の型で見る場合、読み書きの両方向で格納型を守る。例えば共有中の `ArrayRef<Int>` を `ArrayRef<Num>` として書き換えると小数を格納できてしまう。

## 5. レコード、Row、精緻化

**現行**

```kataron
use Kataron;
def Positive: Type = Int { $_ > 0 };
def NonEmpty: Type = Str { length($_) > 0 };
def Range: Type = +{ min: Int, max: Int } { $_->{min} <= $_->{max} };
def Named: Type = +{ name: NonEmpty };
def User: Type = Named & +{ id: Int, email?: Str, nickname: Str | Undef };
def WithName<R: Row>: Type = +{ name: NonEmpty, ..R };

sub rename_user<R: Row>($u: WithName<R>, $name: NonEmpty): WithName<R> {
    +{ %$u, name => $name }
}
```

| フィールド | 欠落 | 明示的な `undef` |
| --- | --- | --- |
| `x: Str` | 不可 | 不可 |
| `x?: Str` | 可 | 不可 |
| <code>x: Str &#124; Undef</code> | 不可 | 可 |
| <code>x?: Str &#124; Undef</code> | 可 | 可 |

`exists $u->{x}` は存在、`defined $u->{x}` は値の定義性を調べる。`+{ client.version: Str }` のドットはキーの一部であり、`$u->{'client.version'}` で読む。`$u->@{qw(id name)}` はハッシュスライス。`ArrayRef<Int { $_ > 0 }>` は各要素を、`ArrayRef<Int> { scalar @$_ > 0 }` は参照全体を制約する。

**提案**　`Field<R, $key>` はキーが既知なら対応する読み出し型に簡約する。閉じたレコードで候補が複数なら値型の和をとり、欠落し得る場合に限り `Undef` を加える。開いた末尾に未知のキーがある場合は、既知のフィールドだけで結果を決めない。引数の再代入前後で記号を分ける。

## 6. 関数、メソッド、ジェネリクス

**現行**

```kataron
use Kataron;
sub identity<T: Type>($x: T): T { $x }
sub greet($name: Str = 'World'): Str { "Hello, $name" }
def Endo<T: Type>: Type = [Pure](T) -> T;
def Identity: Type = <T: Type>[Pure](T) -> T;

my $id: Identity = \&identity;
my $other: Identity = sub<T: Type>($x: T): T { $x };
my $a = $id->(42);
my $b = $id->('Lin');

sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B {
    $f->($x)
}
```

- 呼び出しごとに型引数を推論する。`Endo<Int>` は引数型を固定し、`Identity` は各呼び出しで選べる。戻り値だけが同じでも `(Int) -> Str` と `[Pure](Int) -> Str` の保証は異なる。
- 名前付き `sub f(...)`、匿名 `sub (...)`、名前付き関数の参照 `\&f`、コード参照の適用 `$f->(...)`、メソッド呼び出し `$obj->m(...)` は Perl の呼び出し規約に従う。
- 既定値を持つ引数は省略できる。`Str | Undef` だけでは省略できない。通常の Perl の `@_`、`shift`、未注釈の引数も解析対象になる。
- `sub id<T: Type>($x: T): T` は `T` に応じて値引数と結果の型が変わる。明示適用 `id<Int>(42)` は検討中。`id(42)` は現行。異なる引数群は結合しない。

## 7. 型・Kind・宇宙

| 分類 | 現行の例 | 意味 |
| --- | --- | --- |
| `Type` | `Int`、`T: Type` | 値の型 |
| `Row` | `R: Row`、`..R` | フィールド列 |
| `Effect` | `E: Effect`、`IO` | 追跡する作用の集合 |
| `Prop` | `P: Prop`、`IsSubtype<Int, Num>` | 命題。証明は命題を分類として持つ |
| `Kind` | `def Numeric: Kind = Type { IsSubtype<$_, Num> };` | パラメータに使う分類の制約 |
| `Type -> Type` | `ArrayRef`、`Box` | 単項の型構築子・型演算 |
| `(Type, Type) -> Type` | `Pair` | 二引数の型構築子・型演算 |
| `Int -> Prop` | `IsPositive` | 値に関する述語 |

**提案**　関数分類を共通化し、`(Row, Str) -> Type`、`(Type -> Type, Type) -> Type` も許す。分類、評価段階、暗黙引数、消去、簡約可能性、単射性は独立に扱う。宇宙レベルは内部で管理し、`Type : Type` を仮定しない。利用者が宇宙レベルを書く構文は未決定。

**一部実装済み**　静的関数で旧 DSL の `Index`、`Key` はそれぞれ `Int`、`Str` に移行した。整数は未知の値を区別し、文字列キーには既知の値を要求する。`Fact<Int>` などの表記は候補。`Unknown` に相当する情報不足と、値 `undef`、解析上の `Unchecked` を区別する。`Seq<Type>` は有限列と長さ未知の反復を扱うライブラリ表現で、Perl の配列型 `Array<T>` と区別する。

## 8. 静的な定義、関数、適用

**現行**　名前付きの型別名・述語・高階適用が使える。高階型引数には分類が一致する制約なしの構築子と静的関数を渡せる。静的な値を扱う関数は[関数を受け取り、返すこともできる](../reference/syntax.md#higher-order-static-values)。

```kataron
use Kataron;
def Box<T: Type>: Type = +{ value: T };
def Twice<F: Type -> Type, T: Type>: Type = F<F<T>>;
def Nested: Type = Twice<Box, Int>;
def Matrix: Type = Twice<ArrayRef, Num>;
def IsPositive($n: Int): Prop = $n > 0;
def p: IsPositive(42) = auto_prove();
```

### 静的関数の定義

**一部実装済み**　型を返す関数について、以下の4形式、型関数の別名、型を受け取る高階引数、局所の不変な `my` と末尾の `return` を実装した。[現行の範囲](../reference/syntax.md#type-functions)はインライン定義と `.pt` で共通。整数演算と条件分岐も[実装済み](../reference/syntax.md#static-values)。引数の分類省略は引き続き提案である。

基本形は `def 名前: 分類 = 式;`。分類を一意に推論できれば省略できる。次の4行は同じ静的関数を表す別々の書き方である。

```perl
def optional: Type -> Type = def ($t: Type): Type { $t | Undef };
def optional = def ($t: Type): Type { $t | Undef };
def optional($t: Type): Type = $t | Undef;
def optional($t: Type): Type { return $t | Undef; }
```

```perl
def Optional<T: Type> = T | Undef;
def Maybe = optional;
def twice($f: Type -> Type, $t: Type): Type {
    my $once = $f->($t);
    return $f->($once);
}

def A = twice(ArrayRef, Int);
def B = twice(optional, Int);
def C = Twice<Maybe, Int>;
def N = 42;
```

`A` は `ArrayRef<ArrayRef<Int>>`、`B` と上の `Twice` を使った `C` は `Int | Undef`。引数の分類を満たせば構築子も演算も渡せる。`F<A> = F<B>` から `A = B` を得るには別の根拠が要る。例えば `def Drop<T: Type> = Str;` は入力を捨てる。

| 位置 | 提案する解釈 |
| --- | --- |
| `field` | 静的な定義の参照。引数なしの呼び出しとは区別する |
| `field(R, $key)` | 静的な式中で静的関数に明示引数を渡す |
| `def Field = field;`、`Field<R, $key>` | 同じ項への別名と、その静的適用。名前に応じた変換や自動登録はない |
| `$f->($t)` | 静的本体では静的関数値を適用する。Perl 本体ではコード参照を呼ぶ |
| `\&field` | Perl の関数への参照。これに別名を付けても型演算にはならない |
| `Box<Int>` と `Box(42)` | 同名の静的な型と Perl のコンストラクタが共存できる。静的な位置と Perl 式の位置で名前を解決する |

**提案**　局所定義はその位置で見えているパラメータを参照できる。次の `Items` は関数外から参照できない。

```perl
sub singleton<T: Type>($x: T): ArrayRef<T> {
    def Items = ArrayRef<T>;
    my $items: Items = [$x];
    return $items;
}
```

| 境界の例 | 提案する結果 |
| --- | --- |
| `def twice_n($n: Int): Int = $n * 2;` と `def N = twice_n(21);` | 静的整数演算の範囲で `42` に簡約する |
| `sub double[Pure]($n: Int): Int { $n * 2 }` と `my $n = double(21);` | 戻り値を `Int` と推論し、Perl が呼び出す |
| 同じ `sub` に対する `def N = double(21);` | 実行時関数への静的な適用を診断する |
| `my $n = twice_n(21);` | 静的な定義だけでは Perl の関数が存在しない |
| `def Field = \&field;` | Perl のコード参照を静的な型演算に変換しない。第1節の `def Field = field;` は静的な名前同士の別名 |

**提案する最初の範囲**　静的関数はリテラル、定義・引数の参照、静的な適用、型・命題・作用の演算、不変な局所 `my`、`return`、末尾式を使う。静的な条件分岐は条件が判定できる範囲から始める。一般のループ、再代入、無制限再帰、Magic、暗黙の数値変換、外部 IO は含めない。評価不能な呼び出しを Perl に渡して続行しない。

### 引数と適用の書き分け

**提案**　複数の表記を認め、同じ静的な項・同じ引数群・同じ分類に解決したものには同じ規則を適用する。高階引数の利用者は渡された関数の宣言を読み直す必要がない。

| 場面 | 標準例 | 同じ意味を許す表記 |
| --- | --- | --- |
| 型構築子の適用 | `Optional<Int>` | `Optional(Int)` |
| 型演算の適用 | `field(R, $key)` | `field<R, $key>` |
| 静的な値演算 | `double(21)` | `double<21>` |
| 匿名の型演算 | `def ($t: Type) { +{ value: $t } }` | `def<T: Type> { +{ value: T } }` |
| 仮引数の型を一意に推論できる場合 | `def ($n: Int) { $n * 2 }` | `def ($n) { $n * 2 }` |

`T` と `$t` はそれぞれ導入した綴りで参照する。シジルは分類を決めない。丸括弧での `def optional(T: Type) = ...;` も同じ原則で扱う。裸の静的名は `F<T>` または `F(T)`、関数値を束縛したスカラーは `$f->($t)` と書く。

```perl
def twice($f: Type -> Type, $t: Type): Type {
    return $f->($f->($t));
}

def A = twice(def<T: Type> { +{ value: T } }, Int);
def B = twice(def ($t: Type) { +{ value: $t } }, Int);
```

両方とも `+{ value: +{ value: Int } }` に簡約する。引数群の境界は保つ。`f(R, K)` と `f<R, K>` は一群、`f<R>(K)` は二群である。後続の引数が先行する引数に依存できるため、二群を自動的に一群へ平坦化しない。値 `N` とゼロ引数の適用 `n()` も区別する。対象は静的な文脈に限り、Perl の比較演算子や呼び出し規則には介入しない。

**移行**　既存の匿名 `def` の二形式を保ち、静的な証明ラムダにも広げる。匿名 `sub` は実行時の関数に使う。

| 現行 | 提案 |
| --- | --- |
| `def Wrap: Type -> Type = def<T: Type> { +{ value: T } };` | `def Wrap<T: Type> = +{ value: T };` |
| `def IsEven: Int -> Prop = def ($n: Int) { $n % 2 == 0 };` | `def IsEven($n: Int): Prop = $n % 2 == 0;` |
| `Twice<def<T: Type> { +{ value: T } }, Int>` | そのまま使用可能。丸括弧でも `Twice<def ($t: Type) { +{ value: $t } }, Int>` と書ける |

## 9. エフェクト、制約付きの分類

**現行**

```kataron
use Kataron;
def Network: Effect = axiom();
def FileRead: Effect = axiom();
def External: Effect = FileRead | Network;
def Local: Effect = External - Network;
def IsOffline<E: Effect>: Prop = IsDisjoint<E, Network>;
def Offline: Kind = Effect { IsOffline<$_> };
def Numeric: Kind = Type { IsSubtype<$_, Num> };

sub report[IO]($n: Int): Int { say $n; $n }
sub checked[Pure]($x: Int): Int { $x * 2 }
sub logged<T: Type, E: Effect>[E | IO]($f: [E]() -> T): T {
    say 'calling';
    $f->()
}
```

| 式 | 意味 |
| --- | --- |
| `[Pure]`、`[AnyEffect]` | 追跡対象の作用なし、上限なし |
| `[IO]`、`[State]`、`[Exn]` | 入出力、外部に見える更新、脱出する例外などの上限 |
| <code>[E &#124; F]</code>、`[E & F]`、`[E - F]` | 和、共通部分、差。差を書いても例外の捕捉は起きない |
| `E: Offline & ReadOnly` | 定義済みの複数の分類制約を同時に要求する |
| `[Pure](Str) -> ([IO](Str) -> Void)` | クロージャの作成と呼び出しの作用を分ける |
| `def Decidable: Kind = Prop { IsDecidable<$_> };` | 命題を制約する分類の例。条件には利用可能な根拠が必要 |

本体がある場合、効果注釈の省略は推論を要求する。本体がない場合は純粋性を保証しない。静的な関数の呼び出し権限は `[Pure]` から導けない。

## 10. 前提、戻り値の契約、証拠

**現行**

```kataron
use Kataron;
sub maximum($x: Int, $y: Int): (Int { $_ >= $x && $_ >= $y }) {
    $x >= $y ? $x : $y
}
sub clamp($x: Int, $min: Int, $max: Int): (Int { $min <= $_ && $_ <= $max })
    where $min <= $max
{
    return $min if $x < $min;
    return $max if $x > $max;
    return $x;
}

where<T: Type> (IsSubtype<T, Num>) {
    def Vector: Type = ArrayRef<T>;
    sub twice($x: T): Num { $x + $x }
}
```

戻り値の精緻化には丸括弧を使って本体との境界を示す。呼び出し側は前提、実装側は正常終了ごとの結果を保証する。前置の `where<T: Type> (P) { ... }` は束縛と前提を共有し、入れ子では前提を累積する。式形式の宣言には `= e where P;` と後置する。

```kataron
use Kataron;
def Serializable: Type -> Prop = axiom();
impl Serializable<Int> = axiom();
impl<T: Type> Serializable<ArrayRef<T>> = axiom() where Serializable<T>;
def nested: Serializable<ArrayRef<Int>> = auto_prove();
def positive: IsSubtype<Int, Num> = auto_prove();
impl IsSubtype<Int, Num> = positive;
def identity_proof<P: Prop>: (P) -> P = def ($p) { $p };
```

| 記法 | 役割 |
| --- | --- |
| `IsSubtype<A, B>`、`IsSubset<E, F>` | 型の包含、作用の包含 |
| `IsEqual<A, B>`、`IsDisjoint<A, B>` | 等価性、交わりのなさ。作用の非交差も扱える |
| `IsInhabited<T>`、`IsDecidable<P>` | 居住性、決定可能性を述べる名前。自動証明できる範囲は規則に依存する |
| `P & Q`、<code>P &#124; Q</code>、`Implies<P, Q>` | 連言、選言、含意。証明関数の位置では `(P) -> Q` |
| `def p: P = e;`、`impl P = p;` | 証拠に名前を付ける、検査済みの証拠を暗黙の探索へ登録する |
| `axiom()` | 原始的なラベルや仮定を明示的に信頼する |
| `auto_prove()`、`auto_prove<P>()` | 期待する命題または明示した命題の証拠を要求する |
| `def ($p) { $p }` | 証明位置では制限された証明ラムダ。任意の Perl コードは根拠にならない |

**移行**　証明ラムダは匿名 `def` に移行済み。第11節の辞書メソッドの `sub` はそのまま使う。命題を引数にとる証明は次の両形式で記述できる。

```perl
def identity_proof<P: Prop>: (P) -> P = def ($p) { $p };
def identity_proof<P: Prop>($p: P): P { $p }
```

## 11. 辞書、検証、分岐

**現行**

```kataron
use Kataron;
def Show<T: Type>: Type = +{ display: [Pure](T) -> Str };
impl Show<Int> = +{ display => sub ($n: Int): Str { "n=$n" } };
my $printer = resolve<Show<Int>>();
say $printer->{display}->(42);
```

辞書は呼び出せるメソッドを提供する。静的検査時にはその契約を調べる。メソッド本体は実行時に Perl が呼ぶ。命題の証明だけから実行可能なメソッドは得られない。辞書がない場合や一意でない場合は解決を拒否する。

| 操作 | 意味 |
| --- | --- |
| `decide(IsPort($n))` | 判定可能な述語を実行し、成功した分岐に事実を追加する |
| `validate<Port>($n)` | その場の `Ok`・`Err` を使い `Result<Port, ValidationError>` を構築する |
| `resolve<Show<Int>>()` | 規則から一意な辞書を得る |
| `match($v, Some => sub ($x) { $x->value }, None => sub ($x) { 0 })` | 名目的な和の全分岐を検査する。ハンドラにはオブジェクト全体を渡す |

直接実行で `validate` と `resolve` を呼ぶ場合は `:runtime` が必要。判定した値への書き込みや別名からの更新後には、その値についての古い証拠を使わない。

## 12. パッケージ、名目的な型、クラス

**現行**

```kataron
use Kataron;
package Some {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Some<T: Type>($v: T): Some<T> { bless +{ value => $v }, 'Some' }
package None {
    def __PACKAGE__: Type;
}
sub None(): None { bless +{}, 'None' }
def Option<T: Type>: Type = Some<T> | None;
my $v: Option<Int> = Some(42);
```

| 形式 | 意味 |
| --- | --- |
| `def Id: Type = Int;` | 透過的な別名。固有の同一性は増えない |
| `def __PACKAGE__: Type;` | 現パッケージの不透明なインスタンス型 |
| `def __PACKAGE__<T: Type>: Type { value: T }` | 内部構造付きの名目的な型。波括弧は宣言の本体 |
| `def __PACKAGE__<T: Type>: Type { readonly [Str]: T }` | `.pt` の読み出し契約。存在するキーの値は `T`、通常の読み出しは <code>T &#124; Undef</code>。内部構造との併記は不可 |
| `sub copy($self): __CLASS__ { ... }` | 継承時に受信側のクラスを保つ。`__PACKAGE__` は宣言元 |
| `class App::Item { ... }`、`field $id :param :reader;`、`method id(): Int { ... }` | Perl のクラス、フィールド、暗黙の受信側を持つメソッド。型付きフィールドは `field $id: Int :param :reader;` |
| `$x isa App::Item` | 絞り込み。残りの候補や未処理の分岐を追跡する |

`Option<T>`、`Result<T, E>`、再帰的な `Tree<T>` は利用者が定義できる例。型宣言だけではコンストラクタは生成されない。Moo や Mouse の `has`、`extends`、`with` は各モジュールの Perl API である。

## 13. 外部宣言と Perl の組み込み

**現行**　`.pt` に書く本体なしの宣言例。省略可能な末尾引数の `= undef` は省略の印であり、値 `undef` を渡せるかは引数型で決まる。可変長の末尾引数 `@values: Any` は各要素の型を指定する。

```perl
package Local::Reader;

sub new($class: Str): __CLASS__;
sub get($self: __PACKAGE__, $key: Str, $fallback: Str = undef): Str;
sub read[IO](): Context<Str | Undef, Array<Str>>;
```

`Context<S, L>` は外部宣言の結果全体に限る。スカラー文脈では `S`、リスト文脈では `L` を選ぶ。後者は `Array<T>` か `Tuple<...>`。void 文脈でも作用は残る。外部宣言の `Interpolated` は文字列化可能性を要求する引数専用の契約である。

次は[現行の標準ライブラリ](../reference/perl-builtins.md)からの抜粋。標準で提供する名前と個々のシグネチャは [7分野の宣言ファイル](https://github.com/cwd-k2/kataron/tree/main/ext/stdlib/Kataron/Perl)が正本となる。

```perl
sub say[IO](@values: Any): Bool;
sub splice[State]($array: Any, $offset: Any = undef, $length: Any = undef, @items: Any): Context<Any, Array<Any>>;
sub unpack[Pure]($format: Any, $bytes: Any = undef): Context<Any, Array<Any>>;
sub dump[IO | Exn]($label: Any = undef): Never;
sub lock[State | Exn]($target: Any): Any;
```

| 対象 | 宣言に加えて規則で表現する情報 |
| --- | --- |
| `say`、`print` | 出力先、既定の `$_`、リストの評価、出力まで到達するか |
| `splice` | 対象の場所、削除列と更新列、スカラー文脈での最後の値 |
| `unpack` | 書式、入力のバイト数、生成する列、スカラー文脈での先頭 |
| `stat`、`lstat` | スカラーでは `Bool`、リストでは13項目の宣言。成功経路と `_` による再利用 |
| `dump` | ラベル、組み込みへの名前解決、後続経路の終了 |
| `lock` | 対象の場所、書き込みについて保守的に扱う範囲 |

## 14. 規則・拡張の移行

**実装済みの範囲**　静的な `Rule` と `Goal` でプロジェクトの規則と証明義務を記述できる。組み込みとプロジェクトの規則はリテラル構文を共有する。登録用の Perl DSL は撤去した。[規則の記法と例](../rules/providers.md)を参照する。

**提案**　まず結果だけで表現できる規則を関数の戻り値へ置く。単に演算を定義しただけでは Perl 関数を変更しない。

```perl
package Local::Collection;
use Kataron::Meta::Type qw(Optional);

def Item<T: Type> = Optional<T>;
sub first<T: Type>($xs: ArrayRef<T>): Item<T>;
```

`first` の結果が要素型と `Undef` の和になることは、この宣言だけで表せる。位置ごとの精度や引数の破壊的更新には追加の規則が要る。例えば `splice` 用に正規化済みの区間を置換する演算は次のように書ける。

```perl
def replace(
    $xs: Seq<Type>, $offset: Int, $count: Int, $new: Seq<Type>
): Seq<Type> {
    my $left = take($xs, $offset);
    my $right = drop(drop($xs, $offset), $count);
    return concat(concat($left, $new), $right);
}
```

`take`、`drop`、`concat` は `Kataron::Meta::Seq` で提供する。この関数は更新後の列だけを計算する。引数の評価順、負の長さ、省略、対象への書き戻し、削除列の返却は呼び出し規則で扱う。

| 移行元 | 移行先 |
| --- | --- |
| `operator 'item', ...` | `def item(...): ...` |
| `result 'get', ...`、`result_for ...` | `.pt` の結果式、必要なら文脈を伴う追加規則 |
| `add_effect` | `def Network: Effect = axiom();` など、作用の定義 |
| `add_fact`、`add_rule`、`add_goal` | 表現できる範囲は命題・`impl`・`where`・証明義務。呼び出し位置の観測と更新の API は検討中 |
| `BEGIN { def $name: Type = $base; }` | 既存の動的生成は明示的な `materialize` の対象。通常の静的定義には不要 |

現行の `def $name` は名前を生成する構文であり、実行時の不変変数の導入には流用しない。移行後の記法は[型演算](../reference/type-operators.md)と[規則のリファレンス](../rules/providers.md)を参照する。

## 15. 文法の骨格と未決事項

**提案**　以下はレビュー用の生成規則。通常の Perl 式、文字列や演算子の全字句規則は省略する。角括弧などの引用符付き記号はソース上の文字、引用符外の `?` と `*` は省略可能と反復を表す。

```text
definition  = "def" name binders? staticArgs? annotation? "=" term premises? ";"
            | "def" name staticParams annotation? premises? staticBody
packageType = "def" "__PACKAGE__" binders? ":" "Type" (";" | layout)
instance    = "impl" binders? target "=" term premises? ";"
group       = "where" binders? "(" goals ")" block
premises    = "where" goals
binders     = "<" binder ("," binder)* ">"
binder      = name ":" classification
staticParam = (name | scalar) annotation?
staticArgs  = "(" (staticParam ("," staticParam)* ","?)? ")"
params      = "(" parameters? ")"
annotation  = ":" classification
effects     = "[" effectExpr "]"
runtime     = ("sub" | "method") name binders? effects? params annotation? premises? perlBody
interface   = "sub" name binders? effects? params annotation premises? ";"
staticParams = binders staticArgs? | staticArgs
staticFn    = "def" staticParams annotation? staticBody
runtimeFn   = "sub" binders? effects? params annotation? perlBody
callback    = binders? effects? "(" inputs? ")" "->" result
record      = "+{" fields? "}"
field       = key "?"? ":" type
rowTail     = ".." name
refinement  = type "{" condition "}"
staticGroup = "<" arguments ">" | "(" arguments? ")"
application = name staticGroup staticGroup* | scalar "->" "(" arguments? ")"
```

引数群を持つ関数定義の `:` は結果の分類を指定する。引数なしの `def N = 42;` は値、`def n(): Int = 42;` はゼロ引数の関数。後者は `n()` で適用する。静的な関数宣言だけを許すかは下表の検討対象とする。

| 検討中の事項 | 現時点の推奨 |
| --- | --- |
| `def f(...): T;` のような本体なしの静的宣言 | 不透明な宣言と簡約可能な定義を区別する。宣言だけから計算結果を仮定しない |
| `use` で静的名と実行時名が混在する場合 | 静的な名前だけを Perl の import から除く。任意の import 副作用に依存するケースでは明示的な分離を優先する |
| `Seq`、既知性、フィールド欠落 | 具体的なデータ型と公開名を標準ライブラリで決める。宣言された型と読み出し結果を区別する |
| 複数の引数群と高階適用 | 暗黙引数の推論、明示適用、部分適用の境界を別々に検証する |
| 呼び出し規則の登録と権限 | 観測、結果の計算、作用、書き戻しの許可を分離する。登録方法を確定するまで専用キーワードを追加しない |

ここで挙げた未決事項には、現行の記法に見せかけた仮の予約語を割り当てない。実装時には[現行の文法](../reference/typing.md)と実行可能な例を同時に更新する。
