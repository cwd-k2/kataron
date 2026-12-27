# Storage ownership and type dependencies

## Starting point

```mermaid
flowchart TD
    R[One request] --> L[Lock directory]
    L --> H[Read all events]
    H --> M[Rebuild all parcel states]
    M --> F[Rewrite whole journal]
    E[Shared type change] --> I[Module reader]
    I --> A[All imported names]
    A --> C[Recheck bodies]
    A --> D[Rebuild completion metadata]
```

At e472bf9 transaction cost scales with unrelated history. A delivery worker skips the entire acknowledged prefix. A type provider similarly invalidates consumers that only expose the changed name in completion metadata. Two other gaps are loss of stable argument suffixes after a spread and open caller requirements in the pinned Plack trial.

## Target

```mermaid
flowchart TD
    Q[Validated request] --> T[One transaction]
    T --> S[Latest event by parcel]
    S --> D[Shared transition]
    D --> A[Append accepted event]
    A --> E[Sequence index]
    E --> W[Resume after cursor]
    E --> H[Consistent export]
    P[Export comparison] --> N[Name or module change]
    N --> U[Referenced contracts]
    U --> B[Recheck affected bodies]
    N --> M[Refresh completion metadata]
```

Keep one history and one transition rule. Transactions own the previous value and the accepted append together. External delivery never owns a write transaction during the request. Keep legacy input intact and reject a partial import. Compare every incremental result with a fresh report, including symbols that changed even if the file body did not run. Keep uncertain arity and existing negative controls visible.

## Implemented boundaries

```mermaid
flowchart TD
    L[Legacy events] --> M[One time import]
    M --> T[Write transaction]
    P[POST] --> T
    T --> V[Route and latest state]
    G[GET or HEAD] --> V
    V --> R[In memory transition]
    R --> C{Accepted POST}
    C -->|yes| A[Indexed append]
    C -->|no| O[Response only]
    A --> B[Commit]
    B --> F[Sequence high water mark]
    F --> S[Delayed writer]
    F --> W[Relay from cursor]
    W -->|HTTP success| K[Atomic cursor rename]
    B --> H[Archive SELECT into temporary file]
```

The database has one event table. A primary key orders events and a secondary index finds the last state by ID. Reads need no application lock. Writers acquire the SQLite write transaction before checking the previous state. The transaction helper wraps a callback result so an undefined value remains distinct from failed evaluation. The same request function validates historical and live writes. Application instances open independent connections. The relay uses its own file lock, a stable delivery key and a cursor. A retry may resend an acknowledged event. Neither a live response callback nor HTTP delivery holds a database transaction.

