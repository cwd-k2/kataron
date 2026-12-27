# Forwarding, event delivery and edit costs

This review records the text journal at e472bf9. See the [storage review](ownership.md) for the replacement and new measurements.

## Starting point

```mermaid
flowchart TD
    A[Named relay] --> B[Whole argument list]
    B --> C[Fixed signature]
    D[Anonymous relay] --> E[Open argument list]
    F[Captured prefix] --> E
    E --> G[Unknown arity]
    H[Request handler] --> I[In memory hash]
    H --> J[Buffered response]
    K[Shared edit] --> L[Link all declarations]
    L --> M[Compare each owner twice]
    M --> N[Rebuild provider buckets]
```

At 1900a16 eight new Plack findings included two unresolved argument counts. The named relay test recognizes only a whole argument list. Adding a captured scalar changes positions but preserves the identity of the remaining arguments. Contextual callback inputs also lose the result hint at a direct call. A separate gap in ordinary Perl is that resizing erases the previous length, even when push supplies a guaranteed element. Shared edits pay for fresh binding and linking, duplicate comparisons of declarations and reconstruction of graph edges before rechecking bodies.

## Target

```mermaid
flowchart TD
    A[Direct relay] --> C[Validate prefix and tail]
    B[Callback relay] --> C
    C --> D[Bind remaining slots]
    E[Declared callback] --> D
    D --> F[Check actual call and result]
    G[Request] --> H[Locked state transition]
    H --> I[Publish durable snapshot]
    I --> J[Read event stream]
    J --> K[PSGI writer]
    J --> L[External consumer]
    M[Shared edit] --> N[Compare each definition once]
    N --> O[Traverse affected providers]
```

Keep dynamic spreads, missing caller obligations and mutation visible. Derive callback inputs only for an exact suffix of a fixed, concrete contract. Recheck actual prefix arguments and keep effect inference. Separate transition logic from file ownership and response transport. A read should never publish a transition. Check delayed and streaming responses with the actual Plack protocol and a client. Use differential report checks for changes and repairs. Keep the library audit thresholds fixed.

## Result and review

```mermaid
flowchart TD
    A[Ordinary Perl relay] --> B[One call with untouched tail]
    B --> C{Fixed scalar suffix}
    C -->|Yes| D[Bind remaining argument positions]
    C -->|No| E[Keep open arity]
    F[Declared callback inputs] --> D
    D --> G[Check body and actual result]
    E --> G
    H[Tuple or callback context] --> G
    G --> I[Publish effects and result]
```

A single IR query now recognizes tail relays. Named identity wrappers still transfer the original coordinates. A callback can capture scalar prefix values before forwarding. Only the remaining positions become callback inputs. The target still checks the prefix. Shifts, list producers, reordered arguments and extra statements are outside this rule. Obligations, generic parameters and writes through suffix arguments also preclude copying that contract. Direct call arguments now share the contextual literal rules used by returns and assignments. Several tuple alternatives preserve positions. Multiple callback signatures do not select an arbitrary set of inputs.

The Plack runner now checks 21 selected bodies in the original 70 modules with three added declaration files. The ten additional readers cover request metadata and the scheme test. One existing file-size mismatch and 322 unchecked findings remain in the plain library. With all declarations the totals are one and 325. The two forwarding arity hints are gone. One was already present before declarations, so the number of **new** caller findings falls from eight to seven. They cover two Apache preloaders, Runner, two suite callbacks and the two captured header arguments. The existing baseline still fails on them. In a separate trial, declaring the header factory moved the obligation to eight middleware callers. That wider assumption is excluded from the published example.

```mermaid
flowchart TD
    A[PSGI requests] --> B[Feed]
    B --> C[Journal lock]
    C --> D[Replay accepted paths]
    D --> E[Parcel transitions]
    E --> F{Accepted POST}
    F -->|Yes| G[Replace snapshot]
    F -->|No| H[Return result]
    G --> H
    G --> I[Immutable file generation]
    I --> J[Writer or filehandle]
    I --> K[Separate relay lock]
    K --> L[HTTP POST]
    L --> M{Acknowledged}
    M -->|Yes| N[Advance cursor]
    M -->|No| O[Retry same key next run]
```

PSGI::Buffered, PSGI::Streaming and PSGI::Writer carry the protocol types. The writer is a structural assumption about the server object, represented by a local nominal interface. The example uses the two-element responder form for streaming. It supports a buffered fallback and an ordinary filehandle body. It does not model every valid server response, disconnections, or linear ownership of the writer. The tests check actual chunk order, one close on success, and a filehandle held across a concurrent publication.

The file lock protects replay and publication. The sender takes its own lock and reads a stable snapshot, so a network timeout does not hold the application lock. Acknowledgements permit at-least-once delivery. Receiver-side deduplication is required. The ledger has linear replay and rewrite cost. Private storage, a single destination per cursor and a local filesystem are assumptions. No claim of crash-proof storage or production deployment is made.

