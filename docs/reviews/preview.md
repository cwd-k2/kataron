# Public preview and analysis boundaries

## Starting point at dd5a937

```mermaid
flowchart TD
    A[New user] --> B[Cargo install]
    B --> C[Editor setup]
    A --> D[Japanese first example]
    D --> E[Unstructured feedback]
    F[Array count] --> G[Minimum length]
    H[Explicit scalar count] --> I[Lost refinement]
    J[Last index] --> I
    K[Interface edit] --> L[Validate all interfaces]
    L --> M[Bind and link all files]
    M --> N[Check affected bodies]
```

On a variadic integer parameter, guarding the second element with a direct count worked. An explicit scalar count or a last index comparison still returned a nullable element. Guard extraction treated the spelling of the left operand as the unit of evidence. An unchanged interface was traversed again even for a change to a different interface. The user guide had a first example but no task index or structured way to report these differences.

## Target

```mermaid
flowchart TD
    A[User goal] --> B[Runnable contract]
    B --> C[Edit and repair]
    C --> D[Reproduction]
    D --> E[Regression plus control]
    F[Array observation] --> G[Binding and offset]
    G --> H[Lower bound]
    H --> I[Read]
    J[Write to shared container] --> K[Invalidate]
    K --> I
    L[Changed documents] --> M[Validate new syntax]
    M --> N[Changed public contracts]
    N --> O[Recheck readers]
    O --> E
```

Keep the launch path local and opt-in. Give every profile a reproducible client, a bad use, a real runtime comparison and explicit limits. Keep syntax-only validation separate from semantic linking. Reuse a result only with an identical input and explicit ownership of the cache. A shared change still needs cross-file resolution and a complete fresh comparison. The target includes reuse of semantic inputs, which requires additional evidence beyond syntax identity.

## Exceptional control flow found during the preview

```mermaid
flowchart TD
    A[Defined field] --> B[Alias stores undef]
    B --> C{Throw}
    C -->|Yes| D[Handler observes undef]
    C -->|No| E[Restore field]
    A --> F[Old join]
    E --> F
    D --> G[Required join]
    E --> G
    F --> H[Incorrect definite string]
    G --> I[Nullable string]
```

The initial checker accepted a pure routine returning a required string despite a write through its argument followed by a possible exception before restoration. The old merge considered the state on entry and the state after the last assignment. The target is to accumulate the environments at possible exits while preserving normal evaluation order. A caught exception must not discharge the separate obligation for a caller-visible store.

## Implemented structure

```mermaid
flowchart TD
    G[Task guide] --> C[Strict check and run]
    A[Preview build] --> B[CLI and optional VSIX]
    B --> C
    B --> D[Select executable]
    D --> E[Restart language server]
    E --> F[Edit and repair]
    F --> H[Issue forms]
    C --> H
    H --> I[Reproduction and valid control]
```

The preview is built from a local checkout. The CLI, example, optional editor package and build information are checksummed. The developer command uses an isolated npm tree. The editor settings and file watchers have the lifetime of the extension. Clients have the shorter lifetime of a single server selection. The command palette can retry after a failed launch. No test workflow or new hook is required.

```mermaid
flowchart TD
    A[Scalar input] --> B[Origin set]
    C[Reference copy] --> B
    D[Fresh allocation] --> E[New origin]
    B --> F[Field write]
    F --> G[State effect]
    F --> H[Live environment]
    I[Throw or return site] --> J[Join eval exits]
    H --> J
    H --> K[Fallthrough]
    J --> L[Continuation]
    K --> L
    G --> M[Proof replay]
```

The checker now retains one accumulated environment per active block eval. A potential throw, an unknown effect and an explicit return capture the current environment. The join reuses ordinary branch semantics and keeps the live execution path separate. This costs a traversal of the visible slots per captured exit. Nested evals own their exits. Call arguments are invalidated before recording possible exceptional effects. Direct aggregate writes via incoming scalar slots now contribute State. A new record allocated into the same scalar has a different origin. Both detach and old-alias mutation have controls. [The limited proof](../audit/guarded-returns.md) lists the assumptions.

Array observations reduce to a binding and an offset. A comparison of a last index with an integer lower bound contributes one extra element. A bare last index is not evidence of nonemptiness because -1 is true. Resizing through an alias invalidates the count. A present slot can still contain undef. Saved counts across arbitrary transformations remain open.

