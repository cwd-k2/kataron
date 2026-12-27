# List cardinality and incremental work

See the [adoption review](adoption.md) for subsequent work on multiple segments, branch types, loop aliases and solver scheduling.

## Before

```mermaid
flowchart TD
    A[Inputs] --> B[Optional array]
    B --> C[Map into lexical array]
    C --> D[Element union]
    E[Fixed return suffix] --> D
    D --> F[All positions share a type]
    G[Edit] --> H[Relink all files]
    H --> I[Transitive file readers]
    I --> J[Repeated body checks]
    J --> J
    J --> K[Separate reporting traversal]
```

The original solution forgets how many values a producer emits and which elements follow that producer. Collapsing the suffix is safe for an unknown length but loses facts even at calls passing fixed literal arrays. On edits a file-level dependency can cause many checks, and the solver discards even its final body report. The previous single cold sample and the p95 of twenty edits measure different parts of two distributions.

## Target

```mermaid
flowchart TD
    A[Argument evidence] --> B[Width expression]
    C[One-to-one map] --> B
    B --> D[Prefix and fixed suffix]
    D --> E{Width established}
    E --> F[Exact slots]
    E --> G[Fallback element bound]
    H[Changed evidence] --> I[Notify actual consumers]
    I --> J[Check against current inputs]
    J -->|Changed exports| I
    J -->|Stable| K[Finish links and proof obligations]
```

Keep the ordinary scalar result and the fallback list bound. Transfer length only along a proven cardinality-preserving path. Store no syntax pointers in the cross-file summary. Invalidate the evidence on mutation and join only compatible exits. Compare each edit and repair with an independent fresh snapshot, including diagnostics, navigation, inferred types and proof data. Measure the same edit workload for both strategies.

## Initial measurements

Temporary timing probes on the 54-file application showed that the shared accessor rename made 22 files direct roots through class dependencies. The reverse closure grew to 40. Six inference rounds visited 40, 39, 25, 18, 5 and 2 files. A separate full reporting pass revisited 40 files. One edit took 41 ms through linking, another 7 ms through lowering, 430 ms for the fixed point and 119 ms for body reports and links. The baseline paired run gave 642.1 ms median and 1,085.9 ms p95 for updates versus 723.7 ms median and 1,200.3 ms p95 for fresh snapshots. The earlier timing inversion was not consistent. Repeated work and the narrow margin were real.

## Dispatch invalidation before and target

```mermaid
flowchart TD
    A[One shadowing name] --> B[Previously changed entire class]
    B --> C[All descendant readers]
    A --> D[Target qualified member key]
    D --> E[Lookup hits and misses]
    F[Class or layout change] --> G[Class readers]
    G --> H[Recheck]
    E --> H
```

The existing lookup records a miss before testing whether an opaque declaration shadows its parent. Wake that same lookup on a changed name. Keep topology, private representation and identity as separate invalidation reasons. Compare linked definitions across revisions so unchanged nominal declarations do not look new merely because a containing file changed.

## Propagation granularity

```mermaid
flowchart TD
    A[Edited declaration] --> B[Reader file]
    B --> C[Previous propagation through every export]
    C --> D[Unrelated downstream bodies]
    A --> E[Observed read]
    E --> F[Routine summary]
    E --> G[Shared or recursive context]
    F --> H[Callers of that routine]
    G --> I[All exports]
    H --> E
    I --> E
```

The name refinement reduced direct roots from 22 to 20, yet 40 bodies still ran. The accessor edit moved an unrelated declaration in the same file. One routine in a second file referenced that declaration. Another routine in that second file was used from many packages. Treating all exports as a single node connected unrelated consumers. Record the routine owning each body read. Keep shared statements, provider changes and unresolved recursive components conservative.

## Implemented list inference

```mermaid
flowchart TD
    P[Parameter setup] --> I[Original input coordinates]
    V[Provider declaration] --> R[Reader shape]
    M[Method resolution] --> R
    R --> S[One value in list context]
    L[Literal or scalar expression] --> S
    S --> A[Parallel assignment in constructors]
    S --> T[Length preserving map]
    I --> W[Width of one segment]
    T --> W
    W --> J[Intersect at normal exits]
    X[Resize or alias write] -->|Revoke| W
    J --> C[Indexed result summary]
    C --> D{Call supplies evidence}
    D -->|Yes| E[Exact tuple in list context]
    D -->|No| F[Original element bound]
```

