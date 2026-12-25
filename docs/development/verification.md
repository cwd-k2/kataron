# Development policy

Keep a single current grammar. When syntax or APIs change, migrate implementations, examples, documentation and tests together. Test the behavior of current programs and the invariants of the current grammar. Remove superseded paths and fixtures, including tests whose sole purpose is to reject a previous spelling.

## Build and test independently

Run commands from the repository root unless a directory is specified. Rust 1.88 or later supports the let chains used by the checker. The root manifest sets the edition, resolver, package versions, local dependencies and lint policy. Keep the workspace lockfile in version control.

| Scope | Task | Direct command or requirements |
| --- | --- | --- |
| CLI only | `mise run cli` | `cargo build --locked -p kataron-tools --no-default-features --bin kataron` |
| CLI and LSP | `mise run build` | `cargo build --locked --workspace` with a C compiler |
| Library in isolation | | `cargo test --locked -p kataron-types` or select a package from [architecture](architecture.md#build-boundaries) |
| Rust checks | `mise run lint` | `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| Standalone analysis | `mise run standalone` | See the root README. Executable cases use Perl 5.40+ |
| Stock Perl | | `perl Makefile.PL && make && make test` with matching interpreter headers |
| Magic v2 | `mise run xs` | `sh tools/build-perl.sh && local/perl/bin/perl Makefile.PL && make` |
| Integration | `mise run test` | Rust tests, Perl tests, examples and `python3 tools/check-orders-http.py` using the local Magic interpreter |
| Editor | `mise run editor` | In `editors/vscode`, run `npm ci --ignore-scripts` then `npm run build` for strict TypeScript checking and bundling. Use `npm run package` for a VSIX |
| Documentation | `mise run docs` | Install MkDocs, Material and `./tools/pygments-kataron`, then run `mkdocs build --strict` |

When changing Perl interpreters, clean the previous MakeMaker output with `make realclean` before configuring the new build. Keep its `blib` and interpreter together. Run `perl Makefile.PL` again after adding modules or headers. The scanner has a single source tree with separate compiler outputs for Cargo and MakeMaker.

## Repository layout

| Path | Contents |
| --- | --- |
| `interfaces/lib/` | Opt-in external declarations checked against pinned source by `python3 tools/bench/corpus/catalog.py` |
| `tests/fixtures/interfaces/` | Static consumer examples checked without network requests or loading the upstream Perl modules |
| `example/` | Runnable programs and their supporting modules and declarations |
| `tests/fixtures/daily/` | Small scripts and input data for comparison with the typed examples |
| `tests/fixtures/standalone/` | Self-contained multi-file Perl project for workspace tests |
| `tests/fixtures/language/` | Type notation and scalar operator cases |
| `tools/bench/corpus/` | Pinned library, interface, script and editor probes with reviewed diagnostics in `audit/` |
| `tools/bench/runtime/` | Perl runtime and Magic measurements |
| `tools/bench/workspace.rs` | Incremental analysis benchmark. Run `cargo run --locked --release --example bench_workspace -- 500` |

## Validation

Run `mise run test` or the explicit commands in the README. The type parser round-trips tests/fixtures/language/types.json. The stock and native emitters run the same reference fragments and example programs. Operator fixtures specify inputs and results independently of the parser. Rust integration tests start the checker and language server as separate processes from the same executable and exercise CHECK, UTF-16 positions and stale changes. Perl tests cover scalar stores, result count, argument checks and constructor dispatch.

Sources include [Perl context](https://perldoc.perl.org/perldata#Context), [attributes](https://perldoc.perl.org/attributes), [Perl operators](https://perldoc.perl.org/perlop), the [Perl grammar](https://github.com/tree-sitter-perl/tree-sitter-perl) and the [language server protocol](https://microsoft.github.io/language-server-protocol/).

## Regression checks

Compare incremental reports with a new workspace after editing calls, exported types, missing definitions and inheritance. Exercise both a diagnostic and its repair. Check that unrelated files retain their old reports. See [analysis decisions](../decisions/analysis.md).

Run the [corpus checks](../audit/perl-corpus.md) when changing inference or diagnostics. Keep versioned source locations, the code, message and previous hint count for each reviewed diagnostic. Recheck original inputs before applying temporary controls. Do not relax the limits to accommodate a regression. Measure [editor latency](../reviews/editor.md) separately from cold CLI time.

## Documentation

Run `mkdocs build --strict`. Keep behavior in the reference, implementation ownership in [architecture](architecture.md), acceptance results in reviews and per-finding evidence in the audit. When moving a page, update the navigation and executable example tests together.
