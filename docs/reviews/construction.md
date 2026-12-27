# Construction and workspace review

## Before implementation (5cb6aca)

```mermaid
flowchart TD
    A[Source] --> B[Attribute scan per field]
    B --> C[First write or first branch]
    C --> D[Reader type]
    A --> E[IR and checker]
    E --> F[Store types]
    A --> G[Flat role DFS]
    G --> H[Method lookup]
    I[Import] --> J[Exact path pin]
    J --> K[Installed documents]
    L[Hierarchy or rule edit] --> M[Cold snapshot]
    M --> N[All bodies]
```

The field scan stops before later writes or deletes. A flattened provider list loses the edge where a name changes. A release directory alone does not identify an installed version. A global restart loses unrelated solved bodies. The Depot benchmark includes synthetic consumers only in its scale series.

## Target

```mermaid
flowchart TD
    A[Source IR] --> B[Lexical bindings and normal exits]
    B --> C[Definite fields]
    A --> D[Value and effect checker]
    C --> E[Reader contract]
    D --> F[Store diagnostics]
    G[Provider declarations] --> H[Role edge transformations]
    H --> I[Effective method origins]
    J[Nominal lineage] --> I
    K[Literal version and lock] --> L[Local interface selection]
    L --> M[Watched inputs and misses]
    I --> N[Dependency delta]
    M --> N
    N --> O[Recheck affected bodies]
    O --> P[Compare with cold reports]
```

Keep lexical facts within a hook. Join by intersection at continuing edges and normal returns. Exceptions have no normal successor. Treat unknown writes conservatively. Keep runtime validation in the class scope. Attach library syntax to providers, preserve method identities, and keep role membership out of subtyping. Read bounded metadata without loading modules. Track misses on error as well as success. Retain full checking as the oracle for changes to shared inputs. Measure real application sources independently of generated stress inputs.

The 29 diagrams in packages.md are the baseline. Sections 08, 13, 14 and 27 cover construction, 09, 10 and 28 dispatch, 03, 17, 20 and 29 selection, 15, 16 and 18 revision ownership, 21–24 execution and build. All listed source paths existed at baseline. The arrows from hooks to presence in 27 describe the intended result but omit early termination of the old scan.

## Implemented construction flow

```mermaid
flowchart TD
    A[Project all attributes] --> B[Seed constructor and producer facts]
    B --> C[Hook source IR]
    C --> D[Lexical identity stacks]
    D --> E[Branch intersection]
    D --> F[Loop fixed point]
    D --> G[Normal return]
    D --> H[Throw]
    E --> I[Continuation]
    F --> I
    I --> J[Meet normal exits]
    G --> J
    J --> K[Next hook or reader]
    C --> L[Ordinary store checker]
    L --> M[Runtime boundary]
```

All attributes in a package share one traversal per hook. A loop head loses fields and definite identities monotonically, with at most one loss per fact. Joins cost a traversal of live facts with ordered map lookups. No path enumeration or cross-revision cache is involved. Direct receiver copies are tracked. Unknown calls and indirect writes can invalidate evidence. Arbitrary symbolic references, exception handlers and nonlocal loop labels are not precise. A store of the wrong type remains a type error even when present. The native final adjustment remains independent. See tests/language/packages/construction.rs and perl/t/integration/objects/fields.t.

## Implemented dispatch

```mermaid
flowchart TD
    A[Provider options] --> B[Application edges]
    B --> C[Cycle check]
    C --> D[Export origins per name]
    D --> E[Alias and exclude per edge]
    E --> F[Class conflict checks]
    G[Nominal lineage] --> H[Lookup]
    F --> H
    I[Modifier targets] --> H
    H --> J[Closure checks]
    H --> K[Method call]
    K --> L[Unknown replacement result]
```

A diamond reaching the same declaration has one origin. Constructor inputs still follow the membership graph. Call lookup follows transformed names. Modifier effects are not certified. The paired cases in tests/language/packages/roles.rs and perl/t/integration/objects/roles.t cover two levels of renaming, fallback to a parent, unsupported Moo options and wrapped inherited methods.

## Implemented selection

