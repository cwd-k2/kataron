# 既存の Perl プロジェクトでの Kataron の役割

Kataron は、関数を呼ぶ側と実装する側の間で、値の型、レコードの形、副作用が一致するかを調べます。型注釈のない Perl から始められます。静的検査にアプリケーションのロードは不要です。実行時の契約検査は境界ごとに追加できます。

## エディタと CI

| 確認したいこと | 主に使うもの |
| --- | --- |
| コーディング規約、避けたい書き方 | [Perl::Critic](https://metacpan.org/pod/Perl::Critic) とプロジェクトの `.perlcriticrc` |
| レイアウト | [Perl::Tidy](https://metacpan.org/pod/Perl::Tidy) とプロジェクトの `.perltidyrc` |
| Perl のコンパイル診断、補完、定義ジャンプ、既存ツールの呼び出し | [Perl Navigator](https://github.com/bscan/PerlNavigator) |
| ファイル間の型推論、型とエフェクトの検査、型ヒント | Kataron の CLI と LSP |
| 入力の正規化、既定値、実行時の検査 | 既存のバリデータと必要な境界の Kataron 契約 |

CI では各コマンドを独立に実行します。Kataron は Perl::Critic のポリシーや `## no critic` を解釈しません。Perl Navigator が Perl::Critic を呼んでいる場合、エディタで別の Critic 拡張を併用すると指摘が重複することがあります。

### 最初の一歩

[最小の例](https://github.com/cwd-k2/kataron/tree/main/example/first) のように、通常の `.pm` の横に `.pt` で型宣言を置きます。既存の Perl ソースをそのままコンパイルし、整形し、規約を検査できます。次のコマンドはリポジトリのルートで実行します。

```sh
perlcritic --noprofile --severity 5 example/first/show.pl example/first/lib/Ticket.pm
perltidy -npro -st example/first/show.pl
kataron check --strict --root example/first
```

最初の二つのコマンドは再現用に個人設定を無効にしています。実プロジェクトでは既存の設定を使い、対象を Perl ソースに絞ってください。`.pt` は Kataron の宣言ファイルです。拡張構文を直接書いた `.pm` も、既存の解析器が正しく読めるとは限りません。

### Perl Navigator と VS Code で併用する

Kataron の拡張と CLI を同じリビジョンに更新し、ワークスペース設定に次を加えます。

```json
{
  "kataron.server.mode": "companion"
}
```

既定の `full` では Kataron が単独で動作します。`companion` では型診断、型のインレイヒント、セマンティックトークン、型エラーのクイックフィックスに絞ります。補完、ホバー、定義、参照、リネーム、シンボル、シグネチャヘルプ、整形は登録しません。各機能の利用可否は併用するサーバーに依存します。インレイヒントの表示はエディタ側で設定できます。

`.pt` は VS Code の `kataron` 言語モードで開きます。通常の `.pl`、`.pm` は `perl` のままです。拡張構文を使うファイルだけを分けたい場合は、たとえば `"files.associations": { "**/lib/Typed/*.pm": "kataron" }` を指定します。Perl Navigator の Perl 用セレクターはその文書に適用されません。Kataron のモードは接続全体に適用されるため、そのファイルで Kataron の補完などを使う場合は `full` を選んでください。ファイルの関連付けは CLI の対象や、他のファイルからの読み込みには影響しません。

Kataron の静的解析は対象を実行しません。Perl Navigator のコンパイル検査は Perl を起動し、`BEGIN` や `use` の処理が動き得ます。信頼できるプロジェクトで使ってください。Kataron の設定は他の拡張やそのコンパイル設定を書き換えません。

## 依存関係と名前の付け方

Kataron が提供する連携は `Kataron::` の下に置きます。名前の次の要素で、規則を生成するコードとアプリケーションが実行するコードを区別します。

| 名前 | 責務 |
| --- | --- |
| `Kataron::Provider::Attributes` | 属性宣言からコンストラクタ引数とアクセサの規則を作る共通処理 |
| `Kataron::Provider::Moo` | Moo の `has` を規則生成の対象にする |
| `Kataron::Provider::Mouse` | Mouse の `has` と組み込み制約の対応を登録する |
| `Kataron::Provider::Objects` | Moo と Mouse を両方使う既存の生成スクリプト向けの一括指定 |
| `Kataron::Provider::TypeTiny` | 明示的に import した型や、プロジェクトが宣言した型の対応を解釈する |
| `Kataron::Adapter::TypeTiny` | `kataron_type` で基本型を Type::Tiny の制約にし、`tiny_check` で既存の制約を呼ぶ |
| `Kataron::Adapter::Mouse` | `mouse_type` で Type::Tiny の検査だけを Mouse の制約に渡す |

**Provider** は信頼済みの規則生成スクリプトで使います。Moo だけなら `use Kataron::Provider::Moo ();` を選べます。対象のフレームワークをロードせずに JSON を生成し、CLI と LSP は生成されたデータを読みます。実行時に検査が通ったという事実だけで任意の型同士を静的に同一視することはできません。

**Adapter** は実行時に必要な変換を提供します。Moo は Type::Tiny オブジェクトをそのまま受け取れるため、同じ値を返すだけの `Kataron::Adapter::Moo` は設けていません。`Moo::Kataron` という名前は Moo 側が提供する機能に見え、Kataron の他の連携も探しにくくなります。

`TypeTiny` は既存の公開名で、規則生成側と実行時側で共通の短い識別子です。依存先のモジュール名や import 元は常に `Type::Tiny` と書きます。`Kataron::Adapter::Type::Tiny` への改名は既存の import と保存済み規則に影響します。全モジュールから機械的に `::` を消す規則も設けません。無関係な名前が衝突し得るためです。

現在も `Kataron::Adapter::TypeTiny` から `mouse_type` を import できます。新しいコードでは Mouse 側から import してください。Type::Tiny のネイティブな `->mouse_type` は型変換も引き継ぐ場合があります。ここでの `mouse_type` は述語だけを引き継ぎます。正規化や既定値は既存の呼び出し側が管理できます。[段階移行の例](https://github.com/cwd-k2/kataron/tree/main/example/migration) と [規則の書き方](rules/providers.md) に実装例があります。

## 再現した組み合わせ

Linux で Perl Navigator 0.8.20、Perl::Critic 1.156、perltidy 20250105 と確認しました。通常の Perl の引数を `42` から `'oops'` に替え、同時に `use strict` を取り除くと、Kataron が `TypeMismatch` を、Perl Navigator 経由の Critic が `RequireUseStrict` を報告しました。未保存の修正を送った後に両方が消えることも確認しました。

```sh
perl tools/bin/kataron-dev companion --binary target/debug/kataron --navigator /path/to/perlnavigator
```

この任意の検査は一時ディレクトリに例をコピーし、通常の Perl だけを整形・規約検査した後、二つのサーバーに同じ編集を送ります。各サーバーの登録機能と診断を確認します。VS Code の描画自体は検査しません。
