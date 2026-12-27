# Getting started

[日本語で試す](try-ja.md) · [型で何をしたいかから選ぶ](guide-ja.md) · [Report an issue](https://github.com/cwd-k2/kataron/issues/new/choose)

Kataron infers types from ordinary Perl and accepts inline contracts. You can keep your code and contracts in the same file. A separate `.pt` file is optional.

[既存の Perl ツールとの併用](ecosystem-ja.md) · [Perl 組み込み関数の型とエフェクト](reference/perl-builtins.md) · [入力から診断まで](development/data-flow-ja.md)

To check programs or use the language server, install the `kataron` executable with Rust 1.88+, Cargo and a C compiler.

```sh
cargo install --locked --path .
kataron check --strict --types --root tests/fixtures/standalone
```

The fixture contains two ordinary Perl modules and a test. The checker reads their source without importing them. Changing a field access in the test from `->{stock}` to `->{missing}` produces an unknown-field diagnostic.

To run annotated files directly, build the XS extension with Perl 5.40+, development headers, a C compiler and Make.

```sh
(cd perl && perl Makefile.PL && make && make test && make install)
```

## Language design

[静的言語と Perl の境界](decisions/static-language-ja.md) · [記法一覧と移行案](decisions/notation-ja.md)

These design notes distinguish current syntax from proposals. See [the executable examples](reference/syntax.md) for the current release.

## A first contract

Save this as `demo.pl`.

```kataron
use Kataron;

sub port_or_default($port: Int | Undef = undef): Int {
    $port // 8080
}

say port_or_default(0);
say port_or_default();
```

`Int | Undef` permits a missing value. The default permits omission of the argument. Perl's defined-or operator preserves zero. With static checking enabled, passing `'http'` produces a type error at the call.

```sh
perl demo.pl
kataron check --strict --explain demo.pl
```

The first command prints 0 and 8080. The second checks the source without executing it. See [direct execution](reference/tools.md#direct-execution) for opt-in checks. You can also inspect the generated program with `kataron emit demo.pl`.

## Choose the entry point

| Command | Executes project code | Purpose |
| --- | --- | --- |
| `perl demo.pl` | Yes | Run with the installed syntax extension |
| `kataron check --types` | No | List declarations and their inferred types |
| `kataron lsp` | No | Edit source over stdio |
| `kataron fmt` | No | Print normalized annotation spacing |
| `kataron prove` or `kataron verify` | No | Generate or replay evidence |
| `kataron runtime-proofs` | No | Export native runtime evidence |
| `kataron emit` | No | Emit Perl including boundary checks |
| `kataron run` | Yes | Execute a trusted program |
| `kataron materialize` | Yes | Evaluate trusted declaration generators |

See the [syntax reference](reference/syntax.md), [CLI and editor](reference/tools.md), [module imports](reference/extensions.md) and [runtime checks](reference/magic.md).


## Documentation map

| Question | Page |
| --- | --- |
| What works today? | [Current support](current/status.md) |
| What can I write? | [Syntax](reference/syntax.md), [types](reference/types.md), [tools](reference/tools.md) |
| How do I extend checking? | [Rule providers](rules/providers.md) |
| How is the implementation organized? | [Architecture](development/architecture.md), [decisions](decisions/analysis.md), [development checks](development/verification.md) |
| How do we maintain component boundaries? | [Architecture review](development/architecture-review.md) |
| How was it evaluated? | [Editor review](reviews/editor.md), [diagnostic audit](audit/perl-corpus.md) |
| What has changed and what is planned? | [History](history/milestones.md), [roadmap](roadmap/overview.md) |
