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
