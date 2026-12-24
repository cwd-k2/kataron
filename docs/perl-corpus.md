# Checking real Perl libraries

This experiment exercises the [standalone analyzer and the second ecosystem milestone](ecosystem.md).
It checks 206 Perl modules, 96,426 lines including comments and POD. It uses the
published sources, then edits one method per distribution in a temporary copy.
Each edited module and its valid client pass the default check in isolation.
All three full distributions still have errors.

## Reproduce

On Linux with Python 3.10 or later, run from the repository root.

```sh
cargo build --locked --release
python3 tools/bench-perl-libs.py --runs 5 --lsp target/release/kataron-lsp
```

The runner pins the archive names and SHA-256 digests. Supply
`--archives /path/to/downloads` for an offline run. Only regular `lib/**/*.pm`
files and DBI's top-level `DBI.pm` are extracted. Each distribution has its
own workspace. Test directories, bundled examples, build scripts and XS are
outside the measurement. The runner neither installs nor executes upstream
code. No third-party source or library-specific rule is needed in the analyzer.

## Measurements

Linux release build, five fresh processes per variant. Times are medians
including startup, file I/O and JSON output from
`kataron-check --no-project-rules --json --types`. Peak RSS is the maximum
reported by Linux wait4 in KiB. Download, extraction, JSON decoding, client
checks and editor requests are outside these timings. The OS file cache was
not flushed. Small timing differences can vary between runs.

| Distribution | Files | Lines | Variant | Errors | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |
| [Mojolicious 9.55](https://cpan.metacpan.org/authors/id/S/SR/SRI/Mojolicious-9.55.tar.gz) | 112 | 35,685 | Original | 57 | 5,911 | 718.1 | 54,632 |
| Mojolicious | 112 | 35,685 | Annotated | 57 | 5,911 | 696.4 | 54,448 |
| [Type-Tiny 2.010001](https://cpan.metacpan.org/authors/id/T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz) | 46 | 24,916 | Original | 18 | 4,307 | 547.1 | 42,236 |
| Type-Tiny | 46 | 24,916 | Annotated | 18 | 4,308 | 526.4 | 42,228 |
| [DBI 1.656](https://cpan.metacpan.org/authors/id/H/HM/HMBRAND/DBI-1.656.tgz) | 48 | 35,825 | Original | 56 | 2,554 | 867.6 | 45,412 |
| DBI | 48 | 35,825 | Annotated | 56 | 2,554 | 1,004.4 | 45,432 |

At commit `5d09ba0` the original Mojolicious and Type-Tiny releases had 283
and 166 errors respectively. DBI stopped at the ISO-8859-1 POD following
`__END__` in `DBD/Gofer.pm`. A comparison copy with that file converted
to UTF-8 took 38.6 seconds in one run, reported 421 errors and reached
the global inference limit. The current loader decodes declared Latin-1
documentation after a parsed `__END__` marker for static analysis. The CLI
rejects rewriting that input. Invalid UTF-8 in code still fails.

Only the indexed definition now publishes a result for a duplicate name.
Growing recursive results widen to `Unchecked` and stay there for the current
analysis. Changes to their definitions start fresh inference. These changes
and handling `map` in list context remove the convergence failure on DBI.

## Partial contracts and controls

The runner inserts `use Kataron;`, names the receiver previously read via
`shift` or `$_[0]`, and preserves the method calculation. The contracts
describe structural inputs to the selected bodies. The clients use fully
qualified calls with plain references. No claim is made about constructors,
blessing, subclass dispatch or all permitted argument counts.

| Method | Inferred signature after annotation | Rejected argument | Isolated module Unchecked |
| --- | --- | --- | ---: |
| `Mojo::Collection::size` | `<a: Type>[Pure](ArrayRef<a>) -> Int` | `'bad'` | 60 |
| `Eval::TypeTiny::CodeAccumulator::code` | `[Pure](+{ code: ArrayRef<Str> }) -> Str` | `+{code => [10]}` | 18 |
| `DBI::Util::CacheMemory::size` | `(+{ namespace: Str }) -> Int` | `+{namespace => 1}` | 6 |

For each distribution the runner compares every error's file, start position,
code, message and multiplicity before and after the edit. It requires the
method signature in the full workspace. It separately checks a valid call,
a wrong argument and a wrong return annotation. Each negative control
produced one `TypeMismatch`. In the full LSP workspace each client went
from clean to the same error position as the CLI and back to clean on repair.

## Remaining diagnostics

| Distribution | TypeMismatch | UnknownField | ResultCount | DuplicateDefinition |
| --- | ---: | ---: | ---: | ---: |
| Mojolicious | 46 | 6 | 5 | 0 |
| Type-Tiny | 18 | 0 | 0 | 0 |
| DBI | 51 | 1 | 0 | 4 |

An error count is not an upstream bug count. For example, DBI's optional
W32ODBC emulation also declares four DBI functions. Loading every module
together places both implementations in one index. Numeric coercions,
conditional record updates and context-sensitive list producers need more
coverage. Dynamic imports and unresolved barewords can now produce
`Unchecked` instead of an incorrect definite error. The extra Type-Tiny
hint is at the internal call to `$self->code` in `compile`, where the
receiver's field type cannot be established. Strict mode treats these hints
as errors. The experiment provides no runtime proof or automatic external
type distribution.
