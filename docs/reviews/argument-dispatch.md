# Argument counts at interface boundaries

## Starting point at 0866293

```mermaid
flowchart TD
    D[Interface] --> S[Caller checks]
    D --> A[Argument slots]
    A --> H[Shift receiver]
    H --> R[Remaining slots]
    R --> L[List reads]
    C[Count test] --> Y[Enumerate keys]
    C --> N[Fetch values]
    Y --> M[Join returns]
    N --> M
    M --> E[Mixed element types]
```

The Web profile declares only named calls to param and upload. In Plack 1.0057 a call with no name enumerates keys. The analysis has already consumed the receiver but does not use the remaining argument count to decide which result applies. Treating the two return types as interchangeable would admit a string in place of an upload.

## Target

```mermaid
flowchart TD
    D[Interface] --> S[Caller checks]
    D --> A[Argument slots]
    A --> H[Parameter prologue]
    H --> L[List reads]
    H --> B[Remaining length interval]
    T[Count test] --> P[Possible outcomes]
    B --> P
    P --> K[One feasible arm]
    P --> U[Both arms possible]
    U --> J[Ordinary join]
    K --> E[Check return and effects]
    J --> E
```

Only exclude an arm when all legal calls agree on the outcome. Use the existing input slots and the same lowered prologue as parameter binding. A copy of the argument list does not consume it. A guessed prefix in ordinary Perl is not a length guarantee. Avoid carrying entry assumptions over arbitrary statements, aliases or loop backedges. Keep the runtime behavior and the public input contract unchanged.

## Object hash reads before and after design

```mermaid
flowchart TD
    A[Package identity] --> B[Same owner]
    B --> C[Private fields]
    A --> D[External generic receiver]
    D --> E[Cannot index]
    A --> F[Explicit interface read contract]
    F --> G[Substitute receiver arguments]
    G --> H[Lookup with possible absence]
    G --> I[Enumerate present values]
    F --> J[Reject direct stores]
```

A package may publish hash reads without promising that arbitrary writes preserve its invariants. Hash::MultiValue keeps separate lists of keys and values as well as the last item in each hash slot. A direct write could leave those structures inconsistent. Converting the receiver to HashRef would lose the nominal identity and permit mutation. Keep the view separate from private construction fields and from runtime structural validation. A change to the view must invalidate readers even when no function signature changes.

## Measuring long edits

In the initial 14-file paired runs, the incremental median was lower for both changes. One run for each change still had an incremental p95 above the fresh p95. A sorted list of elapsed times cannot tell us whether the same step was slow in both modes or how much of that time the thread was executing.

```mermaid
flowchart TD
    S[Replacement text] --> I[Update]
    S --> F[Fresh analysis]
    I --> W[Compare reports]
    F --> W
    I --> P[Elapsed samples]
    F --> P
    P --> M[Median and p95]
    P --> T[Optional trace by step]
    C[Thread scheduler samples] --> T
```

Keep paired comparisons and the existing wall clock measurements. Collect separate per-step observations only when requested, outside the elapsed timer. Preserve the samples even when the host provides no scheduler counters.

## Implemented behavior

```mermaid
flowchart TD
    P[Paired plain body] --> S[ParameterSetup]
    S --> A[First decision after setup]
    T[Tuple or argument row] --> C[Length interval]
    C --> A
    A --> F[One arm if forced]
    A --> J[Ordinary branch otherwise]
    V[Interface hash reader] --> I[Class lookup and substitution]
    I --> R[Nullable lookup or present values]
    I --> D[Reject direct writes]
    I --> E[Track class dependency]
    E --> U[Recheck readers on edits]
```

A declared argument tuple has exact length. For an optional or variadic row the required count gives the lower bound. Only a closed row supplies a finite upper bound. The test uses the slots after evaluating the prologue. It recognizes direct truth tests, negation and numeric comparisons with nonnegative decimal integer literals on either side. Equality with a number inside a nontrivial interval keeps both paths. No inferred plain Perl prefix licenses this shortcut. A later decision after arbitrary intervening code still uses ordinary branch analysis.