```mermaid
flowchart TD
    A[Imported name] --> B{Local interface}
    B -->|Present| C[Project declaration]
    B -->|Absent| D{Lock}
    D -->|Absent| E[Include path]
    D -->|Exact| F[Release path]
    D -->|Range| G[First installed source]
    G --> H[Literal version components]
    H --> I[Unique matching interval]
    I --> F
    F --> J[Validate package and provenance]
    G --> K[Record misses and hits]
    F --> K
    K --> L[Refresh after repair]
```

The lock is bounded to 1 MiB. The resolver sorts candidate intervals once and rejects overlap before importing. CLI and LSP share the same visitor. Only the selected declaration enters analysis. Missing or incompatible versions cannot revive an older choice. Tests cover package and variable literals, the decimal grouping convention, inert BEGIN blocks, removal, edits and recreation.

## Implemented incremental analysis

```mermaid
flowchart TD
    A[One revision] --> B{Shared input}
    B -->|No| C[Bind local candidate]
    B -->|Yes| D[Relink declarations]
    D --> E[Compare ancestry and exports]
    D --> F[Compare predicate programs]
    E --> G[Old readers including misses]
    F --> G
    G --> H[Reverse dependency closure]
    C --> H
    H --> I[Discard old facts for dirty files]
    I --> J[Infer bodies and check evidence]
    J --> K[Compare with fresh reports in tests]
    F -->|Unbounded projection change| L[Full check]
```

Hierarchy, role membership, changed predicate conclusions and unsatisfied obligations have reverse dependencies. The proof graph follows premises from both old and new programs. Body-only edits can reuse the effective source theory. Changing a manifest in the editor uses the same update path. Incompatible export sets, compiled inputs, incomplete or ambiguous previous results and changes to non-predicate rule programs can still require a fresh solve. Shared declaration binding and linking remain workspace-wide.

Run `cargo run --release --locked --example bench_workspace -- 500 shared`. On one Linux host the 508-file workload loaded in 48.0 ms, with process high water 22,112 KiB including fresh comparisons. In 20 alternating break and repair edits per case the parent edit checked at most two files (p95 19.0 ms), role three (18.2 ms), axiom two (17.2 ms). The 500 unrelated modules are synthetic. The separate original 55-file Depot run took 163.0 ms cold, 254.4 ms p95 for 50 affected model consumers and 10.0 ms for three invoice files, peak 64,256 KiB. Full Report equality covers diagnostics, symbols, evidence, writes and completion.

## Real application and final review

```mermaid
flowchart TD
    A[Unchanged checkout] --> B[Application tests]
    A --> C[Strict CLI]
    A --> D[Workspace snapshot]
    D --> E[Break shared accessor]
    E --> F[Check consumers]
    F --> G[Restore accessor]
    G --> H[Check restored reports]
    E --> I[Fresh oracle]
    G --> I
    I --> J[Compare all reports]
    F --> J
    H --> J
    C --> K[Record failing gate]
```

The [Sqitch trial](../audit/sqitch.md) exposed a missing distinction between known names and known signatures. Provider metadata owns the name projection. The hierarchy applies renaming to both kinds of exports. A symbol without a signature masks a typed parent. Lookup never synthesizes a return contract from presence. Field references and copies now invalidate the corresponding initialization fact when passed to unknown code or written indirectly. The analysis still cannot track arbitrary reference chains through collections.

A repeat release build measured 61.5 ms cold and 22,348 KiB peak on the same 508-file mixed workload with other tests running. Parent, role and axiom edits retained maxima of two, three and two files and p95 times of 26.9, 24.8 and 26.8 ms. The 55-file Depot run measured 170.9 ms cold and 64,164 KiB peak. Model and invoice edits took 166.8 and 13.2 ms p95, touching 50 and three files. The integration test compares complete reports on all five broken and restored edits. These measurements describe host variability, not a speedup claim.

## Offline distribution review

The range resolver selects files already copied by hand. A publisher can change a file without changing its release string. The desired boundary keeps dependency selection in one parser and makes publication explicit. Read a local catalog only during installation, verify names and bytes before publishing each immutable path and check the same digest on every pinned import. A repair must work without deleting a previously functional version.

