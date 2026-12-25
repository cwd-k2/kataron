# Development policy

Keep a single current grammar. When syntax or APIs change, migrate implementations, examples, documentation and tests together. Test the behavior of current programs and the invariants of the current grammar. Remove superseded paths and fixtures, including tests whose sole purpose is to reject a previous spelling.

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

Run `mise run test` or the explicit commands in the README. The type parser round-trips tests/fixtures/language/types.json. The stock and native emitters run the same reference fragments and example programs. Operator fixtures specify inputs and results independently of the parser. Rust integration tests start both binaries over real process boundaries and exercise CHECK, UTF-16 positions and stale changes. Perl tests cover scalar stores, result count, argument checks and constructor dispatch.

Sources include [Perl context](https://perldoc.perl.org/perldata#Context), [attributes](https://perldoc.perl.org/attributes), [Perl operators](https://perldoc.perl.org/perlop), the [Perl grammar](https://github.com/tree-sitter-perl/tree-sitter-perl) and the [language server protocol](https://microsoft.github.io/language-server-protocol/).

## Regression checks

Compare incremental reports with a new workspace after editing calls, exported types, missing definitions and inheritance. Exercise both a diagnostic and its repair. Check that unrelated files retain their old reports. See [analysis decisions](../decisions/analysis.md).

Run the [corpus checks](../audit/perl-corpus.md) when changing inference or diagnostics. Keep versioned source locations, the code, message and previous hint count for each reviewed diagnostic. Recheck original inputs before applying temporary controls. Do not relax the limits to accommodate a regression. Measure [editor latency](../reviews/editor.md) separately from cold CLI time.

## Documentation

Run `mkdocs build --strict`. Keep behavior in the reference, implementation ownership in [architecture](architecture.md), acceptance results in reviews and per-finding evidence in the audit. When moving a page, update the navigation and executable example tests together.
