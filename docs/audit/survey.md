# Additional distribution survey

Run `python3 tools/bench-perl-libs.py --survey --runs 3 --lsp target/release/kataron-lsp`. The archive, baseline and CLI options match the [acceptance suite](perl-corpus.md). The two populations are kept separate so that additional releases cannot hide a regression against the original sample.

These 62 modules contain 862 indexed functions. The [survey ledger](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-survey.csv) records the exact location, previous number of hints, diagnostic and disposition of all 57 prior findings. The runner verifies all 34 outstanding diagnostics and rejects additional hints at any reviewed location. The raw and annotated runs each have 2,015 hints against a ceiling of 2,050. These workspaces have no zero-error guard control yet.

| Distribution | Modules | Lines | Prior errors | Errors | Prior Unchecked | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [JSON-PP-4.16](https://cpan.metacpan.org/authors/id/I/IS/ISHIGAKI/JSON-PP-4.16.tar.gz) | 2 | 3,185 | 2 | 2 | 269 | 267 | 144.7 | 20,608 |
| [HTML-Tree-5.07](https://cpan.metacpan.org/authors/id/K/KE/KENTNL/HTML-Tree-5.07.tar.gz) | 6 | 7,812 | 10 | 10 | 347 | 345 | 237.3 | 21,248 |
| [CGI-4.66](https://cpan.metacpan.org/authors/id/L/LE/LEEJO/CGI-4.66.tar.gz) | 9 | 5,913 | 17 | 14 | 549 | 527 | 319.0 | 22,360 |
| [Template-Toolkit-3.102](https://cpan.metacpan.org/authors/id/T/TO/TODDR/Template-Toolkit-3.102.tar.gz) | 45 | 27,286 | 28 | 8 | 1,046 | 876 | 970.5 | 41,240 |
| Total | 62 | 44,196 | 57 | 34 | 2,211 | 2,015 | | |

## Results by cause

- CGI cleared three findings. Perl executes a post-test `do` block at least once. The two case-normalization calls use unary plus to pass the operand to `lc`. Remaining findings concern request lengths, numeric environment values, port numbers and conditional initialization of interdependent table dimensions.
- Template Toolkit cleared 20 findings. Six counters come from a fixed list repetition, five operands combine numeric and boolean alternatives, and nine findings involved path-specific index operations. The eight open cases involve timestamps, split tokens, optional feature registration, state stack bounds and numeric string comparison.
- HTML::Tree still has ten findings involving the shape of mutable traversal stacks and dotted numeric addresses.
- JSON::PP still has two findings involving a limit assigned during `BEGIN` and a decimal token built by concatenation. The analyzer does not run initialization code.

These are outstanding review cases, not confirmed upstream defects. A decline in the total error count alone is insufficient evidence of improved precision.

## Partial types

Of 4,225 matching declarations, ten became complete and eight acquired an unknown component. All eight are `$item` or `$ident` parameters in `Template::Stash` and `Template::Stash::Context`. Indexing under a signed decimal match used to impose a numeric parameter requirement on every path, even paths that handle array references or names. The guard now establishes numeric use only inside its branch. The full input domain remains unresolved. These eight changes are excluded from precision gains.

## Annotation controls

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `JSON::PP::get_max_depth` | `[Pure](+{ max_depth: Int }) -> Int` | 267 | 265 |
| `HTML::Element::_int2int` | `[Pure](Int) -> Int` | 345 | 127 |
| `CGI::Util::ascii2ebcdic` | `[Pure](Str) -> Str` | 527 | 9 |
| `Template::Iterator::count` | `[Pure](+{ COUNT: Int }) -> Int` | 876 | 10 |

The four contracts cover a depth accessor, a scalar identity helper, character conversion and an iterator count. Each must preserve the raw diagnostics. The harness checks a valid call, a bad argument, a false return annotation and the corresponding unsaved edit and repair. Only the checked boundaries are covered.
