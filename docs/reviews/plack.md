# Plack adoption and application review

This records the first, buffered trial. The [follow-up](streaming.md) supersedes the function counts, client size and benchmark instructions for the expanded checkout.

## Before

```mermaid
flowchart TD
    A[Project scan] --> B[Perl source filter]
    C[Editor events] --> D[Extension glob]
    D --> B
    E[Explicit file] --> F[Analysis]
    B --> F
    G[Static model] --> F
    H[Optional interface] --> F
    I[PSGI entry] -->|Explicit file only| E
```

The entry point could disappear during directory scans and watched-file changes. Checking only a client could also conceal an incompatible implementation. In the original Plack 1.0057 release the 70 modules converged with 325 unchecked findings and one numeric mismatch. The request accessors use positional reads of the receiver, a returned record and often a further key. Count unresolved results independently of diagnostics. A silent method with an unknown result still gives the caller no guarantee.

## Target

```mermaid
flowchart TD
    A[Pinned Perl library] --> B[Plain snapshot]
    A --> C[Paired implementation check]
    D[Add one contract group] --> C
    B --> E[Compare individual findings]
    C --> E
    D --> F[Client check]
    G[PSGI application] --> F
    G --> H[Real HTTP request tests]
    A --> H
    I[Fault and repair] --> F
    I --> C
```

Keep the application profile explicit. A type for one consumer's environment cannot be assumed for all callers in the distribution. Check additions in a disposable export. Preserve the original failure at the size query until its failure path has been checked. Keep native Perl, the application and the static project independent of the test harness. Test the same entry under both ordinary Perl and the editor. Generic inference must work without any distribution or field name in Rust.

## Gaps found in the first pairing

An untyped getter already exports a path from its input. The path interpreter could read structural records, while the normal expression checker could also read the owning package's layout. Declaring the getter externally instead forced a small view of the environment onto every unrelated reader. Use the same existing private layout check when following a field step inside the owner. Keep the getter inferred.

A file test using the cached stat handle generated an unresolved bareword. The guard recognizer inspected four exact source strings. Move cache use to the built-in operand evaluator and record evidence by predicate site. Distinguish a new fallible lookup from cache reuse and clear success evidence across intervening calls.

## Context from the caller

A literal array assigned to a declared tuple reference kept its positions. Returning that literal widened it to an array. A returned anonymous sub also lost its parameter context. Share contextual literal evaluation between initialization and return sites. Keep checking the actual return values and effects. The router also uses paired regex delimiters. Parse only the pattern body exposed by the grammar and keep rejecting unsupported modifiers and interpolation.

```mermaid
flowchart TD
    A[Declared storage] --> C[Expected literal type]
    B[Declared result] --> C
    C --> D[Check positions in tuple]
    C --> E[Bind callback arguments]
    E --> F[Check callback result]
    D --> G[Validate actual value]
    F --> G
```

## Cross-project counterexamples

The comparison binary also failed the archived library gates before this change. In App::CSV a range of captured digit strings can produce integers or preserve leading zeroes. In DBIx::Class and Mojolicious, evaluating a last index can create an empty array through a writable undefined lexical. In Type::Tiny a parameter is conditionally replaced by an array count before comparison. A constraint on the new local value cannot be applied unconditionally to the old argument. Keep the original parameter open if its reaching value is ambiguous. Retain an explicit numeric obligation where the conversion cannot be verified.

## Measured adoption

Run from a checkout with Perl 5.36+, the prerequisites for Plack 1.0057, HTTP::Request::Common and the pinned archive in the specified directory. The runner verifies the distribution checksum and works on disposable copies. Only run the request tests with trusted code. Static inspection does not execute the project.

```sh
cargo build --locked --release --bin kataron --example bench_project
perl tools/bin/kataron-dev plack --archives /path/to/downloads
target/release/kataron check --strict --types --no-project-rules example/parcel
```

The same declarations in `example/parcel/lib` serve both checks. The library trial puts them next to the original modules. The application trial imports them without installing a global profile. Only the application assumes the inherited `Plack::Middleware::Head->wrap` signature. Its implementation is exercised by requests but has no independent static verification here.

| Plack 1.0057 inputs | Errors overall | Unchecked overall |
| --- | ---: | ---: |
| 70 unmodified modules | 1 | 322 |
| Add TRUE and FALSE | 1 | 322 |
| Add constructor and request layout | 1 | 324 |
| Add five readers | 1 | 324 |
| Add class_to_file, header_push and header_exists | 1 | 327 |

All eleven selected bodies pass scoped enforcement. The runner checks the error count with strict selectors alone and again against the **original** baseline. Three prior hints disappear and eight caller obligations become visible. These cover Apache preloaders, the runner, two test suite callbacks and forwarded header arguments. The baseline comparison still blocks adoption of this entire profile. An independent typo in REQUEST_METHOD produces UnknownField. Both the source repair and the removal of all declarations restore their respective reports.

The remaining ordinary error is in `Plack/Util.pm` at line 83. The file size lookup on the handle may fail and the subtraction needs a number. A previous handle check alone cannot establish a successful lookup. This is an unresolved diagnostic, not a confirmed upstream defect.

