# Kataron

Static checking, optional runtime contracts and editor support for Perl 5.40+. The CLI and language server share a Rust analyzer. The Perl module uses only core modules.

```perl
use v5.40;
use Kataron;

sub identity :T(a -> a) ($x) { $x }

my $count :T(Int) = identity(42);
my $title :T(Str) = identity('answer');
```

Here `a` stands for the caller's type. Each call makes a fresh choice. The implementation must work for every choice.

## Try it from this checkout

Use Rust 1.85 or newer, Cargo, a C compiler and Perl 5.40 or newer.

```sh
cargo build --locked
target/debug/kataron-check --strict example
perl -Ilib example/generics.pl
```

The [generic example](example/generics.pl) prints `42` and `0`. It defines a pair and a result type, swaps the pair, and handles success and failure. This is the development branch. No compatibility layer is installed.

| I want to… | Start here |
| --- | --- |
| Install Kataron and check a file | [Getting started](docs/index.md) |
| Look up an attribute, helper or import | [Keywords and API](docs/keywords.md) |
| Choose a type or compare two forms | [Type reference](docs/types.md) |
| Write a polymorphic function or define a type family | [Generics](docs/generics.md) |
| Preserve extra record fields | [Open rows](docs/generics.md#open-record-rows) |
| Infer callback effects and verify their bounds | [Effects](docs/effects.md) |
| Require evidence at calls or inspect a proof | [Constraints and proofs](docs/constraints.md) |
| Share types with Moo, Mouse or another library | [Extensions](docs/extensions.md) |
| Teach the checker about a Perl DSL | [Rule providers](docs/rules.md) |
| Configure the editor or interpret diagnostics | [Tools](docs/tools.md) |
| Understand inference and its limits | [Typing](docs/typing.md) and [compilation phases](docs/phases.md) |
| Change the analyzer or Perl distribution | [Architecture and tests](docs/architecture.md) |

## Verification

```sh
cargo fmt --check
cargo test --locked
prove -l t
```

`mise run test` also checks the examples. The integration suite starts the CLI and LSP and exercises the Perl CHECK bridge. Moo and Mouse are optional test dependencies.
