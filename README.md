# Kataron

Kataron checks Perl programs, infers types across local modules and provides a language server. Add annotations to the boundaries that matter. The checker and editor never load the application.

```perl
use Kataron;

def Pair<A: Type, B: Type>: Type = +{ first: A, second: B };

sub swap<A: Type, B: Type>($p: Pair<A, B>): Pair<B, A> {
    +{ first => $p->{second}, second => $p->{first} }
}

my $input: Pair<Int, Str> = +{ first => 42, second => 'answer' };
my $output = swap($input);
say $output->{second};
```

Kataron infers `[Pure]` for `swap` from its body. Adding `[Pure]` explicitly makes it a requirement, so adding `say` to that function would fail checking. See [effect inference](docs/reference/effects.md).

The result has type `Pair<Str, Int>`. The program prints `42`. The [complete example](example/generics.pl) also constructs and matches a generic result.

## Install and run

Build the Perl extension with Perl 5.40+, its development headers, Make and a C compiler. Use the same Perl for installation and execution.

```sh
perl Makefile.PL
make
make test
make install
perl example/generics.pl
```

You can also run `perl -Mblib example/generics.pl` immediately after `make`. The default `use Kataron;` enables signatures, `say` and the Kataron syntax in the current lexical scope. Perl runs the original file without a transpilation step, Rust linkage, an external command or implicit type checks. For example, `my $n: Int = 'wrong';` runs as an ordinary assignment.

For static analysis, the language server or opt-in checking, install the `kataron` executable with Rust 1.88+, Cargo and a C compiler.

```sh
cargo install --locked --path .
kataron --help
kataron check --strict --types --no-project-rules tests/fixtures/daily example/daily
kataron check --strict --types --root tests/fixtures/standalone
kataron check --strict example
kataron run example/generics.pl
kataron emit example/result.pl > compiled.pl
perl compiled.pl
```