The prologue records the position after each shift and the binding of a final array or hash. A list summary retains a prefix, one variable segment and a suffix. The segment can consume remaining arguments, dereference a positional or named input, or select between two literal counts by truth or definedness. A one-output map preserves this relation. A list copy records the relation at the time of the copy. A subsequent resize through a reference invalidates affected aliases. Rebinding a parameter or changing an option before reading it prevents recovery of the original relation.

```perl
sub columns {
    my ($head, %p) = @_;
    my @keys = map { $_ || 'unnamed' } @{ $p{items} // [] };
    return ($head, @keys, 42);
}
my ($a, $last) = columns('id');
my ($b, $k1, $k2, $also_last) = columns('id', items => ['x', 'y']);
```

Both last slots are Int. Scalar calls keep the independently inferred scalar result. The checker uses evaluated arguments and original sites. Named lookup requires a complete list of literal keys and uses the last duplicate. A string containing just zero is false and defined. An absent key and an unknown key have different meanings. An opaque reader can supply one value even if its validator cannot supply a storage type. No additional contract, purity, initialization or runtime bypass follows from that evidence. A replacing wrapper removes the reader guarantee.

Multiple variable segments, filters, unknown emission counts, open argument spreads, differing exit summaries and recursive results retain the general bound. Tuple expansion checks the type budget before cloning any repeated type and caps the variable segment at 256 slots. The summary does not track arbitrary predicates or the individual types of values passed through a variable segment.

## Implemented invalidation

```mermaid
flowchart TD
    A[Changed inputs] --> B[Compare linked identities and layouts]
    A --> C[Old and new definitions]
    B --> D[Changed member and class keys]
    C --> E[Reverse index]
    D --> E
    E --> F{Which context read the key}
    F -->|Routine| G[That exported summary]
    F -->|Shared or cyclic| H[All file exports]
    G --> E
    H --> E
    F --> I[Dirty file]
    I --> J[Check bodies]
    J -->|Revised input| I
    J -->|Stable| K[Keep last report]
    J -->|Exhausted| L[Check widened result]
    K --> M[Finalize links and proofs]
    L --> M
```

The graph owns the reverse index and per-file read contexts. Each key is traversed once per closure. An isolated routine contributes its own summary edges. Shared statements, nested sibling environments and unresolved cycles retain broader dependencies. A changed name wakes misses as well as successful lookups. A change from a reader to another kind of method under the same name also matters. A source body reads the public signature attached by an interface even when it has no callers. Removing package-wide invalidation initially exposed that missing edge. The regression now compares every report through contract addition, replacement, invalidation, recovery and removal.

The solver retains provisional reads for the entire solve. It skips a redundant notification if a later file in the same round will already see the new input. A stable body report is retained until a subsequent invalidation. Link resolution, proof replay and cycle diagnostics still run at the end. The fallback after nonconvergence explicitly checks widened results.

The remaining distance to the target is measurable. Shared declaration changes can still relink the entire workspace. The closure conservatively follows possible changes to exported summaries. A selected file still checks all its bodies. Global rule program changes and uncertain conflicts can force a fresh solve. Memory includes the extra read contexts and stable reports. No per-edit latency guarantee follows from one project.

## Ownership review after the first revision

A second paired workload edits the common Depot model. It reached 50 of 55 files. Before the ownership changes the median update was 136.5 ms versus 141.8 ms fresh. The p95 was 212.5 ms versus 179.5 ms fresh. With that much real fan-out, incremental overhead can outweigh the small amount of reusable work.

```mermaid
flowchart TD
    A[Old snapshot] --> B[Copy reverse graph]
    B --> C[Delete invalidated reads]
    A --> D[Deep copy stable results]
    A --> E[Copy declarations for export test]
    F[Target ownership transfer] --> G[Move graph and retained reports]
    G --> C
    F --> H[Borrow declaration membership]
```

