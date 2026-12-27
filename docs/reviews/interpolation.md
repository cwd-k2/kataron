# Text conversion and call evidence

## Before

```mermaid
flowchart TD
    A[Object or scalar] --> B[External argument]
    B --> C[Scalar union]
    C --> D[Reject overloaded object]
    E[Open wrapper] --> B
    C --> F[Infer scalar storage requirement]
    F --> G[Reject wrapper caller]
    H[Overload table] --> I[Unused]
```

At 3c6d71e the two optional interface families exposed eight additional mismatches together. The signature for interpolation had become a storage restriction even for open parameters passed on by ordinary Perl wrappers. A conversion is an operation and can invoke user code. A nominal subtype edge from object to Str would allow the object into unrelated string slots and discard effects.

## Target

```mermaid
flowchart TD
    A[Argument convention] --> B{Input evidence}
    B -->|Scalar| C[Check domain]
    B -->|Open| D[Residual operation]
    D --> E[Wrapper call]
    E --> B
    B -->|Object| F[Literal overload and dispatch]
    F --> G[Validate operands and result]
    G --> H[Observe effects and invalidate writes]
    I[Class and method dependencies] --> F
    B -->|Aggregate| J[Reject implicit address]
```

Only the declaration that consumes a value can opt into interpolation. Each possible object needs a usable conversion. Keep type equality, storage checks, runtime validators and proof elision independent. Invalidate consumers on changes to the overload, method, parents and modifiers. Check the three actual Perl operands, including the placeholder and swap flag. No source module is loaded during analysis.

## Storage identity before and target

```mermaid
flowchart TD
    A[Right hand values] --> B[Previous single identity]
    B --> C[Destructured copy lost]
    C --> D[Deletion can leave stale presence]
    A --> E[Snapshot positional identities]
    E --> F[Parallel assignment]
    F --> G[Receiver or slot alias]
    G --> H[Invalidate or establish presence]
    E --> I[Unknown expansion]
    I --> J[No definite alias]
```

The original constructor input and a later copy have different lexical names. Reading all right-hand identities before changing bindings is necessary even for a simple swap. The previous pass accepted a deletion through a destructured copy, and rejected initialization through the same copy. Expression checking already checked assignment values independently.

## Key guards before and target

```mermaid
flowchart TD
    A[Truthy hash read] --> B{Binding}
    B -->|Lexical| C[Slot facts]
    B -->|Ambient| D[Previously dropped]
    B -->|Ambient target| E[Path facts by binding and key]
    E --> F[Same read on true branch]
    E --> G[Revoke after possible write]
    H[Join incoming paths] --> I[Keep common keys]
    E --> H
```

The lexical lookup path already records evidence for a truthy hash element. Perl supplies some hashes outside a lexical declaration. A fake declaration site would alias unrelated ambient values. Keep their presence facts with the other branch facts, expire them at a possible external write and avoid assuming a stable computed key.

## Conditional lists before and target

```mermaid
flowchart TD
    A[Condition] --> B[Scalar evaluation of arms]
    B --> C[Later positions missing]
    A --> D[Branch with caller context]
    D --> E[Scalar result]
    D --> F[List operands evaluated once]
    F --> G{Equal known widths}
    G -->|Yes| H[Join by position]
    G -->|No| I[Unknown arity and element union]
```

A choice between two triples lost its second and third elements in destructuring, even with literals on both sides. Evaluation context must flow into the alternatives before the merge. An unchosen short list does not contribute actual undef arguments before a later argument. Do not certify an exact call arity by padding such alternatives.

## Unbounded return lists before and target

```mermaid
flowchart TD
    A[Expanding prefix and scalar suffix] --> B[Element union]
    B --> C[Previously treated as a reference]
    C --> D[Second slot undef]
    B --> E[Target list projection]
    A --> F[Target scalar projection of last operand]
    E --> G[Contextual return]
    F --> G
    G --> H[Caller selects projection]
```

A reduced example returning a variable number of names, an array reference and a literal exposed a second loss of context. The list's element bound had been exposed as an array reference at the call. The caller may observe zero or more elements of the prefix. The last scalar operand is independent of the width of that prefix.

## Installed constructor forms

```mermaid
flowchart TD
    A[Method call] --> B[Version constructor classification]
    C[Qualified function] --> B
    B --> D[Decimal parse or new method]
    B --> E[Dotted declare or qv]
    B --> F[Unknown or unsupported]
    D --> G[PerlVersion]
    E --> G
    G --> H[Lock selection]
    F --> I[No selection]
```

The previous reader only recognized methods and constructed an invalid v.01 for a dotted declaration of .01. The local Perl interpreter normalized both qualified qv forms and declare to dotted components. Function calls to version::parse and version::new did not produce version objects of the same class. They must not share the method rule. Unqualified names have no implicit binding.

## Modifier composition before and target

