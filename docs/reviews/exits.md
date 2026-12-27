# Loop exits and consumer evidence

## Starting point at b127ae5

```mermaid
flowchart TD
    L[Source loop] --> C[Type checker]
    L --> P[Presence checker]
    C --> A[Detect post-test loop]
    C --> B[Collect every transfer together]
    P --> D[Invalidate all header variables]
    D --> E[Assume zero trips]
    E --> F[Merge last, next and redo]
    F --> E
```

A guaranteed first iteration was lost even for a literal list. A shadowed iterator could clear an unrelated field. An unconditional last in a bare block could let an unreachable assignment certify a field. The two analyses also disagreed on do blocks and omitted the continue block's value checks.

## Target

```mermaid
flowchart TD
    I[Shared loop description] --> T[Value and effect checks]
    I --> S[Entry transfer]
    S -->|Possible skip| O[Normal exits]
    S --> H[Body head]
    H --> B[Body transfer]
    B -->|Last| O
    B -->|Redo| H
    B -->|Fallthrough or next| C[Continue or increment]
    C --> Q[Repeat test]
    Q --> H
    Q --> O
    B -->|Return| R[Hook returns]
    O --> Z[Intersect fields]
    R --> Z
```

The grammar owns loop parts and literal trip facts. The type checker owns values, diagnostics and effects. Construction owns must facts and joins only paths reaching the same destination. A loop's temporary binding and transfer accumulators expire at scope exit. No evaluation of application code or enumeration of paths is necessary. The check must retain the zero-trip case for unknown conditions and lists.

## Loop result

```mermaid
flowchart TD
    N[Syntax site] --> L[Loop parts and trip facts]
    N --> D[Lexical transfer target]
    L --> C[Value and effect pass]
    L --> B[Construction fixed point]
    D --> C
    D --> B
    C --> V[Store diagnostics]
    B --> E[Reachable normal exits]
    E --> F[Field presence]
    F --> R[Reader contract]
```

Both passes now use the lexical target identity and shared header description. The presence pass has separate accumulators for last, next and redo. Each loop head can only lose fields or definite identities. A jump to an outer label updates the destination frame directly. Computed labels cannot certify a later write. The value pass checks continuation expressions and conservatively joins transfer environments. It does not prove exact trip counts or the behavior of arbitrary iterator aliases. The final native field check remains independent.

The new tests cover zero trips, post-tests, false conditions, a loop initializer, continuation writes, early exits, nested labels and shadows. Both Perl interpreters produced 1, 2 and 3 through the three readers after construction. The focused Rust run passed 62 tests. The portable and native suites passed 418 and 817 tests respectively.

## Modifiers before and target

```mermaid
flowchart TD
    D[Dispatch root] --> A[Search until a method wins]
    D --> B[Scan all ancestor modifiers]
    A --> C[Selected child method]
    B --> X[Unrelated parent wrapper]
    X --> U[Unknown child result]
    C --> U
    D --> T[Target dispatch path]
    T --> M[Accumulate active wrappers]
    M --> W[Stop at winning definition]
```

In Mouse and Moo an overriding child returned 2 while a sibling inheriting the wrapped parent returned the replacement string. A modifier on the parent cannot replace the new implementation. The dispatch search should own this boundary and track reads of the contributing classes and roles.

## Implemented dispatch boundary

```mermaid
flowchart TD
    A[Receiver or union arm] --> B[Select lineage]
    B --> C[Accumulate local and role wrappers]
    C --> D{Implementation at this level}
    D -->|No| E[Next ancestor]
    E --> C
    D -->|Yes| F[Method plus active modifiers]
    F --> G[Argument and effect checks]
    F --> H[Result evidence]
    F --> I[Guard eligibility]
```

A single dispatch walk now selects the declaration and accumulates wrapper effects up to that point. An around call loses result projections, numeric evidence and class identity. Wrapped predicates cannot establish a pure narrowing guard. The actual framework tests returned 3, 2 and 4 for a wrapped base, a local override and a role override respectively. Unknown wrapper effects remain unresolved.

## Installed versions before and target

```mermaid
flowchart TD
    A[Module syntax] --> B[One literal assignment]
    A --> C[Constructor call rejected]
    A --> D[Later conditional write ignored]
    A --> E[Target version reader]
    E --> F[One unambiguous literal]
    E --> G[Reject additional visible writes]
    F --> H[Decimal or dotted interpretation]
    H --> I[Existing lock intervals]
```

Perl's version parser treats the string 1.2 as v1.200.0 under parse and v1.2.0 under declare. The source reader must preserve that distinction, reject unknown constructors or computed arguments and invalidate stale choices without loading the module. The same version evidence must be used for disk and editor revisions.

## Version selection after review

```mermaid
flowchart TD
    A[Disk source] --> C[Syntax reader]
    B[Editor overlay] --> C
    C --> D[Package and direct assignment sites]
    D --> E{Unique literal}
    E -->|Yes| F[Normalize constructor argument]
    E -->|No| G[Selection error]
    F --> H[PerlVersion and lock intervals]
    H -->|Mismatch| G
    H -->|Match| I[Selected interface and provenance]
```

