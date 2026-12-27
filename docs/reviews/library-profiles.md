# Reusable web and database declarations

## Before

```mermaid
flowchart TD
    A[Parcel Desk] --> P[Local Plack declarations]
    A --> S[Local SQLite assumptions]
    C[Other clients] --> D[Optional DBI reads]
    C --> U[Unresolved web methods]
    R[Registry of eight files] --> F[Inventory failure]
    L[Fifteen installed profiles] --> F
    F --> X[Skipped client and source comparisons]
```

At bff8eba the reusable DBI declarations stop at single-row reads. The application assumes a raising driver and non-null text from specific queries. General clients must also account for failures, SQL NULL, zero affected rows and end of data. Plack callbacks in the adoption trial deliberately use a small profile validated against selected upstream bodies. A wider client profile needs its own scope and compatibility checks. The inventory assumed every interface was paired with one source file, excluding standalone and multi-module profiles.

## Target

```mermaid
flowchart TD
    C[Ordinary client] --> I[Literal import lookup]
    I --> L[Local application contract]
    I --> O[Optional library contract]
    O --> T[Transitive type dependencies]
    T --> A[Shared analysis]
    L --> A
    M[Inventory] --> V[Client type snapshots]
    M --> P[Pinned source comparison]
    A --> V
    A --> P
    R[Trusted installed libraries] --> E[Runtime probes]
```

Keep reusable declarations under ext/lib. Keep the stricter project assumptions local. Check inferred client types with and without declarations, preserve source obligations and verify runtime semantics separately. Never load an analyzed module to discover its interface. Test optional parameter positions, missing rows and repeated values in scalar and list contexts, explicit failure modes, and calls that cross library boundaries.

## List evidence found during pairing

```mermaid
flowchart TD
    A[Optional arguments] --> H[Homogeneous array bound]
    H --> B[Copied array]
    B --> J[Union at every position]
    J --> X[String accepted as a possible attribute]
    A --> R[Ordered prefix and rest]
    R --> P[Share immutable position evidence]
    P --> D[Destructure evaluated target]
    P --> C[Copy into independent array]
    C --> W[Invalidate after mutation]
```

The upper path describes the initial implementation at DBI.pm line 596. The lower path is the intended data flow for any simple array copy. Preserve a separate minimum length and never evaluate a nested assignment twice.

## After review

```mermaid
flowchart TD
    P[Profile manifest] --> I[Compare exact file inventory]
    F[Optional interfaces] --> I
    I --> B[Build selected releases]
    B --> L[Lock and local catalog]
    L --> V[Validate and vendor]
    V --> O[Offline CLI and editor]
    I --> C[Client snapshots]
    U[Pinned Perl sources] --> S[Source comparison]
    C --> S
    T[Trusted runtime] --> H[Request and database probes]
    H --> R[Review outcomes]
    S --> R
```

The release manifest in `ext/profiles.json` owns file membership and interface revisions. The benchmark registry owns client paths, source groups and expected source diagnostics. Multiple clients can share a distribution. A type bundle does not need to extract CPAN archives. The static checks do not execute client code. The separate runtime tests use trusted installations, in-memory databases and a loopback HTTP server.

```mermaid
flowchart TD
    S[Incoming positions] --> A[Original array]
    A --> C[Copy slots]
    C --> B[Independent array]
    A --> P[Immutable prefix and rest]
    B --> P
    P --> D[Destructuring and calls]
    B --> M[Shift or indexed write]
    M --> N[Update or forget local evidence]
    A --> R[Original positions remain]
```

A chained array assignment exposes the evaluated destination. Copying the list preserves positional types and a separate minimum length. Copying an array does not alias its container. References in the copied slots can still refer to shared data. This corrects the spurious string alternative in DBI's attribute parameter and covers copies of optional and repeated arguments. Arbitrary transformations of the list, nested mutable references and driver-dependent option semantics remain outside this evidence.

### Local release

From a checkout, choose an unused output directory. The profile names are Web, Database, Core and Utilities. Omit the profile filter to export the entire collection.

```sh
perl tools/bin/kataron-dev bundle --profile Web,Database --output ../interfaces
```

The selected set contains twelve files. Review the generated `kataron.interfaces.lock` and add its entries to the client lock. From that client's root run `kataron vendor-interfaces /absolute/path/to/interfaces/catalog`. Retain the lock and installed directory together. An updated distribution must use a fresh revision when its bytes change. Release 0.1.0 is the declaration revision. This bundle does not assert a compatible range of CPAN versions.

