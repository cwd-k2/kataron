# Dispatch and coverage

For the later comparison against this baseline, see [method results](results.md).

The target in the [previous audit](backend.md) was at most 10,248 Unchecked diagnostics on the original 22 releases, half of 20,496. The comparison below uses [the immediately preceding revision](https://github.com/cwd-k2/typist/commit/b993a2ab05ff2736ceb53b7a71f25b87af6176fc). Both checkers analyze the same SHA-256 verified releases independently with project rules disabled.

| Input | Previous Unchecked | Unchecked | Previous errors | Errors |
| --- | ---: | ---: | ---: | ---: |
| 18 original library releases | 16,683 | 8,705 | 34 | 41 |
| 4 additional releases | 1,784 | 1,285 | 31 | 31 |
| All 921 library files | 18,467 | 9,990 | 65 | 72 |
| 21 scripts, counted separately | 1,824 | 1,363 | 121 | 136 |

The original library sources are 258 diagnostics below the target, down 51.3% from 20,496 and 45.9% from the previous revision. Unresolved methods fell from 11,906 to 5,702, unresolved function calls from 3,044 to 1,312 and unresolved barewords from 1,061 to 536.

All 33,196 previous declaration locations still appear. Among them 433 lost their last unknown component and 125 gained one. Of those 125, 46 previously contained `Never`. For example, consuming a known prefix of `@_` used to leave an apparently empty list even when further arguments were possible. There are now 33,290 declarations, including 24,906 with at least one unknown component and 1,156 with call requirements. The two categories can overlap.

The 22 annotated copies have 10,014 Unchecked diagnostics, including 5,714 unresolved methods, and 72 errors. Each copy adds a selected contract to the upstream source. The remaining declarations are still ordinary Perl.

The runner limits both original and annotated copies to 8,900 plus 1,348 Unchecked diagnostics and 5,350 plus 550 unresolved methods. It also checks convergence, declaration counts, complete types, the error ledger and hint counts at audited locations.

## What the numbers measure

The index resolves static inheritance and generated methods separately from ordinary package functions. A known class can supply a method even if the actual storage is private. An unresolved operation on an unmodified implicit argument with a known arity can become a [requirement on its caller](../reference/extensions.md#inferred-call-requirements). The checker propagates that requirement through wrappers. A caller lacking evidence gets an Unchecked diagnostic. A known incompatible argument can produce a type error. Code outside the workspace may still break the contract.

A resolved call does not guarantee a known result, a pure implementation or a fully inferred declaration. A throwing base implementation alone cannot prove that a virtual call will always throw. The checker must still visit the following code. Recursive list growth can yield an array with an unknown element type instead of a sequence of ever longer tuples.

## Review of the six previous findings

The [ledger](https://github.com/cwd-k2/typist/blob/develop/tools/bench/corpus/audit/perl-audit-backend.csv) retains all six sites. No changes to the original source are required to clear the first five.

- DateTime 1.68 lines 1011, 1015 and 1582 concern month and quarter lengths on valid finite dates. Month is in 1–12 and quarter is in 1–4. The month-length postcondition requires the month producer. Passing 13 directly does not supply this evidence. The separate quarter-length contract assumes a finite DateTime. Infinite dates and arbitrary overrides are outside this validation.
- Both comparisons at line 2035 have bounds under the contract of `is_between`. An explicitly absent bound produces an error. A direct `compare(undef)` retains a possibly undefined result.
- LWP::Protocol::file line 138 compares a `sysread` result with zero. A read from a directory file descriptor on Linux returned `undef` with `EISDIR`. The finding remains. Checking the read with `// die` clears it while preserving a successful zero-byte read.

As a separate check, the pure Perl calendar core in DateTime 1.68 round-tripped all 292,194 day numbers from −146096 through 146097 using `_rd2ymd` and `_ymd2rd`. Each month was in range and each quarter equaled `1 + int(($month - 1) / 3)`. This isolated run supplied the infinity constants and bypassed the extra leap-second module. It did not exercise the entire distribution or establish a formal proof.

## Newly visible diagnostics

The [12 additional sites](https://github.com/cwd-k2/typist/blob/develop/tools/bench/corpus/audit/perl-audit-dispatch.csv) include dependent uses of the same input. Perl accepts many numeric strings. These findings indicate missing evidence about the input and do not establish 12 independent upstream bugs.

| Distribution | Sites | Evidence missing |
| --- | ---: | --- |
| Mojolicious | 3 | Successful current directory lookup and a numeric CGI content length |
| DBIx::Class | 2 | A version capture admitting multiple periods can capture `1.2.3` |
| HTTP::Message | 5 | Validation of the Age header before arithmetic and subsequent comparisons |
| libwww-perl | 2 | Numeric Content-Length before comparison with a file size |

The runner tests repairs on disposable copies. The main set must clear the errors without dropping function declarations, with DBI and the alternative emulation package checked separately. The four-release survey retains its independent ledger.

## Scripts

The [script ledger](https://github.com/cwd-k2/typist/blob/develop/tools/bench/corpus/audit/perl-audit-scripts.csv) covers each error in 21 separate programs. The directory entries from list-context `readdir` in git-send-email are strings. In zipdetails a copied scalar can retain its optional type after a call. This exposes 14 more uses of offsets from potentially short reads. Two assignments also require a successful directory lookup. Two existing messages changed their displayed unions.

On a disposable copy of zipdetails, checking eleven field reads reduced the 111 findings to 71. Checking the directory result left 69. Checking the separate ZIP64 locator left 66. These controls change the behavior on invalid input. The original programs are counted without these edits.

## Reproduction

Build the preceding revision separately and set `BASELINE` to its absolute release checker path. Use the optional `--archives` argument for cached archives. The benchmark never executes upstream code. Each library run also checks an annotated copy, a valid caller, invalid arguments and results, and editor diagnostics before and after an unsaved repair.

```sh
cargo build --locked --release
cargo test --locked --test dispatch --test tools
python3 tools/bench/corpus/libraries.py --runs 2 --baseline "$BASELINE" --lsp target/release/kataron-lsp
python3 tools/bench/corpus/libraries.py --runs 2 --survey --baseline "$BASELINE" --lsp target/release/kataron-lsp
python3 tools/bench/corpus/scripts.py --baseline "$BASELINE"
```
