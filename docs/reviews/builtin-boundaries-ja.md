# Perl 組み込み関数の移行後に残った責務の重複

[修正後の構造・目標・再検証結果](builtin-resolution-ja.md)を別に記録しました。以下の「現行版」は監査時の版を指します。

2026年12月28日、[標準ライブラリ](../reference/perl-builtins.md)の導入前後を監査しました。**最優先は、書き込み先の追跡と引数評価の中断を、各組み込みが独自に処理している箇所です。** 前者には型検査の見逃し、後者には到達しない操作の戻り値とエフェクトが残る問題があります。この監査では製品コードを変更していません。

## 比較方法

| 版 | 変更点 |
| --- | --- |
| [a7ffb41](https://github.com/cwd-k2/kataron/commit/a7ffb41) | 組み込みの標準ライブラリ導入前 |
| [698c15d](https://github.com/cwd-k2/kataron/commit/698c15d) | 型宣言とエフェクトを標準ライブラリに移行 |
| [4597410](https://github.com/cwd-k2/kataron/commit/4597410) | 評価操作の合成、書式表、成功分岐、`lock` と `dump` を追加 |

各版を別々にビルドし、[30件の入力と90件の観測結果](../audit/builtin-boundaries.json)を記録しました。各入力を独立したファイルとして `check --no-project-rules --strict --types -` に渡し、終了コード、標準出力、標準エラーを保存しました。比較用のビルドは `--locked --no-default-features` です。現行版は既定機能を有効にしたバイナリとも全30件が一致しました。これは責務の境界を狙った標本であり、組み込み全体の正答率は測っていません。

## 1. 配列の更新が参照先に伝わらない

**型の見逃し。3版で再現。** `nested` は全版で終了コード0です。

```kataron
use v5.40;
my $r=+{list=>[1,2]};
splice @{$r->{list}},0,1,'bad';
my $v=$r->{list}[0];
my $n: Int=$v // 0;
```

解析結果は `$v` が `Int | Undef`、`$n` が `Int` です。型注釈を外した同じ式を Perl 5.40.1 で実行すると `$n` は文字列 `bad` です。引数に明示した `ArrayRef<Int>` を直接更新する対照例 `flat` は `TypeMismatch` になり、レコードのフィールドに置いた `bound` は通ります。静的な見逃しを確認したもので、実行時の検査省略にまで影響するかは未確認です。

- 移行前の `check/call/splice.rs` と現行の `check/call/standard/steps.rs`、`check/call/sequence.rs` は、配列の制約を探すときと更新を確定するときに基底の束縛を使います。対して `check/arrays.rs` の `array_target` は要素の内側まで読めます。読み出せた経路を更新時に復元できていません。
- [f8c5bfc](https://github.com/cwd-k2/kataron/commit/f8c5bfc) で整理した `check/flow/store.rs` の `targets` は、書き込みが確実な対象と可能性のある対象を区別します。`publish_array` は独自に参照元の集合を比較します。この差は設計上のリスクです。上の例だけで別名処理全体の誤りまでは断定できません。
- **修正条件**。左辺を評価したときに、根の束縛、要素への経路、参照元、書き込み制約を保持します。`cut` と `fill` は列の変換に限定し、`store` は保存した対象を共通の更新処理に渡します。追跡不能なら古い要素型の保証を捨てます。`flat` と `bound` の診断を一致させ、`nested` の不正な `Int` を拒否し、別名・添字の副作用・更新先の再束縛も検査します。

## 2. 引数の途中で評価が止まっても外側の呼び出しが成立する

**戻り値とエフェクトの誤り。** 最後の引数を `die 'x'` にした場合、ここで比較する入力には外側の操作へ進む正常経路がありません。各行は独立したサブルーチンです。

| 入力 | 導入前 | 現行版 |
| --- | --- | --- |
| `say die 'x'` | `[Exn]() -> Never` | 同左 |
| `splice @a,0,1,die 'x'` | `[Exn]() -> Never` | 同左 |
| `push @a,die 'x'` | `[Exn]() -> Int` | <code>[Exn &#124; State]() -&gt; Int</code> |
| `open my $fh,'<',die 'x'` | <code>[Exn &#124; IO]() -&gt; Bool</code> | 同左 |
| `read(STDIN,my $buf,die 'x')` | <code>[Exn &#124; IO]() -&gt; Int &#124; Undef</code> | 同左 |

`push` の戻り値の問題は移行前からあり、`State` の過大評価は `698c15d` からです。Perl 5.40.1 では `eval` で例外を捕捉した後も対象配列の長さは1でした。

`check/call/append.rs` と `check/call/io.rs` のヘルパーは引数を評価して状態を変更し、呼び出し元に中断を返せません。`check/call/standard.rs` はそのまま宣言の戻り値とエフェクトを使います。一方、`text_list` と `rest` は中断を呼び出し元へ返しています。

**修正条件**。引数評価が完了したかを、宣言自体の戻り値が `Never` であることと区別します。中断までに評価した式の副作用は残し、残りの引数、外側の書き込みとエフェクトを適用しません。前後に別の副作用を置いた例も必要です。

## 3. 同じ呼び出しを構文、索引、分岐で解釈し直す

| 観測 | 責務が分かれた場所 | 修正条件 |
| --- | --- | --- |
| `bless(+{x=>$x},'C')` は型変数を保ち、`CORE::bless(+{x=>$x},'C')` は `Unchecked`。全版で再現 | [92ec275](https://github.com/cwd-k2/kataron/commit/92ec275) 以来、`index/infer.rs` の仮シグネチャとコンストラクタ認識に名前比較が残る | 索引では候補を保持し、名前解決後にクラス付与と判明した場合に限って一般化する。インポートした同名関数も対照にする |
| `CORE::bless +{x=>$x},'C'` は現行版で引数不足と数値演算の診断 | `ir/source.rs` の単項プラスの回復が特定の構文ノードに限られる。括弧付きの精度低下とは別の問題 | Perl 5.40.1 で両表記が同じ値を返すことを確認済み。構文のテストで引数のまとまりを先に確認する |
| `wantarray() ? (1,2) : 's'` はスカラーとリストを区別するが、`wantarray( )` と `(wantarray)` は <code>Int &#124; Str</code> に合流。全版で再現 | `check/flow/mod.rs` が条件全体の文字列から末尾の `()` を除いて候補を検索する | 括弧、空白、修飾を正規化した呼び出しを使う。分岐を選ぶために条件を二度評価しない |
| `open my $fh,...` の成功後は `IO::Handle`、先に宣言した `$fh` は `Unchecked` | `open_handle` と `check/flow/guards.rs` がそれぞれ宣言構文に依存 | 成功した書き込み先を分岐へ渡し、宣言位置に依存せず同じ変数を絞り込む |

`stdlib::candidate`、`ir::Op::evaluation` は解決前の候補を得る用途があります。枝の型を確定する場合は、解決後の `standard_plan` が持つ証拠を優先します。単純に全経路で `CORE::` を削ると、名前の上書きやインポートの意味を失います。

## 4. 標準規則の検査が保証していないこと

**型名の往復。** `Rules.pm` の `open_handle 1 DirHandle` は `check/call/io.rs` で名前付き型を直接生成します。`opendir` の成功後に推論される `DirHandle` を引数注釈に使うと、全版で `InvalidSignature` になります。`signature/contract.rs` では `IO::Handle` と `ValidationError` を個別に認識します。移行前の `io.rs` にも両ハンドル名がありました。

Perl 5.40.1 で観測したディレクトリハンドルは、IO スロットを持つ非 bless の GLOB です。`perl/lib/Kataron/Boundary/Matcher.pm` は `IO::Handle` でこの形を受け入れます。名前だけ追加しても通常のファイルとの区別は証明できません。公開する型と内部だけの資源情報を分け、注釈と実行時照合の範囲を決めてから、標準規則の型参照をリンク時に検査します。

**操作の引数。** 隔離した `4597410` で `cut 2 3` だけを `cut 1 1` に変えて再ビルドしました。第1引数は書き込み先の配列です。`stdlib/rules/plan.rs` は既読範囲にあるかを検査しますが、数値として読んだ位置かは検査しません。`cargo test --locked -p kataron --lib stdlib` の3件は通り、`my @x=(1,"text"); my $v=splice(@x,1,1)` の結果は `Str` から `Int | Str | Undef` に変わりました。改変版で全テストが通るという意味ではありません。元の作業ツリーにはこの変更を加えていません。

**修正条件**。引数位置の範囲と列の状態に加えて、各位置を数値、保存先、展開列のどの用途で取得したかを検査します。誤った規則は最初の呼び出しより前に拒否し、正しい別名の規則や別の書式表は再利用できることを保ちます。

## 5. 残す境界と次に分ける判断

| 領域 | 現在の責務と見直す条件 |
| --- | --- |
| 標準規則と証明 | `Kataron::Rules` は項を収集します。同梱した `builtin` の本体は `stdlib/rules/plan.rs` が順序付き操作として検査します。一般の論理節の証明や利用者の任意の Perl コード実行とは権限が異なります。共通化する場合も入力形式と実行権限は分けます。 |
| 書式と推論 | `unpack` の文字・型・幅は `Rules.pm` にあります。`check/call/template.rs` には反復、修飾子、短い入力の扱いが残ります。書式文法を広げる場合は、Perl の書式を解釈する部分と、長さから何項が確実かを計算する部分を分けます。展開上限は解析資源の制限として維持します。 |
| 外部ライブラリ | `ext/models/core.json` の `gettimeofday` は戻り値と振る舞いの両方を指定し、`src/models/src/catalog.rs` と `check/call/external.rs` が同じ文脈型を組み立てます。結果型を一箇所で定義し、追加のエフェクトだけを別に与えられます。`check/call/library/options.rs` のオプション型対応もライブラリ固有です。 |
| 構文と再解析 | `src/syntax/src/surface.rs` は [c6a917a](https://github.com/cwd-k2/kataron/commit/c6a917a) 以来の `Try::Tiny` 対応を持ち、構文エラー時に字句スコープを調べて再解析します。構文木を得る前の処理です。次の構文拡張では、許可するインポートの判断と位置を保つ回復処理を分けます。 |
| エディタ | `src/editor/src/completion.rs` の型候補は手書きです。候補の選び方はエディタが持ち、公開名の有効性は宣言側から得ると、ハンドル型のような追加時の差を検出できます。 |
| Perl と XS | `ir/perl.rs` と `perl/xs/magic/optree.h` は取り込める命令を限定し、`src/emit/src/ops.rs` はさらに狭い範囲で証拠を出力します。標準宣言の存在だけで実行時検査の省略を許可しません。`perl/contract.json` から生成済みの記述と、実行時に値や命令を確かめる処理を区別します。 |

表のうち、接頭辞のない Rust ファイル名は `src/analysis/src/` からの相対パスです。実行時の証明、XS、エディタは実装と依存方向を調査しました。全プログラムでの等価性や性能は今回の測定対象外です。

## 再現と回帰確認

修正順は、ネストした保存先、評価中断、呼び出しの同定、公開型と規則の検査です。現行版で改善した `shift`、`stat-shadow`、`context-core`、`new`、`lock`、`dump-label` の各入力も維持します。`readline` と `diamond` は全版で同じ型とエフェクトです。

保存した値は当時の観測結果です。修正後に旧版との一致を要求するテストには使いません。次の手順はリポジトリのルートで実行でき、入力プログラムは静的解析だけに渡します。`CORE::dump` は実行しません。

```sh
cargo build --locked --bin kataron
python3 - <<'PY'
import json, subprocess
with open("docs/audit/builtin-boundaries.json") as f:
    cases = json.load(f)
for name, case in cases.items():
    run = subprocess.run(
        ["target/debug/kataron", "check", "--no-project-rules", "--strict", "--types", "-"],
        input=case["source"], text=True, capture_output=True, timeout=10)
    current = dict(exit=run.returncode, stdout=run.stdout, stderr=run.stderr)
    if current != case["observations"]["4597410"]:
        print(name, current)
PY
```

依存関係、ディレクトリ構成、実行時契約の生成物、標準規則の収集はそれぞれ `kataron-dev architecture`、`kataron-dev layout`、`kataron-dev contract --check`、`prove -Itools/lib tools/t/stdlib.t` で検査しました。これらが通っても型やエフェクトの一致は保証されないため、上記の対照例を併用しています。