The integration test rejects an unknown profile and an occupied output path. It installs twice, deletes the distribution, checks the installed application offline, corrupts one file, verifies rejection and restores the identical report. The CLI and editor share the [installed declaration resolver](../reference/extensions.md#installed-declarations).

### Client coverage

`perl tools/bin/kataron-dev catalog --archives PATH` checks the profile manifest against the tree, resolves indirect imports and compares every client type. The ordinary baseline includes bundled models. A declaration can still contain an unknown type when no diagnostic occurs.

| Client | Resolved before | Resolved after | Unchecked before | Unchecked after |
| --- | ---: | ---: | ---: | ---: |
| Core | 2 / 14 | 14 / 14 | 11 | 0 |
| Single-row DBI | 1 / 7 | 7 / 7 | 3 | 0 |
| Transactions | 10 / 18 | 18 / 18 | 0 | 0 |
| Web | 0 / 23 | 23 / 23 | 29 | 0 |
| Utilities | 0 / 9 | 9 / 9 | 10 | 0 |

All 71 client declarations pass strict checking without Any or unresolved components. This measurement is scoped to these clients. Some older signatures, including HTTP::Tiny constructor arguments, still accept Any. Its response now models redirect records and a possibly absent body. The runtime probe confirms missing content on HEAD and 204 and inspects the earlier redirect.

The Web profile contains 78 sub declarations. It includes two middleware wrappers and a buffered PSGI contract. Database contains 31 sub declarations. The [reference](../reference/extensions.md#web-and-database-clients) specifies their scope. Neither profile checks SQL semantics, text encodings, middleware ordering or an arbitrary driver's runtime behavior.

### Applications and editor

`perl tools/bin/kataron-dev plack --archives PATH` runs the upstream trial and the applications. It requires Plack prerequisites, HTTP::Request::Common, Test::TCP, DBI and DBD::SQLite. The new 31 checks cover repeated parameters and headers, multipart data, GET and HEAD middleware, SQLite transactions and exceptions, stock lookup and HTTP redirects. The stock application distinguishes missing SKU, absent row, SQL NULL and numeric zero. The existing request and service suites pass 96 and 66 assertions. The two named upstream callbacks also pass. The independent `database` command runs the DBD::Sponge context matrix.

Parcel Desk retains its self-contained declarations. Its database boundary now guards connection and preparation, and normalizes the state from the text column. A second trial removes the local Web and Database declarations in a temporary copy, then discovers the shared interfaces through the include path. Both runs pass strict checking, with 21 files and 195 declarations locally and 25 files and 283 declarations using shared profiles. The extra files and declarations include dependency contracts. Four additional faults and repairs agree with live LSP diagnostics.

Paired release benchmarks use the stock application, its companion and all twelve Web and Database files. Each row compares twenty edits with a fresh snapshot of the same inputs. Times are milliseconds. High water memory includes the reference run.

| Edit | Cold | Edit median | Fresh median | Edit p95 | Fresh p95 | Rechecked | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Wrong status value | 38.55 | 4.62 | 5.22 | 4.94 | 6.25 | 1 / 14 | 11,956 |
| Changed status argument contract | 22.67 | 5.17 | 5.62 | 11.51 | 8.72 | 2 / 14 | 11,892 |

Both edit medians were lower in this run. The shared argument change had a higher incremental p95. These small workloads do not establish a general speedup. The broader [shared response benchmark](ownership.md#paired-edits) remains open.

### Unresolved provider findings

The optional client contracts do not certify the implementations. The catalog comparison checks exact source diagnostics separately. No baseline exempts any client finding.

| Source group | Errors before and after | Unchecked before and after |
| --- | --- | --- |
| DBI 1.656, DBI.pm | 0 to 2 | 86 to 90 |
| Plack 1.0057, Request, Upload, Response and Util | 1 to 20 | 46 to 101 |

DBI still lacks effect proofs on both connection paths. Plack retains the original file size error. The broad pairing adds 14 effect obligations and five type mismatches involving hash access on blessed multi-value objects, key enumeration versus named upload access, and status and body normalization in finalize. These are open analysis and contract questions. The narrower 21-routine [adoption trial](ownership.md#library-and-adoption-controls) is a different measurement. The middleware and support libraries were exercised as dependencies and have no paired source certification here.

The unmodified 22-library comparison matched the previous reports. Frozen survey and release gates still stop on CGI and Mojolicious respectively. The 11-project comparison passed 223 edits. The 21 scripts retained 136 errors and 1,307 unchecked findings. Remote distribution, multi-release compatibility and the medium-sized application target remain open.
