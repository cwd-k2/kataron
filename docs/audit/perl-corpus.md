# Checking real Perl libraries

The acceptance suite covers 18 pinned Perl distributions. A separate [challenge set](survey.md) exercises four more.
The checker analyzes 859 modules and 259,928 lines including POD and comments.
No upstream code is installed or run. Each distribution has its own workspace.

## Reproduce

Use Linux and Python 3.10 or later. From the repository root run

```sh
cargo build --locked --release
python3 tools/bench-perl-libs.py --runs 3 --lsp target/release/kataron-lsp
```

Use `--archives /path/to/downloads` for offline runs. The runner verifies
SHA-256 before extracting regular `lib/**/*.pm` files and the top-level
`DBI.pm`. The CLI uses `--no-project-rules --json --types`. To reproduce
the prior columns, supply `--baseline /path/to/old/kataron-check` built from
[c6a917a](https://github.com/cwd-k2/typist/commit/c6a917a55704fd30db933faec52b05a29a5154f3).

## Acceptance criteria

- Check all 859 modules. Require convergence and identical reports on repeated runs.
  Count at least 6,559 function declarations. Every raw function name must
  remain in the same file with at least the same multiplicity after annotation.
- Check the [original 131 findings](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit.csv) and the
  [extended audit](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-extended.csv). The latter records
  the 46 previous findings, 27 from newly added libraries and three new
  findings from more precise analysis. The first two ledgers include the same four
  DBI declarations. The [I/O ledger](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-io.csv) adds six findings at three file-size lookups.
  Together these checks cover 213 audit rows. The runner compares the exact error multiset by path,
  line, column, code and message. It rejects extra `Unchecked` hints at any
  audited position, including positions that already had a hint.
- Allow at most 20,600 `Unchecked` diagnostics in each of the raw and
  annotated runs. The measured totals were 20,504 and 20,516. Strict
  mode still fails on the libraries. The counts are specific to these releases.
- Separate the competing DBI packages. Require zero errors in the emulation
  module and in temporary copies of the other affected workspaces, including
  the DBI core, after applying the explicit guards or corrections below. Restore the original bytes
  before testing annotations. No upstream correction is applied to the raw run.
- For each annotated workspace, retain the exact raw errors, accept a valid
  caller, reject a bad argument type or arity, and reject a false return
  contract. With `--lsp`, an unsaved client edit must produce the CLI's
  diagnostic code and location, and repair must clear it.

## Unmodified distributions

| Distribution | Modules | Lines | Prior errors | Errors | Prior Unchecked | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Mojolicious-9.55](https://cpan.metacpan.org/authors/id/S/SR/SRI/Mojolicious-9.55.tar.gz) | 112 | 35,685 | 1 | 5 | 4,403 | 4,295 | 960.5 | 54,956 |
| [Type-Tiny-2.010001](https://cpan.metacpan.org/authors/id/T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz) | 46 | 24,916 | 0 | 0 | 3,310 | 3,263 | 661.4 | 42,060 |
| [DBI-1.656](https://cpan.metacpan.org/authors/id/H/HM/HMBRAND/DBI-1.656.tgz) | 48 | 35,825 | 4 | 5 | 1,825 | 1,582 | 1080.7 | 46,140 |
| [Moo-2.005005](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Moo-2.005005.tar.gz) | 13 | 3,633 | 0 | 0 | 368 | 359 | 125.7 | 36,140 |
| [URI-5.40](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/URI-5.40.tar.gz) | 68 | 7,094 | 1 | 1 | 379 | 332 | 200.6 | 36,140 |
| [DateTime-1.68](https://cpan.metacpan.org/authors/id/D/DR/DROLSKY/DateTime-1.68.tar.gz) | 9 | 6,658 | 5 | 5 | 628 | 624 | 237.6 | 36,140 |
| [Plack-1.0057](https://cpan.metacpan.org/authors/id/M/MI/MIYAGAWA/Plack-1.0057.tar.gz) | 70 | 11,835 | 0 | 1 | 1,180 | 1,087 | 264.0 | 36,140 |
| [DBIx-Class-0.082844](https://cpan.metacpan.org/authors/id/R/RI/RIBASUSHI/DBIx-Class-0.082844.tar.gz) | 156 | 43,246 | 0 | 0 | 4,225 | 3,914 | 1152.4 | 65,536 |
| [Test-Simple-1.302226](https://cpan.metacpan.org/authors/id/E/EX/EXODIST/Test-Simple-1.302226.tar.gz) | 200 | 50,166 | 0 | 0 | 2,549 | 2,417 | 999.7 | 58,360 |
| [Email-MIME-1.954](https://cpan.metacpan.org/authors/id/R/RJ/RJBS/Email-MIME-1.954.tar.gz) | 6 | 2,742 | 0 | 0 | 151 | 150 | 59.6 | 36,140 |
| [HTTP-Message-7.04](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/HTTP-Message-7.04.tar.gz) | 10 | 5,067 | 0 | 0 | 403 | 376 | 154.2 | 36,140 |
| [JSON-MaybeXS-1.004008](https://cpan.metacpan.org/authors/id/E/ET/ETHER/JSON-MaybeXS-1.004008.tar.gz) | 1 | 360 | 0 | 0 | 23 | 23 | 7.4 | 36,140 |
| [Module-Runtime-0.018](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Module-Runtime-0.018.tar.gz) | 1 | 520 | 0 | 0 | 16 | 16 | 8.2 | 36,140 |
| [PPI-1.236](https://cpan.metacpan.org/authors/id/M/MI/MITHALDU/PPI-1.236.tar.gz) | 93 | 19,171 | 2 | 2 | 853 | 824 | 319.1 | 36,140 |
| [Path-Tiny-0.150](https://cpan.metacpan.org/authors/id/D/DA/DAGOLDEN/Path-Tiny-0.150.tar.gz) | 1 | 3,946 | 0 | 0 | 267 | 218 | 143.9 | 36,140 |
| [Try-Tiny-0.32](https://cpan.metacpan.org/authors/id/E/ET/ETHER/Try-Tiny-0.32.tar.gz) | 1 | 820 | 0 | 0 | 22 | 18 | 5.9 | 36,140 |
| [YAML-Tiny-1.78](https://cpan.metacpan.org/authors/id/E/ET/ETHER/YAML-Tiny-1.78.tar.gz) | 1 | 1,489 | 0 | 0 | 73 | 61 | 196.3 | 36,140 |
| [libwww-perl-6.83](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/libwww-perl-6.83.tar.gz) | 23 | 6,755 | 1 | 1 | 988 | 945 | 240.5 | 36,140 |
| Total | 859 | 259,928 | 14 | 20 | 21,663 | 20,504 | | |

Median wall time includes process startup, file I/O and JSON serialization.
Peak RSS is the maximum reported by Linux wait4 over three processes.
Downloads, extraction, decoding and editor checks are outside the timer.

## Disposition of findings

All 14 earlier diagnostics remain. The six additional diagnostics follow
three fresh file-size queries. An earlier file test or a successful open does
not eliminate a later operating system failure. A single nullable value can
reach several arithmetic expressions. The [Perl file test documentation](https://perldoc.perl.org/functions/-X) specifies the failure result.
These are unproven conditions. A successful guard experiment alone cannot
establish a reachable defect.

| Source | Count | Reason and independent control |
| --- | ---: | --- |
| DBI W32ODBC | 4 | Both implementations define connect, disconnect, err and errstr. Check the 47-module core separately from the emulation layer. |
| PPI Normal/Standard.pm | 1 | Scalar map returns a count. Strict Perl cannot dereference this count as a hash. Collect the pairs in a hash reference. |
| PPI Element.pm | 1 | The location accessor can return undef. Return early before indexing a missing location. |
| DateTime.pm and DateTime/PP.pm | 5 | Three month-length reads and two newly tracked cumulative-table uses rely on valid month indices. Reject missing table entries explicitly. The raw run cannot prove the validator and calendar invariants. |
| URI _server.pm | 1 | The base default_port returns undef. Use a sentinel outside the valid port range for the comparison. Subclasses can override the method. |
| LWP Protocol/http.pm | 1 | The timestamp is written under a different condition from the timeout adjustment. Initialize it before testing either condition. |
| Mojo DOM.pm | 1 | Scalar projection of an empty return from _nodes. Use an empty array reference when the helper returns undef. Reachability depends on the parsed tree. |
| Mojo UserAgent/Transactor.pm | 4 | One file size feeds two comparisons, a running total and a final comparison. Stop on a failed lookup before recording the initial size. |
| DBI ProfileDumper.pm | 1 | Both open paths check success. Check the size query on the handle separately. |
| Plack Util.pm | 1 | An open descriptor does not imply a successful size query. Check the result before subtracting the stream position. |

The seven guarded workspaces preserve the hint counts of the corresponding
inputs, using the isolated core for DBI. None of the controls changes the raw
source measurement.
The [runner](https://github.com/cwd-k2/typist/blob/develop/tools/bench-perl-libs.py) contains the edits. No library name
or source position is used to suppress a checker diagnostic.

## Inference and negative controls

Of 28,657 declarations shared by file, position and name, 26 lost their
last `Unchecked` component. None acquired one. These are declaration
comparisons, independent of the 1,159 fewer hints on unmodified files.
The measurement excludes declarations without a matching position.
Use the [editor review](../reviews/editor.md) for interactive timings.

The checker tracks scalar and list projections, declaration scope,
conditional initialization, index ranges, alias writes and callback returns.
External assumptions such as `Time::HiRes::gettimeofday` are recorded in
[Perl definitions](https://github.com/cwd-k2/typist/blob/develop/definitions/perl.json). They supply no runtime proof.
Dynamic loading, method dispatch and list expansion remain major sources
of uncertainty.

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `Mojo::Collection::size` | `<a: Type>[Pure](ArrayRef<a>) -> Int` | 4,295 | 39 |
| `Eval::TypeTiny::CodeAccumulator::code` | `[Pure](+{ code: ArrayRef<Str> }) -> Str` | 3,264 | 8 |
| `DBI::Util::CacheMemory::size` | `[Pure](+{ namespace: Str }) -> Int` | 1,582 | 1 |
| `Moo::HandleMoose::_TypeMap::EXISTS` | `[Pure](HashRef<Str>, Str) -> Bool` | 359 | 7 |
| `URI::_idna::decode` | `(Str) -> Str` | 334 | 5 |
| `DateTime::Duration::delta_days` | `[Pure](+{ days: Int }) -> Int` | 624 | 48 |
| `Plack::Util::class_to_file` | `[Pure](Str) -> Str` | 1,090 | 44 |
| `DBIx::Class::Storage::DBI::ACCESS::sqlt_type` | `[Pure](Str) -> Str` | 3,914 | 17 |
| `Test2::Event::Encoding::summary` | `[Pure](+{ encoding: Str }) -> Str` | 2,419 | 3 |
| `Email::MIME::default_header_class` | `[Pure](Any) -> Str` | 150 | 94 |
| `HTTP::Status::is_success` | `[Pure](Int) -> Bool` | 377 | 4 |
| `JSON::MaybeXS::_choose_json_module` | `() -> Str` | 23 | 23 |
| `Module::Runtime::module_notional_filename` | `(Str) -> Str` | 15 | 15 |
| `PPI::Token::length` | `[Pure](+{ content: Str }) -> Int` | 824 | 6 |
| `Path::Tiny::_is_root` | `(Str) -> Bool` | 220 | 220 |
| `Try::Tiny::checked_value` | `[Pure](Int) -> Int` | 18 | 18 |
| `YAML::Tiny::_unquote_single` | `[Pure](Any, Str) -> Str` | 63 | 63 |
| `LWP::UserAgent::_agent` | `[Pure](Any) -> Str` | 945 | 261 |

Seventeen edits annotate existing functions, adapting argument binding
where necessary. The Try::Tiny case adds a small typed consumer to the
module to exercise a block expression. These are static boundary tests.
They cover one calling convention per site and do not certify an entire API.
