# Development policy

Keep a single current grammar. When syntax or APIs change, migrate implementations, examples, documentation and tests together. Test the behavior of current programs and the invariants of the current grammar. Remove superseded paths and fixtures, including tests whose sole purpose is to reject a previous spelling.

Pair the automated checks with the [architecture review](architecture-review.md) for each change and at milestones.

## Git hooks

Run `perl tools/bin/kataron-dev hooks` or `mise run hooks` once per clone. This sets the local `core.hooksPath` to `tools/hooks`. If you already use another hook directory, integrate the two entry points there instead. Restore the default with `git config --local --unset core.hooksPath`.

Both hooks check repository layout and run `cargo fmt --all --check` with Cargo offline. The commit hook checks the staged tree. The push hook checks each distinct outgoing tip tree once and ignores deletions. Temporary indexes keep unstaged files and generated products out of both checks. No compilation, test suite, framework installation or network access belongs in a hook.

## Selecting integration tests

Use the [directory map](layout.md#test-directories) to locate the suite. For example, `cargo test --locked --test workspace forwarding::` checks incremental changes in forwarding functions. List the full names with `cargo test --locked --test workspace -- --list`. When using `--exact`, include the module prefix shown in that list.

## Runtime tests

MakeMaker discovers tests recursively. Rerun `perl Makefile.PL` when adding or moving test files. The stock build includes `t/unit/`, `t/syntax/`, `t/contracts/` and `t/integration/`. Magic adds `t/native/` for CV hooks, value propagation, bundled providers and proof installation. Test drivers live under `t/lib/KataronTest/` and input programs under `t/fixtures/`. The compiler-dependent cases require a debug build or an explicit `KATARON_BIN`.

### Reproducing the object integration tests

Run `perl tools/bin/kataron-dev test-deps` or `mise run test-deps`. The command uses the pinned Magic interpreter, verifies the SHA-256 of each CPAN release in `tools/deps/perl.lock` and builds in dependency order. It verifies module locations and the Mouse XS backend before publishing an isolated installation keyed by the Perl ABI and the lockfile. A failed build leaves the previous installation intact. For offline setup use `--archives DIR` with the listed tarballs and, for a fresh interpreter, `perl-5.45.6.tar.gz`.

After `cargo build --locked`, run `perl tools/bin/kataron-dev test-native`. This command and `mise run test` require both object frameworks, Type::Tiny, Type::Params, Data::Validator and Function::Return. The [migration comparison](https://github.com/cwd-k2/kataron/blob/main/perl/t/integration/adoption/migration.t) exercises the scalar return hook and named inputs against the same orders at four stages. The test prefix is only added to the native test process. Direct MakeMaker tests keep these example dependencies optional for distribution users.

The parity test runs the same typed program with and without proof-based elimination, checking values, rejected inputs and observed native proof status. For a flagged import, setting `KATARON_NO_ELISION=1` disables portable projection and forwarding shortcuts and native result and pad proofs. This diagnostic setting does not enable checks on unflagged imports.

## Build and test independently

Run commands from the repository root unless a directory is specified. Rust 1.88 or later supports the let chains used by the checker. The root manifest sets the edition, resolver, package versions, local dependencies and lint policy. Keep the workspace lockfile in version control.

| Scope | Task | Direct command or requirements |
| --- | --- | --- |
| CLI only | `mise run cli` | `cargo build --locked -p kataron-tools --no-default-features --bin kataron` |
| CLI and LSP | `mise run build` | `cargo build --locked --workspace` with a C compiler |
| Library in isolation | | `cargo test --locked -p kataron-types` or select a package from [architecture](architecture.md#build-boundaries) |
| Rust checks | `mise run lint` | `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| Standalone analysis | `mise run standalone` | See the standalone commands below. Executable cases use Perl 5.40+ |
| Stock Perl | `mise run portable` | `(cd perl && perl Makefile.PL && make && make test)` with matching interpreter headers |
| Magic v2 | `mise run xs` | `perl tools/bin/kataron-dev perl && (cd perl && ../local/perl/bin/perl Makefile.PL && make)` |
| Integration | `mise run test` | Rust tests, Perl tests, examples and `perl tools/bin/kataron-dev checkout` using the local Magic interpreter |
| Editor | `mise run editor` | In `editors/vscode`, run `npm ci --ignore-scripts` then `npm run build` for strict TypeScript checking and bundling. Use `npm run package` for a VSIX |
| Documentation | `mise run docs` | Install MkDocs and Material, build the default binary, then run `perl tools/bin/kataron-dev docs --binary target/debug/kataron` |

When changing Perl interpreters, clean the previous MakeMaker output with `make -C perl realclean` before configuring the new build. Keep its `blib` and interpreter together. Run `perl Makefile.PL` in `perl/` again after adding modules or headers. The scanner has a single source tree with separate compiler outputs for Cargo and MakeMaker.

## Integration from a checkout

Use the same interpreter for building and loading XS. The [layout checks](layout.md) and archive tests use Git and Perl 5.36+. The dependency check reads Cargo metadata and resolves three production dependency graphs. A cold Cargo cache requires registry access. Use `cargo tree --locked -p kataron-tools --no-default-features -e normal,build` to inspect the CLI without the server and editor. Cargo defaults to the executable package. Use `cargo test --locked --workspace` for every package. Disabling default features on the binary excludes the server. A workspace-wide test still exercises every member explicitly. The full suite also exercises a loopback checkout server.

```sh
perl tools/bin/kataron-dev layout
perl tools/bin/kataron-dev architecture
prove -Itools/lib tools/t
perl tools/bin/kataron-dev test-deps
export PATH="$PWD/local/perl/bin:$PATH"
cargo build --locked --workspace
export KATARON_BIN="$PWD/target/debug/kataron"
perl tools/bin/kataron-dev test-native
cargo test --locked --workspace
PERL5LIB=perl/blib/lib:perl/blib/arch "$KATARON_BIN" run --native --strict example/magic.pl
"$KATARON_BIN" check --strict --rules example/extension/kataron.rules.json example
perl tools/bin/kataron-dev checkout
```

Use `cargo test --locked --workspace --exclude kataron-tools`, `cargo test --locked --test cli --test gradual --test standalone --test invariants --test executable` and `cargo test --locked --test tools standalone_` for the standalone subset. The incremental benchmark is `cargo run --locked --release --example bench_workspace -- 500`.

## Validation

Run `mise run test` or the commands above. The type parser round-trips tests/fixtures/language/types.json. The stock and native emitters run the same reference fragments and example programs. Operator fixtures specify inputs and results independently of the parser. Rust integration tests start the checker and language server as separate processes from the same executable and exercise CHECK, UTF-16 positions and stale changes. Perl tests cover scalar stores, result count, argument checks and constructor dispatch.

Sources include [Perl context](https://perldoc.perl.org/perldata#Context), [attributes](https://perldoc.perl.org/attributes), [Perl operators](https://perldoc.perl.org/perlop), the [Perl grammar](https://github.com/tree-sitter-perl/tree-sitter-perl) and the [language server protocol](https://microsoft.github.io/language-server-protocol/).

## Regression checks

Compare incremental reports with a new workspace after editing calls, exported types, missing definitions and inheritance. Exercise both a diagnostic and its repair. Check that unrelated files retain their old reports. See [analysis decisions](../decisions/analysis.md).

Run the [corpus checks](../audit/perl-corpus.md) when changing inference or diagnostics. Keep versioned source locations, the code, message and previous hint count for each reviewed diagnostic. Recheck original inputs before applying temporary controls. Do not relax the limits to accommodate a regression. Measure [editor latency](../reviews/editor.md) separately from cold CLI time.

## Documentation

Run `perl tools/bin/kataron-dev docs --binary target/debug/kataron`. Keep behavior in the reference, implementation ownership in [architecture](architecture.md), acceptance results in reviews and per-finding evidence in the audit. When moving a page, update the navigation and executable example tests together. The strict build rejects omitted pages, missing targets and broken anchors. Use relative links between pages in `docs/`. Link to files outside that directory with a full repository URL. Only the documentation tree is staged for the site.

## Local acceptance

`mise run test` runs both Perl suites in sequence, rebuilding XS when the interpreter changes. It also runs Clippy, architecture and tooling checks, Rust workspace tests including Depot, example programs and the loopback HTTP checkout. For direct commands, run `perl tools/bin/kataron-dev test-portable` after building the binary and before switching to the native interpreter. Each suite cleans previous MakeMaker output in the distribution directory.

Run `perl tools/bin/kataron-dev sqitch --source ../sqitch` separately with the [application dependencies](../audit/sqitch.md) available. It exports the pinned Git revision without fetching it, compares the edited and repaired reports, saves the unsuppressed report in `target/sqitch-strict.json` and runs the SQLite suite. A failed strict check fails this command even when the application tests pass. GitHub Actions only builds and publishes the documentation.
