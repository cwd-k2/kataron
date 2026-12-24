# Kataron

Static checking, optional runtime contracts and editor support for Perl. The CLI and language server share a Rust analyzer.

## Standalone tools

From the checkout, install both commands with Cargo (Rust 1.85+ and a C compiler).

```sh
cargo install --locked --path .
kataron-check --strict --types --root fixtures/standalone
```

The [sample application](fixtures/standalone) contains ordinary Perl modules and a test. The analyzer reads source without loading modules, running a build or requiring XS. Run `kataron-check --verbose` in a project directory to see unresolved checks, or start `kataron-lsp` over stdio. Use `--json --types` for machine-readable positions and inferred declarations.

Try an explicit contract through standard input.

```sh
echo 'sub identity<T: Type>[Pure]($x: T): T { $x } my $n = identity(42);' | kataron-check --types -
```

The [inline syntax](docs/provisional-syntax.md) is supported by the static tools. Stock Perl cannot execute these annotations. See [sharing types](docs/extensions.md) and [gradual adoption](docs/tools.md#gradual-adoption).

## Optional runtime contracts

The executable examples below use [Magic v2](docs/magic.md) and an XS keyword plugin on a custom Perl 5.45.6 build.

```perl
use v5.40;
use Kataron;

type UserId = Int;
data Result(a, e) = Ok(a) | Err(e);

sub identity :T(a -> a) ($x) { $x }

my $count :T(UserId) = identity(42);
my $title :T(Str) = identity('answer');
```

Declarations are compiled as Perl reads the file. Use `BEGIN` for [computed declarations](docs/keywords.md#computed-declarations). The development syntax is provisional.

Here `a` stands for the caller's type. Each call makes a fresh choice. The implementation must work for every choice.

### Build the runtime

Use Rust 1.85+, Cargo, a C compiler, make, curl, tar and sha256sum. The bootstrap builds Perl 5.45.6 with Value Magic in an isolated local directory. This interpreter is experimental.

```sh
sh tools/build-perl.sh
export PATH="$PWD/local/perl/bin:$PATH"
perl Makefile.PL && make
cargo build --locked
target/debug/kataron-check --strict example
perl -Mblib example/generics.pl
perl -Mblib example/magic.pl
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
| Look up standalone syntax | [Provisional syntax](docs/provisional-syntax.md) |
| Review the standalone and CPAN adoption plan | [Perl ecosystem](docs/ecosystem.md) |

## Verification

Run the standalone acceptance tests without building the runtime.

```sh
cargo test --locked --test standalone
cargo test --locked --test tools standalone_
```

For the whole suite use the runtime PATH above. Run `mise run bench` for the [runtime measurements](docs/magic.md#measurements).

```sh
perl Makefile.PL && make
cargo fmt --check
cargo test --locked
make test
```

`mise run test` also checks the examples. The integration suite starts the CLI and LSP and exercises the Perl CHECK bridge. Moo and Mouse are optional test dependencies.
