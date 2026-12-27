# Trying Kataron and maintaining inference

## Before this revision

```mermaid
flowchart TD
    A[Return expressions] --> B{One variable segment}
    B -->|Yes| C[Prefix and suffix]
    B -->|No| D[Element bound]
    C --> E[Single call]
    E -->|Wrapper| D
    F[Updated output] --> G[Schedule producer again]
    F --> H[Schedule readers]
    G --> I[Check file]
    H --> I
    I --> F
```

The previous list summary stores one width between two fixed vectors. A second width discards every position. A direct argument tail and a transformed sequence have different value semantics even when lengths agree. A wrapper forwarding the original arguments loses evidence. The solver schedules a producer whenever any result changes, even if the body consumed none of the changed facts. The installation guide also mixes the syntax extension with the independent static checker. Its hook description disagrees with the local implementation.

## Target

```mermaid
flowchart TD
    A[Parameter binding] --> B[Ordered result segments]
    C[Control flow and writes] --> B
    B --> D[Checked summary]
    D --> E[Direct call]
    D --> F[Unmodified argument relay]
    F --> E
    E --> G{All positions proven}
    G -->|Yes| H[Bounded tuple]
    G -->|No| I[Element bound]
    J[Changed fact] --> K[Readers including self reads]
    L[Changed body input] --> K
    K --> M[Revised report]
```

Keep a single bounded summary with separate evidence for identity and length. Never evaluate operands again. Separate changes to binding inputs from results published to readers. Preserve real recursive edges, widened results, navigation and proof replay. Use fresh snapshots as an independent check for every benchmark step.

At the library boundary, a short constructor name depends on its import at the declaration site. Reuse literal import parsing and reject ambiguous bindings. For first use, demonstrate the default CLI on ordinary Perl followed by a single annotated boundary. Allow each user to opt into the extension and runtime enforcement separately.

## Alias review

A counterexample during development changed each element of an argument copy through the implicit loop topic. The caller still saw its original integer. A callback already recorded topic writes and propagated them to input storage. A loop localized the iterator and then discarded its writes. The common operation is a possible write to each contributing lvalue. Record it separately from the localized binding, join loop exits, then apply the same checks to callback and loop inputs. While a loop is active, a return cannot rely on a still pending alias summary.

## Construction review

The previous constructor analysis invalidated every foreach input before the body. It also identified a native field by the spelling of the variable used for a write. A single known field used as an iterator source aliases that slot even when the local iterator has a different name. Store the field key in the existing identity stack. Restore lexical depth on exit and keep multi-input aliases conservative. Expression checking still owns the type of the write.

## Branch precision review

The first ordered version improved list lengths but returned the same union for both positions of an optional string/integer pair. The two arm evaluations already record individual scalar types before their join. Keep these types in bounded, immutable arm summaries and select them with the same test used for the length. A transformation must erase identity even when it preserves length. A write to an alias must revoke the summary. Keep the summary in one shared slice to avoid a separate box around a vector in every forwarded result.

## Implemented data flow

```mermaid
flowchart TD
    A[Evaluate once] --> B[Scalar slots by expression]
    A --> C[Original parameter positions]
    B --> D[Ordered segments]
    C --> D
    E[Loop or callback write] --> F[Update aliased storage]
    F --> G[Revoke affected shapes]
    G --> D
    D --> H[Immutable result slice]
    H --> I[Unchanged relay]
    H --> J[Call arguments]
    I --> J
    J --> K{Known and bounded}
    K -->|Yes| L[Tuple in list context]
    K -->|No| M[Original element bound]
```

A caller selects a branch by truth or definedness from a known positional or named input. A literal zero is false and defined. A nonempty optional pair can now preserve a string followed by an integer. Unchanged argument tails contribute individual actual types. A single-output map preserves only the width. The scalar projection remains separate. The summary accepts at most eight source segments, bounds each precise branch by the same limit and stops expansion at 256 values or the existing type budget. Relations never re-evaluate a call. A direct relay shares the result slice only when the return contracts agree. An unknown spread, modified relay or pending loop write cannot establish positional evidence.