```mermaid
flowchart TD
    A[Project lock] --> B[Parse release alternatives]
    B --> C[Read catalog]
    C --> D[Validate interface and digest]
    D --> E[Publish immutable file]
    E --> F[Offline store]
    B --> G[Resolve installed version]
    G --> H[Verify selected document]
    F --> H
    H --> I[CLI and editor]
    H --> J[Reject mismatch and watch path]
```

The installer now consumes the same lock parser as selection. It uses RustCrypto sha2 in the project crate. Checking each unique declaration takes linear time in its size. Only one catalog document is parsed at a time. Earlier immutable files can remain after an interrupted batch. Publishing a new file does not replace another release or edit the lock.

```mermaid
flowchart TD
    A[Editor buffers] --> B[Shared document revisions]
    B --> C[Local project]
    B --> D[Store overlays]
    C --> E[Selected path]
    F[Installed bytes] --> G[Verify selected input]
    D --> G
    E --> G
    G --> H[Follow imports]
    G --> I[Report invalid pin]
    H --> J[Analysis snapshot]
    I --> K[Retain editable text]
    K --> A
```

An open file in the store previously counted as a local declaration. The editor now retains its revision independently of whether the project accepted it. Tests cover installation, repeat installation, conflicting contents, invalid syntax, a changed upstream contract, rollback without a catalog, on-disk tampering and restoration by unsaved edits.

An isolated catalog containing all 11 declarations under ext/lib installed in 5.6 ms. Over 20 repeat invocations, p95 was 12.1 ms including process startup and verification of both source and destination. Every file used its actual SHA-256 digest. The test did not contact a registry. The 29 diagrams in the package review retain their numbering. This pass updated entry points, revisions, editor overlays, build jobs, hook exits, role origins and lock selection.

## Batch revision review

Single-file hints were checked against all other revisions and a mismatch forced a fresh solve. The editor also created a fresh snapshot after provider refresh. Both paths discarded reverse dependencies even when all changed inputs were known. The target is a single shared relink with roots derived from the complete before and after sets. A local hint remains a fast path only when every other document has the expected identity.

```mermaid
flowchart TD
    A[Editor refresh] --> B[Cold snapshot]
    C[Edit hint] --> D{Other changes}
    D -->|Yes| B
    D -->|No| E[Local edit]
    B --> F[All bodies]
    G[Target revision] --> H[Added, removed and changed documents]
    I[Previous revision] --> H
    H --> J[Shared declaration delta]
    J --> K[Union of reverse dependencies]
    K --> L[Dirty bodies]
```

### Implemented batch path

```mermaid
flowchart TD
    A[Single edit] --> B{All other revisions stable}
    B -->|Yes| C[Check local eligibility]
    C -->|Local| D[Recheck candidate and readers]
    C -->|Shared| E[Relink declarations]
    B -->|No| E
    F[Editor refresh] --> E
    E --> G[Compare raw revisions and module identities]
    E --> H[Compare declarations, ancestry and proofs]
    G --> I[Merge roots]
    H --> I
    I --> J[One reverse traversal]
    J --> K[Replace affected reports]
    E -->|Incompatible program| L[Fresh solve]
```

A shared solve now receives the previous snapshot without assuming one changed path. It checks both sides of a removal or replacement. Equal text on a new tree can reuse a body report. Input comparison precedes interface filtering so an empty file and a rejected declaration remain distinct. Binding and linking still visit the project. The ordered document scans cost O(n log n) plus the bytes compared for new revisions, before reverse traversal. Local edits keep the identity check and candidate path. Single edits that indirectly reach paired interfaces can now relink without discarding every body. The tests compare entire reports, including a simultaneous parent replacement and proof change followed by rollback, malformed interfaces, a rescan with identical text and a hint that omitted a deletion.

The mixed 508-file release trial measured 46.2 ms cold and peak RSS 22,300 KiB. Across 20 alternating revisions, individual parent, role and axiom changes reached at most two, three and two files at p95 17.9, 18.6 and 16.7 ms. A combined revision reached at most seven files at p95 45.4 ms. Unrelated bodies were never checked during these edits. The previous staged-edit test expected three bodies after a deletion and addition. It now expects the new file and the reader of the removed definition, while continuing to compare every report with a fresh solve.

