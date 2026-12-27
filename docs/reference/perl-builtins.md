# Perl 組み込み関数の型とエフェクト

素の Perl にも標準ライブラリを適用します。CLI と LSP は同じ宣言を読みます。利用者が `use Kataron` や `-Iext/lib` を追加する必要はありません。

## say の例

[IO.pt](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Perl/IO.pt) に引数、エフェクト、戻り値を宣言します。

```kataron
sub say[IO](@values: Any): Bool;
sub print[IO](@values: Any): Bool;
```

`@values` は可変長のリストです。数値も出力できるため、引数を `Str` に限定していません。[Rules.pm](https://github.com/cwd-k2/kataron/blob/main/ext/stdlib/Kataron/Perl/Rules.pm) では両方の関数に同じ規則を指定します。

```perl
add_fact('text_list say', [qw(text_list print say)]);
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
| `Rules.pm` | 引数の扱い、分岐による絞り込み、条件付きの結果・エフェクト、ファイルテスト |

通常の `.pt` と同じく `= undef` は引数を省略できることを表します。Perl が実行時に選ぶ既定値は演算ごとに異なります。`Any` は宣言上の上限です。解析時には規則と呼び出し側の情報により、さらに絞り込めます。

## 宣言と規則の組み合わせ

```kataron
sub length[Pure]($value: Any = undef): Int | Undef;
sub keys<K: Type>[Pure]($container: Any): Context<Int, Array<K>>;
sub readline[IO]($handle: Any = undef): Context<Str | Undef, Array<Str>>;
```

| 宣言に加える規則 | 呼び出し側で使う情報 |
| --- | --- |
| `propagate_undef length` | 引数が定義済みなら `Int`、未定義なら `Undef`。判断できなければ両方を残します。 |
| `project_keys keys` | 配列の添字は `Int`、ハッシュのキーは `Str` として `K` に代入します。スカラー文脈では個数を返します。 |
| `probe_slot exists` と `probe_defined defined` | 前者はキーの存在、後者は値が定義済みであることも成功分岐で保証します。 |
| `effect_if_empty IO gmtime localtime` | 時刻を指定しなければ現在時刻を読むため `IO` が加わります。 |
| `write_at State 4 1 substr` | 4引数のときだけ第1引数への書き込みを追跡します。 |
| `local_args shift pop` | サブルーチン内の引数配列を消費する操作は局所的です。トップレベルの暗黙の対象は `@ARGV` です。 |
| `local_fresh bless` | 作成直後の無名配列・無名ハッシュを対象とする場合、外部の参照先は変更されません。 |

`Context<S, L>` の第1項はスカラー文脈、第2項はリスト文脈です。`readline` と `<STDIN>` は同じ宣言を使います。引数や戻り値だけで表せる関数の追加には既存の `.pt` に宣言を加えます。既存の操作を適用するには `Rules.pm` の該当する事実に名前を加えます。引数位置は1から数えます。

## 解析の境界

`kataron-models` はソースをバイナリに同梱します。`src/analysis/src/stdlib/` は初回利用時に既存の構文解析器と型検査用のシグネチャ解析器で宣言を読み、リテラルの `Kataron::Rules::add_fact` を評価手順に変換します。解析時に Perl コードを実行したり、作業ディレクトリ内の同名ファイルを読み込んだりしません。この処理は同梱された規則専用です。任意の Perl 式やプロジェクトの規則をここで実行する仕組みはありません。

`check/call/standard.rs` が評価手順を適用します。制御フロー、エイリアス、書き込み先、評価文脈は解析対象のプログラムに依存します。`splice` の範囲計算、`unpack` のテンプレート解釈、`stat` のキャッシュ追跡などには引き続き Rust の専用処理があります。新しい種類の評価手順を追加する場合には、この境界の変更が必要です。

## 監査と制約

[Perl 5.40 の perlfunc](https://perldoc.perl.org/5.40.0/perlfunc) と Perl 5.40.1 の `Pod::Functions` の索引228項目を照合しました。

| 区分 | 項目数 | 検査範囲 |
| --- | ---: | --- |
| 名前付きの標準宣言 | 188 | 通常の呼び出しと `CORE::` 指定を静的に比較。最小引数数が0の91件は括弧なしの形も比較 |
| `-X` | 1 | 27種類に展開し、戻り値と `IO` を検査 |
| その他 | 39 | 構文・制御、引用・正規表現、`map`、`grep`、`sort`、`__CLASS__`、`import` など。全リストは [tools/t/stdlib.t](https://github.com/cwd-k2/kataron/blob/main/tools/t/stdlib.t) に記載 |

索引には宣言や構文も含まれます。`dump` と `lock` に専用の型規則はありません。動的な `unpack`、`tie` の利用者コード、`select` の各形式、OS 固有の検索結果は精度に制約があります。特に `AnyEffect` は純粋性を保証しません。呼び出しの比較ではプロセスやネットワーク操作を実行しません。

```sh
kataron check --no-project-rules --strict ext/stdlib
cargo test --locked -p kataron --lib stdlib
cargo test --locked --test perl_inference standard_library
prove -Itools/lib tools/t/stdlib.t
```
