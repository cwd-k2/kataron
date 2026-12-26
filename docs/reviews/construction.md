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

All attributes in a package share one traversal per hook. A loop head loses fields and definite identities monotonically, with at most one loss per fact. Joins cost a traversal of live facts with ordered map lookups. No path enumeration or cross-revision cache is involved. Direct receiver copies are tracked. Unknown calls and indirect writes can invalidate evidence. Arbitrary symbolic references, exception handlers and nonlocal loop labels are not precise. A store of the wrong type remains a type error even when present. The native final adjustment remains independent. See tests/packages.rs and perl/t/integration/fields.t.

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

A diamond reaching the same declaration has one origin. Constructor inputs still follow the membership graph. Call lookup follows transformed names. Modifier effects are not certified. The paired cases in tests/packages.rs and perl/t/integration/roles.t cover two levels of renaming, fallback to a parent, unsupported Moo options and wrapped inherited methods.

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

Hierarchy, role membership, changed predicate conclusions and unsatisfied obligations have reverse dependencies. The proof graph follows premises from both old and new programs. Body-only edits can reuse the effective source theory. Changing a manifest in the editor uses the same update path. A staged multi-file revision, incompatible export sets, compiled inputs or changes to non-predicate rule programs can still require a fresh solve. Shared declaration binding and linking remain workspace-wide.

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

A final release build measured 61.5 ms cold and 22,348 KiB peak on the same 508-file mixed workload with other tests running. Parent, role and axiom edits retained maxima of two, three and two files and p95 times of 26.9, 24.8 and 26.8 ms. The 55-file Depot run measured 170.9 ms cold and 64,164 KiB peak. Model and invoice edits took 166.8 and 13.2 ms p95, touching 50 and three files. The integration test compares complete reports on all five broken and restored edits. These measurements describe host variability, not a speedup claim.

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
