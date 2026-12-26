# Local verification and analysis boundaries

## Before

```mermaid
flowchart TD
    A[Staged tree] --> B[Layout and tool tests]
    C[Outgoing tree] --> B
    C --> D[CLI only]
    D --> E[Portable and native XS]
    F[Published revision] --> G[Depot workflow]
    G --> H[Rust and Perl]
    G --> I[HTTP checkout]
    F --> J[Pages]
    K[Acceptance branch] --> L[Sqitch workflow]
```

The outgoing snapshot excluded the editor and the Rust integration suite. A second runner repeated the XS builds after publication. The external application required an unrelated checkout and database packages. Multiple entry points owned the order in which the native ABI became visible.

## Target

```mermaid
flowchart TD
    A[Staged tree] --> B[Isolated lint]
    C[Distinct outgoing trees] --> B
    B --> D[Layout and formatting]
    E[Explicit local test] --> F[Portable and native XS]
    E --> G[Rust including Depot and LSP]
    E --> H[HTTP checkout]
    I[Pinned local checkout] --> J[SQLite suite]
    I --> K[Strict and edit oracle]
    L[Published docs inputs] --> M[Pages only]
```

Git owns tree selection and lifetime. The two hooks share the same lightweight checks. Full verification runs explicitly. Runtime helpers own interpreter isolation. The independent application run must retain the strict report even when it fails. Neither hook may compile the project, fetch a crate, require the Magic interpreter or execute a third-party application.

## Implemented checks

```mermaid
flowchart TD
    A[Git index] --> C[Temporary checkout]
    B[Deduplicated push trees] --> C
    C --> D[Offline layout and rustfmt]
    E[Local test task] --> F[Portable MakeMaker]
    E --> G[Locked dependencies]
    F --> H[Native MakeMaker]
    G --> H
    H --> I[Rust and application checks]
    J[Explicit Sqitch command] --> K[Pinned export]
    K --> L[Edit oracle and strict JSON]
    L --> M[SQLite suite]
    M --> N[Require both results]
```

Only the two lint checks run automatically. Existing layout checks also catch a new workflow path outside the documentation deployment. A local check took 0.78 seconds. The full suites are explicit. The first local Sqitch replay reached the repeated revert and deploy in DBIEngineTest.pm and encountered the upstream composite key collision on change_id and committed_at. The runner propagates the failure and does not retry it.

## Import arguments before and target

```mermaid
flowchart TD
    A[Use statement] --> B[All children after module]
    B --> C[Version treated as request]
    B --> D[Configuration treated as names]
    C --> E[Lost default exports]
    D --> F[Spurious private names]
    A --> G[Target argument classification]
    G --> H[Keep version and configuration intact]
    G --> I[Resolve defaults or explicit names]
    G --> J[Preserve suppressed import]
```

The name list also controls which spans the emitter may rewrite. One classifier must serve interfaces, calls, rule observations and emission. A minimum version is a requirement on loading the Perl module. It must survive removal of type-only imports. A configured provider may select defaults without giving the analyzer permission to run import or rewrite its payload.

## List boundaries before and target

After loading the new interface, the unchanged application produced 22 extra arity diagnostics. The parser greedily associated the remaining comma-separated fields with an unparenthesized unary call. This also hid later hash keys. The target is to restore the list once for all consumers while retaining each original source location.

```mermaid
flowchart TD
    A[Ambiguous call in list] --> B[Parser consumes later fields]
    B --> C[Extra arguments]
    B --> D[Lost hash keys]
    A --> E{Known scalar prototype}
    E -->|Yes| F[First operand belongs to call]
    F --> G[Return tail to enclosing list]
    E -->|No| H[Keep parser grouping]
    I[Explicit parentheses] --> H
    G --> J[Record, sequence or call]
    H --> J
```

The grammar is independent of installed modules. Prototype facts belong to the model and must respect source overrides. An ordinary one-parameter signature alone gives no precedence guarantee. Repeated normalization must not duplicate an argument or evaluate an effect twice.

## Destructive array operations before and target

The same command pattern failed in three places when a short-circuit expression could leave an uninitialized reference untouched. A subsequent removal saw the join of undef and an empty reference. A direct removal from either state was already valid. The join lost the operation.