A refreshed snapshot replaces its predecessor. The relink path can consume the old revision. Default imports only test membership, so they can query the new declarations and unchanged owners without constructing a replacement index.

## Ownership after relinking

```mermaid
flowchart TD
    A[Prior snapshot] --> B[Compare with new declarations]
    B --> C[Transfer graph]
    C --> D[Remove dirty edges]
    D --> E[Collect current reads]
    B --> F[Transfer unaffected definitions]
    F --> G[Solve selected files]
    G --> E
    A --> H[Transfer unaffected reports]
    G --> I[New snapshot]
    H --> I
    E --> I
```

The batch path consumes the previous snapshot, moves the graph, removes dirty edges and transfers unchanged definitions and reports. The graph no longer implements Clone. The local default export query tests membership in the replacement declarations or an unchanged owner. The source declaration index and the resolved index remain separate because the next revision needs both.

## Local verification

The workspace suite passed 466 Rust tests. The portable and native Perl runs passed 418 and 821 tests respectively. The developer tools passed 144 tests. The CLI and live server agreed on the checkout edits. The prove plugin passed 12,072 tests in Test-Harness and both partitions of Test-More, covering 188 and 187 files. The installed-version fixture compares reports after every selection, failed selection and recovery without executing the module.

The paired benchmark uses the same edit parse and the same retained unmodified documents on both sides. The independent snapshot is built after each incremental update. Comparison is outside both timers. The cold measurement additionally includes loading all files. Peak RSS covers the process including both snapshots. Each row represents ten break and repair cycles. The reported median uses sample ten and p95 uses sample nineteen in ascending order.

| Run | Rechecked | Cold ms | Edit median ms | Fresh median ms | Edit p95 ms | Fresh p95 ms | Peak KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sqitch 1 | 23 | 756.4 | 187.3 | 640.4 | 728.3 | 1,175.0 | 68,080 |
| Depot 1 | 50 | 149.1 | 117.6 | 118.4 | 145.5 | 448.0 | 68,180 |
| Sqitch 2 | 23 | 1,380.9 | 178.5 | 631.4 | 230.9 | 1,063.7 | 68,188 |
| Depot 2 | 50 | 160.4 | 124.5 | 126.8 | 377.6 | 173.0 | 68,092 |
| Sqitch 3 | 23 | 933.7 | 193.8 | 681.7 | 254.0 | 793.2 | 68,116 |
| Depot 3 | 50 | 167.7 | 134.3 | 133.4 | 240.4 | 175.0 | 68,200 |

All 120 paired report comparisons passed. The tested source is [a314256](https://github.com/cwd-k2/kataron/commit/a3142561a2c7f5d57a68d99530aac8d34b37a56a). The [Sqitch command](../audit/sqitch.md#method) uses the same inputs and attribute rename as the baseline. The Depot command uses the same executable with the following arguments.

```sh
KATARON_BENCH_PAIRED=1 target/release/examples/bench_project \
    example/depot/lib/Depot/Model.pm 'units: Int' 'units: Str' example/depot
```

Sqitch visited 23 of 54 files at every step. Its median and p95 were lower than the fresh snapshot in all three runs. The peak rose from 65,888 KiB in the baseline paired run to 68,188 KiB at most. Depot still visited 50 of 55 files for the common model. The new model produced 16 mismatches and repair removed them. The median was close to fresh and the p95 was worse in two runs. A separate invoice edit reached only three files and had a p95 of 7.5 ms. The original 55 files remain clean with 776 reported types and no unknown components. These are 1,795 application lines with no generated additions.

The shared-input stress run with 500 independent files and ten test files took 47.6 ms cold and peaked at 23,676 KiB. A parent, role, export or predicate edit reached at most two files. Their respective p95 times were 18.3, 16.4, 23.3 and 111.2 ms. A simultaneous batch reached eight files at 16.3 ms p95. The predicate outlier and the Depot results show why a count of rechecked files alone cannot certify interactive latency. Work on declaration reuse and tracking actual changes to individual exports remains open.