```mermaid
flowchart TD
    A[Earlier wrapper] --> B[Replace owner's map]
    C[Later wrappers] --> B
    B --> D[Lost replacement risk]
    A --> E[Target join per owner and name]
    C --> E
    F[Unknown target or composition] --> G[Unknown dispatch]
    E --> H[Effective wrapper]
    G --> H
    H --> I[Restrict conversion and guards]
```

Two sources can contribute modifiers to one package. The previous map insertion discarded the first contribution. A diagnostic on a computed target did not invalidate the caller's result. Accumulate modifier strength monotonically along the effective lookup path.

## Reopened applications before and target

```mermaid
flowchart TD
    A[Per-source applications] --> B[Parent edge replacement]
    A --> C[Last source per owner]
    B --> D[False cycle on a second source]
    C --> E[Lost methods after a modifier]
    A --> F[Target application sets by owner]
    F --> G[Reachability and cycles]
    F --> H[Per-edge transformations]
    G --> H
    H --> I[Effective member origins]
```

The assembly step treated a second role list like a repeated parent declaration. A separate map retained only one file for each package. Preserve every application with its own options and use that same collection to compute reachability and method origins. This makes independent contributions insensitive to path order. Runtime ordering of conflicting installations remains outside the model.

## Implementation review

```mermaid
flowchart TD
    A[Constructor assignment] --> B[Evaluate right side]
    B --> C[Snapshot known identities]
    C --> D[Bind in parallel]
    D --> E[Presence on normal exits]
    F[Expression checker] --> G[Assignment type checks]
    F --> H[Branch evaluator]
    H --> I[Contextual sequence]
    I --> J[Exact slots or element bound]
    H --> K[Ambient facts]
    K --> L[Intersect or expire]
```

The constructor transfer uses one snapshot of the fixed prefix, with linear additional space in that prefix. Later right-hand side effects can change an earlier scalar before the parallel store. A Perl probe with two distinct references confirmed that behavior. Unknown list positions cannot establish receiver identity. The value checker still rejects an invalid write through a known copy. The flow pass shares grouping, branch evaluation and expression recording. A direct truth or defined guard on a literal ambient key is valid only until an invalidating operation. Calls, possible writes and loop entries conservatively discard that evidence. A later read after a stateful path constructor is still nullable.

```mermaid
flowchart TD
    A[Source contributions] --> B[Role applications]
    B --> C[Reachability]
    B --> D[Export origins]
    C --> D
    A --> E[Modifier join]
    A --> F[Named overload]
    F --> G[Dispatch]
    D --> G
    E --> G
    H[Open parameter demand] --> I[Argument check]
    I --> G
    G --> J[Observe effect or report gap]
    G --> K[Class and method reads]
    K --> L[Recheck affected callers]
```

The hierarchy borrows all role applications while linking and retains the reachability and export tables. It shares contributor traversal between provider lookup, modifier checks and requirement validation. Temporary indexing adds one reference per application. Lookup stops at the selected implementation. The overload table records absence, a unique named method or unusable evidence. Changing a virtual method, a modifier or the mapping invalidates callers through ordinary lookup dependencies. The conversion convention is confined to external arguments. It supplies neither a runtime storage predicate nor a proof for removing checks.

| Evidence | Observed boundary |
| --- | --- |
| Mouse v2.6.2 | Applying two independent roles in separate package blocks, renaming price to unit, excluding price and adding a before wrapper gives 6 for unit times qty. The old name is absent. |
| Moo 2.005005 with Role::Tiny 2.002005 | The same option hash is rejected. Two literal roles and a before wrapper without that hash give 6 and retain price. |
| Path::Class and Locale::TextDomain | A real path object printed as a/b via the translation function. The matching interface client passed. Assigning the directory to a Str slot produced exactly one mismatch. |
| Local version reader | Literal dotted constructors enter the same range selector as other version forms. Computed and unsupported forms remove the selection. The editor tests also cover recovery. |
| Workspace regressions | Overload removal, replacement and restoration, a child override, wrappers spread over files and a missing role all match fresh reports, including symbols and proof data. An unrelated file stays outside the work set. |

In the release build the mixed 510-file probe took 57.8 ms cold and peaked at 22,616 KiB. Parent, role, export and axiom edits checked at most 2, 3, 2 and 2 files respectively. Their p95 times were 22.1, 22.8, 19.4 and 18.7 ms. A batch checked nine files at 23.2 ms p95. Depot took 203.5 ms cold and peaked at 64,432 KiB. The shared model edit checked 50 files at 158.3 ms p95 and an invoice edit checked three at 9.5 ms p95. These local runs overlapped other tests and do not establish a speedup.

### Remaining discrepancies

The [application comparison](../audit/sqitch.md#conversion-and-list-context) distinguishes convergence from complete evidence. An unbounded list currently loses the association between an input option and the width of its output prefix. Wrappers retain an argument obligation but do not yet specialize arbitrary effect variables from the eventual conversion. Dynamic role order, anonymous overloads and unrestricted aliases require more evidence. Broad changes still incur declaration work and some global rule changes require a full solve. Formal preservation for mutable records and exceptions remains open.