```mermaid
flowchart TD
    A[Undefined lexical] --> B[Conditional shift]
    B --> C[Empty array reference]
    B --> D[Skipped write]
    C --> E[Join]
    D --> E
    E --> F[Previous rejection]
    E --> G[Target transfer per alternative]
    G --> H[Join removed values]
    G --> I[Join remaining storage]
    J[Declared storage bound] --> I
```

Apply the transfer only to writable references. Keep rejection of non-array alternatives and fixed shapes. Distinguish autovivifying the original lexical from mutating the array seen by an alias. In particular, a copy made before autovivification may remain undefined.

## Counter values before and target

The checker returned the incoming type for both postfix operations. Perl 5.40.1 gave 0 for an undefined lexical under postfix increment and undef for postfix decrement, leaving 1 and -1 in storage. Both prefix forms returned the stored number.

```mermaid
flowchart TD
    A[Incoming value] --> B[Compute stored type]
    B --> C[Validate and write]
    C --> D{Postfix}
    D -->|No| E[Stored value]
    D -->|Yes| F{Increment}
    F -->|No| G[Incoming value]
    F -->|Yes| H[Map undef to zero]
```

Apply this distinction per union arm without treating arbitrary strings as valid array indexes.

## Numeric evidence before and target

After the list and storage changes, all 22 remaining mismatches on plain Sqitch were numeric operands. Four involved a decimal constant and two involved a digit capture with a numeric fallback. Other cases, including unvalidated external version strings and possibly absent array elements, do not provide equivalent evidence.

```mermaid
flowchart TD
    A[Numeric literal text] --> B[Local expression fact]
    A --> C[Generated function returning Str]
    C --> D[Fact lost at dispatch]
    E[Capture with fallback] --> F[Str or Int]
    F --> D
    A --> G[Target numeric evidence]
    E --> G
    G --> H[Meet reachable returns]
    H --> I[Dispatch and mutable slot]
    I --> J[Arithmetic only]
    I --> K[Retain storage type]
```

Keep evidence distinct from the value type. Distinguish no evidence, numeric if nonempty and unconditional numeric use. Require every returning path to support its published claim. Provider replacement and a change in the declaration must revoke old evidence.

## Implemented analysis boundaries

```mermaid
flowchart TD
    V[Perl use statement] --> A[Classify payload once]
    A --> B[Export requests]
    A --> C[Replaceable name span]
    C --> D[Emit with version intact]
    B --> F[Resolved call key]
    E[Model and source override] --> F
    F --> G{Bare unary call}
    G -->|Yes| H[Return comma tail to parent]
    G -->|No| I[Original argument grouping]
    H --> J[Check ordered expressions]
    I --> J
```

The classifier is shared by the interface validator and source analysis. Only the immediate import list can be rewritten. The model separates a scalar first argument from a unary prototype. A source implementation supersedes the bundled assumption. A syntax node retains its original identity and the checker records the split for the lifetime of one body. Lists without a split incur no additional vector allocation. Parsing arbitrary user prototypes remains open.

```mermaid
flowchart TD
    A[Writable array reference] --> B[Remove from each possible array]
    B --> C[Join removed values]
    B --> D[Join remaining storage]
    D --> E[Check binding bound]
    D --> F[Invalidate alias facts]
    G[Counter operand] --> H[Compute stored number]
    H --> E
    G --> I[Postfix value]
    C --> J[Expression type]
    I --> J
    H -->|Prefix| J
```

The removal transfer handles an undefined alternative only for a writable dereference. An existing reference can be shared. Creating a new array leaves an earlier copy of undef unchanged. The conservative alias join keeps that possibility. Fixed tuple bounds and non-array alternatives still produce diagnostics. Mutation walks the live slots to find overlapping origins. No global alias cache survives an edit.

```mermaid
flowchart TD
    L[Literal or capture evidence] --> R[Reachable normal returns]
    R --> M[Weakest numeric evidence]
    T[Result type] --> F[Indexed function]
    M --> F
    F --> A[Arithmetic operand check]
    T --> S[Assignment and call contracts]
    F --> D[Changed function summary]
    D --> C[Recheck readers]
```

