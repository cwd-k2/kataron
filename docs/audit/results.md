# Return types after method resolution

See [caller requirements](requirements.md) for the subsequent per-argument audit.

The baseline is [a574dba](https://github.com/cwd-k2/typist/commit/a574dbae2e58c9d298f0a8115ac38ffd5a577ec5), following the [dispatch audit](dispatch.md). Both checkers used the same 22 pinned distributions and disabled project rules. The 21 released scripts are measured separately.

## Original library sources

| Measurement | Baseline | Current |
| --- | ---: | ---: |
| Library files | 921 | 921 |
| Declarations | 33,290 | 33,290 |
| Declarations with at least one unknown component | 24,906 | 23,951 |
| Declarations with no unknown component | 8,384 | 9,339 |
| Routine results with no unknown component | 2,628 | 2,922 |
| Declarations carrying call requirements | 1,156 | 1,427 |
| Unresolved methods | 5,702 | 4,939 |
| Calls whose structural requirements could not be verified | 424 | 551 |
| All Unchecked diagnostics | 9,990 | 9,279 |
| Errors | 72 | 72 |

All declaration locations matched by file, line, column and name. Among those locations, 955 lost their last unknown component and none gained one. Of those 955, 894 have an inferred type containing an opaque object interface. This establishes a class for dispatch and propagation through collections. It leaves the private representation unspecified. The other 61 have types without that notation. The 72 error locations, codes and messages were unchanged.

Among 7,741 named routine signatures, 294 gained a result free of unknown components and none lost one. This comparison considers only the return portion of the outer signature. Parameters can still be unknown, so this count overlaps with the change in complete declarations.

The checker published 497 [result paths](../reference/extensions.md#inferred-call-requirements). A path describes a relationship to an argument even when no concrete caller is available. An open result still counts as partial. A call requirement can also apply to an operation whose result is discarded.

Some formerly unresolved methods now become obligations on callers. The count of unverified calls rose by 127. A single diagnostic may group several missing members. The two counts cannot be subtracted to infer how many methods returned concrete values. The benchmark limits both categories and checks declaration coverage independently.

## Controls

The dispatch tests use two instances with different payload types at the same getter, a reordered wrapper around a generic method, callbacks, collections and scalar versus list context. They check that a changed input, a computed key or disagreeing exits cannot reuse a stale result. A workspace test changes a member from an integer to a string and back, comparing the incremental report with a clean analysis. The CLI and LSP tests inspect both the open declaration and the concrete result.

The 22 annotated copies produced 9,301 Unchecked diagnostics, including 4,951 unresolved methods, and 72 errors. Each copy passed the positive and negative caller checks and the LSP edit and repair sequence.

The annotated Type-Tiny copy exercises an opaque object passed to a routine requiring a specific record. The interface alone cannot establish that layout. A conflicting concrete record still produces a type error. In the URI copy a successful regular expression requiring a nonempty subject excludes undef before a string argument is checked. A pattern matching the empty string would leave the optional type intact.

The 21 standalone scripts produced 1,319 Unchecked diagnostics, down from 1,363. They retained 136 errors. In enc2xs at lines 530 and 531, a successful unanchored digit match excludes undef but does not establish that the entire string is numeric. Both messages now report `Str` in place of `Str | Undef`.

## Reproduction

Set `BASELINE` to the release checker built at the linked revision in a separate directory. Pass `--archives` to each benchmark for a local cache. The library runs compare repeated reports and check unsaved editor edits against an annotated copy of each release.

```sh
cargo build --locked --release
cargo test --locked --test dispatch --test workspace --test tools
python3 tools/bench/corpus/libraries.py --runs 2 --baseline "$BASELINE" --lsp target/release/kataron-lsp
python3 tools/bench/corpus/libraries.py --runs 2 --survey --baseline "$BASELINE" --lsp target/release/kataron-lsp
python3 tools/bench/corpus/scripts.py --baseline "$BASELINE"
```