The [operating instructions](https://github.com/cwd-k2/kataron/tree/main/example/parcel) describe the offline upgrade. Keep the old journal as a backup. Concurrent old and new writers, database replacement under a running reader and truncation are unsupported. SQLite serializes writes. Download space and buffered response memory grow with history. The streaming and relay paths currently perform one indexed lookup per event. The DBI interfaces assume exceptions and non-null text result columns for this client's SQL. The checker does not validate SQL.

### Storage measurements

Run `perl -Iexample/parcel/lib tools/bench/plack/journal.pl` from the repository root. To compare, substitute the earlier checkout's library path in the same command. The probe registers 1,000 unique IDs, checking each response. At each checkpoint it times 50 in-process reads of the first ID with a monotonic clock, including connection setup. Times are milliseconds on one development host with Perl 5.40.1, DBI 1.656 and DBD::SQLite 1.76. These are warm local reads, excluding HTTP and network delivery.

| Events | e472bf9 median | e472bf9 p95 | SQLite median | SQLite p95 |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 0.401 | 0.491 | 0.147 | 0.256 |
| 1,000 | 4.156 | 11.675 | 0.164 | 0.218 |

The request suite passed 96 assertions. The service suite passed 66 including a write from the response callback, two concurrent snapshots, distinct writers, three competing registrations, HTTP 503 and retry, cursor corruption, partial migration failure, repair and restart. The 21 files contain 194 reported declarations with complete inference, zero errors, zero unchecked diagnostics and no Any or unknown components. Nine negative edits and repairs agreed with the live editor. The application is still below the [medium application requirements](../roadmap/overview.md#build-a-medium-sized-application). Dependency code, generated consumers and test code do not count.

## Analysis after review

```mermaid
flowchart TD
    E[Shared edit] --> L[Bind and link declarations]
    L --> T[Package import tables]
    T --> M[Refresh editor metadata]
    T --> D{Export difference}
    D -->|Visibility| I[Module readers]
    D -->|Definition or location| N[Named and default readers]
    I --> G[Reverse graph]
    N --> G
    G --> B[Dirty bodies]
    B --> R[Merge reports]
    M --> R
    F[Fresh analysis] --> Q[Compare complete reports]
    R --> Q
```

The old file-wide symbol table could mix identically named imports across packages during re-export. Binding now owns a single package-scoped table shared across inference passes. Publication takes only the public symbols of that package. Explicit imports, default imports and qualified references register reads independently. The signature parser also handles spaces around namespace separators. Re-linking refreshes completion tables even in a file whose body stays clean. Changes in visibility still invalidate module readers, including misses. A local update without a fresh library comparison retains conservative module edges.

```mermaid
flowchart TD
    A[Evaluate arguments once] --> P{Open expansion}
    P -->|no| X[Exact application]
    P -->|yes| H[Stable prefix]
    P -->|yes| L[Guaranteed count]
    P -->|yes| W[Possible write aliases]
    L --> C{Fits fixed arity}
    C -->|no| E[Arity error]
    C -->|yes| S[Align final suffix from right]
    S --> U[Keep count unresolved]
    H --> U
    W --> I[Invalidate affected storage]
```

For a fixed required count n, a suffix of k known values after the final spread can only begin at n minus k on an arity-correct call. Intervening values between spreads do not have this property. This check catches type errors and impossible minimum counts. It cannot bind generic variables or establish preconditions. Optional counts and inferred open tails still need more evidence. A mutable argument following an expansion can correspond to more than one parameter.

### Paired edits

Use the [paired benchmark commands](streaming.md#measurements) with release binaries. Each row compares twenty edits with a fresh analysis of the same sources and checks complete reports. Times are milliseconds. Peak RSS is the process high water mark in KiB including the comparison. The first two rows use the same 21-file input on both binaries.

| Checker and edit | Cold | Edit median | Full median | Edit p95 | Full p95 | Rechecked | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| e472bf9 shared response | 14.81 | 8.83 | 8.20 | 9.92 | 9.58 | 13 | 14,084 |
| Current shared response | 13.33 | 7.95 | 7.68 | 8.58 | 8.46 | 12 | 13,488 |
| Current writer payload | 23.92 | 4.28 | 7.83 | 4.58 | 8.18 | 1 | 13,448 |
| Current unchanged save | 19.79 | 0.002 | 7.66 | 0.003 | 8.35 | 0 | 13,360 |

On the original 18-file input, the shared edit also fell from 13 to 12 bodies, with a median of 6.84 ms vs 6.48 ms fresh. The broad change still pays for full declaration binding, linking, export comparisons and graph maintenance. Next measure these phases independently and retain declaration inputs across unrelated edits. A smaller dirty set alone does not establish better latency.

## Library and adoption controls

The [Plack command](plack.md#measured-adoption) now also exercises two reversible edits in the extracted distribution. The original 70 files report one error and 322 unchecked diagnostics. The paired profiles report one error and 325 unchecked, with seven new caller obligations. A file-size guard checks both stat and tell failures, eliminating that error. The test runs a positioned file, EOF, an array and an undefined body. Giving two PSGI handlers names and contracts then exposes a nullable chunk. Rejecting the missing body reduces unchecked findings to 323 with no errors. The trial executes both original table entries via GET and POST. It checks the remaining diagnostic multiset across moved lines and exact reports after rollback. Five new caller obligations remain in the two Apache adapters, Runner and two header closures. Input stream read and seek requirements remain open. No upstream files were published.

The 11-project comparison passed 223 edits. Plain projects had 17 errors and 488 unchecked, rising to 493 unchecked at the selected typed boundaries. The 21 scripts had 136 errors and 1,307 unchecked. These comparisons test stability, not strict acceptance. Sqitch's selected boundary passed after repair, with 2,219 unchecked overall. The unmodified 22-library reports matched the previous release binary after normalizing extraction paths. They still contain 69 errors and 8,583 unchecked diagnostics. The frozen audit gates remain red. The survey stops at CGI's declaration floor and the release gate stops at a new indirect last-index obligation in Mojolicious. Inspection also found differences for DBI, DBIx::Class and Template Toolkit. Keep these controls intact while investigating list and storage evidence.