The accompanying Depot run measured 220.4 ms cold, p95 175.0 ms for the model and 9.7 ms for the invoice, peak 64,180 KiB. Sqitch measured 1,178 ms cold, p95 1,274 ms for 40 rechecked files and peak 64,584 KiB under concurrent load. Both CLI reports matched their pre-batch JSON byte for byte. Additional work remains on the wide edit and global declaration costs.

### Package diagram audit

The package review has 29 Mermaid blocks. The dependency diagram's ten workspace packages and 16 direct normal edges match Cargo metadata including the optional LSP edge. All 128 repository paths referenced under source, tests, tooling, extension, application, editor, docs and workflow directories exist. The revised diagrams cover changed boundaries in sections 02, 16, 20, 24 and 27–29. Sections 04–15, 17–19, 21–23 and 25–26 still describe the scanner, declarations, checking, evidence and execution boundaries. These checks establish graph and path consistency. They do not prove all semantic arrows correct.

## Imported callback syntax

The prior parser retry recognized an imported try block with a statement modifier but left a following handler unattached. The target is to preserve both source blocks and their spans, with separate return scopes and a conservative join of writes. A handler must not be interpreted as the right operand of a logical operator.

```mermaid
flowchart TD
    A[Imported block pair] --> B[Native statement parse]
    B --> C[Modifier error]
    C --> D[Original single block retry]
    D --> E[Detached handler]
    C --> F[Target paired retry]
    F --> G[Protected callback]
    F --> H[Handler callback]
    G --> I[Merge possible writes]
    H --> I
```

### Implemented parser and flow boundaries

```mermaid
flowchart TD
    A[Failed native parse] --> B{Imported syntax active}
    B -->|No| C[Keep syntax error]
    B -->|Yes| D[Retry same width anchors]
    D -->|Incomplete| C
    D -->|Complete| E[Mark handler position]
    E --> F[Paired callback expression]
    F --> G[First return scope]
    F --> H[Handler return scope]
    G --> I[Conservative write and result join]
    H --> I
    I --> J[Unknown effects]
```

The retry is confined to source parsing. The original source, emission and runtime remain unchanged. The marker on the recovered operator identifies the handler before expression lowering. The checker visits both blocks with independent return frames. It merges outer writes and keeps effects uncertain. This does not model every throw location, exception payload, finally block or dynamic import.

The parser and installed module reader share one Perl version comparison implementation. On Perl 5.40.1 with Try::Tiny 0.32, the same modified callback under v5.16, v5.36 and v5.38 returned 0 for a skipped call, 1 on success and 2 after an exception. Enabling the v5.40 feature bundle caused a native catch syntax error. Regression tests preserve that error and exercise literal imports, feature toggles, invalid handlers, two bad stores and the declaration following the callbacks.

## Acceptance workflow review

An upstream dependency download failed on both attempts before any application tests ran. The same upstream revision had already passed locally on Debian 13. The acceptance job now installs the matching distribution dependencies from signed package indexes and verifies the XML::Tiny archive against the digest measured locally. Only the application job executes the upstream test suite. Both checkouts pin the same revision and disable Git credential persistence.

```mermaid
flowchart TD
    A[Pinned upstream] --> B[Application job]
    A --> C[Static job]
    B --> D[Debian Perl and SQLite]
    D --> E[Upstream suite]
    C --> F[Shared accessor edit and repair]
    F --> G[Compare fresh reports]
    G --> H[Strict check]
    H --> I[Preserve JSON on failure]
    E --> J{Both jobs pass}
    H --> J
    J -->|No| K[Milestone remains open]
```

The 508-file benchmark repeated with the parser changes measured 112.3 ms cold and peak RSS 22,344 KiB. The parent, role, axiom and batch edits reached at most 2, 3, 2 and 7 files at p95 20.8, 19.5, 19.8 and 17.8 ms respectively. Depot repeated at 263.4 ms cold with 64,188 KiB peak. Its model change reached 50 files at p95 156.0 ms and its invoice change reached three at 9.2 ms. The [application audit](../audit/sqitch.md) records the larger edit and SQLite measurements. Timing varies with shared host load. The number of bodies checked and agreement with the full reports were stable.
