# Additional distribution survey

The original measurements below precede the [backend and inference audit](backend.md). The [B2 comparison](#review-of-list-length-in-cgi) records a later change to two CGI diagnostics.

Run `perl tools/bin/kataron-dev libraries --survey --runs 3 --lsp`. The archive, baseline and CLI options match the [acceptance suite](perl-corpus.md). The two populations are kept separate so that additional releases cannot hide a regression against the original sample.

These 62 modules contain 899 indexed functions. The [survey ledger](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/audit/perl-audit-survey.csv) records the exact location, previous number of hints, diagnostic and disposition of 59 reviewed findings. At this earlier revision the runner checked 31 outstanding errors and rejected additional hints at any reviewed location. The raw and annotated runs each had 1,796 hints against a ceiling of 1,800. These workspaces have no zero-error guard control yet.

| Distribution | Modules | Lines | Prior errors | Errors | Prior Unchecked | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [JSON-PP-4.16](https://cpan.metacpan.org/authors/id/I/IS/ISHIGAKI/JSON-PP-4.16.tar.gz) | 2 | 3,185 | 2 | 2 | 237 | 228 | 223.0 | 20,096 |
| [HTML-Tree-5.07](https://cpan.metacpan.org/authors/id/K/KE/KENTNL/HTML-Tree-5.07.tar.gz) | 6 | 7,812 | 5 | 5 | 338 | 326 | 328.8 | 21,012 |
| [CGI-4.66](https://cpan.metacpan.org/authors/id/L/LE/LEEJO/CGI-4.66.tar.gz) | 9 | 5,913 | 16 | 16 | 504 | 453 | 313.5 | 22,200 |
| [Template-Toolkit-3.102](https://cpan.metacpan.org/authors/id/T/TO/TODDR/Template-Toolkit-3.102.tar.gz) | 45 | 27,286 | 8 | 8 | 820 | 789 | 1136.3 | 41,924 |
| Total | 62 | 44,196 | 31 | 31 | 1,899 | 1,796 | | |

## Results by cause

- CGI previously cleared three findings. Perl executes a post-test `do` block at least once. The two case-normalization calls use unary plus to pass the operand to `lc`. Remaining findings concern request lengths, numeric environment values, port numbers and conditional initialization of interdependent table dimensions. Two additional findings involve the filename returned by `caller` for an arbitrary stack depth and a duration pattern that accepts `.s` with no digits. Checking the filename and requiring at least one digit before conversion removed both diagnostics on an isolated copy.
- Template Toolkit previously cleared 20 findings. Six counters come from a fixed list repetition, five operands combine numeric and boolean alternatives, and nine findings involved path-specific index operations. The eight open cases involve timestamps, split tokens, optional feature registration, state stack bounds and numeric string comparison.
- HTML::Tree cleared five findings in the run stack. A loop can consume pairs inserted by an earlier iteration. The checker previews the loop body using the same transfer functions, then joins the possible element types before checking the loop. Five findings remain. Two involve corresponding indices in separate traversal stacks, where the index is now `Int | Undef`. Three involve dotted numeric addresses.
- JSON::PP still has two findings involving a limit assigned during `BEGIN` and a decimal token built by concatenation. The analyzer does not run initialization code.

These are outstanding review cases, not confirmed upstream defects. A decline in the total error count alone is insufficient evidence of improved precision.

## Partial types

Of 4,262 matching declarations, 3 became complete and none acquired an unknown component. This is separate from the 103 fewer hints.

The eight previously reviewed `$item` and `$ident` parameters in `Template::Stash` and `Template::Stash::Context` remain open. All eight now show the reference or decimal tests on those variables in [CLI and editor output](../reference/tools.md). Neither test describes every possible input. The measured sites in Stash.pm are lines 208, 253, 425 and 593. The corresponding lines in Stash/Context.pm are 222, 274, 403 and 604.

## Annotation controls

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `JSON::PP::get_max_depth` | `[Pure](+{ max_depth: Int }) -> Int` | 228 | 226 |
| `HTML::Element::_int2int` | `[Pure](Int) -> Int` | 326 | 121 |
| `CGI::Util::ascii2ebcdic` | `[Pure](Str) -> Str` | 453 | 6 |
| `Template::Iterator::count` | `[Pure](+{ COUNT: Int }) -> Int` | 789 | 10 |

The four contracts cover a depth accessor, a scalar identity helper, character conversion and an iterator count. Each must preserve the raw diagnostics. The harness checks a valid call, a bad argument, a false return annotation and the corresponding unsaved edit and repair. Only the checked boundaries are covered.

## Review of list length in CGI

The [second application review](projects.md#second-application-review) also changed CGI 4.66. In `CGI::Util`, `rearrange` ends with `@$result`. The possible values of `$result` include array references and `undef`. The old checker treated the operand as a single list slot. In `CGI.pm` that made both `$rows` and `$columns` appear to be absent. The guard immediately before `_tableize` requires at least one of them to be defined.

The checker cannot prove the length or element types. At line 2414, columns 22 and 28, the former errors expecting `Num` and reporting `Undef` are now explicit `Unchecked` obligations. The ledger marks both as `unverified` and requires exactly one matching hint at each position. A missing slot in a known short tuple and an actual reference passed to a numeric parameter still produce errors.

All 1,182 CGI declarations remain indexed. Relative to `ec6a4e8`, 157 formerly complete types now contain `Unchecked`. These include 129 previously classified as `Undef`, 23 as empty tuples and five dependent string or tuple types. CGI errors changed from 16 to 14 and hints from 305 to 312. Across the four distributions, 29 errors remain, two findings are unverified and 28 were resolved.

The previous aggregate minimum of 1,615 complete declarations included the spurious missing slots. The survey now checks each release independently, so gains elsewhere cannot hide a loss in one release. The minimums are 121 for JSON-PP, 207 for HTML-Tree, 421 for CGI and 723 for Template-Toolkit. The total declaration floor remains 4,266. The separate 18-distribution acceptance suite retains its existing thresholds.
