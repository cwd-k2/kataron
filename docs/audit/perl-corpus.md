# Checking real Perl libraries

See [client and source measurements](#client-and-source-measurements) for the [roadmap](../roadmap/overview.md) baseline. The acceptance suite and earlier comparisons below describe the original corpus.

The [A2 path comparison](guarded-returns.md#shared-paths-and-loop-entries) reports generated Perl cases and a fixed-tree type comparison independently of the external corpus.

The acceptance suite covers 18 pinned Perl distributions. A separate [challenge set](survey.md) exercises four more.
The checker analyzes 859 modules and 259,928 lines including POD and comments.
No upstream code is installed or run. Each distribution has its own workspace.

## External interface checks

Run `perl tools/bin/kataron-dev interfaces` after a release build. The same `--archives` option works offline. The probe covers one existing function in each of 21 distributions. The Try::Tiny control adds a synthetic function and has no upstream implementation to pair.

For each function the probe checks a valid call, its inferred result and a bad argument, with a local `.pt`, alongside the unchanged module and from a separate consumer with only `-I` pointing to the distribution's library directory. The probe checks that the inferred symbols include the expected `.pt` from `lib/`. Module diagnostics must match the original baseline measured before writing the declaration. The original `HTTP::Status::is_success` can return its integer input on a false short circuit. Its interface uses `Bool | Int`. The separate rewritten control below always returns a comparison result.

## Client and source measurements

See the [checkout review](checkout.md) for per-provider removal, obligations inside the implementation and client diagnostics after edits.

Compare against [6b01948](https://github.com/cwd-k2/kataron/commit/6b01948c10a058b5a15d53fab26ee71a92c51747) with project rules off. Use `perl tools/bin/kataron-dev catalog` for the [five optional interfaces](../reference/extensions.md#optional-interface-collection). The script accepts the same offline archive directory as the larger suites.

The unchanged catalog client has 14 variables. Counting only declarations from the client file, 2 are complete with the default checker and 14 with `-Iext/lib`. Unchecked diagnostics fall from 11 to 0. Tests check the actual class names, status union, response fields, missing arguments, wrong receiver types and invalid form values. The client never runs during the check.

For each upstream file separately, adding the corresponding declaration keeps errors at zero. Unchecked counts change from 45 to 47 for HTTP::Tiny, 3 to 4 for HTTP::Status, 33 to 27 for Mojo::URL, 45 to 49 for Mojo::Util and 12 to 12 for Module::Runtime. These checks expose additional obligations in implementation bodies, including the return from `post_form` and strings passed to `unquote`. A precise client type does not prove every implementation path.

The separate unmodified suites load no declarations from this collection. No reviewed error changed location, code or message.

| Metric | Before | After |
| --- | ---: | ---: |
| Unchecked in 921 modules across 22 distributions | 8,644 | 8,426 |
| Unresolved method calls | 4,587 | 4,560 |
| Unverified call requirements | 330 | 304 |
| Declarations containing unknowns out of 33,290 | 23,794 | 23,769 |
| Library errors | 72 | 72 |
| Unchecked across 21 scripts | 1,318 | 1,309 |
| Script errors | 136 | 136 |

At matching locations 27 declarations became complete and two became partial. Both losses are in HTML::Element. `DESTROY` and `deobjectify_text` previously borrowed a return type from the package's `delete` method for a Perl deletion operator. The deleted values have no reliable type there. In LWP::UserAgent the same distinction exposes a call to `header` on a user-supplied option whose class is unknown.

## Reproduce

Use Linux, Perl 5.36 or later, curl, tar and xz. From the repository root run

```sh
cargo build --locked --release
perl tools/bin/kataron-dev libraries --runs 3 --lsp
```

Use `--archives /path/to/downloads` for offline runs. The runner verifies
SHA-256 before extracting regular `lib/**/*.pm` files and the top-level
`DBI.pm`. The suite invokes `kataron check --no-project-rules --json --types`. For a new comparison, supply `--baseline /path/to/other/kataron`. Both executables must support `kataron check`. The historical baseline came from
[b15c481](https://github.com/cwd-k2/kataron/commit/b15c48124a5144d9ef17f109966440eab1916495).

## Acceptance criteria

- Check all 859 modules. Require convergence and identical reports on repeated runs.
  Count at least 6,559 function declarations. Every raw function name must
  remain in the same file with at least the same multiplicity after annotation.
- Check the [original 131 findings](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/audit/perl-audit.csv) and the
  [extended audit](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/audit/perl-audit-extended.csv). The latter records
  the 46 previous findings, 27 from newly added libraries and three new
  findings from more precise analysis. The first two ledgers include the same four
  DBI declarations. The [I/O ledger](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/audit/perl-audit-io.csv) adds six findings at three file-size lookups.
  The [flow ledger](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/audit/perl-audit-flow.csv) records the two event ID uses and six additional input checks.
  The [backend ledger](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/audit/perl-audit-backend.csv) adds six rows to the previous 221. Together these checks cover 227 audit rows. The runner compares the exact error multiset by path,
  line, column, code and message. It rejects extra `Unchecked` hints at any
  audited position, including positions that already had a hint.
- Allow at most 18,750 `Unchecked` diagnostics in each of the raw and
  annotated runs. The measured totals were 18,700 and 18,708. Strict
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
| [Mojolicious-9.55](https://cpan.metacpan.org/authors/id/S/SR/SRI/Mojolicious-9.55.tar.gz) | 112 | 35,685 | 5 | 5 | 4,361 | 4,331 | 1059.1 | 55,604 |
| [Type-Tiny-2.010001](https://cpan.metacpan.org/authors/id/T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz) | 46 | 24,916 | 0 | 0 | 3,179 | 2,681 | 717.7 | 42,528 |
| [DBI-1.656](https://cpan.metacpan.org/authors/id/H/HM/HMBRAND/DBI-1.656.tgz) | 48 | 35,825 | 7 | 7 | 1,374 | 1,261 | 1501.3 | 46,648 |
| [Moo-2.005005](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Moo-2.005005.tar.gz) | 13 | 3,633 | 0 | 0 | 355 | 279 | 116.8 | 36,836 |
| [URI-5.40](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/URI-5.40.tar.gz) | 68 | 7,094 | 1 | 1 | 316 | 282 | 220.2 | 36,836 |
| [DateTime-1.68](https://cpan.metacpan.org/authors/id/D/DR/DROLSKY/DateTime-1.68.tar.gz) | 9 | 6,658 | 5 | 5 | 605 | 595 | 194.1 | 36,836 |
| [Plack-1.0057](https://cpan.metacpan.org/authors/id/M/MI/MIYAGAWA/Plack-1.0057.tar.gz) | 70 | 11,835 | 1 | 1 | 1,072 | 1,038 | 332.1 | 36,836 |
| [DBIx-Class-0.082844](https://cpan.metacpan.org/authors/id/R/RI/RIBASUSHI/DBIx-Class-0.082844.tar.gz) | 156 | 43,246 | 2 | 2 | 3,887 | 3,757 | 1179.3 | 66,096 |
| [Test-Simple-1.302226](https://cpan.metacpan.org/authors/id/E/EX/EXODIST/Test-Simple-1.302226.tar.gz) | 200 | 50,166 | 4 | 4 | 2,357 | 2,228 | 862.7 | 59,056 |
| [Email-MIME-1.954](https://cpan.metacpan.org/authors/id/R/RJ/RJBS/Email-MIME-1.954.tar.gz) | 6 | 2,742 | 0 | 0 | 146 | 144 | 60.5 | 37,236 |
| [HTTP-Message-7.04](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/HTTP-Message-7.04.tar.gz) | 10 | 5,067 | 0 | 0 | 358 | 272 | 171.5 | 37,236 |
| [JSON-MaybeXS-1.004008](https://cpan.metacpan.org/authors/id/E/ET/ETHER/JSON-MaybeXS-1.004008.tar.gz) | 1 | 360 | 0 | 0 | 18 | 12 | 5.3 | 37,236 |
| [Module-Runtime-0.018](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Module-Runtime-0.018.tar.gz) | 1 | 520 | 0 | 0 | 15 | 15 | 7.2 | 37,236 |
| [PPI-1.236](https://cpan.metacpan.org/authors/id/M/MI/MITHALDU/PPI-1.236.tar.gz) | 93 | 19,171 | 2 | 2 | 801 | 797 | 263.4 | 37,236 |
| [Path-Tiny-0.150](https://cpan.metacpan.org/authors/id/D/DA/DAGOLDEN/Path-Tiny-0.150.tar.gz) | 1 | 3,946 | 0 | 0 | 204 | 161 | 140.7 | 37,236 |
| [Try-Tiny-0.32](https://cpan.metacpan.org/authors/id/E/ET/ETHER/Try-Tiny-0.32.tar.gz) | 1 | 820 | 0 | 0 | 14 | 14 | 9.9 | 37,236 |
| [YAML-Tiny-1.78](https://cpan.metacpan.org/authors/id/E/ET/ETHER/YAML-Tiny-1.78.tar.gz) | 1 | 1,489 | 0 | 0 | 38 | 28 | 227.6 | 37,236 |
| [libwww-perl-6.83](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/libwww-perl-6.83.tar.gz) | 23 | 6,755 | 1 | 1 | 923 | 805 | 285.9 | 37,236 |
| Total | 859 | 259,928 | 28 | 28 | 20,023 | 18,700 | | |

Median wall time includes process startup, file I/O and JSON serialization.
The historical table uses Linux wait4 for peak RSS. The Perl runner samples the child’s Linux `VmHWM` while it runs. A short-lived process can exit before its final peak is observed. An unavailable measurement is reported as null.
Downloads, extraction, decoding and editor checks are outside the timer.

## Disposition of findings

All 28 earlier diagnostics remain. Six of these follow values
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
The [release catalog](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/releases.json) contains the edits. No library name
or source position is used to suppress a checker diagnostic.

## Inference and negative controls

Of 28,933 matching declarations, 17 lost their last `Unchecked` component.
None gained one. The raw hint count fell by 1,323.
The measurement excludes declarations without a matching position.
Use the [editor review](../reviews/editor.md) for interactive timings.

The checker tracks scalar and list projections, declaration scope,
conditional initialization, index ranges, alias writes and callback returns.
External assumptions such as `Time::HiRes::gettimeofday` are recorded in
[the call catalog](https://github.com/cwd-k2/kataron/tree/main/ext/stdlib/Kataron/Provider). They supply no runtime proof.
Across both samples, the 20,496 raw hints include 13,911 unresolved
methods, 3,384 unresolved calls and 1,061 unresolved barewords. These
counts group JSON diagnostics with code `Unchecked` by the first two
words of the message. One missing method definition can affect many
sites. The [CLI reference](../reference/tools.md#gradual-adoption)
distinguishes these hints from unknown components in declarations.

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `Mojo::Collection::size` | `<a: Type>[Pure](ArrayRef<a>) -> Int` | 4,331 | 39 |
| `Eval::TypeTiny::CodeAccumulator::code` | `[Pure](+{ code: ArrayRef<Str> }) -> Str` | 2,682 | 7 |
| `DBI::Util::CacheMemory::size` | `[Pure](+{ namespace: Str }) -> Int` | 1,261 | 1 |
| `Moo::HandleMoose::_TypeMap::EXISTS` | `[Pure](HashRef<Str>, Str) -> Bool` | 279 | 4 |
| `URI::_idna::decode` | `(Str) -> Str` | 284 | 5 |
| `DateTime::Duration::delta_days` | `[Pure](+{ days: Int }) -> Int` | 595 | 46 |
| `Plack::Util::class_to_file` | `[Pure](Str) -> Str` | 1,038 | 43 |
| `DBIx::Class::Storage::DBI::ACCESS::sqlt_type` | `[Pure](Str) -> Str` | 3,757 | 16 |
| `Test2::Event::Encoding::summary` | `[Pure](+{ encoding: Str }) -> Str` | 2,230 | 3 |
| `Email::MIME::default_header_class` | `[Pure](Any) -> Str` | 144 | 92 |
| `HTTP::Status::is_success` | `[Pure](Int) -> Bool` | 273 | 3 |
| `JSON::MaybeXS::_choose_json_module` | `() -> Str` | 12 | 12 |
| `Module::Runtime::module_notional_filename` | `(Str) -> Str` | 14 | 14 |
| `PPI::Token::length` | `[Pure](+{ content: Str }) -> Int` | 797 | 6 |
| `Path::Tiny::_is_root` | `(Str) -> Bool` | 162 | 162 |
| `Try::Tiny::checked_value` | `[Pure](Int) -> Int` | 14 | 14 |
| `YAML::Tiny::_unquote_single` | `[Pure](Any, Str) -> Str` | 30 | 30 |
| `LWP::UserAgent::_agent` | `[Pure](Any) -> Str` | 805 | 225 |

Seventeen edits annotate existing functions, adapting argument binding
where necessary. The Try::Tiny case adds a small typed consumer to the
module to exercise a block expression. These are static boundary tests.
They cover one calling convention per site and do not certify an entire API.
