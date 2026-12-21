# Typist

Perl type contracts with a Rust checker and language server. The Perl module has no non-core dependencies. The checker reads source without loading the application.

```perl
use v5.40;
use Typist;

sub port_or_default :T(Int? -> Int) ($port = undef) {
    $port // 8080
}

my $port = port_or_default(0);       # 0
my $default = port_or_default();     # 8080
my $bad = port_or_default("http");   # TypeMismatch at "http"
```

This is the breaking development branch. [Migration notes](docs/migration.md) describe the supported language and the changes from the Perl-only implementation.

## Type notation

Use `:T` on a lexical scalar or a named sub. In `[{id: Int, name?: Str}]` the name key may be absent. In `{Int?}` each hash value may be undef. See the [notation index](docs/types.md), [typing rules](docs/typing.md) and [working examples](example/types.pl).

## Type libraries and objects

[Extensions](docs/extensions.md) shows how to share checked scalar types, check subtype claims during compilation and reuse constraints with Moo and Mouse. See the [working examples](example/extension). Both frameworks are optional.

## Constraints and proofs

```perl
use v5.40;
use Typist -check;

BEGIN { prove 'Int <: Num' }
sub twice :T(<A> A -> Num where A <: Num) ($x) { $x + $x }
say twice(21);
```

A requirement is a local assumption in the body and a proof obligation at a call. [Constraints and proofs](docs/constraints.md) covers structural inclusion, [user-defined predicates](example/extension/Local/Printable.pm) and [source certificates](example/extension/constraints.pl).

## User-defined inference

Define facts, recursive rules and proof goals in [Perl](docs/rules.md). The examples implement [nested array inference](example/extension/Local/Nested.pm), [object declarations](example/extension/Local/Objects.pm) and [schema-based call rules](example/extension/Local/Rules.pm). Regenerate the v2 manifest with `perl -Ilib typist.rules.pl` after changing a provider. The CLI and LSP use the same data without executing Perl. See [compilation and inference phases](docs/phases.md).

## Build and run

Use Perl 5.40 or newer, Cargo with Rust 1.85 or newer, and a C compiler for the Perl grammar.

```sh
cargo build --locked
cargo run --locked --bin typist-check -- --strict example
perl -Ilib example/ports.pl
perl -Ilib example/result.pl
```

The examples print `0`, `8080` and then `user 42`, `no user`. Install both tools with `cargo install --locked --path .`. Add Cargo's bin directory to PATH. For the Perl module, use `perl -Ilib` in this checkout or run `perl Makefile.PL`, `make test` and `make install` with your preferred Perl installation.

| Entry point | Behavior |
| --- | --- |
| `use Typist` | Accepts attributes and installs declaration helpers. Explicit constructors check their payloads. |
| `use Typist -runtime` | Adds named subroutine contracts and checked scalar stores. |
| `use Typist -check` | Runs typist-check once at CHECK for saved files that opted in. A failed check stops execution. |
| `typist-check --json FILE` | Reports diagnostics, including unresolved checks. Pass additional files or a directory for cross-file resolution. |
| `typist-check --prove` | Pass source paths for prove and where obligations, or omit paths for manifest goals. Replay with `typist-check --verify proof.json` and the same paths. |
| `typist-lsp` | Serves editors over standard input and output. Loads the workspace lib directory and overlays open buffers. |

## Test

```sh
cargo fmt --check
cargo test --locked
prove -l t
```

Or run `mise run test`. The Rust integration tests launch Perl, the CLI and the language server.

[Usage](docs/index.md) · [Type system](docs/types.md) · [Architecture](docs/architecture.md) · [Migration](docs/migration.md)
