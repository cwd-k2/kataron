# Kataron

Kataron checks Perl programs, infers types across local modules and provides a language server. Add annotations to the boundaries that matter. The checker and editor never load the application.

**Development preview (0.1.0)** · [日本語で試す](docs/try-ja.md) · [目的別ガイドと ADT](docs/guide-ja.md) · [手元のデータで試す](example/tools/) · [Plain Perl example](example/first/)

## Feature examples

[機能別サンプルと期待出力](example/README.md) · [Static functions and Meta](example/README.md#static) · [Modules](example/README.md#modules) · [Proofs](example/README.md#proofs) · [Contracts](example/README.md#runtime) · [CLI and LSP](example/README.md#tools)

From a source checkout, run `sh example/verify.sh core` with Perl 5.40+ and the Rust build prerequisites. It checks the whole example tree, runs the standalone lessons, replays proofs and exercises a live language server. The [verification guide](example/README.md#verify) covers Magic v2, the Perl applications and the Plack services.

## Working with other Perl tools

Keep Perl::Critic policies and perltidy on regular Perl sources. Put contracts in adjacent `.pt` files when the source must stay compatible with existing tools. With Perl Navigator, set [`kataron.server.mode` to `companion`](editors/vscode/README.md#using-perl-navigator) to keep type diagnostics and hints without a second completion or formatting provider.

[既存ツールとの併用とライブラリの選び方](docs/ecosystem-ja.md) · [Static providers](docs/rules/providers.md#framework-adapters) · [Runtime adapters](docs/reference/extensions.md#keep-an-existing-typetiny-constraint)

## What works today

- [x] Inspect inferred types in unannotated Perl scripts and local modules with the CLI or VS Code.
- [x] Add a `.pt` file beside existing Perl code and enforce strict checks one function or module at a time.
- [x] Model [distinct outcomes with an ADT](docs/guide-ja.md) using packages and a union. Check that `match` handles every case.
- [x] Check records, generics and callback effects. Opt into runtime contracts with `use Kataron ':runtime';`.
- [x] [Migrate one billing function](example/migration/) from Data::Validator and Function::Return while keeping Moo, Mouse and Type::Tiny constraints.
- [x] Check selected Plack and DBI calls, including [parameter and upload lookups](docs/reviews/argument-dispatch.md), with experimental profiles.
- [x] Check an entire application in strict mode, as in [Depot](docs/current/status.md#depot) (55 modules).

**Still open**

- [ ] Resolve arbitrary dynamic dispatch and runtime role composition. Some calls remain `Unchecked`.
- [ ] Verify all paths involving mutable aliases and exceptions. The [safety proof](docs/audit/guarded-returns.md) covers a limited subset.
- [ ] Pass strict checks across a real application with 10,000–50,000 handwritten lines of Perl.

See [current support](docs/current/status.md) and [tested configurations](docs/reviews/preview.md).

## Try one function

This example needs Rust 1.88+, Cargo, a C compiler and Perl. You can skip the XS extension. From the repository root, run

```sh
cargo build --release --locked --bin kataron
perl -Iexample/first/lib example/first/show.pl
./target/release/kataron check --strict --types --root example/first
```

Change `42` to `'oops'` in [show.pl](example/first/show.pl) and repeat the last two commands. Perl prints `job-oops`. The checker reports a wrong argument using [Ticket.pt](example/first/lib/Ticket.pt). Restore `42` to clear the error.

## Try the preview on your own code

Start with a small script or an existing module. Use `kataron check --types file.pl` for discovery and [scope strict checking](docs/reference/tools.md#strict-checks-in-a-mixed-project) to a function you own.

[Report a problem](https://github.com/cwd-k2/kataron/issues/new/choose) in English or Japanese. A valid program rejected by the checker and an invalid program accepted by it are both useful. [Contribute a regression or library declaration](.github/CONTRIBUTING.md).

To assemble a local CLI, first example and optional VS Code client in an unused directory, run the following from a Git checkout with Perl 5.36+ and the build prerequisites above. Omit `--vscode` to skip Node.js and npm.

```sh
perl tools/bin/kataron-dev preview --vscode --output ../kataron-preview
../kataron-preview/kataron check --strict --types --root ../kataron-preview/example/first
```

The [editor instructions](editors/vscode/README.md) explain how to install the VSIX and select this binary.

## Writing contracts in Perl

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

For static checking and editor support, install the CLI from this checkout with Rust 1.88+, Cargo and a C compiler. Checking a file does not run the program.

```sh
cargo install --locked --path .
kataron check --strict --types example/generics.pl
kataron --help
```

For a CLI-only installation, use `cargo install --locked --path . --no-default-features`. This omits the language server and semantic editor packages.

For direct execution with Perl 5.40+, build the [Perl extension](perl/) with matching development headers, Make and a C compiler. Use the same interpreter for installation and execution.

```sh
(cd perl && perl Makefile.PL && make && make test && make install)
perl example/generics.pl
```

To try the extension without installing it, omit `make install` and run `perl -Mblib=perl example/generics.pl` from the repository root. Plain `use Kataron;` has no Rust dependency. The opt-in flags require `kataron` on `PATH` or an executable path in `KATARON_BIN`.

| Import in a Perl file | Behavior of `perl script.pl` |
| --- | --- |
| `use Kataron;` | Read annotations and run ordinary Perl |
| `use Kataron ':check';` | Also reject static errors during compilation |
| `use Kataron ':runtime';` | Install runtime contracts and enable `validate` and `resolve` |
| `use Kataron qw(:check :runtime);` | Both checks, with verified check elimination where supported |

## Using Kataron

For [gradual adoption](docs/reference/tools.md#strict-checks-in-a-mixed-project), run `kataron check --root . --strict-path lib/Billing` or select one function with `--strict-sub Invoice::total`. Both keep existing callers in the analysis. Use `--baseline` with a previous JSON report to distinguish existing findings from regressions.

- [Commands and editor setup](docs/reference/tools.md) cover `kataron check`, `run`, `emit`, `fmt`, proofs and `lsp`. The [VS Code client](editors/vscode/) starts the server automatically.
- [Literal proofs](example/proofs/integers.pl) check the same integer predicates at analysis time and in Perl.
- [Rule identities](docs/rules/providers.md#rule-identity) let packages use the same local name. The [train example](example/README.md#proofs) verifies certificates with the modules in reverse order.
- [Syntax](docs/reference/syntax.md), [types](docs/reference/types.md), [effects](docs/reference/effects.md) and [proofs](docs/reference/constraints.md) describe the language.
- [External type declarations](docs/reference/extensions.md) can live beside Perl files or on Perl's search path. The [optional collection](ext/) is available with `-Iext/lib`.
- The [inventory example](docs/reference/extensions.md#object-systems) follows a Moo constructor through validation, conversion and generated readers in plain Perl.
- [Depot](example/depot/) handles purchasing, stock reservations, shipping and refunds with strict checking across the entire application.
- [Command-line examples](example/tools/) measure Git changes, inspect PNG dimensions, summarize Plack logs and reconcile payments. [More examples](example/) cover language features and complete applications.
- [Current support](docs/current/status.md) and the [roadmap](docs/roadmap/overview.md) describe scope and limitations.

## Development

Kataron is a work in progress. The Rust workspace, Perl distribution and VS Code extension stay at `0.1.0` during this period. Use the Git commit for exact build identification. If a build needs a separate label, append a suffix to `0.1.0` without incrementing the numeric version.

See the [module index](docs/development/modules.md) and [入力から診断まで](docs/development/data-flow-ja.md) to trace changes across packages. Follow the [architecture review guide](docs/development/architecture-review.md) for changes to component responsibilities and for whole-system reviews at milestones.

After cloning, run `perl tools/bin/kataron-dev hooks` once to enable the [local checks](docs/development/verification.md#git-hooks). Commit and push hooks check the proposed tree layout and Rust formatting. Run the test suites separately. Use `perl tools/bin/kataron-dev test-deps` to prepare the isolated interpreter and pinned Moo, Mouse, Type::Tiny, Data::Validator and Function::Return test dependencies. These dependencies are confined to development tests.

Run `cargo test --locked --workspace` to include library tests after building XS. For development-only commands, run `perl tools/bin/kataron-dev help` and see the [tooling guide](tools/README.md). Start with the [repository layout](docs/development/layout.md), [architecture](docs/development/architecture.md) and [build and verification guide](docs/development/verification.md).