### Reproduction and scope

Run the [Plack command](plack.md#measured-adoption) with Test::TCP installed. The first seven files pass with 50 declarations. Adding the persistent service and delivery worker brings the total to 18 files and 138 declarations. Both strict checks have zero errors and zero unchecked findings. Nine independent faults and their repairs matched the live editor in 27 states. The tests exercise invalid status, headers, request environment, factory arguments, writer chunks, filehandle body, dotted field spelling, HTTP options and service configuration.

Plack::Test and an isolated loopback HTTP receiver passed 96 and 42 assertions in the two suites. The second suite includes a 503 on the second delivery, restart in another Perl process, three parallel writers, malformed history, cursor corruption and recovery. A separate local HTTP::Server::PSGI run registered, dispatched and delivered 20 parcels in 60 sequential POST requests. Median and p95 latencies from the loopback client were 0.51 and 0.62 ms. Peak server RSS was 16,440 KiB. Both stream and archive returned the same 1,090 bytes. These short runs only exercise a small history.

For untyped Perl, push and unshift now establish a lower bound from newly supplied slots. Unknown expansions provide no guarantee. The same alias and resize rules invalidate that bound. Last-index reads can create a missing nested array in unconstrained writable storage. Explicit storage contracts still apply. Compared with 1900a16, the 22 plain distributions (921 modules) moved from 71 to 69 errors with 8,583 unchecked findings. The two removed mismatches concern the last item just appended and a nested array in DBIx::Class. Eleven projects (223 edits) and 21 scripts passed their comparison tests with unchanged totals. The Sqitch trial preserved repair equality and passed 837 upstream tests after repair.

The normal library audit still stops on the unresolved last-index operand in Mojo/DOM/CSS.pm at line 308. The extended audit still finds 420 complete declarations against the CGI floor of 421. Independent comparisons also retain ledger differences for DBI, Template Toolkit and DBIx::Class. No audit expectations have been reduced.

## Incremental ownership

```mermaid
flowchart TD
    A[Workspace inputs] --> B{Same sources and rules}
    B -->|Yes| C[Keep reports and update revisions]
    B -->|No| D[Local edit or shared relink]
    D --> E[Prior provider edges]
    D --> F[New names and changed keys]
    E --> G[Find affected owners]
    F --> G
    G --> H[Reset affected signatures]
    I[Prior resolved index] --> H
    H --> J[Infer dirty bodies]
    J --> K[Compare with fresh snapshot]
```

Equivalent saves avoid parsing and inference. The unchanged test includes path sets, recoding state, rule identity and compiled inputs. An unchanged edit hint cannot hide a different changed file. Shared relinking compares each old declaration once. New names explicitly seed readers of missing definitions. The graph traverses the previous generation of provider edges. The solver retains clean resolved entries, removes obsolete names and copies new declarations only for affected owners. The fresh linked index becomes the next declaration snapshot. Cross-file contract changes, removals, repair and callback arity are compared against fresh reports.

### Measurements

The paired benchmark now uses two independent input workspaces. Reusing the buffer just inserted by the incremental side would make the full side skip parsing. Each row is a single 20-step Linux release run. Every full report matched. Peak RSS includes both snapshots. Times are milliseconds.

| Input | Cold | Edit median | Full median | Edit p95 | Full p95 | Rechecked | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Writer chunk | 15.19 | 3.94 | 7.07 | 4.42 | 7.86 | 1 / 18 | 13,280 |
| Shared response status | 12.46 | 7.65 | 7.07 | 8.40 | 9.23 | 13 / 18 | 13,264 |
| Same declaration saved | 13.36 | 0.002 | 6.91 | 0.074 | 34.84 | 0 / 18 | 13,220 |
| Plack request key | 310.49 | 86.95 | 224.38 | 256.50 | 269.50 | 3 / 73 | 41,492 |

On the original seven-file fixture, the shared edit median was 1.96 ms with the prior checker and 2.02 ms here. With the original Plack declarations, the corresponding library edit medians were 78.09 and 78.48 ms. Those runs show no clear improvement on changed text. Broad edits still pay shared binding and linking costs and can exceed a fresh solve. The next comparison should separate binding time from graph maintenance and measure dependencies of individual imported types. The unchanged path is the clear win.

```sh
export KATARON_BENCH_PAIRED=1
bench=target/release/examples/bench_project
client=example/parcel
"$bench" "$client/lib/ParcelDesk/Feed.pm" 'write($line)' 'write(42)' "$client"
"$bench" "$client/lib/PSGI/Buffered.pt" 'TupleRef<Int,' 'TupleRef<Str,' "$client"
KATARON_BENCH_UNCHANGED=1 "$bench" "$client/lib/PSGI/Buffered.pt" 'TupleRef<Int,' 'TupleRef<Int,' "$client"
```

For the library edit use the Request.pm command in the [paired benchmark](plack.md#paired-edit-costs). No generators, baseline changes or server-specific logic in the checker are required.
