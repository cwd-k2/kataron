# Data::Validator と Function::Return から段階的に移行する

単価 250 セントの商品を 3 個買い、50 セント分のクレジットを使うと、請求額は 700 セントです。[比較用の Perl スクリプト](../../perl/t/integration/adoption/migration.t) は Moo の商品と Mouse の買い物かごから同じ注文を作り、4 通りの実装に渡します。呼び出し側はどの段階でもハッシュリファレンスを 1 個渡し、スカラーで請求額を受け取ります。

| 段階 | 入力の検査と既定値 | 戻り値の検査 |
| --- | --- | --- |
| 1. 既存の `original` | Data::Validator と Mouse の制約 | Function::Return の `:Return(PositiveInt)` |
| 2. 計算を移した `mixed` | 既存のバリデータを継続 | [Billing::Charge](lib/Billing/Charge.pm) の `Charge` |
| 3. [Billing::Tiny](lib/Billing/Tiny.pm) | Kataron のレコードと Types::Common::Numeric | 同じ `Charge` |
| 4. [Billing::Total](lib/Billing/Total.pm) | Kataron のレコードと十進表記の制約 | 同じ `Charge` |

## 実行する

リポジトリのルートで実行します。静的検査は CPAN モジュールをロードしません。最後の段階だけなら、Perl 5.40 以降とその開発用ヘッダー、Make、C コンパイラ、Rust 1.88 以降があれば試せます。

```sh
cargo build --locked --bin kataron
target/debug/kataron check --strict --types example/migration/lib
(cd perl && perl Makefile.PL && make)
export KATARON_BIN="$PWD/target/debug/kataron"
perl -Mblib=perl -Iexample/migration/lib -MBilling::Total \
  -E 'say Billing::Total::total(+{cents => 250, units => "003", credit => 50})'
```

`"003"` を `"1e2"` に変えると、入力の検査で失敗します。`credit` を 750 に変えると、計算結果が 0 になるため請求を拒否します。

同じ Perl に Type::Tiny、Moo、Mouse、Data::Validator、Function::Return が入っていれば、次のコマンドで全段階を比較できます。

```sh
KATARON_REQUIRE_FRAMEWORKS=1 perl -Mblib=perl perl/t/integration/adoption/migration.t
```

開発用の固定バージョンを使う場合は、上の Cargo ビルド後に次の 2 コマンドを実行します。専用の Perl をビルドし、XS をその Perl 用に再構築します。

```sh
perl tools/bin/kataron-dev test-deps
perl tools/bin/kataron-dev test-native
```

## 戻り値から移す

まず `Data::Validator` に引数名の確認と既定値の補完を任せたまま、計算を別モジュールに取り出します。既存関数の `:Return` はこの時点で外せます。

```perl
sub mixed ($input) {
    my $o = $validator->validate($input);
    return Billing::Charge::calculate($o->{cents}, $o->{units}, $o->{credit});
}
```

`Charge` は `Int { $_ > 0 }` です。計算関数内で 0 以下を明示的に拒否するので、静的検査でも正常に返る値が正だと分かります。[計算関数](lib/Billing/Charge.pm) の `unless $amount > 0` を含む行を削って再検査すると、戻り値に `Unproven` が出ます。

## 既存の型を持ち込む

次に、入力をレコードで表します。型名が同じでも受理する値は異なります。段階 3 では既存の制約オブジェクトを渡し、Kataron の基底型と元の制約の両方に通る値だけを受け付けます。

```perl
use Kataron ':runtime';
use Types::Common::Numeric qw(PositiveInt PositiveOrZeroInt);
use Kataron::Adapter::TypeTiny qw(tiny_check);

def Positive: Type = Int { tiny_check(PositiveInt, $_) };
def Credit: Type = Int { tiny_check(PositiveOrZeroInt, $_) };
def Order: Type = +{ cents: Positive, units?: Positive, credit?: Credit };
```

`tiny_check` は Type::Tiny の `check` を呼び、Perl の真偽値を返します。型変換はせず、制約が投げた例外は伝播します。静的検査器は外部の述語を実行しません。独自の制約を維持したい場合はこの段階で止められます。

段階 4 では十進表記の条件を Perl で記述します。単価と数量は正、クレジットは 0 以上で、いずれも上限は 999999 です。`units` の省略時は 1、`credit` の省略時は 0 です。明示した `undef` は拒否します。レコード型は追加のキーを許すため、`unit` などの綴り間違いは `check_keys` で拒否します。

## 既存の API に Kataron の型を渡す

逆に、検査の呼び出し方を維持したまま、一項目だけ Kataron の判定に替えることもできます。

```perl
use Data::Validator;
use Function::Return;
use Kataron::Adapter::TypeTiny qw(kataron_type);
use Kataron::Adapter::Mouse qw(mouse_type);

my $v = Data::Validator->new(units => mouse_type(kataron_type('Int')));
sub echo_units :Return(kataron_type('Int')) { return $_[0] }
```

この例では `'1e2'` が文字列のまま通ります。元の `PositiveInt` が拒否する入力なので、受理範囲を維持したい箇所では元の制約を残します。

比較対象は通常のハッシュリファレンスとスカラー戻り値です。18 ケースで各段階の結果または拒否を比較します。例外の文面や発生場所、複数戻り値、リスト・void 文脈、Data::Validator のロールや coercion は同等性を確認していません。`:Return` やバリデータの定義から自動で Kataron の宣言を生成する機能も含みません。