See the [command reference](docs/reference/tools.md#commands) for formatting, proofs and editor integration.

The [Cargo workspace](docs/development/architecture.md#build-boundaries) builds independently of XS. For a checker-only installation, use `cargo install --locked --path . --no-default-features --bin kataron`. This omits the language server and its dependencies.

| Import in a Perl file | Behavior of `perl script.pl` |
| --- | --- |
| `use Kataron;` | Read annotations and run ordinary Perl |
| `use Kataron ':check';` | Also reject static errors during compilation |
| `use Kataron ':runtime';` | Install runtime contracts and enable `validate` and `resolve` |
| `use Kataron qw(:check :runtime);` | Both checks, with verified check elimination where supported |

The flags require `kataron`. A [Magic v2 build](docs/reference/magic.md) adds native guards and proof installation. See [direct execution](docs/reference/tools.md#direct-execution) for the behavior of type-directed operations.

For a small backend, try the [checkout example](example/checkout). The CGI script validates a query and returns JSON. The pricing module checks stock and computes shipping in whole yen. The [receipt](example/checkout/receipt.pl) shows how inferred types follow nested field reads into local variables.

The [order endpoint](example/checkout/orders.pl) validates a bounded POST body, prices orders on the server and commits inventory under a separate lock. GET reads back a receipt. After building the Perl extension, run `python3 tools/check-orders-http.py` to exercise retries and competing buyers through a temporary loopback server. The [checkout notes](docs/current/status.md#checkout-example) describe the fixture and its limits.

The [typed daily examples](example/daily) pair with [ordinary Perl fixtures](tests/fixtures/daily) for line input, TSV sums, word counts, collection transforms, dates, arguments, options, literal JSON and file paths. The fixtures also include a [typed calculation](tests/fixtures/daily/cost.pl). Run `perl tests/fixtures/daily/lines.pl tests/fixtures/daily/in.tsv` with ordinary Perl or `perl -Mblib example/daily/lines.pl tests/fixtures/daily/in.tsv` after building the extension. Both print `2`. See [coverage and limits](docs/current/status.md#daily-scripts).

The [shop fixture](tests/fixtures/standalone) is ordinary Perl. Extended programs use the [Kataron grammar](docs/reference/syntax.md). Run them with `kataron run` or save Perl source with `kataron emit`. The generated program embeds its boundary checks. Only run trusted code. The separate `kataron materialize` command executes compile-time generators.

Use `kataron check --verbose` for unresolved checks, `--strict` to fail on them, and `--explain --json` for proof steps and diagnostic origins. Start `kataron lsp` over stdio. The [VS Code client](editors/vscode) enables [semantic highlighting](docs/reference/tools.md#semantic-highlighting) for Perl and Kataron. An optional [dark palette](editors/vscode/examples/dark.json) gives fields, parameters and local variables distinct colors.

## Type an external Perl module

Put external declarations in [lib/Math/Trig.pt](example/interfaces/lib/Math/Trig.pt). The [caller](example/interfaces/angles.pl) stays ordinary Perl. The checker infers `Num` for both conversions. Perl loads the installed `Math::Trig` and prints `90`.

```sh
kataron check --strict --types example/interfaces/angles.pl
perl example/interfaces/angles.pl
```

A single-file check also picks up a matching sibling such as `app.pt` beside `app.pl` or `Catalog.pt` beside `Catalog.pm`. A literal `use Math::Trig` finds the interface under `lib/` even if the implementation is only installed in Perl.

Library authors can install `Shop/Catalog.pt` alongside `Shop/Catalog.pm`. When a caller writes `use Shop::Catalog`, both the CLI and the editor look up its declarations on [Perl's search path](docs/reference/extensions.md#installed-declarations). A local declaration takes precedence. Use `kataron check -I/path/to/lib app.pl` for an additional directory. See [external interfaces](docs/reference/extensions.md#external-interfaces) for exports, methods and checking implementations.

The [optional interface collection](interfaces/lib) covers selected calls in HTTP::Tiny, HTTP::Status, Mojo::URL, Mojo::Util and Module::Runtime. Check the [catalog client](tests/fixtures/interfaces/catalog.pl) without sending requests.

```sh
kataron check --no-project-rules --strict --types -Iinterfaces/lib tests/fixtures/interfaces/catalog.pl
```

The client uses ordinary Perl. The checker follows the URL through the HTTP call and infers `Str` for `$response->{content}` and `$body`. See [coverage and versions](docs/reference/extensions.md#optional-interface-collection).

## Examples

| Program | Demonstrates | Output |
| --- | --- | --- |
| [angles.pl](example/interfaces/angles.pl) | External Math::Trig signatures | 90 |
| [ports.pl](example/ports.pl) | Defaults and `Undef` | 0 and 8080 |
| [types.pl](example/types.pl) | Structural types and callbacks | 3 |
| [generics.pl](example/generics.pl) | Type parameters and results | 42 and 0 |
| [fold.pl](example/fold.pl) | Effect-polymorphic traversal of a recursive tree | 42, 12 and `2:3:7` |
| [logic.pl](example/proofs/logic.pl) | Higher-order proofs, recursive rules and scoped assumptions | Five source certificates with `kataron prove` |
| [result.pl](example/result.pl) | Nested matching | user 42 and no user |
| [magic.pl](example/magic.pl) | Checked projections and nominal data | 42 |
| [server.pl](example/extension/server.pl) | Imported refinements | 443 and 8080 |
| [constraints.pl](example/extension/constraints.pl) | Recursive evidence | value: 42 and 42 |
| [effects.pl](example/extension/effects.pl) | Effect polymorphism and open rows | 42 |
| [settings.pl](example/extension/settings.pl) | Literal-dependent results | localhost:8080 and 8080 |
| [nested.pl](example/extension/nested.pl) | A recursive inference rule | 42 and ok |

Run extension examples from the checkout root. The included rule manifest covers the provider-defined relations.

```sh
perl -Iexample/extension example/extension/server.pl
kataron run --strict --rules kataron.rules.json --root example/extension example/extension/server.pl
```

The [proof examples](docs/reference/constraints.md#worked-proofs) include a four-bit adder built from NAND gates and a river-crossing puzzle. Both ship as self-contained rule manifests.

The optional [object adapter](example/extension/objects.pl) also needs Moo and Mouse.

## Reference

- [Getting started](docs/index.md), [keywords](docs/reference/keywords.md) and [types](docs/reference/types.md)
- [Generics](docs/reference/generics.md), [effects](docs/reference/effects.md) and [proofs](docs/reference/constraints.md)
- [Sharing types](docs/reference/extensions.md), [gradual adoption](docs/reference/tools.md#gradual-adoption) and [providers](docs/rules/providers.md)
- [Typing](docs/reference/typing.md), [phases](docs/development/phases.md), [architecture](docs/development/architecture.md) and [native runtime](docs/reference/magic.md)
- [Current support](docs/current/status.md), [roadmap](docs/roadmap/overview.md) and [history](docs/history/milestones.md)
- [Analysis decisions](docs/decisions/analysis.md), [verification](docs/development/verification.md) and [editor latency](docs/reviews/editor.md)
- [21 released Perl scripts](docs/audit/scripts.md)
- [18-distribution acceptance suite](docs/audit/perl-corpus.md) and [four additional distributions](docs/audit/survey.md)

## Verification

With mise, run `mise run build` for the full executable or `mise run cli` for the checker. Use `mise run standalone` for the standalone tests and `mise run test` for the integration suite including Magic v2 and HTTP checkout. The [development guide](docs/development/verification.md) lists the separate editor and documentation builds.

The standalone suite needs no XS build. Run the executable examples with Perl 5.40+.

```sh
cargo fmt --all --check
cargo test --locked --workspace --exclude kataron-tools
cargo test --locked --test cli --test standalone --test invariants --test executable
cargo test --locked --test tools standalone_
cargo run --locked --release --example bench_workspace -- 500
```

For the full integration suite, use the same interpreter for building and loading XS.

```sh
sh tools/build-perl.sh
export PATH="$PWD/local/perl/bin:$PATH"
perl Makefile.PL && make
cargo build --workspace --locked
cargo test --workspace --locked
make test
PERL5LIB=blib/lib:blib/arch target/debug/kataron run --native --strict example/magic.pl
```

The development branch targets the current [Kataron syntax](docs/reference/syntax.md).
