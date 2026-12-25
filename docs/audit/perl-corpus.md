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
[d496e55](https://github.com/cwd-k2/typist/commit/d496e557f8d2acd5733c5797e57f3fbf109a151f).

## Acceptance criteria

- Check all 859 modules. Require convergence and identical reports on repeated runs.
  Count at least 6,559 function declarations. Every raw function name must
  remain in the same file with at least the same multiplicity after annotation.
- Check the [original 131 findings](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit.csv) and the
  [extended audit](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-extended.csv). The latter records
  the 46 previous findings, 27 from newly added libraries and three new
  findings from more precise analysis. The first two ledgers include the same four
  DBI declarations. The [I/O ledger](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-io.csv) adds six findings at three file-size lookups.
  The [flow ledger](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-flow.csv) records the two event ID uses and six additional input checks.
  Together these checks cover 221 audit rows. The runner compares the exact error multiset by path,
  line, column, code and message. It rejects extra `Unchecked` hints at any
  audited position, including positions that already had a hint.
- Allow at most 20,150 `Unchecked` diagnostics in each of the raw and
  annotated runs. The measured totals were 20,023 and 20,031. Strict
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
| [Mojolicious-9.55](https://cpan.metacpan.org/authors/id/S/SR/SRI/Mojolicious-9.55.tar.gz) | 112 | 35,685 | 5 | 5 | 4,241 | 4,361 | 1225.3 | 55,528 |
| [Type-Tiny-2.010001](https://cpan.metacpan.org/authors/id/T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz) | 46 | 24,916 | 0 | 0 | 3,188 | 3,179 | 889.4 | 42,468 |
| [DBI-1.656](https://cpan.metacpan.org/authors/id/H/HM/HMBRAND/DBI-1.656.tgz) | 48 | 35,825 | 5 | 7 | 1,481 | 1,374 | 1477.4 | 46,616 |
| [Moo-2.005005](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Moo-2.005005.tar.gz) | 13 | 3,633 | 0 | 0 | 352 | 355 | 173.7 | 36,772 |
| [URI-5.40](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/URI-5.40.tar.gz) | 68 | 7,094 | 1 | 1 | 318 | 316 | 218.2 | 36,772 |
| [DateTime-1.68](https://cpan.metacpan.org/authors/id/D/DR/DROLSKY/DateTime-1.68.tar.gz) | 9 | 6,658 | 5 | 5 | 624 | 605 | 164.2 | 36,772 |
| [Plack-1.0057](https://cpan.metacpan.org/authors/id/M/MI/MIYAGAWA/Plack-1.0057.tar.gz) | 70 | 11,835 | 1 | 1 | 1,073 | 1,072 | 348.3 | 36,772 |
| [DBIx-Class-0.082844](https://cpan.metacpan.org/authors/id/R/RI/RIBASUSHI/DBIx-Class-0.082844.tar.gz) | 156 | 43,246 | 0 | 2 | 3,880 | 3,887 | 1300.4 | 65,964 |
| [Test-Simple-1.302226](https://cpan.metacpan.org/authors/id/E/EX/EXODIST/Test-Simple-1.302226.tar.gz) | 200 | 50,166 | 2 | 4 | 2,349 | 2,357 | 1405.1 | 58,864 |
| [Email-MIME-1.954](https://cpan.metacpan.org/authors/id/R/RJ/RJBS/Email-MIME-1.954.tar.gz) | 6 | 2,742 | 0 | 0 | 146 | 146 | 72.3 | 38,280 |
| [HTTP-Message-7.04](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/HTTP-Message-7.04.tar.gz) | 10 | 5,067 | 0 | 0 | 359 | 358 | 227.1 | 38,280 |
| [JSON-MaybeXS-1.004008](https://cpan.metacpan.org/authors/id/E/ET/ETHER/JSON-MaybeXS-1.004008.tar.gz) | 1 | 360 | 0 | 0 | 18 | 18 | 6.3 | 38,280 |
| [Module-Runtime-0.018](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Module-Runtime-0.018.tar.gz) | 1 | 520 | 0 | 0 | 15 | 15 | 9.5 | 38,280 |
| [PPI-1.236](https://cpan.metacpan.org/authors/id/M/MI/MITHALDU/PPI-1.236.tar.gz) | 93 | 19,171 | 2 | 2 | 805 | 801 | 296.1 | 38,280 |
| [Path-Tiny-0.150](https://cpan.metacpan.org/authors/id/D/DA/DAGOLDEN/Path-Tiny-0.150.tar.gz) | 1 | 3,946 | 0 | 0 | 208 | 204 | 142.5 | 38,280 |
| [Try-Tiny-0.32](https://cpan.metacpan.org/authors/id/E/ET/ETHER/Try-Tiny-0.32.tar.gz) | 1 | 820 | 0 | 0 | 16 | 14 | 10.9 | 38,280 |
| [YAML-Tiny-1.78](https://cpan.metacpan.org/authors/id/E/ET/ETHER/YAML-Tiny-1.78.tar.gz) | 1 | 1,489 | 0 | 0 | 39 | 38 | 238.0 | 38,280 |
| [libwww-perl-6.83](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/libwww-perl-6.83.tar.gz) | 23 | 6,755 | 1 | 1 | 929 | 923 | 207.7 | 38,280 |
| Total | 859 | 259,928 | 22 | 28 | 20,041 | 20,023 | | |

Median wall time includes process startup, file I/O and JSON serialization.
Peak RSS is the maximum reported by Linux wait4 over three processes.
Downloads, extraction, decoding and editor checks are outside the timer.

## Disposition of findings

All 22 earlier diagnostics remain. Six additional findings follow values
from line input, regex captures and path components into uses with stricter
requirements. The 6,844 indexed functions now include nested named subs.
The earlier six file-size findings involve three fresh lookups. An earlier file test or a successful open does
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
| Test2 IPC/Driver/Files.pm | 2 | The filename parser can return a missing or nonnumeric event ID. Validate the field and convert it to an integer before returning the record. |
| DBI ExampleP.pm | 1 | A filename containing an embedded newline can fail the untaint pattern. Require a defined capture before joining the path. |
| DBI Proxy.pm | 1 | A proxy version may fail to match or contain multiple dots. Check the decimal format before conversion. |
| DBIx Class Storage/DBI.pm | 2 | Leading or repeated dots allow empty version components. Validate each component before comparison. |
| Test2 IPC/Driver/Files.pm | 2 | Reading the process and thread IDs supplies text. Validate both decimal strings before comparing them with numeric IDs. |

The nine guarded workspaces preserve the hint counts of the corresponding
inputs, using the isolated core for DBI. None of the controls changes the raw
source measurement.
The [runner](https://github.com/cwd-k2/typist/blob/develop/tools/bench-perl-libs.py) contains the edits. No library name
or source position is used to suppress a checker diagnostic.

## Inference and negative controls

Of 28,648 matching declarations, 246 lost their last `Unchecked` component.
Two gained one. In PPI/Lexer.pm at lines 286 and 1273 the no-argument
calls to `PPI::Statement->new` share a constructor summary with calls that
supply a token. Tracking the conditional push into `children` exposes an
unknown element type. The analyzer cannot specialize this summary to the
absent token. The raw hint count fell by 18.
The measurement excludes declarations without a matching position.
Use the [editor review](../reviews/editor.md) for interactive timings.

The checker tracks scalar and list projections, declaration scope,
conditional initialization, index ranges, alias writes and callback returns.
External assumptions such as `Time::HiRes::gettimeofday` are recorded in
[Perl definitions](https://github.com/cwd-k2/typist/blob/develop/definitions/perl.json). They supply no runtime proof.
Across both samples, the 21,922 raw hints include 13,916 unresolved
methods, 3,452 unresolved calls and 1,743 unresolved barewords. These
counts group JSON diagnostics with code `Unchecked` by the first two
words of the message. One missing method definition can affect many
sites. The [CLI reference](../reference/tools.md#gradual-adoption)
distinguishes these hints from unknown components in declarations.

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `Mojo::Collection::size` | `<a: Type>[Pure](ArrayRef<a>) -> Int` | 4,361 | 39 |
| `Eval::TypeTiny::CodeAccumulator::code` | `[Pure](+{ code: ArrayRef<Str> }) -> Str` | 3,180 | 9 |
| `DBI::Util::CacheMemory::size` | `[Pure](+{ namespace: Str }) -> Int` | 1,374 | 1 |
| `Moo::HandleMoose::_TypeMap::EXISTS` | `[Pure](HashRef<Str>, Str) -> Bool` | 355 | 6 |
| `URI::_idna::decode` | `(Str) -> Str` | 318 | 5 |
| `DateTime::Duration::delta_days` | `[Pure](+{ days: Int }) -> Int` | 605 | 46 |
| `Plack::Util::class_to_file` | `[Pure](Str) -> Str` | 1,072 | 43 |
| `DBIx::Class::Storage::DBI::ACCESS::sqlt_type` | `[Pure](Str) -> Str` | 3,887 | 16 |
| `Test2::Event::Encoding::summary` | `[Pure](+{ encoding: Str }) -> Str` | 2,359 | 3 |
| `Email::MIME::default_header_class` | `[Pure](Any) -> Str` | 146 | 94 |
| `HTTP::Status::is_success` | `[Pure](Int) -> Bool` | 359 | 3 |
| `JSON::MaybeXS::_choose_json_module` | `() -> Str` | 18 | 18 |
| `Module::Runtime::module_notional_filename` | `(Str) -> Str` | 14 | 14 |
| `PPI::Token::length` | `[Pure](+{ content: Str }) -> Int` | 801 | 6 |
| `Path::Tiny::_is_root` | `(Str) -> Bool` | 205 | 205 |
| `Try::Tiny::checked_value` | `[Pure](Int) -> Int` | 14 | 14 |
| `YAML::Tiny::_unquote_single` | `[Pure](Any, Str) -> Str` | 40 | 40 |
| `LWP::UserAgent::_agent` | `[Pure](Any) -> Str` | 923 | 257 |

Seventeen edits annotate existing functions, adapting argument binding
where necessary. The Try::Tiny case adds a small typed consumer to the
module to exercise a block expression. These are static boundary tests.
They cover one calling convention per site and do not certify an entire API.
