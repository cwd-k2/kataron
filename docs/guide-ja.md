# 型で何をしたいかから選ぶ

既存の Perl で最初に困った箇所を一つ選びます。たとえば「取り寄せ待ちを在庫ゼロと混同した」「商品コードと顧客コードを逆に渡した」「エラー時にも注文を書き込んだ」では、それぞれ役に立つ型が違います。

| 防ぎたい失敗 | 使う機能 | 動く例 |
| --- | --- | --- |
| 既存 API の呼び出し間違い | 隣に置く `.pt`、関数単位の strict | [最初の一関数](try-ja.md) |
| 既存の引数・戻り値検査を移す際の挙動の変化 | Type::Tiny の制約と実行時契約の併用 | [Data::Validator と Function::Return からの移行](https://github.com/cwd-k2/kataron/tree/main/example/migration) |
| ゼロと欠損の混同 | `T \| Undef`、`defined`、`//` | [ログの応答サイズ](https://github.com/cwd-k2/kataron/tree/main/example/tools/access) |
| 項目の欠落や綴り間違い | レコード、必須・省略可能なフィールド | [請求と入金の照合](https://github.com/cwd-k2/kataron/tree/main/example/tools/reconcile) |
| 同じ表現の ID の取り違え | パッケージごとの名目的な型 | [result.pl](https://github.com/cwd-k2/kataron/blob/main/example/result.pl) |
| 成功・失敗の組み合わせ漏れ | 代数的データ型（ADT）、和型、`match` | [補充の判断](https://github.com/cwd-k2/kataron/blob/main/example/depot/lib/Depot/Stock/Allocation.pm) |
| 操作の途中で要素型を失う | 型引数とコールバック | [generics.pl](https://github.com/cwd-k2/kataron/blob/main/example/generics.pl) |
| 再帰データを深さごとに分岐する | 再帰的な和型と畳み込み | [fold.pl](https://github.com/cwd-k2/kataron/blob/main/example/fold.pl) |
| 計算処理に I/O が混ざる | `[Pure]` とエフェクト多相 | [効果の伝播](reference/effects.md) |
| バイナリの読み取り不足 | 長さの絞り込み、`unpack`、`ref` | [PNG の画素数検査](https://github.com/cwd-k2/kataron/tree/main/example/tools/png) |
| 外部から壊れた値が入る | 検証・絞り込み・実行時契約 | [制約と証明](reference/constraints.md) |

## .pt を書かずに始める

**日常の解析・型注釈に、自分で用意する `.pt` は不要です。** 次の2例は同じ `label.pl` の変更前と変更後です。どちらも `kataron check --strict --types label.pl` で確認できます。

まず普通の Perl を解析します。戻り値と `$text` は `Str` と推論できます。補間しているだけでは、引数を整数に限定する意図は伝わりません。

```kataron
use v5.40;
sub label($project, $id) { "$project-$id" }
my $text = label('job', 42);
say $text;
```

次に、同じファイルに必要な契約を書きます。第2引数の `42` を `'oops'` に替えると `TypeMismatch` が出ます。実行するときは `kataron run label.pl`、または拡張を導入して `perl label.pl` を使います。

```kataron
use v5.40;
use Kataron;
def TicketId: Type = Int;
sub label($project: Str, $id: TicketId): Str { "$project-$id" }
my $text = label('job', 42);
say $text;
```

モジュールに分割しても契約を別ファイルに転記する必要はありません。次の2ファイルだけを置いたディレクトリで `kataron check --strict --types --root .` を実行すると、呼び出し元にも契約が適用されます。

```perl
# lib/Ticket.pm
package Ticket;
use v5.40;
use Kataron;
def TicketId: Type = Int;
sub label($project: Str, $id: TicketId): Str { "$project-$id" }
1;
```

```perl
# app.pl
use v5.40;
use Ticket ();
my $text = Ticket::label('job', 42);
say $text;
```

実装を解析に含められない外部ライブラリや、ソースに手を入れずに契約を足したい場合には [別添の `.pt` を使う例](try-ja.md) が役立ちます。解析対象にも既知の宣言にも情報がなければ、推論結果に `Unchecked` が残ることがあります。

## 試し方

[手元のデータで試す](https://github.com/cwd-k2/kataron/tree/main/example/tools) には Git の差分、Plack のアクセスログ、PNG、請求と入金の TSV を使う手順があります。実際にコードを壊して、どの診断が出るか確認できます。

静的検査には CLI だけを使えます。以下のコードはそれぞれ独立した例です。既存コードへの導入は [日本語の導入手順](try-ja.md) から始められます。型注釈付きの例を通常の Perl で動かす場合は、Perl 5.40 以降で同じインタープリター向けに拡張をビルドします。

```sh
kataron check --strict --types example/result.pl
(cd perl && perl Makefile.PL && make)
perl -Mblib=perl example/result.pl
```

## 1. 在庫ゼロと欠損を分ける

```kataron
use v5.40;
use Kataron;
def Stock: Type = +{ sku: Str, units: Int | Undef, note?: Str };
sub display[Pure]($item: Stock): Str {
    my $units = $item->{units};
    return 'pending' unless defined $units;
    return "$units";
}
say display(+{ sku => 'PEN', units => 0 });
say display(+{ sku => 'PEN', units => undef });
```

出力は `0` と `pending` です。`units` は常に必要で、値には `undef` を許します。`note?` はキーを省略できます。`units` を削ると必須項目の欠落です。`||` で代替値を選ぶとゼロも置き換わるので注意してください。

## 2. 状態ごとに必要な情報を変える

出荷できるなら個数、出荷できないなら理由が必要です。両方を省略可能にすると、どちらもない状態まで表現できます。各状態を独立したパッケージにし、それらの和を一つの型として扱います。

```kataron
use v5.40;
use Kataron;

package Stock::Ready {
    def __PACKAGE__: Type { units: Int }
    sub units($self): Int { $self->{units} }
}
package Stock::Blocked {
    def __PACKAGE__: Type { reason: Str }
    sub reason($self): Str { $self->{reason} }
}
def Availability: Type = Stock::Ready | Stock::Blocked;

sub availability($n: Int): Availability {
    if ($n > 0) { return bless +{ units => $n }, 'Stock::Ready'; }
    return bless +{ reason => 'empty' }, 'Stock::Blocked';
}
sub render($r: Availability): Str {
    return match($r,
        'Stock::Ready' => sub ($x) { 'ready ' . $x->units },
        'Stock::Blocked' => sub ($x) { $x->reason },
    );
}
say render(availability(2));
say render(availability(0));
```

出力は `ready 2` と `empty` です。各パッケージが持つフィールドの組が直積、どのパッケージかという選択が直和です。`__PACKAGE__` は定義中のパッケージを指します。実行時の値は通常の Perl のオブジェクトです。

**試す変更**　`'Stock::Blocked' => sub ...` の行を消して strict 検査を繰り返してください。`NonExhaustive` が出ます。復元してから、最初の分岐で `reason` を呼んでみてください。そこで使えるメソッドは `Stock::Ready` のものです。

分岐には通常の Perl の [`isa`](https://github.com/cwd-k2/kataron/blob/main/example/result.pl) も使えます。`isa` は継承関係も考慮します。[`match`](https://github.com/cwd-k2/kataron/blob/main/example/generics.pl) はパッケージ名の完全一致で分岐し、ハンドラーにオブジェクト全体を渡します。

未知の外部オブジェクトを受け付ける箇所では、和型の前提を先に確認します。Perl 自体は他のコードによる `bless` やハッシュの直接変更を禁止しません。`use Kataron;` の有効な範囲では `match(...)` と `decide(...)` は組み込み操作です。既存の同名関数は `MyApp::decide(...)` のように修飾します。

## 3. 共通の処理で型と副作用を保つ

```kataron
use v5.40;
use Kataron;
sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B {
    $f->($x)
}
sub twice[Pure]($x: Int): Int { $x + $x }
my $answer: Int = apply(21, \&twice);
say $answer;
```

出力は `42` です。`A` は入力、`B` は出力、`E` は渡した処理の効果です。`twice` に `say $x;` を足すと純粋性の契約に違反します。記録が必要なら、計算の結果を受け取る側に置く方法があります。

一般の `Result<T, E>` は成功値と失敗値を別々に指定できます。[実装例](https://github.com/cwd-k2/kataron/blob/main/example/generics.pl) の `Ok<T>` と `Err<E>` は上の二つの状態に型引数を持たせたものです。例外を投げる API を包む場合、例外をどこで捕捉して失敗値に変えるかも決めてください。和型だけで例外が捕捉されることはありません。

## 4. 既存システムに広げる

1. まず `kataron check --types --root .` で現状を確認し、未検証の呼び出しを一つ選びます。
2. 入出力と失敗時の動作を実装・テストで確認し、隣に `.pt` を置きます。外部宣言は仮定です。HTTP や DB の返却値が正しいことを保証しません。
3. `kataron check --root . --strict-sub Invoice::total` の関数名を置き換えて実行します。新しい契約を呼び出す古いコードの退行も [ベースライン比較](reference/tools.md#strict-checks-in-a-mixed-project) で確認します。
4. [Plack と DBI の利用例](https://github.com/cwd-k2/kataron/blob/main/tests/fixtures/ext/stock.psgi) では、接続・準備の失敗、取得エラー、行なし、SQL NULL、数値ゼロを別々に扱います。型付けを広げる前に、その境界で誤った入力を拒否するテストを追加します。

### Plack で同じキーが複数回届くとき

[リクエストの例](https://github.com/cwd-k2/kataron/blob/main/tests/fixtures/ext/web.pl) は `tag=red&tag=blue` を受け取ります。`$query->{tag}` で得るのは最後の `blue` です。キーがない場合もあるので型は `Str | Undef` です。両方必要なら `my @tags = $query->get_all('tag')` と書きます。こちらは `Array<Str>` で、キーがなければ空になります。

```sh
kataron check --types tests/fixtures/ext/web.pl
kataron check --strict --types -Iext/lib tests/fixtures/ext/web.pl
perl tests/fixtures/ext/web.pl
```

最後のコマンドは Plack とその依存モジュールを使います。先の二つは同じ Perl ファイルを検査します。外部型定義を指定すると、`$latest` と `@present` の型がどう変わるか確認してください。

**試す変更**　コピーしたファイルの `my $latest = $query->{tag};` の直後に `$query->{tag} = 'green';` を入れて strict 検査を繰り返してください。直接代入すると、ハッシュと全件を保持する内部リストの内容がずれるおそれがあります。外部型定義の `readonly [Str]: T` がこの書き込みを拒否します。

`use Kataron;` では型注釈を読み、動的な引数の検査には [実行時検査](reference/magic.md) を別途有効にします。外部からの値にはアプリケーション固有の範囲・権限・整合性の検証も必要です。
