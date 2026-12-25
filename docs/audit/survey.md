# Additional distribution survey

Run `python3 tools/bench-perl-libs.py --survey --runs 3 --lsp target/release/kataron-lsp`. The archive, baseline and CLI options match the [acceptance suite](perl-corpus.md). The two populations are kept separate so that additional releases cannot hide a regression against the original sample.

These 62 modules contain 899 indexed functions. The [survey ledger](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-survey.csv) records the exact location, previous number of hints, diagnostic and disposition of 59 reviewed findings. The runner verifies all 31 outstanding diagnostics and rejects additional hints at any reviewed location. The raw and annotated runs each have 1,899 hints against a ceiling of 1,960. These workspaces have no zero-error guard control yet.

| Distribution | Modules | Lines | Prior errors | Errors | Prior Unchecked | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [JSON-PP-4.16](https://cpan.metacpan.org/authors/id/I/IS/ISHIGAKI/JSON-PP-4.16.tar.gz) | 2 | 3,185 | 2 | 2 | 266 | 237 | 172.7 | 20,736 |
| [HTML-Tree-5.07](https://cpan.metacpan.org/authors/id/K/KE/KENTNL/HTML-Tree-5.07.tar.gz) | 6 | 7,812 | 5 | 5 | 344 | 338 | 369.9 | 21,504 |
| [CGI-4.66](https://cpan.metacpan.org/authors/id/L/LE/LEEJO/CGI-4.66.tar.gz) | 9 | 5,913 | 14 | 16 | 507 | 504 | 292.8 | 22,668 |
| [Template-Toolkit-3.102](https://cpan.metacpan.org/authors/id/T/TO/TODDR/Template-Toolkit-3.102.tar.gz) | 45 | 27,286 | 8 | 8 | 817 | 820 | 1318.3 | 41,904 |
| Total | 62 | 44,196 | 29 | 31 | 1,934 | 1,899 | | |

## Results by cause

- CGI previously cleared three findings. Perl executes a post-test `do` block at least once. The two case-normalization calls use unary plus to pass the operand to `lc`. Remaining findings concern request lengths, numeric environment values, port numbers and conditional initialization of interdependent table dimensions. Two additional findings involve the filename returned by `caller` for an arbitrary stack depth and a duration pattern that accepts `.s` with no digits. Checking the filename and requiring at least one digit before conversion removed both diagnostics on an isolated copy.
- Template Toolkit previously cleared 20 findings. Six counters come from a fixed list repetition, five operands combine numeric and boolean alternatives, and nine findings involved path-specific index operations. The eight open cases involve timestamps, split tokens, optional feature registration, state stack bounds and numeric string comparison.
- HTML::Tree cleared five findings in the run stack. A loop can consume pairs inserted by an earlier iteration. The checker previews the loop body using the same transfer functions, then joins the possible element types before checking the loop. Five findings remain. Two involve corresponding indices in separate traversal stacks, where the index is now `Int | Undef`. Three involve dotted numeric addresses.
- JSON::PP still has two findings involving a limit assigned during `BEGIN` and a decimal token built by concatenation. The analyzer does not run initialization code.

These are outstanding review cases, not confirmed upstream defects. A decline in the total error count alone is insufficient evidence of improved precision.

## Partial types

Of 4,225 matching declarations, 37 became complete and none acquired an unknown component. This is separate from the 35 fewer hints.

The eight previously reviewed `$item` and `$ident` parameters in `Template::Stash` and `Template::Stash::Context` remain open. All eight now show the reference or decimal tests on those variables in [CLI and editor output](../reference/tools.md). Neither test describes every possible input. The measured sites in Stash.pm are lines 208, 253, 425 and 593. The corresponding lines in Stash/Context.pm are 222, 274, 403 and 604.

## Annotation controls

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `JSON::PP::get_max_depth` | `[Pure](+{ max_depth: Int }) -> Int` | 237 | 235 |
| `HTML::Element::_int2int` | `[Pure](Int) -> Int` | 338 | 123 |
| `CGI::Util::ascii2ebcdic` | `[Pure](Str) -> Str` | 504 | 6 |
| `Template::Iterator::count` | `[Pure](+{ COUNT: Int }) -> Int` | 820 | 10 |

The four contracts cover a depth accessor, a scalar identity helper, character conversion and an iterator count. Each must preserve the raw diagnostics. The harness checks a valid call, a bad argument, a false return annotation and the corresponding unsaved edit and repair. Only the checked boundaries are covered.
