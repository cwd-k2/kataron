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