| Parcel desk inputs | Errors | Unchecked |
| --- | ---: | ---: |
| Plain app.psgi and ParcelDesk.pm | 0 | 6 |
| Add library and PSGI declarations | 1 | 2 |
| Declare reply and build | 0 | 1 |
| Declare handle | 0 | 0 |

The middleware first expects a callback returning a three-position response while the unannotated factory returns a callback with a widened array. Declaring the response and factory preserves the tuple and gives the callback its environment. The handler contract supplies the type of the mutable ledger. All seven files converge under strict checking with 39 declarations. The runner checks the CLI against twelve live editor states covering an invalid factory argument, status, header value and environment, each followed by repair.

The app uses buffered strings, a per-instance hash, and request method, path, script and query fields. Tuple checking establishes positions and element types. It does not prove an HTTP status range, header parity, valid state transitions or protocol compliance. Plack::Test with Lint exercises those boundaries in 83 assertions. A local HTTP::Server::PSGI process also handled registration, dispatch, delivery, GET and HEAD. The separate upstream run on Perl 5.40.1 reported 1,277 successful tests in 155 files with 25 skipped files. The service has no persistent storage and is outside the medium application acceptance count.

## Structure after review

```mermaid
flowchart TD
    E[Editor file events] --> P[Project source filter]
    C[CLI directory scan] --> P
    P --> A[Perl and PSGI input]
    A --> W[Workspace]
    D[Local declarations] --> W
    W --> V[Resolve calls and literals]
    F[Private layout in owner] --> V
    V --> R[Inferred values and effects]
    R --> S[Strict selectors]
    R --> L[Editor diagnostics]
    S --> B[Original baseline comparison]
```

One evaluator now handles tuple and function literals in assignments and at exits. The expected callback result guides nested literal evaluation. Actual exits and effects still determine the inferred function. The field step on a returned path reuses the receiver layout inside the owner. Another package cannot obtain that private layout through the inferred getter. Editor registration still repeats the source suffix list and needs a corresponding update for future file kinds.

```mermaid
flowchart TD
    A[Check operand] --> B{Cache reuse}
    B -->|Fresh| C[Fallible lookup]
    B -->|Bare underscore| D[Read current fact]
    C --> E[Successful guard]
    E --> F[Success on this path]
    F --> D
    F --> G[Call or new lookup]
    G --> H[Discard evidence]
    F --> I[Join continuing paths]
    H --> I
```

### Independent comparisons

Compared to the release build at `7791980`, the same 22 original distributions and 921 modules produced 71 errors instead of 91 and 8,583 unchecked findings instead of 8,594. The reductions in errors were 14 in Type::Tiny, five in DBIx::Class and one in Mojolicious. Two new unchecked sites in Type::Tiny retain uncertainty after conversion. This comparison measures diagnostics and does not establish the truth of every inference.

The eleven small projects completed 223 editor steps. The plain runs recorded 17 errors and 488 unchecked findings, and the single-boundary runs recorded 17 and 493. The 21 scripts recorded 136 errors and 1,307 unchecked findings, down four hints. These are comparison tests with retained diagnostics. Six outdated receiver signatures in the project fixtures were updated after reproducing the concrete invocants with the comparison binary.

Both existing library gates remain red. The survey requires 421 complete declarations in CGI and finds 420. The regular gate reports an unreviewed hint in Mojo/DOM/CSS.pm at line 308. The separate full sweep also found audit differences in Template Toolkit, DBI and DBIx::Class. The thresholds and review ledgers are unchanged.

### Paired edit costs

A local Linux release run used `KATARON_BENCH_PAIRED=1` and 20 alternating defects and repairs for each input. Cold time includes loading and the first snapshot. Each subsequent full comparison reuses the unchanged parse trees and builds a fresh snapshot. Each comparison asserted report equality for every file. Peak resident memory includes the comparison snapshots.

| Edit | Cold ms | Edit median ms | Full median ms | Edit p95 ms | Full p95 ms | Rechecked | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Status literal in reply | 6.64 | 2.77 | 2.96 | 5.39 | 5.36 | 1 / 7 | 9,664 |
| Shared response status type | 4.52 | 2.04 | 1.92 | 2.55 | 2.57 | 6 / 7 | 9,492 |
| Request method key in paired Plack | 268.16 | 86.94 | 239.57 | 115.50 | 535.70 | 3 / 73 | 40,736 |

The narrow library edit benefits from reuse. On the small service even a single-file edit has similar tail latency to a fresh solve. A shared response edit reaches six files and the median includes more overhead than a fresh solve. No general speedup is established. Measure invalidation and snapshot construction separately before choosing a crossover policy.

```sh
export KATARON_BENCH_PAIRED=1
bench=target/release/examples/bench_project
client=example/parcel
"$bench" "$client/lib/ParcelDesk.pm" '[$status, $headers,' '["oops", $headers,' "$client"
"$bench" "$client/lib/PSGI/Buffered.pt" 'TupleRef<Int,' 'TupleRef<Str,' "$client"
lib=/path/to/Plack-1.0057/lib
"$bench" "$lib/Plack/Request.pm" 'sub method      { $_[0]->env->{REQUEST_METHOD} }' \
  'sub method      { $_[0]->env->{REQUEST_METHDO} }' "$lib" \
  "$client/lib/PSGI/Buffered.pt" "$client/lib/Plack/Request.pt" "$client/lib/Plack/Util.pt"
```