```mermaid
flowchart TD
    A[Check body] --> B{Changed summary}
    B -->|No| C[Retain report]
    B -->|Yes| D[Schedule readers]
    B -->|Yes| E{Changed body inputs}
    E -->|Yes| F[Schedule producer]
    E -->|No| C
    D --> G[Unique work set]
    F --> G
    G --> A
```

The previous extra pass was independent of whether a body consumed its own output. A change to parameters, arity, forwarding obligations, widening or receiver classification still rechecks the producer. Recursive calls create real reader edges. Consumers of changed exports still need rechecking. In particular, Depot imports a shared state record whose item type changes transitively. Updating the record still costs most of a full check. Reducing repeated solver work also helps fresh analysis.

```mermaid
flowchart TD
    A[Iterator source] --> B{Single known field}
    B -->|Yes| C[Bind field key]
    B -->|No| D[Invalidate possible targets]
    C --> E[Intersect normal exits]
    D --> E
    E --> F[Field presence]
    A --> G[Element contract]
    H[Iterator writes] --> I[Validate stored type]
    G --> I
    H --> J[Record State effect]
```

The initialization index and expression checker both use the iteration plan. A field can be present and still receive an invalid value. Native fields and a package's own hash layout now have regression cases for this distinction. Real Mouse and Moo constructors populate a role-provided reader through a localized alias. This comparison covers one concrete composition. It does not infer arbitrary modifier bodies or resolve dynamic application.

The project reader recognizes a preceding import of `qv` or `declare` from `version`. The static lookup rejects visible competing declarations and conflicting named imports. CLI and LSP tests exercise file replacement and recovery without loading the installed module. Unknown exports and runtime symbol replacement remain outside the model. The offline catalog still needs broader independent distribution tests.

## Local verification

A fresh checkout of the staged tree built the release CLI with cached dependencies, no Perl extension and no application environment variables. The [walkthrough](../try-ja.md) demonstrates the same program with an external signature. Its automated test covers adding the file, breaking and repairing a caller, and removing the file. The initial untyped report is restored exactly. The two inputs to the label function are unchecked without the contract even though no diagnostic is emitted.

The Rust workspace passed 472 tests. The portable Perl suite passed 418 with optional framework cases skipped. The native suite passed 821 with the framework dependencies present. The developer tools passed 144. The prove integration passed 12,072 Test-Harness tests and 375 Test-More files in two shards. The HTTP checkout, example checks, CLI and live editor boundary checks also passed.

### Editing measurements

Use the [previous paired commands](cardinality.md#local-verification) on the same inputs. Times are milliseconds. Each row alternates ten edits and ten repairs with a fresh snapshot of the identical workspace. Peak RSS includes both snapshots. The first two rows use [4280041](https://github.com/cwd-k2/kataron/commit/42800415721a7187e7646368c1d8e5ca968c0dbd).

| Run | Rechecked | Cold | Edit median | Fresh median | Edit p95 | Fresh p95 | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sqitch before | 23/54 | 838.6 | 166.0 | 580.7 | 368.0 | 851.2 | 68,300 |
| Depot before | 50/55 | 137.6 | 115.4 | 112.9 | 139.5 | 138.9 | 68,180 |
| Sqitch 1 | 23/54 | 644.4 | 142.8 | 488.7 | 155.8 | 1,037.1 | 68,148 |
| Depot 1 | 50/55 | 139.5 | 104.0 | 110.1 | 118.0 | 154.6 | 68,176 |
| Sqitch 2 | 23/54 | 647.2 | 154.3 | 497.3 | 170.6 | 627.3 | 68,164 |
| Depot 2 | 50/55 | 131.5 | 102.7 | 106.4 | 132.1 | 120.5 | 68,156 |

All 80 new comparisons matched. The Sqitch edit added five missing methods and the Depot edit added 16 type errors. Repair restored each baseline. Depot reported 776 types, no unchecked or Any components and no issues. The separate real-source Depot benchmark measured 8.5 ms p95 and three rechecked files for a local invoice edit. It counted 1,795 application lines and zero generated lines. The strict medium application milestone remains open.

There is no consistent speed advantage on the broad Depot change. A local solver improvement cannot remove the transitive cost of materializing the entire shared state. The next comparison should separate binding, linking and body costs and track how much of a changed record each consumer reads. Keep the independent report oracle, including failed lookups, symbols and proof obligations. These timings are observations on a shared host.