Both input paths reuse the same reader. The tests change the constructor while keeping the argument fixed, introduce a second write and restore the source. The CLI test also places a filesystem side effect inside BEGIN and checks that it never runs. This detects syntactically visible writes, without attempting to predict arbitrary Perl side effects or overridden constructors.

## Export invalidation before and target

```mermaid
flowchart TD
    A[Default list edit] --> B[Compare whole maps]
    B -->|Different| C[Cold body analysis]
    A --> D[Target per-module keys]
    D --> E[Readers including misses]
    E --> F[Reverse caller closure]
    F --> G[Replace affected reports]
    H[Unrelated reports] --> I[Retain]
```

The ordinary module edge names the first library in a file. Other packages in that file can have separate default sets. An import without an explicit list depends on the effective defaults for its package even if none resolve yet. Absence and an empty override differ because only absence permits catalog fallback.

## Export invalidation after review

```mermaid
flowchart TD
    A[Import site] --> B[Module read at link]
    A -->|No explicit list| C[Default read at check]
    D[Effective default sets] --> E[Changed package keys]
    E --> F[Default readers]
    C --> F
    B --> G[Module readers]
    F --> H[Shared reverse closure]
    G --> H
    H --> I[Recheck affected bodies]
```

Module reads now come from the existing symbol link walk, including package blocks. The checker records default reads before fallback. A regression changes the second package of a provider, exercises misses, addition, replacement, clearing and removal, and compares every report, including symbols and proof data, to a cold solve. Shared declaration linking remains project-wide.

A local release run of bench_workspace 500 shared used 510 files, 20 edits per case and cold comparisons on each first broken and repaired revision. The baseline used the same driver with the unrelated-file assertion disabled so it could finish. No correctness comparisons were disabled.

| Metric | Before | After |
| --- | ---: | ---: |
| Cold ms | 51.85 | 53.88 |
| Default change max files | 510 | 2 |
| Default change p95 ms | 36.54 | 23.12 |
| Batch max files | 510 | 9 |
| Batch p95 ms | 35.35 | 19.87 |
| Peak KiB including oracle | 24,056 | 22,624 |

After the change, parent, role and axiom edits rechecked at most 2, 3 and 2 files with p95 of 18.58, 20.82 and 130.37 ms. Timing includes host scheduling noise. File counts are the regression criterion.

## Real path library before and target

```mermaid
flowchart TD
    A[Path constructor] --> B[Unresolved import]
    B --> C[Unknown receiver]
    D[Single version assignment in bare block] --> E[Rejected provider]
    A --> F[Target optional declarations]
    F --> G[Distinct File and Dir]
    G --> H[Validate chained calls and effects]
    D --> I[Target unique literal site]
    I --> J[Existing interval selector]
```

Path::Class 0.37 uses a bare block around its fully qualified version assignment. The reader can recognize that one unguarded statement without generalizing conditional blocks. The interface should model non-null path components and leave operations such as opening files outside this subset. A single undefined component can produce no directory. Compare plain source, localization declarations and both libraries without changing the application.

## Library boundary after review

```mermaid
flowchart TD
    A[Literal use] --> B[Path::Class declarations]
    B --> C[Directory object]
    B --> D[File object]
    C -->|file| D
    D -->|parent| C
    C --> E[Explicit text]
    D --> E
    F[Undefined component] --> G[Type mismatch]
```

For the path a/b/x, the real library returned a directory, a file, the parent basename b and the full string. The optional interfaces pass a strict client and preserve the receiver change. A file's undeclared subdir method stays unchecked. No Rust rule names the library. A single bare version assignment now uses the same reader as a top-level declaration. A conditional assignment or a preceding transfer cannot select a release.

The [application comparison](../audit/sqitch.md#boundary-comparison-after-loop-analysis) exposed a remaining gap between string conversion and interpolation. The guard regression also adds and removes a wrapper on one arm of a union. Each revision compares every report with cold analysis, loses the protected integer result under the wrapper and recovers it on removal. This tests narrowing invalidation, without establishing formal soundness for mutable storage, exceptions or all runtime checks.

The package review still contains 29 diagrams. All 129 distinct referenced source paths resolve. The 16 local dependency edges match Cargo metadata. The incremental diagram now includes import changes. Structural validation alone cannot prove the semantics of every diagram.

## Integrated local checks

The complete workspace passed 449 Rust tests. The portable Perl run passed 418 and the final native run passed 821, including the role checks. Developer tools passed 144. The prove plugin ran Test-Harness 3.52 with 12,072 tests and split Test-More into 188 and 187 files. Both partitions passed, with upstream skips retained.

Depot had 55 files, 776 reported types, zero errors and zero unchecked sites. No rendered type contained Any or Unchecked. The release run on the handwritten application measured 216.4 ms cold, a peak of 64,300 KiB and edit p95 of 584.5 ms for Model and 15.1 ms for Report/Invoice. Those changes rechecked 50 and 3 files respectively. Shared model latency remains a concern.
