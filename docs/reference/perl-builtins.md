# Perl 組み込み関数の型とエフェクト

素の Perl にも標準ライブラリを適用します。CLI と LSP は同じ宣言を読みます。利用者が `use Kataron` や `-Iext/lib` を追加する必要はありません。

## say の例

[IO.pt](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Perl/IO.pt) に引数、エフェクト、戻り値を宣言します。

```kataron
sub say[IO](@values: Any): Bool;
sub print[IO](@values: Any): Bool;
```

`@values` は可変長のリストです。数値も出力できるため、引数を `Str` に限定していません。[Rules.pt](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Perl/Rules.pt) では両方の関数に同じ規則を指定します。

```perl
def output: Rule = rule(['builtin', 'print', 'say'], ['text_list']);
```

`text_list` は出力先と出力するリストを区別し、引数を一度だけ評価します。出力する式を省略すると `$_` を参照します。配列参照やハッシュ参照を意図せず文字列化する可能性がある場合は `Unchecked` を報告します。

| Perl のコード | 推論結果 |
| --- | --- |
| `sub show { say; }` | `[IO]() -> Bool` |
| `sub show { say() }` | `[IO]() -> Bool` |
| `sub show { say $_ }` | `[IO]() -> Bool` |
| `sub show { CORE::say('n=', 42) }` | `[IO]() -> Bool` |
| `sub show { say die 'stop' }` | `[Exn]() -> Never` |

最後の例では引数の評価中に例外が発生し、出力まで到達しません。ローカルの関数、明示的なインポート、プロジェクトの規則で解決済みの呼び出しには、その解決結果を使います。`CORE::` を明示すると Perl の組み込みを直接選びます。

## 定義の場所

