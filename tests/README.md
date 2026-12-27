# 統合テストの探し方

検証したい振る舞いからテストを選びます。各行の名前はリポジトリ直下で実行する `cargo test --locked --test <名前>` の引数です。

| 検証対象 | ディレクトリ | ターゲット |
| --- | --- | --- |
| 素の Perl の式、参照、呼び出し、制御フロー | [inference](inference/) | `analysis`, `backend`, `daily`, `dispatch`, `flow_precision`, `perl_inference`, `standalone` |
| 宣言、表記、クラス、拡張 | [language](language/) | `declarations`, `extensions`, `invariants`, `notation`, `packages` |
| 制約、エフェクト、証明、規則 | [contracts](contracts/) | `constraints`, `effects`, `logic`, `proof_terms`, `rules` |
| 外部宣言、依存解決、変更の伝播 | [project](project/) | `interfaces`, `library_profiles`, `workspace` |
| コード生成、Perl との照合、実行時の検査 | [execution](execution/) | `executable`, `ir`, `runtime` |
| CLI、段階導入、LSP | [clients](clients/) | `cli`, `gradual`, `tools` |
| サンプルアプリの検査と修正 | [applications](applications/) | `depot`, `field_tools` |

## レコードの変更を追う例

1. [読み書きの推論](inference/dispatch/records.rs)を `cargo test --locked --test dispatch records::` で確認します。
2. [変更後に呼び出し側を再解析する検査](project/workspace/evidence.rs)を `cargo test --locked --test workspace evidence::` で確認します。
3. [未保存の編集とホバー](clients/tools/fields.rs)を `cargo test --locked --test tools fields::` で確認します。このターゲットは既定の `lsp` 機能を使います。

分割したテストで `--exact` を使うときは、先に `cargo test --locked --test dispatch -- --list` などでモジュール名を含む関数名を確認してください。

## 追加先

- 既存の対象には、該当するファイルか同じディレクトリのモジュールに追加します。複数ファイルのターゲットは `main.rs` で子モジュールを宣言します。
- 新しいターゲットは `<分野>/<名前>.rs` または `<分野>/<名前>/main.rs` に置き、[Cargo.toml](../Cargo.toml) の `[[test]]` に登録します。ステージ後に `perl tools/bin/kataron-dev architecture` で登録漏れを調べられます。
- 複数ターゲットが使う補助処理は [common](common/)、入力と期待値は [fixtures](fixtures/)、Lean による検証は [proofs](proofs/) に置きます。
- 単一のライブラリ内で完結する検査は対応する [Rust パッケージ](../src/) に置きます。Perl 配布物のテストは [perl/t](../perl/t/)、開発ツールのテストは [tools/t](../tools/t/) にあります。[検証手順](../docs/development/verification.md)に実行環境をまとめています。
