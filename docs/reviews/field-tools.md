# Useful scripts and evidence

## Starting point

```mermaid
flowchart TD
    A[Example index] --> B[Fixed values]
    A --> C[Multi-module services]
    B --> D[Expected output]
    C --> E[Setup and dependencies]
    E --> F[Integration suites]
```

The short programs isolate language features. Many choose their input in the source. A user trying their own data has to invent a parser or set up a service before testing the checker.

## Target

```mermaid
flowchart TD
    A[Real producer] --> B[Input boundary]
    C[Replayed fixture] --> B
    B -->|valid| D[Aggregate]
    B -->|malformed| E[Error and exit]
    D --> F[Stable report]
    D --> G[Changed contract]
    G --> H[Diagnostic]
    H --> I[Repair]
    I --> F
```

Keep the programs independent. Git needs no annotations. Log parsing can gain a contract without changing the program. A two-input join benefits from explicit record types and a closed set of outcomes. The analyzer must receive the same source as a user, with no project rules. Exercise normal and invalid data separately from static defects.

## Decimal validation

The first Git trial exposed a gap. A bounded decimal argument checked against an anchored pattern still caused a numeric operand error. A second issue is that a guard applied only when an option is supplied can lose that fact at the join. Check the match in isolation before considering branch joins.

```mermaid
flowchart TD
    P[Perl pattern] --> R[Raw spelling]
    P --> H[Parsed literal]
    R --> S[Two accepted spellings]
    H --> C[Capture types]
    H --> N[Nonempty subject]
    S --> A[Arithmetic]
```

Target one parsed pattern as the source of capture, nonempty and decimal evidence. Numeric use must require a full match with at least one digit. Retain the original string type. Exclude partial, interpolated and global matches. A value validated only on one branch needs explicit conversion or a new test after the join.

## Implementation and review

```mermaid
flowchart TD
    S[Literal pattern] --> H[Parsed expression]
    H --> G[Numbered capture slots]
    H --> A{Anchored decimal body}
    A -->|Yes| D[Numeric use on success]
    A -->|No| E{Must consume input}
    E -->|Yes| F[Exclude undef on success]
    G --> J[Flow environment]
    D --> J
    F --> J
    J --> K[Check arithmetic and calls]
```

The analyzer now uses the same parsed representation to establish match facts. Both anchors, an optional single sign and a nonempty sequence of decimal digits are checked structurally. The representation can include bounded repetitions, groups and alternatives. This does not check numeric range or convert a string into an integer. The reconciliation tool uses a bounded ASCII digit pattern before comparing the amount with zero. At 9994538 the comparison produced a false positive. The Git option still converts the checked string explicitly after a conditional guard.

```mermaid
flowchart TD
    A[Git numstat] --> B[Plain Perl]
    P[Parcel Desk] --> L[Plack access logs]
    L --> C[Parser and adjacent contract]
    I[Invoices] --> J[Typed ledger]
    T[Payments] --> J
    B --> R[Command output and exit status]
    C --> R
    J --> R
    B --> S[Strict analysis]
    C --> S
    J --> S
    S --> D[Edit and repair]
    D --> F[Compare with fresh analysis]
```

The three programs share a test harness with Depot. They have no runtime dependency on each other. [Try them locally](https://github.com/cwd-k2/kataron/tree/main/example/tools). The CLI checked five files and 74 declarations without project rules, errors, unresolved obligations, `Any` or `Unchecked` in the reported types.

| Program | Evidence | Limits |
| --- | --- | --- |
| Git review | The 50 consecutive first-parent diffs ending at 9994538 agreed with Git shortstat on file, addition and deletion counts. The single diff from 5cb6aca to 9994538 had 273 files, 14,925 additions and 1,418 deletions. | Line-oriented input. One active row and one retained path. Binary changes count towards files only. |
| Access logs | Two runs of the Parcel Desk lifecycle through Plack 1.0057 produced 12 common and combined entries, including a quoted user agent. The summary counted six 200s and two each of 201, 404 and 409. | Status and size projection only. At most 500 status buckets. Unreadable lines produce a partial report and nonzero exit. |
| Reconciliation | The sample produced identical output and exit 1 with direct Perl 5.45.6, checked execution and native Magic. Split payments, duplicate IDs, malformed fields, missing invoices and amount limits have runtime tests. | Synthetic input. One currency. Memory grows with unique invoices and payment IDs. Sorting uses invoice IDs as strings. |

[Six deliberate defects](https://github.com/cwd-k2/kataron/blob/main/tests/applications/field_tools.rs) each produced the expected diagnostic. After each edit and repair every report matched a fresh solve. Removing the log contract preserved the inferred result record and left the input type unresolved. Restoring it recovered the string parameter. [Process tests](https://github.com/cwd-k2/kataron/blob/main/perl/t/integration/applications/field-tools.t) check input behavior separately. The live middleware test requires the Plack dependencies.

On Debian x86-64, 21 local process launches with warm file caches gave the following times. Git data was supplied from memory. Times include startup and exclude Git itself. The checker used a release build. These are small workload measurements.

| Command | Median | p95 |
| --- | ---: | ---: |
| Perl review on the 273-file diff | 2.25 ms | 3.60 ms |
| Strict checking of all three tools | 12.18 ms | 16.72 ms |

The 21 existing script trials still report 136 errors and 1,307 unchecked sites. On 11 projects the 223 edit states pass the existing checks, with 17 errors and 488 unchecked sites on original inputs. These totals match the prior binary. This release of the examples does not establish broad compatibility with unmodified Perl.