```mermaid
flowchart TD
    A[Current interface] --> B{Same accepted source}
    B -->|No| C[Validate surface]
    C -->|Invalid| D[Empty semantic input]
    C -->|Valid| E[Bind imports]
    B -->|Yes| E
    E --> F{Same package definitions}
    F -->|Yes and cached| G[Reuse annotations]
    F -->|No or new| H[Interpret annotations]
    D --> I[Link declarations]
    G --> I
    H --> I
    I --> J[Recheck affected bodies]
```

A snapshot owns the interpreted annotations together with the package names that determined them. Neither borrowed syntax nodes nor solved bodies enter this cache. Invalid interfaces never supply cache entries. A change to an imported alias forces reinterpretation even when the consumer's text is identical. All interfaces are still bound and linked on a shared edit. Global rule collection, linking and graph maintenance can still dominate.

## Measurements

The stock PSGI app, its companion and all twelve Web and Database interfaces form the 14-file workload described in the [original review](library-profiles.md#applications-and-editor). Compare the dd5a937 and revised release binaries alternately three times. Each run performs 20 paired edits including repairs and checks every report against a fresh snapshot. Times are medians across runs in milliseconds. RSS is the largest process high water mark including the fresh comparisons. Other workloads were active on the host.

| Change | Build | Cold | Edit median | Fresh median | Edit p95 | Fresh p95 | Rechecked | Peak KiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Call | Prior | 12.17 | 4.35 | 5.00 | 6.47 | 7.43 | 1 | 11,944 |
| Call | Revised | 10.82 | 3.57 | 5.05 | 3.97 | 5.58 | 1 | 12,480 |
| Shared signature | Prior | 11.22 | 4.81 | 5.02 | 6.83 | 7.50 | 2 | 11,888 |
| Shared signature | Revised | 11.82 | 4.02 | 5.03 | 6.31 | 7.62 | 2 | 12,340 |

The cache retains more memory. In one revised shared run the edit p95 reached 10.91 ms versus 9.01 ms fresh. The tail criterion is still open. [Depot](../current/status.md#depot) also has a high fan-out model. At the time of this review its 1,874 handwritten lines were below the application milestone.

The 22 unmodified distributions retain 69 errors and 8,583 unchecked sites. In 219 type strings State appears where it was previously absent. Three additional strings already contained State in a nested type. Three diagnostic origins change with the signatures and one diagnostic span moves inside grouping parentheses. The frozen Mojolicious last-index hint at DOM/CSS.pm line 308 and CGI completion floor (420 against 421) still fail. Do not infer an array from an unknown cache entry just to meet those thresholds. The 11 projects pass 223 edit states with 17 errors and 488 unchecked on ordinary input. The 21 scripts retain 136 errors and 1,307 unchecked. The Sqitch boundary recovers with 2,219 unchecked overall. The same experimental Plack and DBI provider findings as in the [library review](library-profiles.md#unresolved-provider-findings) remain visible.

## Tested configurations

| Component | Local evidence | Limits |
| --- | --- | --- |
| Debian 13 x86-64, Rust 1.101.0 | Locked CLI, analyzer, editor protocol and release builds | Other platforms and the minimum toolchain need separate runs |
| Perl 5.40.1 | Portable extension, direct execution and integration tests | XS must match the interpreter |
| Perl 5.45.6 | Native checks, Magic and proof tests | Development interpreter |
| Plack 1.0057, DBI 1.656, DBD::SQLite 1.76 | PSGI client, transactions and Parcel Desk with shared interfaces | Provider source and multi-version compatibility remain open |
| Test-Harness 3.52 and Test-More 38b0e20 | 12,072 assertions and two partitions of 188 and 187 files | Upstream skips retained |
| Node 24.24.0 | TypeScript check, isolated VSIX packaging and simulated client restart | No graphical VS Code session in this environment |

Use [the issue forms](https://github.com/cwd-k2/kataron/issues/new/choose) and [contribution guide](https://github.com/cwd-k2/kataron/blob/main/.github/CONTRIBUTING.md) to report a reproduction. The profile collection stays offline. A public package channel and broad source compatibility remain separate release work.
