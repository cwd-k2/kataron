# Checking real Perl libraries

The [ecosystem experiment](ecosystem.md) covers 18 pinned Perl distributions.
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
[fdd7cd7](https://github.com/cwd-k2/typist/commit/fdd7cd779c8af83b8433031ce47799977c645784).

## Acceptance criteria

- Check all 859 modules. Require convergence and identical reports on repeated runs.
  Count at least 6,559 function declarations. Every raw function name must
  remain in the same file with at least the same multiplicity after annotation.
- Check the [original 131 findings](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit.csv) and the
  [extended audit](https://github.com/cwd-k2/typist/blob/develop/tools/perl-audit-extended.csv). The latter records
  the 46 previous findings, 27 from newly added libraries and three new
  findings from more precise analysis. Both ledgers include the same four
  DBI declarations. The runner compares the exact error multiset by path,
  line, column, code and message. It rejects extra `Unchecked` hints at any
  audited position, including positions that already had a hint.
- Allow at most 21,800 `Unchecked` diagnostics in each of the raw and
  annotated runs. The measured totals were 21,663 and 21,675. Strict
  mode still fails on the libraries. The counts are specific to these releases.
- Require zero errors in separate DBI profiles and in temporary copies
  with the explicit guards or corrections below. Restore the original bytes
  before testing annotations. No upstream correction is applied to the raw run.
- For each annotated workspace, retain the exact raw errors, accept a valid
  caller, reject a bad argument type or arity, and reject a false return
  contract. With `--lsp`, an unsaved client edit must produce the CLI's
  diagnostic code and location, and repair must clear it.

## Unmodified distributions

| Distribution | Modules | Lines | Prior errors | Errors | Prior Unchecked | Unchecked | Median ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Mojolicious-9.55](https://cpan.metacpan.org/authors/id/S/SR/SRI/Mojolicious-9.55.tar.gz) | 112 | 35,685 | 0 | 1 | 4,431 | 4,403 | 1245.9 | 53,788 |
| [Type-Tiny-2.010001](https://cpan.metacpan.org/authors/id/T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz) | 46 | 24,916 | 0 | 0 | 3,379 | 3,310 | 749.8 | 41,272 |
| [DBI-1.656](https://cpan.metacpan.org/authors/id/H/HM/HMBRAND/DBI-1.656.tgz) | 48 | 35,825 | 4 | 4 | 1,852 | 1,825 | 1523.2 | 46,752 |
| [Moo-2.005005](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Moo-2.005005.tar.gz) | 13 | 3,633 | 1 | 0 | 391 | 368 | 140.5 | 36,248 |
| [URI-5.40](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/URI-5.40.tar.gz) | 68 | 7,094 | 1 | 1 | 380 | 379 | 206.8 | 36,248 |
| [DateTime-1.68](https://cpan.metacpan.org/authors/id/D/DR/DROLSKY/DateTime-1.68.tar.gz) | 9 | 6,658 | 5 | 5 | 635 | 628 | 344.6 | 36,248 |
| [Plack-1.0057](https://cpan.metacpan.org/authors/id/M/MI/MIYAGAWA/Plack-1.0057.tar.gz) | 70 | 11,835 | 0 | 0 | 1,193 | 1,180 | 494.8 | 36,248 |
| [DBIx-Class-0.082844](https://cpan.metacpan.org/authors/id/R/RI/RIBASUSHI/DBIx-Class-0.082844.tar.gz) | 156 | 43,246 | 18 | 0 | 4,285 | 4,225 | 1946.6 | 65,708 |
| [Test-Simple-1.302226](https://cpan.metacpan.org/authors/id/E/EX/EXODIST/Test-Simple-1.302226.tar.gz) | 200 | 50,166 | 17 | 0 | 2,654 | 2,549 | 1452.8 | 59,392 |
| [Email-MIME-1.954](https://cpan.metacpan.org/authors/id/R/RJ/RJBS/Email-MIME-1.954.tar.gz) | 6 | 2,742 | 2 | 0 | 158 | 151 | 77.8 | 36,248 |
| [HTTP-Message-7.04](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/HTTP-Message-7.04.tar.gz) | 10 | 5,067 | 2 | 0 | 418 | 403 | 161.6 | 36,248 |
| [JSON-MaybeXS-1.004008](https://cpan.metacpan.org/authors/id/E/ET/ETHER/JSON-MaybeXS-1.004008.tar.gz) | 1 | 360 | 0 | 0 | 23 | 23 | 7.1 | 36,248 |
| [Module-Runtime-0.018](https://cpan.metacpan.org/authors/id/H/HA/HAARG/Module-Runtime-0.018.tar.gz) | 1 | 520 | 0 | 0 | 16 | 16 | 8.8 | 36,248 |
| [PPI-1.236](https://cpan.metacpan.org/authors/id/M/MI/MITHALDU/PPI-1.236.tar.gz) | 93 | 19,171 | 13 | 2 | 856 | 853 | 402.1 | 36,248 |
| [Path-Tiny-0.150](https://cpan.metacpan.org/authors/id/D/DA/DAGOLDEN/Path-Tiny-0.150.tar.gz) | 1 | 3,946 | 0 | 0 | 270 | 267 | 145.4 | 36,248 |
| [Try-Tiny-0.32](https://cpan.metacpan.org/authors/id/E/ET/ETHER/Try-Tiny-0.32.tar.gz) | 1 | 820 | 0 | 0 | 22 | 22 | 6.3 | 36,248 |
| [YAML-Tiny-1.78](https://cpan.metacpan.org/authors/id/E/ET/ETHER/YAML-Tiny-1.78.tar.gz) | 1 | 1,489 | 0 | 0 | 73 | 73 | 192.0 | 36,248 |
| [libwww-perl-6.83](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/libwww-perl-6.83.tar.gz) | 23 | 6,755 | 10 | 1 | 986 | 988 | 244.9 | 36,248 |
| Total | 859 | 259,928 | 73 | 14 | 22,022 | 21,663 | | |

Median wall time includes process startup, file I/O and JSON serialization.
Peak RSS is the maximum reported by Linux wait4 over three processes.
Downloads, extraction, decoding and editor checks are outside the timer.

## Disposition of findings

The original nine releases went from 46 errors to 11 and from 19,200
hints to 18,867. Across all 18 releases, 62 of the 73 prior diagnostics
cleared. Eleven remain and three were newly detected. The table separates
a demonstrated Perl error from conditions the checker cannot prove.
A successful guard experiment alone does not establish a reachable defect.

| Source | Count | Reason and independent control |
| --- | ---: | --- |
| DBI W32ODBC | 4 | Both implementations define connect, disconnect, err and errstr. Check the 47-module core separately from the emulation layer. |
| PPI Normal/Standard.pm | 1 | Scalar map returns a count. Strict Perl cannot dereference this count as a hash. Collect the pairs in a hash reference. |
| PPI Element.pm | 1 | The location accessor can return undef. Return early before indexing a missing location. |
| DateTime.pm and DateTime/PP.pm | 5 | Three month-length reads and two newly tracked cumulative-table uses rely on valid month indices. Reject missing table entries explicitly. The raw run cannot prove the validator and calendar invariants. |
| URI _server.pm | 1 | The base default_port returns undef. Use a sentinel outside the valid port range for the comparison. Subclasses can override the method. |
| LWP Protocol/http.pm | 1 | The timestamp is written under a different condition from the timeout adjustment. Initialize it before testing either condition. |
| Mojo DOM.pm | 1 | Newly detected scalar projection of an empty return from _nodes. Use an empty array reference when the helper returns undef. Reachability depends on the parsed tree. |

The five guarded workspaces keep the same number of hints as the originals.
The [runner](https://github.com/cwd-k2/typist/blob/develop/tools/bench-perl-libs.py) contains the edits. No library name
or source position is used to suppress a checker diagnostic.

## Inference and negative controls

Of 28,705 declarations shared by file, position and name, 348 lost their
last `Unchecked` component. This includes 283 initially empty lexical arrays
with element type `Never` until a write supplies evidence. Thirteen acquired
an unknown component. Ten had previously treated missing positions of
open lists as definitely undefined. Three had inferred a numeric element
from the scalar count of a list producer. The dynamic method supplying
DateTime's third date component is still unresolved. The libwww-perl hint
count rose by two overall, including new open argument expansions.
The largest reduction was 293 fewer unresolved `can` calls. A literal
lookup on a known class can retain the unbound method signature. A
dynamic lookup yields a possible code reference with an open argument
list and unknown result. It does not establish that a later call is safe.
These measurements describe partial types separately from diagnostics.

The checker tracks scalar and list projections, declaration scope,
conditional initialization, index ranges, alias writes and callback returns.
External assumptions such as `Time::HiRes::gettimeofday` are recorded in
[Perl definitions](https://github.com/cwd-k2/typist/blob/develop/definitions/perl.json). They supply no runtime proof.
Dynamic loading, method dispatch and list expansion remain major sources
of uncertainty.

| Annotated site | Contract | Annotated workspace Unchecked | Module and client Unchecked |
| --- | --- | ---: | ---: |
| `Mojo::Collection::size` | `<a: Type>[Pure](ArrayRef<a>) -> Int` | 4,403 | 39 |
| `Eval::TypeTiny::CodeAccumulator::code` | `[Pure](+{ code: ArrayRef<Str> }) -> Str` | 3,311 | 8 |
| `DBI::Util::CacheMemory::size` | `[Pure](+{ namespace: Str }) -> Int` | 1,825 | 1 |
| `Moo::HandleMoose::_TypeMap::EXISTS` | `[Pure](HashRef<Str>, Str) -> Bool` | 368 | 8 |
| `URI::_idna::decode` | `(Str) -> Str` | 381 | 5 |
| `DateTime::Duration::delta_days` | `[Pure](+{ days: Int }) -> Int` | 628 | 48 |
| `Plack::Util::class_to_file` | `[Pure](Str) -> Str` | 1,183 | 51 |
| `DBIx::Class::Storage::DBI::ACCESS::sqlt_type` | `[Pure](Str) -> Str` | 4,225 | 17 |
| `Test2::Event::Encoding::summary` | `[Pure](+{ encoding: Str }) -> Str` | 2,551 | 3 |
| `Email::MIME::default_header_class` | `[Pure](Any) -> Str` | 151 | 95 |
| `HTTP::Status::is_success` | `[Pure](Int) -> Bool` | 404 | 4 |
| `JSON::MaybeXS::_choose_json_module` | `() -> Str` | 23 | 23 |
| `Module::Runtime::module_notional_filename` | `(Str) -> Str` | 15 | 15 |
| `PPI::Token::length` | `[Pure](+{ content: Str }) -> Int` | 853 | 6 |
| `Path::Tiny::_is_root` | `(Str) -> Bool` | 269 | 269 |
| `Try::Tiny::checked_value` | `[Pure](Int) -> Int` | 22 | 22 |
| `YAML::Tiny::_unquote_single` | `[Pure](Any, Str) -> Str` | 75 | 75 |
| `LWP::UserAgent::_agent` | `[Pure](Any) -> Str` | 988 | 269 |

Seventeen edits annotate existing functions, adapting argument binding
where necessary. The Try::Tiny case adds a small typed consumer to the
module to exercise a block expression. These are static boundary tests.
They cover one calling convention per site and do not certify an entire API.
