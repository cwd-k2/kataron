# Caller requirements and method coverage

The baseline is [92ec275](https://github.com/cwd-k2/typist/commit/92ec2752757bc89c53b744288e6528055fcb390b), documented in the [method result audit](results.md). Both checkers analyzed the same 22 pinned releases with project rules disabled.

## Unmodified sources

| Measurement | Baseline | Current |
| --- | ---: | ---: |
| Library files | 921 | 921 |
| Declarations at matching locations | 33,290 | 33,290 |
| Declarations containing an unknown component | 23,951 | 23,794 |
| Fully known declarations | 9,339 | 9,496 |
| Fully known results among 7,741 routines | 2,922 | 2,943 |
| Declarations carrying call requirements | 1,427 | 1,242 |
| Unresolved methods | 4,939 | 4,587 |
| Unverified arguments at calls | 551 | 330 |
| All Unchecked diagnostics | 9,279 | 8,644 |
| Errors | 72 | 72 |

The 72 library errors match by location, code and message. Method resolution removed 390 previous hints and added 38. Some receivers previously relied on a local variable called `$class` being the enclosing package. A dynamic class selected from a configuration hash or a plugin name provides no such guarantee.

Of the 165 newly complete declarations, 102 have an object interface somewhere in the type. For example, the request generator in `Plack::Test::Suite` accepts a callback returning an `HTTP::Response`. The callback, response variable and calls such as code now have types. This uses a bundled API contract. It does not infer the protocol of an arbitrary table of closures.

Eight declarations went the other way. Four signatures expose a previously omitted argument from parenthesized shift. Two hub variables previously had the empty array storage of the stack. One token constructor uses a dynamically built package name. One positional assignment follows a newly resolved list method whose length is unknown. Separately, 25 routine results became complete and four became partial (`load_plugin`, `compose_namespace`, `new_hub` and `HTTP::Headers::new`). A caller may still have an interface for an open implementation.

## Audit of all 551 diagnostics

The [per-argument ledger](call-requirements.csv) records source file, line, column, argument number, old and new obligations and new hints on the same line. Each diagnostic can group several operations. Exact matches are paired first, including duplicates. The remaining entries at the same argument are paired as changes. Classification uses the original obligations in the order field, index, callback, method chain, plain method.

| Requirement | Original | Cleared | Changed | Unchanged |
| --- | ---: | ---: | ---: | ---: |
| Plain methods | 328 | 108 | 6 | 214 |
| Field access | 137 | 84 | 0 | 53 |
| Callback invocation | 26 | 22 | 0 | 4 |
| Method chains | 50 | 7 | 10 | 33 |
| Indexed access | 10 | 0 | 0 | 10 |
| Total | 551 | 221 | 16 | 314 |

No new argument site acquired a requirement diagnostic. Eleven changed entries have fewer operations, five include an additional `has_coercion` call. All 16 count toward the remaining 330. The number of individual operations across the messages fell from 1,316 to 848.

Of 221 cleared entries, 219 have no new hint on the same line. In DBIx::Class::Schema at lines 1529 and 1545 the receiver comes from `result_class`. Both lines now report unresolved `mk_classdata`, and the latter also reports unresolved resultset. These two rows are diagnostic changes, not evidence that the calls are fully checked. The line comparison cannot rule out displacement to a different line.

DBIx::Class went from 181 unverified arguments to 92, Type::Tiny from 71 to 18, Test::Simple from 64 to 33 and Template Toolkit from 25 to four. Remaining cases include dynamically selected storage drivers, incomplete inputs to DBI table helpers and optional streaming response bodies. The checker still requires evidence for each operation.

## Reproduction

Build both revisions in release mode. Set `BASELINE` to the earlier `kataron` executable supporting the same subcommands. Each command verifies archive hashes. The first two also check annotated copies, valid and invalid callers and unsaved LSP changes.

~~~sh
python3 -B -m tools.bench.corpus.libraries --runs 2 --baseline "$BASELINE" --requirements-audit target/main.csv --lsp
python3 -B -m tools.bench.corpus.libraries --runs 2 --survey --baseline "$BASELINE" --requirements-audit target/survey.csv --lsp
cat target/main.csv >target/call-requirements.csv
tail -n +2 target/survey.csv >>target/call-requirements.csv
python3 -B -m tools.bench.corpus.scripts --baseline "$BASELINE"
~~~

The 22 annotated copies produced 8,666 Unchecked diagnostics, including 4,599 unresolved methods and 330 unverified arguments. They retained 72 errors. Every copy passed the caller controls and the LSP edit and repair sequence.

The separate 21-script run covered 25,194 lines and 4,007 declarations. Unchecked diagnostics fell from 1,319 to 1,318. The 136 errors retained their locations and codes. Two `zipdetails` messages changed because references to open Perl subs now retain an open parameter list. The script ledger records the resulting union without the duplicate zero-argument signature.
