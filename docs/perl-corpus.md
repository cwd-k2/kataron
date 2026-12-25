# Checking real Perl libraries

The [ecosystem experiment](ecosystem.md) covers nine pinned distributions,
722 modules and 219,058 lines including comments and POD. Each run checks
the published source and a temporary copy with one method annotated.
No distribution is installed or executed. No project rules are loaded.

## Reproduce

Use Linux and Python 3.10 or later. From the repository root run

```sh
cargo build --locked --release
python3 tools/bench-perl-libs.py --runs 3 --lsp target/release/kataron-lsp
```

The runner verifies SHA-256 before extracting regular `lib/**/*.pm` files
and DBI's top-level `DBI.pm`. Each distribution has its own workspace.
Use `--archives /path/to/downloads` for offline runs. Supply
`--baseline /path/to/old/kataron-check` to compare the same inputs with
an older binary. The baseline below is commit
[`3322bb8`](https://github.com/cwd-k2/typist/commit/3322bb880e177a87faf564e642d014eae34d80c5).
The command uses `--no-project-rules --json --types`. Strict mode would
also fail on any remaining `Unchecked` diagnostic.

## Unmodified distributions

| Distribution | Modules | Lines | Prior errors | Errors | Prior Unchecked | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Mojolicious-9.55](https://cpan.metacpan.org/authors/id/S/SR/SRI/Mojolicious-9.55.tar.gz) | 112 | 35,685 | 57 | 0 | 5,911 | 4,431 | 1374.4 | 53,808 |
| [Type-Tiny-2.010001](https://cpan.metacpan.org/authors/id/T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz) | 46 | 24,916 | 18 | 0 | 4,307 | 3,379 | 685.1 | 41,356 |
| [DBI-1.656](https://cpan.metacpan.org/authors/id/H/HM/HMBRAND/DBI-1.656.tgz) | 48 | 35,825 | 56 | 4 | 2,554 | 1,852 | 1519.5 | 46,364 |
| [Moo-2.005005](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Moo-2.005005.tar.gz) | 13 | 3,633 | 7 | 1 | 553 | 391 | 146.8 | 32,152 |
| [URI-5.40](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/URI-5.40.tar.gz) | 68 | 7,094 | 8 | 1 | 604 | 380 | 180.6 | 32,152 |
| [DateTime-1.68](https://cpan.metacpan.org/authors/id/D/DR/DROLSKY/DateTime-1.68.tar.gz) | 9 | 6,658 | 21 | 5 | 777 | 635 | 203.1 | 32,152 |
| [Plack-1.0057](https://cpan.metacpan.org/authors/id/M/MI/MIYAGAWA/Plack-1.0057.tar.gz) | 70 | 11,835 | 10 | 0 | 1,494 | 1,193 | 399.0 | 32,152 |
| [DBIx-Class-0.082844](https://cpan.metacpan.org/authors/id/R/RI/RIBASUSHI/DBIx-Class-0.082844.tar.gz) | 156 | 43,246 | 298 | 18 | 5,916 | 4,285 | 1410.0 | 64,960 |
| [Test-Simple-1.302226](https://cpan.metacpan.org/authors/id/E/EX/EXODIST/Test-Simple-1.302226.tar.gz) | 200 | 50,166 | 84 | 17 | 3,885 | 2,654 | 1297.9 | 59,376 |
| Total | 722 | 219,058 | 559 | 46 | 26,001 | 19,200 | | |

The timing columns cover three fresh release processes, including startup,
file I/O and JSON output. Peak RSS is the maximum reported by Linux wait4.
Downloads, extraction, decoding and editor checks are outside the timer.
Other processes shared this machine. The runner requires identical reports
on every repetition.

## Historical audit

[The audit ledger](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit.csv)
records the original 131 diagnostics, including multiple errors at the same
expression. The runner verifies the remaining error multiset by path, line,
column, code and message. At every original position it also rejects an
increase over the original count of `Unchecked` diagnostics. Four positions
already had a hint alongside the error.

- Mojolicious, Type-Tiny and DBI together dropped from 131 errors to 4 and
  from 12,772 hints to 9,662. All 127 cleared diagnostics stayed within
  their original hint counts.
- DBI's optional `lib/DBI/W32ODBC.pm` emulates DBI and also declares
  `DBI::connect`, `disconnect`, `err` and `errstr`. The combined workspace
  must still diagnose these four collisions. The 47-module core and the
  emulation module each have zero errors in separate checks.
- The six additional distributions have 42 errors. These include unsupported
  Perl syntax, dynamic fields and nullable numeric values. They are analyzer
  findings, not confirmed upstream defects.

The checker now tracks list slots separately from scalar results, branch
and loop exits, mutations through aliases, conditional initialization and
bounds of repeated lists. Explicit storage contracts still constrain writes.
Numeric text can participate in arithmetic while retaining its string type.
Literal digit captures retain possible match failure. The checker reads
a small set of qualified function assumptions from `definitions/perl.json`
at build time, including Carp exits and numeric predicates. These assumptions
do not establish runtime proofs. No CPAN installation is required.

## Inferred types and negative controls

Across 24,923 declarations shared by path, position and name, 870 type
displays lost their last `Unchecked` component and 250 acquired one.
Of those 250, 125 changed from a definite `Undef` to `Unchecked`.
For example, an open argument list can supply another value beyond its
known prefix. Inferring `Undef` for every such slot was too specific.
These counts measure the presence of unknown types separately from
reported diagnostics. Neither measure guarantees soundness.

| Edited method | Checked signature | Annotated workspace Unchecked | Isolated module and client Unchecked |
| --- | --- | ---: | ---: |
| `Mojo::Collection::size` | `<a: Type>[Pure](ArrayRef<a>) -> Int` | 4,431 | 39 |
| `Eval::TypeTiny::CodeAccumulator::code` | `[Pure](+{ code: ArrayRef<Str> }) -> Str` | 3,380 | 8 |
| `DBI::Util::CacheMemory::size` | `[Pure](+{ namespace: Str }) -> Int` | 1,852 | 1 |
| `Moo::HandleMoose::_TypeMap::EXISTS` | `[Pure](HashRef<Str>, Str) -> Bool` | 391 | 8 |
| `URI::_idna::decode` | `(Str) -> Str` | 382 | 5 |
| `DateTime::Duration::delta_days` | `[Pure](+{ days: Int }) -> Int` | 635 | 48 |
| `Plack::Util::class_to_file` | `[Pure](Str) -> Str` | 1,196 | 51 |
| `DBIx::Class::Storage::DBI::ACCESS::sqlt_type` | `[Pure](Str) -> Str` | 4,285 | 17 |
| `Test2::Event::Encoding::summary` | `[Pure](+{ encoding: Str }) -> Str` | 2,656 | 3 |

Each edit preserves line numbers. The full workspace must keep the same
errors, including multiplicity. Each isolated module accepts the valid
client, rejects a wrong argument and rejects a wrong return annotation.
The LSP must report the same position as the CLI after an unsaved edit and
clear it on repair. The fixtures test one concrete use of each method.
They do not model every supported calling convention or certify the
remaining code. Dynamic method dispatch, code references, runtime loading
and list expansion still account for many hints.
