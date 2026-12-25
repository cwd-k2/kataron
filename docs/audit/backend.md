# Backend and inference audit

This page records the baseline for the [dispatch audit](dispatch.md), which revisits the six findings and the coverage target.

Compared with [the preceding develop revision](https://github.com/cwd-k2/typist/commit/1df587aa732a3c7ece449019d9e3efe0eda12333). Each release is checked independently with project rules disabled. The runner verifies the source digests. The older audit pages retain their original point-in-time comparisons.

| Input | Previous errors | Errors | Previous Unchecked | Unchecked |
| --- | ---: | ---: | ---: | ---: |
| 18 library distributions | 28 | 34 | 18,700 | 16,683 |
| 4 additional distributions | 31 | 31 | 1,796 | 1,784 |
| 21 scripts | 122 | 121 | 1,836 | 1,824 |

The 22 libraries have 18,467 hints, down 2,029 from 20,496. The goal of at most 10,248 was still open at this revision. Of 33,196 matching declarations, 105 lost their last unknown component and one gained an unknown component. In Plack’s file watcher the loop variable was previously inferred as `Never`. The watcher callback supplies the array but its event type remains unknown.

The largest remaining categories are 11,906 unresolved method calls, 3,044 unresolved function calls and 1,061 unresolved barewords. A resolved method may still return an unknown type. For example, a literal accessor declaration establishes a method and its setter convention, but its default alone does not establish the type of an arbitrary getter result. A reduction in hints is therefore separate from the count of fully inferred declarations.

## Changed diagnostics

The [six new library findings](https://github.com/cwd-k2/typist/blob/develop/tools/bench/corpus/audit/perl-audit-backend.csv) are reviewed obligations. None constitutes a confirmed upstream bug by itself.

- DateTime has three uses of month or quarter lengths without a proven range and two uses of potentially undefined comparison results. The repair control checks the table reads and the lower and upper comparisons separately.
- LWP compares a `sysread` result with zero without ruling out failure. The control checks definedness at the read. A successful zero-byte read remains valid.
- The [script ledger](https://github.com/cwd-k2/typist/blob/develop/tools/bench/corpus/audit/perl-audit-scripts.csv) records all remaining error positions, messages, causes and hint ceilings. Git SVN now recognizes a true computed hash element. Two time variables in lwp-download are initialized on the same branch as the tested length. Outside the callback, initialization remains uncertain. An unresolved response length can no longer hide the path on which it is undefined. Git CVS server has two additional uses of an unvalidated transfer size.
- The 95 zipdetails findings include many dependent uses of the same partial results. Inserting checks at eleven unpack sites on a temporary copy leaves 67. The copy changes failure behavior. The original source still needs evidence for short reads, size lookups and parser state.

## Reproduction

Build the previous revision in a separate directory and set `BASELINE` to the absolute path of its release checker. The benchmark accepts an optional `--archives` directory of cached archives.

```sh
cargo build --release --locked
python3 tools/bench/corpus/libraries.py --baseline "$BASELINE" --lsp target/release/kataron-lsp
python3 tools/bench/corpus/libraries.py --survey --baseline "$BASELINE" --lsp target/release/kataron-lsp
python3 tools/bench/corpus/scripts.py --baseline "$BASELINE"
```

See the [checkout exercise](../current/status.md#checkout-example) for runtime, HTTP and negative type tests. The external corpus runs static analysis only.