A nonempty digit capture with a numeric fallback can participate in arithmetic. Defined-or can retain the empty string and receives no such upgrade. The evidence never authorizes subtype conversion or skipping a runtime check. Changing a returned literal from '1.25' to 'free' retains Str and invalidates arithmetic in the caller. Reversal restores the original report. Interface insertion and deletion also agree with full analysis.

## Local release measurements

| Workload | Files | Cold ms | Edit p95 ms | Rechecked | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Parent, role, axiom, batch | 508 | 64.54 | 55.16 / 18.15 / 16.99 / 17.00 | at most 2 / 3 / 2 / 7 | 22,452 |
| Depot model, invoice | 55 | 162.56 | 314.55 / 9.60 | 50 / 3 | 64,144 |
| Sqitch shared accessor | 54 | 776.64 | 1,132.80 | 40 | 64,496 |

Each row is one Linux process using the release examples bench_workspace, bench_depot and bench_project respectively. The mixed graph is synthetic. Depot uses only handwritten files. Peak memory is the process high-water mark. These runs overlap other tests. The fan-out of the shared edits still dominates both applications. See the [Sqitch comparison](../audit/sqitch.md#local-inference-and-interface-comparison) for strict results.

## Constructor receiver before and target

In an ordinary Mouse BUILD, both `my $obj = shift` and `my ($obj, $args) = @_` left the receiver unknown. The presence analysis rejected a valid field write and the type checker missed an invalid value. A list declaration could also leave a shadowed outer variable visible.

```mermaid
flowchart TD
    S[Explicit parameter] --> A[Existing presence analysis]
    M[Name convention] --> B[Existing type link]
    P[Perl argument setup] --> C[Ordinary body inference]
    S --> D[Target first argument site]
    P --> D
    F[Provider hook] --> D
    D --> E[Bind identity at declaration]
    D --> G[Link package type]
```

Use the same first input site as ordinary inference. A discarded slot, unrelated shift or later lexical with the same spelling cannot acquire the receiver. Keep field presence and value compatibility as separate results. Read hook names from provider metadata and leave ordinary subs alone.

## Implemented constructor receiver

```mermaid
flowchart TD
    M[Provider metadata] --> H[Hook and role flag]
    S[Signature] --> R[First scalar input site]
    P[Shared argument prologue] --> R
    R --> H
    H --> I[Bind at lexical declaration]
    I --> A[Intersect initialized fields]
    H --> D{Role}
    D -->|Yes| C[Consumer method requirements]
    D -->|No| T[Package receiver type]
    T --> V[Check stored value]
```

The index retains one hook entry per declaration while linking the file. A missing scalar receiver still permits checking normal exits. A local copy can carry identity, and every scalar in a destructuring declaration shadows an outer binding. The checker keeps using the ordinary argument tuple. There is no extra scan of method bodies during a field read. A discarded first argument, a second shift, an unrelated array, a reassignment and an early return all fail to establish presence in the regression cases.

Mouse and Moo each returned 42 through the reader after writes via both shift and list unpacking. An incompatible store in either form raises TypeMismatch independently of presence. This comparison covers ordinary Perl construction and static detection. Arbitrary direct hash writes do not acquire a new runtime guard.

An intermediate version bound a role hook to the role's package. On Sqitch this lost the demands for command and properties and added five unverified calls. The corrected linker leaves the consumer open and preserves both demands. The paired regression checks the requirement itself, including for an explicit signature. It cannot pass by dropping a diagnostic alone.

On the final release build, both the plain and localization-enabled Sqitch CLI reports matched their pre-hook JSON byte for byte. The shared accessor replay checked 40 files at 1,071 ms p95, 861 ms cold and 64,444 KiB peak. Breaking and repairing the accessor added and removed five missing methods and matched a fresh solve. Depot measured 175 ms cold and 64,100 KiB peak. The model edit touched 50 files at 229 ms p95 and the invoice edit touched three at 11.8 ms p95. The 508-file graph retained maxima of 2, 3, 2 and 7 files with 69 ms cold, p95 of 133, 26, 23 and 21 ms respectively and 22,304 KiB peak. The concurrent test load makes the timing spread too large to infer a speedup.