The hash reader is interface metadata. Generic arguments use the same substitution as package layouts. Lookups record the class dependency even if the read contract is missing. Conflicting layouts revoke the view in either load order. Readonly applies to the indexed slot. It does not certify code that bypasses the checker, mutations through arbitrary aliases, tied storage or runtime overloads. No Plack or Hash::MultiValue names enter the checker.

### Release checks

- The broad Plack 1.0057 pairing uses Request, Request::Upload, Response and Util plus nine Web interfaces. At 0866293 the totals were 20 errors and 101 unchecked sites. Argument dispatch alone yielded 19 and 99. Adding typed hash reads yielded 17 and 97. The remaining errors are 14 unproven effect bounds, two result mismatches in Response::finalize and one file-size mismatch in Util. The [catalog](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/catalog.json) still checks exact errors. The profile accepts only named calls to param and upload. No-argument key enumeration remains outside the caller contract.
- [Real multipart requests](https://github.com/cwd-k2/kataron/blob/main/tools/bench/plack/profiles.pl) check key enumeration, repeated names, missing fields and upload identity. The client reads both the final value and all values. All 26 Web declarations resolve under strict checks. Across five clients all 74 resolve without Any. The separate 70-file plain Plack run reports one error and 322 unchecked sites.
- The [application trial](../current/status.md#external-libraries) passed with both the local Parcel Desk declarations and the shared profiles. The three application suites passed 96, 36 and 66 assertions. The 21 released scripts and 11 project comparisons retained their previous totals, including 136 errors and 1,307 unchecked sites for the scripts. The project replay covered 223 edits.
- The Web bundle revision is `0.1.0_01`. Using `vendor-interfaces`, the old bundle built from 0866293 and the new bundle coexist. Alternating the two locks twice on the extended web.pl reproduced both reports byte for byte. The previous declaration lacks the new hash operations. Only the new lock passed strict checking on the extended client.

### Paired edits

Run `cargo build --locked --release --example bench_project`. In a temporary directory `$root` put the four Plack modules, the nine declarations from the Web profile (preserve package paths) and `tests/fixtures/ext/web.pl`. No upstream sources are edited on disk.

```sh
export KATARON_BENCH_PAIRED=1
bench=target/release/examples/bench_project
"$bench" "$root/Plack/Request.pt" \
    'sub upload[IO | State | Exn]($self: __PACKAGE__, $key: Str)' \
    'sub upload[IO | State | Exn]($self: __PACKAGE__, $key: Str = undef)' "$root"
"$bench" "$root/Hash/MultiValue.pt" 'readonly [Str]: T' 'readonly [Str]: Int' "$root"
```

Each of three runs alternated 20 edits and repairs. The table uses the median across runs in milliseconds and maximum process peak including the reference snapshot. All 120 incremental reports matched their fresh counterparts. The two edits introduced three and two additional type errors respectively. Both repairs restored the original counts.

| Edit | Cold | Edit median | Fresh median | Edit p95 | Fresh p95 | Rechecked | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Optional upload key | 48.03 | 18.57 | 30.98 | 25.19 | 42.69 | 3 / 14 | 15,296 |
| Hash value type | 39.68 | 17.57 | 29.63 | 22.22 | 38.46 | 4 / 14 | 15,180 |

The slowest p95 comparisons were 59.54 versus 51.09 ms and 57.85 versus 51.83 ms respectively. Use `KATARON_BENCH_TRACE=1` to record each elapsed sample on stderr, with approximate thread CPU and run-queue time when [Linux scheduler statistics](https://docs.kernel.org/6.18/scheduler/sched-stats.html) are available. Sampling boundaries differ from the elapsed timer. Short CPU deltas can exceed elapsed time.

Three additional traced runs per change passed all 120 comparisons. The slowest key edit took 98.46 ms, with 97.33 ms recorded CPU and 0.03 ms of run-queue wait. Scheduling delay alone cannot explain that sample. Traced runs did not reproduce the p95 inversion. The original spikes have no per-phase attribution. The latency target remains open.