[ext/stdlib/Kataron/Perl/](https://github.com/cwd-k2/kataron/tree/main/ext/stdlib/Kataron/Perl) が標準ライブラリです。

| ファイル | 定義する内容 |
| --- | --- |
| `Builtin.pt` | 数値、文字列、型の判定、例外、時刻 |
| `Container.pt` | キーと値の射影、反復、配列の変更、削除 |
| `IO.pt` | ファイル、ディレクトリ、ハンドル、出力 |
| `Lookup.pt` | ユーザー、グループ、ホスト、サービスの検索 |
| `Network.pt` | ソケット、送受信 |
| `Process.pt` | プロセス、シグナル、待機 |
| `System.pt` | OS 固有の操作、IPC、DBM |
| `Rules.pt` | 二項演算、引数の扱い、分岐による絞り込み、条件付きの結果・エフェクト、ファイルテスト |

通常の `.pt` と同じく `= undef` は引数を省略できることを表します。Perl が実行時に選ぶ既定値は演算ごとに異なります。`Any` は宣言上の上限です。解析時には規則と呼び出し側の情報により、さらに絞り込めます。

## 宣言と規則の組み合わせ

```kataron
sub length[Pure]($value: Any = undef): Int | Undef;
sub keys<K: Type>[Pure]($container: Any): Context<Int, Array<K>>;
sub readline[IO]($handle: Any = undef): Context<Str | Undef, Array<Str>>;
```

規則の先頭の `builtin` に対象名を並べ、後続の項に必要な操作を順番に書きます。引数位置は1から数えます。`Context<S, L>` の第1項はスカラー文脈、第2項はリスト文脈です。`readline` と `<STDIN>` は同じ宣言を使います。

| 対象 | 操作 | 結果 |
| --- | --- | --- |
| `length` | `operand scalar`, `fact text_length`, `result length_result` | 定義済みなら `Int`、未定義なら `Undef`。判断できなければ両方を残します。 |
| `keys` | `container`, `bind K key`, `key_sequence` | 配列なら `Int`、ハッシュなら `Str` を `K` に代入します。スカラー文脈では個数を返します。 |
| `exists`, `defined` | `operand slot`, `fact present` または `fact defined` | キーの存在と値が定義済みであることを区別します。 |
| `gmtime`, `localtime` | `effect_when IO none reads_clock` | 時刻を指定しない場合に `IO` を加えます。 |
| `substr` | `minimum slice_minimum`, `result slice_result`, `effect_when State escape:1 replaces_text` | 部分列の最小長を引き継ぎ、4引数のときだけ書き込みを追跡します。 |
| `shift`, `pop` | `edit implicit`, `declared_when shared_array` | サブルーチン内の引数配列の消費は局所的です。トップレベルの既定の対象は `@ARGV` です。 |
| `bless` | `reference`, `class`, `tag`, `instance`, `declared_when shared_input` | 生成直後の無名配列・無名ハッシュを対象とする場合は外部の参照先を変更しません。 |

引数をどう読むかは `operand` で指定します。`fact` は解決済みの呼び出しと評価済みの引数を結び付けます。`ref` の `reference_kind` と `length` の `text_length` は同じスカラー入力を使います。後の分岐でこの情報を参照しても引数を再評価しません。`split` では区切りの指定と、数値として扱える部分、正規化の候補にできる先頭の個数、捕捉したリテラルの有無を分けています。

## 演算子と処理に伴う作用

`constraint` は要求する型と診断名、二つの静的な述語を関連付けます。`accept` は既知の値で通常の部分型検査を省けるか、`infer` は未知の引数に要求を伝えるかを判断します。例えば数値の等値比較でも両辺の型が未知なら `Num` と決めません。`0 + $x` による明示的な変換も、引数そのものの型を決める根拠にはなりません。

`decimal` は小数点や十進指数を含むリテラルについて、有効な数字列の長さ、末尾のゼロの個数、指数から小数部の桁数を引いた値を受け取ります。`decimal_result` はゼロと、整数であることが分かる十進15桁以内の値を `Int` とします。例えば `100e-2` は `Int`、`1.00000000000000001` と `1e15` は `Num` です。浮動小数点への変換による丸めを整数の根拠には使いません。

`unary` と `binary` は同じ関数適用を使います。単項負号は `distribute` で和型の各要素を扱い、`when` が証明できた場合だけ結果を返します。演算子の綴りや制約名を追加しても、既存の観測を使う限り解析器の変更は不要です。構文の認識と短絡の制御フローは Perl の解析側で扱います。

`binary` はオペランドに課す条件と対象の演算子を指定します。結果には固定型か静的関数の適用を指定します。次は同梱する規則の抜粋です。

```text
def fractional: Rule = rule(['binary', 'numeric', '/', '**'], ['fixed', 'Num']);
def order_number: Rule = rule(['binary', 'order', '<=>'],
    ['apply', 'Kataron::Perl::Scalar::ordering_result', 'subtype:1:Int', 'subtype:2:Int']);
```

`subtype:1:Int` は現在の前提で左辺が `Int` の部分型だといえるかを表す `Bool` です。`ordering_result` は両辺にその根拠があるとき `Int`、それ以外では `Int | Undef` を返します。算術の `defined_subtype:1:Int` は定義済み部分について問い合わせます。元のオペランドに対する診断は独立に行います。参照やオーバーロードを認める条件は静的な述語が指定し、診断位置は解析器が決めます。

`probe_slot` は未設定かもしれないオブジェクトの属性を調べる読み方を指定します。`//`、`||`、`or` の左辺に適用し、通常のレコードの未知フィールドは引き続き診断します。`reference_tag` は `ref` の返す文字列を内部の配列・ハッシュ・スカラー・コードの表現に対応させます。クラス名を返す可能性があるオブジェクトには、この対応から格納形式を推定しません。

`event` は外から見える書き込み、モジュール読み込み、例外発生に伴う作用を設定します。`require` は `IO` と `Exn` を観測し、モジュール本体が起こす未確定の作用も残します。`ambient_effects` が規則から個別宣言なしで参照できるラベルを定めます。例外の捕捉、プロセスの終了、局所的な更新かどうかは制御フローで判断します。

`Kataron::Perl::Rules` のソースを検査すると、同梱した宣言と静的関数に対して操作名、引数の位置と分類、更新先を検査します。編集中の規則は診断専用で、解析中の他のファイルには適用されません。宣言や関数も変更した場合は再ビルドしてから標準ライブラリ全体を検査してください。

## 公開型と成功時の絞り込み

`Rules.pt` の `nominal` は `IO::Handle`、`DirHandle`、`ValidationError` を注釈と補完に公開します。`output 1 replace IO::Handle|Undef` と `when_true 1 defined` の組み合わせは宣言済みの変数にも、その場で宣言した変数にも、成功分岐で使える型を記録します。

```kataron
sub directory($path: Str): DirHandle {
    my $dh;
    opendir($dh, $path) or die 'opendir';
    return $dh;
}
```

実行時の `DirHandle` は、IO スロットを持つ未 bless の GLOB で、現在のディレクトリ位置を取得できるものを受け入れます。通常のファイルや閉じたディレクトリを渡すと契約違反になります。`IO::Handle` の照合はより広く、将来の読み取り成功まで保証しません。ハンドルを閉じた後の生存性は静的に証明しません。

## 操作を組み合わせる

### 配列の変更と戻り値

```perl
def replace_array_range: Rule = rule(['builtin', 'splice'],
    ['edit', 'range', 'Kataron::Perl::Sequence::splice_result'],
    ['context', 'Kataron::Meta::Seq::final_item']);
```

書き込み先を先に確保し、位置、長さ、置換列を一度ずつ評価します。途中で終了した場合は、それまでの効果だけを残します。評価後の配列を `source` に取り、同じ列から [Kataron の型演算](type-operators.md) で取り出す列と更新後の列を別々に計算します。`splice_result` が更新後の列、取り出す列、保証できる最小長を返します。第1項で参照先を更新し、第2項をリスト結果として `context` でスカラー結果を選びます。末尾がなければ `Undef` です。

たとえば `my @a=(1,'s',3); my $v=splice(@a,1,1,2)` の結果は `$v` が `Str`、更新後の `@a` が `Tuple<Int, Int, Int>` です。長さが省略された場合は評価後の列に `size` を適用します。指定した位置や長さが確定しない場合は要素型を結合します。

`push` と `unshift` では、追加する項をリスト文脈で一度だけ評価します。長さ不明の列を展開すると位置は未確定となり、配列参照は1項を占めます。`append` と `prepend` は更新後の列、戻り型、追加分から保証できる最小長を計算します。

`shift` と `pop` は既定の対象と、列に適用する関数を規則で指定します。`remove_first` と `remove_last` はそれぞれ一度の適用で残す列、返す項、最小長を計算します。位置ごとの型と可変長の末尾が分かる引数列には `first_row` と `last_row` が適用されます。別名の更新と固定長の契約は解析側で検査します。

### バイナリの書式

```perl
def units: Rule = rule(['format', 'each', 'Kataron::Perl::Layout::repeat_count', 'Kataron::Perl::Layout::fixed']);
def block: Rule = rule(['format', 'one', 'Kataron::Perl::Layout::single_count', 'Kataron::Perl::Layout::counted']);
def binary_grammar: Rule = rule(['layout', 'binary', '*', '()']);
def octets: Rule = rule(['field', 'binary', 'cC', 'Int', 'each', '1']);
def shorts: Rule = rule(['field', 'binary', 'sS', 'Int', 'each', '2', '<>']);
def shorts_ordered: Rule = rule(['field', 'binary', 'nv', 'Int', 'each', '2']);
def longs: Rule = rule(['field', 'binary', 'lL', 'Int', 'each', '4', '<>']);
def longs_ordered: Rule = rule(['field', 'binary', 'NV', 'Int', 'each', '4']);
def quads: Rule = rule(['field', 'binary', 'qQ', 'Int', 'each', '8', '<>']);
def strings: Rule = rule(['field', 'binary', 'aAZ', 'Str', 'one', '1']);
def nibbles: Rule = rule(['field', 'binary', 'hH', 'Str', 'one', '2']);
def bits: Rule = rule(['field', 'binary', 'bB', 'Str', 'one', '8']);
def binary_fields: Rule = rule(['builtin', 'unpack'],
    ['scan', 'binary', '1', '2'], ['context', 'measured'], ['singleton']);
```

`scan` は書式とデータの位置を取り、リテラルや長さの検査から得た情報を使います。`format` で出力数を計算する関数と、次の位置と出力に必要な最小バイト数を組で返す関数を指定します。`*` では残りの単位数が不明です。`counted` はこの場合も最小バイト数を 0 とし、次の位置は未確定のまま保ちます。`each` は項ごとに、`one` は指定された単位数全体に対して一度出力します。`fixed` は幅を加え、`counted` は単位数を密度で割って切り上げたバイト数を加えます。`context measured` は入力長から決まる先頭の候補を使います。`unpack('B8C','XY')` はリストで `Tuple<Str, Int>`、スカラーで `Str` です。同じ単一値を保証できる場合は `singleton` が文脈の区別を外します。

この2種類の数え方に収まる書式は表への追記で拡張できます。入力が短いと数値が欠けて後続の文字列が前に詰まることがあります。動的な書式、未対応の組み合わせ、256項を超える固定展開には `Unchecked` を報告します。

### 成功時の型とキャッシュ

リスト代入を条件にすると、真偽は右辺の項数で決まります。`on_success` の静的関数が返す列を、配列への代入と個々の変数への代入で共有します。右辺は一度だけ評価します。

```perl
def iterator: Rule = rule(['builtin', 'each'], ['container'],
    ['bind', 'K', 'key'], ['bind', 'V', 'value'],
    ['on_success', 'Kataron::Perl::Sequence::entry', 'key', 'value'], ['key_at', '1']);
```

`each` の成功時はキーと格納値をそのまま使います。`key_at` はキーの位置を1から数えます。`while (my ($k, $v) = each %h)` で、反復終了に由来する `Undef` は取り除けます。格納値が `Str | Undef` なら `$v` は `Str | Undef` のままです。後の代入先が同じ変数なら、先の項の保証を使いません。

```perl
def file_metadata: Rule = rule(['builtin', 'stat'], ['sentinel', '_'],
    ['cache', 'file', 'Str'], ['on_success', 'Kataron::Meta::Seq::map_defined', 'list'], ['on_hit', 'success']);
def link_metadata: Rule = rule(['builtin', 'lstat'],
    ['sentinel', '_'], ['on_success', 'Kataron::Meta::Seq::map_defined', 'list']);
```

`IO.pt` のリスト型は失敗時に欠け得る13項です。`on_success` は `if (my @s=stat($path))` の成功分岐で各項の `Undef` を除きます。`stat(_)` の `_` は引用符なしの特別な引数です。`cache` と `on_hit` は成功が証明された経路でだけこの型を再利用します。通常の関数呼び出しや、証拠の異なる経路の合流では再利用をやめます。`lstat` は同じ成功規則を使い、通常のファイルのキャッシュからは成功を仮定しません。

### 終了とロック

| 呼び出し | 規則 | 推論上の扱い |
| --- | --- | --- |
| [CORE::dump](https://perldoc.perl.org/5.40.0/functions/dump) | `label`, `core_only`, `terminate` | ラベルは省略可能で、式なら先に評価します。通常の戻り値は `Never`、エフェクトは `Exn \| IO` です。 |
| [lock](https://perldoc.perl.org/5.40.0/functions/lock) | `location`, `weak` | スカラーの型を保持し、配列・ハッシュ・サブルーチンからは参照型を得ます。同名の関数を優先でき、`CORE::lock` は組み込みを選びます。 |

`lock` では共有状態を静的に保証できないため、スレッドの有無を問わず `Exn | State` を見込みます。ロックの保持期間や競合の有無は証明しません。

## 解析の境界

`kataron-models` が標準ライブラリを同梱します。`ext/stdlib/Time/HiRes.pt` と `ext/stdlib/Getopt/Long.pt` の宣言は修飾名に対して登録します。`library` 規則で `GetOptions` に与える `write_pairs` は、オプション仕様と参照を対として読み、指定の接尾辞に対応した型が書き込まれる可能性を記録します。動的な仕様は `Unchecked` になります。詳しくは[責務分離と検証結果](../reviews/builtin-resolution-ja.md)を参照してください。

`src/analysis/src/stdlib/` が初回利用時に既存の構文解析器と型検査器で宣言を読み、静的な `Rule` 定義 を結び付けます。対象名や書式の重複、未知の操作・表、引数位置の誤り、未完の配列更新などを拒否します。作業ディレクトリの同名ファイルを読み込んだり、解析時に Perl の `BEGIN` を実行したりしません。

`check/call/standard.rs` が名前解決後に引数の評価方法を選び、`standard/steps.rs` がその呼び出しの値と証拠に対して操作を順に適用します。宣言、操作の選択と順序、書式表の変更には標準ライブラリを編集して再ビルドします。新しい評価方法や、既存の操作では表せない状態遷移を追加するときは Rust 側の検査器と実行部も拡張します。書き込みや制御を伴う操作は同梱された標準ライブラリ専用です。純粋な型演算はプロジェクトでも定義できます。

## 監査と制約

[Perl 5.40 の perlfunc](https://perldoc.perl.org/5.40.0/perlfunc) と Perl 5.40.1 の `Pod::Functions` の索引228項目を照合しました。

| 区分 | 項目数 | 検査範囲 |
| --- | ---: | --- |
| 名前付きの標準宣言 | 190 | 189件は通常と `CORE::` 指定を静的に比較。省略可能な91件は括弧なしも比較。`dump` は修飾必須 |
| `-X` | 1 | 27種類に展開し、戻り値と `IO` を検査 |
| その他 | 37 | 構文・制御、引用・正規表現、`map`、`grep`、`sort`、`__CLASS__`、`import` など。全リストは [tools/t/stdlib.t](https://github.com/cwd-k2/kataron/blob/main/tools/t/stdlib.t) に記載 |

索引には宣言や構文も含まれます。動的な `unpack`、`tie` の利用者コード、`select` の各形式、OS 固有の検索結果は精度に制約があります。特に `AnyEffect` は純粋性を保証しません。危険な操作は実行せず、`CORE::dump` も構文検査と静的解析だけで検証します。

```sh
kataron check --no-project-rules --strict ext/stdlib
cargo test --locked -p kataron --lib stdlib
cargo test --locked --test perl_inference standard_library
prove -Itools/lib tools/t/stdlib.t
```

### Perl が供給する変数と式

`Kataron/Perl/Environment.pt` で、暗黙の変数、ハッシュの読み書き、構文から得る戻り型と作用を指定します。字句束縛は同名の暗黙変数に優先します。例えば `my @ARGV = (7)` の後の `shift @ARGV` は `Int` です。

`<>` は `readline` のシグネチャを共有し、ループ中の `$_` にスカラー結果の定義済み部分を渡します。コマンド出力は直後に終了状態の成功を確認した場合だけ定義済みと判断します。解析中にコマンドを実行することはありません。
