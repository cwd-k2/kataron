# Package contracts and architecture review

This review follows the replacement of generated constructors in revision `dd3e272`. It covers the code after the follow-up fixes. Diagram 01 uses direct Cargo edges. The other diagrams trace responsibilities, data or control paths. The arrows do not imply a call graph or a particular wall-clock order.

## Findings and changes

| Reproduction | Previous behavior | Corrected boundary |
| --- | --- | --- |
| Untyped `bless +{id => 'bad'}, 'User'` with a separately declared integer field | The caller could bypass layout validation | Resolve the class in shared layout metadata |
| Private read through `Box<Int>` | A valid return could be reported as `T` | Substitute the actual receiver arguments |
| Native field default, write or shadow | Writes could escape checking or remain pure | Use lexical storage and account for the implicit receiver |
| Handler declared for the wrong class | A handler could replace its input type | Check the input against its arm, retaining contextual types |
| Attribute with `init_arg => undef` | No constructor was projected | Keep an empty parameter set |
| Shared reader or refined Boolean guard | A common call was unresolved or lost its effects | Specialize all applicable branches before joining |
| Opaque interface paired with an implementation | Layout information could be lost or rejected as duplicate | Pair distinct roles and check receiver-dependent results |

The follow-up review found that a default could establish an integer reader while returning a string, and that a missing native parameter was optional. Regression tests exercise constants, callbacks, lazy builders, adjustments, shadowed fields, role requirements, mutations, generic union calls and declaration edits. The [adoption trial](../current/status.md#prove-plugin) covers the application boundary.

Regression coverage lives in `tests/language/packages/main.rs`. The acceptance paths include `tests/applications/depot.rs`, `tests/project/interfaces/main.rs`, `tests/language/extensions.rs`, `perl/t/integration/compiler/runtime.t` and `perl/t/integration/compiler/recursive.t`. The [architecture reference](../development/architecture.md) lists module responsibilities. The [review guide](../development/architecture-review.md) describes how to repeat the traces.

## 01 · Workspace dependencies

Direct Cargo dependencies point to the imported crate. The default LSP feature is optional. Analysis owns no editor, filesystem discovery or emission dependency.

```mermaid
flowchart TD
    A["kataron"]
    B["kataron-editor"]
    C["kataron-emit"]
    D["kataron-logic"]
    E["kataron-lsp"]
    F["kataron-models"]
    G["kataron-project"]
    H["kataron-syntax"]
    I["kataron-tools"]
    J["kataron-types"]
    A --> D
    A --> F
    A --> H
    A --> J
    B --> A
    C --> A
    E --> A
    E --> B
    E --> G
    F --> J
    G --> A
    I --> A
    I --> C
    I -.-> E
    I --> G
    J --> D
```

`Cargo.toml` · `src/analysis/Cargo.toml` · `src/lsp/Cargo.toml` · `tools/lib/Kataron/Dev/Architecture.pm`

## 02 · User entry points

Plain execution enters through the XS hook. CLI and editor commands have different lifetimes. Neither client owns type rules.

```mermaid
flowchart TD
    A["Kataron"]
    B["Perl import"]
    C["CLI"]
    D["Editor"]
    E["Direct execution"]
    F["check"]
    G["emit and run"]
    H["Proof replay"]
    I["LSP session"]
    J["Navigation"]
    K["Diagnostics"]
    A --> B
    A --> C
    A --> D
    B --> E
    C --> F
    C --> G
    C --> H
    C --> L["Install locked interfaces"]
    L --> M["Verified local store"]
    D --> I
    I --> J
    I --> K
```

`src/main.rs` · `src/cli/command.rs` · `src/cli/proof.rs` · `perl/lib/Kataron.pm` · `editors/vscode/src/extension.ts`

## 03 · Project input and trust

The project reader finds sources and interfaces without importing user code. Invalid interfaces are masked in the analysis view. Original offsets remain available for diagnostics.

```mermaid
flowchart TD
    A["Source files"]
    B["Include paths"]
    C["Project reader"]
    D["Sibling .pt"]
    E["Rule manifests"]
    F["Workspace"]
    G["Unsaved buffers"]
    H["Interface checks"]
    I["Usable documents"]
    J["Rejected interface"]
    K["Diagnostic"]
    A --> C
    B --> C
    C --> D
    D --> F
    C --> F
    E --> F
    G --> F
    F --> H
    H --> I
    H --> J
    J --> K
```

`src/project/src/load.rs` · `src/project/src/perl_path.rs` · `src/project/src/rules.rs` · `src/analysis/src/workspace/interfaces.rs` · `src/analysis/src/workspace/interfaces/validate.rs`

## 04 · Shared scanner and syntax

The C scanner supplies ranges. Rust validates anchors against the parse tree. XS cooperates with the Perl lexer. Agreement on ranges alone does not establish equivalent execution.

```mermaid
flowchart TD
    A["Perl source"]
    B["C scanner"]
    C["Rust captures"]
    D["Tree-sitter"]
    E["Validated spans"]
    F["Document"]
    G["Perl lexer"]
    H["XS hook"]
    I["Perl compiler"]
    A --> B
    B --> C
    A --> D
    C --> E
    D --> E
    D --> J["Recover imported block syntax"]
    J --> E
    E --> F
    A --> G
    B --> H
    G --> H
    H --> I
```

`src/syntax/native/scan.c` · `src/syntax/native/cursor.h` · `src/syntax/src/scanner.rs` · `src/syntax/src/contract.rs` · `src/syntax/src/lib.rs` · `src/syntax/src/surface.rs` · `src/syntax/src/version.rs` · `perl/xs/keywords.h`

## 05 · Names and private representations

Previously the name table stored private pseudo-symbols, the function index copied layouts and emission searched all scopes. A workspace now owns one shared layout table. Identities precede aliases, layouts follow them.

```mermaid
flowchart TD
    A["Documents"]
    B["Package identities"]
    C["Imported names"]
    D["Aliases and binders"]
    E["Layout collection"]
    F["Shared Layouts"]
    G["Scope"]
    H["Checked"]
    I["Body checker"]
    J["Descriptor builder"]
    A --> B
    B --> C
    C --> D
    D --> E
    E --> F
    F --> G
    F --> H
    G --> I
    H --> J
```

`src/analysis/src/index/classes.rs` · `src/analysis/src/index/classes/layouts.rs` · `src/analysis/src/workspace/bindings.rs` · `src/analysis/src/workspace/checked.rs`

## 06 · Attribute projections

Storage, constructor key and accessor names are independent. Provider conversions keep their input contracts. A suppressed input no longer erases the zero-argument constructor. Unsupported projections remain open.

```mermaid
flowchart TD
    A["Native field"]
    B["Literal has"]
    C["Provider rules"]
    D["Attribute"]
    E["Member projection"]
    F["Constructor inputs"]
    G["Reader and writer"]
    H["Method index"]
    I["Unsupported options"]
    J["Unchecked"]
    A --> D
    B --> D
    B --> C
    D --> E
    C --> E
    E --> F
    E --> G
    F --> H
    G --> H
    B --> I
    I --> J
```

`src/analysis/src/index/classes/attributes.rs` · `src/analysis/src/index/classes/members.rs` · `src/analysis/src/rules/project.rs` · `ext/stdlib/Kataron/Provider/Declarations.pt` · `perl/lib/Kataron/Provider/Objects.pm`

## 07 · Type algebra and substitution

Substitutions belong to a call or an instance. Private reads now specialize the declared layout with the actual receiver arguments. An unknown input cannot establish a successful subtype judgment.

```mermaid
flowchart TD
    A["Type syntax"]
    B["Signature parser"]
    C["Type variables"]
    D["Type expression"]
    E["Actual values"]
    F["Bindings"]
    G["Substitution"]
    H["Subtype check"]
    I["Accepted"]
    J["TypeMismatch"]
    K["Unchecked"]
    A --> B
    B --> D
    C --> D
    D --> F
    E --> F
    F --> G
    G --> H
    D --> H
    H --> I
    H --> J
    H --> K
```

`src/analysis/src/signature/contract.rs` · `src/types/src/lib.rs` · `src/types/src/instantiate.rs` · `src/types/src/lattice.rs` · `src/types/src/subtype.rs` · `src/analysis/src/check/expected.rs`

## 08 · Construction and storage

A literal bless target resolves independently of annotations in the caller. The actual record binds type arguments before field validation. A dynamic target cannot provide nominal evidence by itself.

```mermaid
flowchart TD
    A["bless"]
    B["Identity evidence"]
    C["Hash layout"]
    D["Check fields"]
    E["Nominal instance"]
    F["Opaque package"]
    G["Native or has"]
    H["Named inputs"]
    I["Check arguments"]
    J["Unknown class"]
    K["Open storage"]
    A --> B
    B --> C
    C --> D
    D --> E
    B --> F
    F --> E
    G --> H
    H --> I
    I --> E
    B --> J
    J --> K
```

`src/analysis/src/check/call/builtins.rs` · `src/analysis/src/check/call/dispatch.rs` · `src/analysis/src/check/call/named.rs` · `src/analysis/src/check/aggregate.rs`

## 09 · Inheritance and receiver types

A lexical return keeps the declaring package. A receiver-dependent return preserves the invoking class. The emitter captures the original receiver before the body can rebind it.

```mermaid
flowchart TD
    A["Class call"]
    B["Instance call"]
    C["Receiver identity"]
    D["Class lineage"]
    E["Method lookup"]
    F["Receiver signature"]
    G["Declared package"]
    H["Dynamic receiver"]
    I["Result type"]
    A --> C
    B --> C
    C --> D
    D --> E
    E --> F
    F --> G
    F --> H
    G --> I
    H --> I
```

`src/analysis/src/index/hierarchy.rs` · `src/analysis/src/index/link.rs` · `src/analysis/src/check/call/dispatch.rs` · `src/analysis/src/check/flow/mod.rs` · `src/emit/src/emit/subroutine.rs`

## 10 · Call resolution

Edges show possible resolution paths, not a universal search order. A resolved source target must not inherit the prototype of an unrelated builtin. Special calling conventions remain a high-cost boundary.

```mermaid
flowchart TD
    A["Call site"]
    B["Function"]
    C["Method"]
    D["Callback"]
    E["Source or interface"]
    F["Library model"]
    G["Project rule"]
    H["Open target"]
    I["Prototype-aware arguments and context"]
    J["Effects and writes"]
    K["Return or diagnostic"]
    A --> B
    A --> C
    A --> D
    B --> E
    C --> E
    D --> I
    B --> F
    C --> F
    B --> G
    C --> G
    B --> H
    C --> H
    E --> I
    F --> I
    G --> I
    H --> I
    I --> J
    J --> K
```

`src/analysis/src/check/call/mod.rs` · `src/analysis/src/check/call/resolve.rs` · `src/analysis/src/check/call/apply.rs` · `src/analysis/src/check/call/arguments.rs` · `src/analysis/src/check/call/fallback.rs` · `src/analysis/src/check/call/prototypes.rs` · `src/analysis/src/check/call/removal.rs`

## 11 · Union narrowing and matching

The isa operator uses ancestry. Match dispatch uses exact class names and passes the entire object. Explicit handler parameters must accept the corresponding arm. Predicate names alone cannot narrow a receiver.

```mermaid
flowchart TD
    A["Union receiver"]
    B["isa"]
    C["Boolean reader"]
    D["Exact match"]
    E["True arms"]
    F["Remaining arms"]
    G["Handler argument"]
    H["Return join"]
    I["Missing return"]
    J["Missing handler"]
    A --> B
    A --> C
    A --> D
    B --> E
    B --> F
    C --> E
    C --> F
    D --> G
    D --> J
    E --> H
    F --> H
    F --> I
    G --> H
```

`src/analysis/src/check/flow/instances.rs` · `src/analysis/src/check/flow/guards.rs` · `src/analysis/src/check/flow/mod.rs` · `src/analysis/src/check/patterns.rs` · `perl/lib/Kataron/Boundary.pm`

## 12 · Method calls on a union

Resolve alternatives with known contracts first. Evaluate the argument list once. Apply the ordinary signature rules per arm and defer invalidation until each branch has consumed the same pre-call evidence. Only suitable Boolean readers provide truth refinements.

```mermaid
flowchart TD
    A["Union method call"]
    B["Resolve every arm"]
    C["Evaluate arguments once"]
    D["Check each signature and its premises"]
    E["Join return types"]
    F["Accumulate effects"]
    J["Invalidate possible writes"]
    G["Truth refinements"]
    H["Narrow branches"]
    I["Open call"]
    A --> B
    B --> C
    C --> D
    D --> E
    D --> F
    D --> G
    D --> J
    G --> H
    B --> I
    C --> I
```

`src/analysis/src/check/call/union.rs` · `src/analysis/src/check/call/dispatch.rs` · `src/analysis/src/check/call/resolve.rs` · `src/analysis/src/check/effects.rs` · `src/analysis/src/check/flow/instances.rs`

## 13 · Storage and mutations

Native fields now enter the normal lexical environment. Defaults and subsequent stores respect the storage bound. A field write marks receiver position zero and contributes State. Ordinary local rebindings are distinct.

```mermaid
flowchart TD
    A["Declaration"]
    B["Lexical binding"]
    C["Storage bound"]
    D["Current type"]
    E["Guard"]
    F["Narrowed type"]
    G["Store"]
    H["Bound check"]
    I["Alias invalidation"]
    J["State effect"]
    A --> B
    B --> C
    B --> D
    D --> E
    E --> F
    F --> G
    B --> G
    C --> H
    G --> H
    H --> I
    H --> J
```

`src/analysis/src/check/file.rs` · `src/analysis/src/check/expr/assignment.rs` · `src/analysis/src/check/flow/alias.rs` · `src/analysis/src/check/flow/mutation.rs` · `src/analysis/src/check/routine.rs`

## 14 · Instruction sources

Source lowering works without executing Perl. A supplied operation stream must agree with the source sites before contributing evidence. Unmatched operations cannot authorize elision.

```mermaid
flowchart TD
    A["Perl syntax tree"]
    B["Source lowering"]
    C["Compiled Perl ops"]
    D["Validate source sites"]
    E["Program"]
    F["Binding identities"]
    G["Instructions"]
    H["Expression checker"]
    I["Missing evidence"]
    A --> B
    C --> D
    B --> E
    D --> E
    E --> F
    E --> G
    F --> H
    G --> H
    D --> I
```

`src/analysis/src/ir/mod.rs` · `src/analysis/src/ir/source.rs` · `src/analysis/src/ir/perl.rs` · `src/analysis/src/ir/arguments.rs` · `src/emit/src/ops.rs`

## 15 · Fixed point and reporting

Lookups record misses as well as hits. Changed declarations wake readers. Convergence and budget exhaustion are distinct outcomes of the same bounded solver.

```mermaid
flowchart TD
    A["Linked declarations"]
    B["Dirty files"]
    C["Check bodies"]
    D["Read dependencies"]
    E["Updated signature"]
    F["Affected readers"]
    G["Stable result"]
    H["Finalize links and evidence"]
    I["Reports"]
    J["Budget exhausted"]
    A --> B
    B --> C
    C --> D
    C --> E
    D --> F
    E --> F
    F --> B
    C --> G
    G --> H
    H --> I
    C --> J
    J --> K["Recheck widened result"]
    K --> H
```

`src/analysis/src/workspace/inference.rs` · `src/analysis/src/workspace/dependencies.rs` · `src/analysis/src/index/lookup.rs` · `src/analysis/src/check/file.rs` · `src/analysis/src/report.rs`

## 16 · Incremental invalidation

The [incremental review](cardinality.md#implemented-invalidation) shows how an individual routine propagates its reads while shared statements affect the whole file. Class references record missing identities and literal bless lookups. Shared edits can relink declarations across the project while limiting body analysis to the reverse dependency closure. A shared edit compares dispatch origins, overload mappings, ancestors, effective default imports and predicate dependencies. Other global rule programs can still require a fresh solve. Tests compare full reports with a fresh solve.

```mermaid
flowchart TD
    A["Changed document"]
    L["Project rescan"]
    B["Snapshot checks"]
    C["Unbounded global change"]
    D["Fresh solve"]
    J["Relink shared declarations"]
    E["Local candidate"]
    F["Dependency closure"]
    G["Recheck readers"]
    H["Report comparison"]
    I["Published snapshot"]
    A --> B
    B --> C
    C --> D
    B --> E
    B --> J
    L --> M["Compare original inputs"]
    M --> J
    J --> K["Dispatch, imports and proof changes"]
    K --> F
    E --> F
    F --> G
    F --> D
    G --> H
    D --> H
    H --> I
```

`src/analysis/src/workspace/mod.rs` · `src/analysis/src/workspace/update.rs` · `src/analysis/src/workspace/dependencies.rs` · `src/lsp/src/session/buffers.rs` · `tests/language/packages/main.rs` · `tests/applications/depot.rs`

## 17 · External contracts and rules

The optional results interfaces cover single-value constructors and readers. Trusted provider output becomes a manifest. Static evaluation does not execute arbitrary Perl validators.

```mermaid
flowchart TD
    A["Library .pt"]
    B["Interface pairing"]
    C["Function index"]
    D["Perl provider"]
    E["Rule manifest"]
    F["Source facts"]
    G["Rule evaluation"]
    H["Projected bindings"]
    I["Call checking"]
    J["Model catalog"]
    A --> B
    B --> C
    D --> E
    E --> G
    F --> G
    G --> H
    H --> C
    C --> I
    J --> I
```

`ext/lib/results.pt` · `ext/lib/Result/Ok.pt` · `ext/lib/Result/Err.pt` · `perl/lib/Kataron/Provider/Objects.pm` · `src/analysis/src/index/interfaces.rs` · `src/analysis/src/rules/project.rs` · `src/analysis/src/stdlib/catalog.rs`

## 18 · Evidence and replay

Proof search and replay are distinct. A valid static judgment does not identify a live CV. Runtime elision needs separate evidence about the compiled operation.

```mermaid
flowchart TD
    A["Signature premises"]
    B["Flow facts"]
    C["Obligation"]
    D["Rule search"]
    E["Certificate"]
    F["Replay"]
    G["Verified result"]
    H["Unproven"]
    I["Supplied certificate"]
    A --> C
    B --> C
    C --> D
    D --> E
    E --> F
    I --> F
    F --> G
    D --> H
    F --> H
```

`src/analysis/src/obligation.rs` · `src/logic/src/lib.rs` · `src/types/src/effects.rs` · `src/cli/proof.rs` · `src/analysis/src/check/refinement.rs`

## 19 · Reports and gradual adoption

The analysis reports coverage. CLI policy interprets severity and baseline state. Checked is borrowed for one solve. Snapshot owns the revision used for later editor queries.

```mermaid
flowchart TD
    A["Shared solve"]
    B["Report"]
    C["CLI policy"]
    D["Baseline"]
    E["Text or JSON"]
    F["Snapshot"]
    G["Editor queries"]
    H["Checked view"]
    I["Emitter"]
    A --> B
    B --> C
    D --> C
    C --> E
    A --> F
    F --> G
    A --> H
    H --> I
```

`src/analysis/src/report.rs` · `src/analysis/src/workspace/checked.rs` · `src/cli/policy.rs` · `src/cli/baseline.rs` · `src/cli/report.rs` · `src/editor/src/inspect.rs`

## 20 · Editor request and response

The server owns document versions, URIs and UTF-16 conversion. Editor queries use byte ranges on solved documents. Mixing unsaved and on-disk revisions would invalidate navigation.

```mermaid
flowchart TD
    A["VS Code"]
    B["JSON-RPC"]
    C["Session buffers"]
    D["Project sources"]
    E["Workspace"]
    F["Snapshot"]
    G["Editor query"]
    H["UTF-16 ranges"]
    I["Reply"]
    J["Diagnostics"]
    A --> B
    B --> C
    C --> K["Resolve and verify overlays"]
    D --> K
    K --> E
    E --> F
    F --> G
    G --> H
    H --> I
    F --> J
    J --> H
```

`editors/vscode/src/extension.ts` · `src/lsp/src/protocol.rs` · `src/lsp/src/session/buffers.rs` · `src/lsp/src/session/diagnostics.rs` · `src/lsp/src/queries.rs` · `src/editor/src/highlight/annotations.rs`

## 21 · Execution paths

Plain Perl needs the lexical hook only. Check-only execution returns to the ordinary hook after validation. Runtime output uses explicit annotations. Emit and run share lowering.

```mermaid
flowchart TD
    A["Perl import"]
    B["XS keywords"]
    C["Check flag"]
    D["Runtime flag"]
    E["Perl filter"]
    F["Static analysis"]
    G["Checked view"]
    H["Portable Perl"]
    I["Native plans"]
    J["Perl execution"]
    K["CLI emit or run"]
    A --> B
    A --> C
    A --> D
    C --> E
    D --> E
    E --> F
    K --> F
    F --> G
    G --> H
    G --> I
    B --> J
    H --> J
    I --> J
    F --> B
```

`perl/lib/Kataron.pm` · `perl/lib/Kataron/Checked.pm` · `perl/lib/Kataron/Compiler.pm` · `src/cli/filter.rs` · `src/cli/execute.rs` · `src/emit/src/emit.rs`

## 22 · Runtime descriptors and recursion

A declared hash layout specializes field descriptors. A recursive slot points back to a prior descriptor. External native and opaque objects provide class identity only. Instrumented native classes separately check construction and direct field stores. Static field bounds are stronger than that runtime guarantee.

```mermaid
flowchart TD
    A["Explicit signature"]
    B["Checked layout"]
    C["Descriptor"]
    D["Opaque identity"]
    E["Hash fields"]
    F["Recursive slot"]
    G["Matcher"]
    H["Success"]
    I["Boundary error"]
    A --> C
    B --> C
    C --> D
    C --> E
    E --> F
    D --> G
    E --> G
    F --> G
    G --> H
    G --> I
```

`perl/contract.json` · `src/emit/src/schema.rs` · `src/emit/src/schema/wire.rs` · `perl/lib/Kataron/Contract.pm` · `perl/lib/Kataron/Boundary/Matcher.pm` · `perl/t/integration/compiler/recursive.t`

## 23 · Magic lifetime and elision

Plans are tied to live code. Slot metadata and value metadata have different owners. Only verified operations qualify for elision. Lexical Magic attributes cannot be placed on class fields.

```mermaid
flowchart TD
    A["Native emitter"]
    B["CV plan"]
    C["Slot or value"]
    D["Magic hooks"]
    E["Witness"]
    F["Optree verification"]
    G["Eligible operation"]
    H["Normal check"]
    I["Mutation invalidation"]
    A --> B
    A --> C
    B --> D
    C --> D
    A --> E
    E --> F
    D --> F
    F --> G
    F --> H
    C --> I
    I --> H
```

`src/emit/src/witness.rs` · `src/emit/src/emit/native.rs` · `perl/lib/Kataron/Runtime/Plans.pm` · `perl/lib/Kataron/Runtime/Registry.pm` · `perl/xs/magic/optree.h` · `perl/xs/magic/witness.h` · `perl/xs/magic/value.h`

## 24 · Build, verification and publication

[Local verification](local.md) separates lightweight Git hooks, explicit test commands and documentation publication.

```mermaid
flowchart TD
    A[Staged index] --> C[Disposable tree]
    B[Outgoing tips] --> C
    C --> D[Layout and rustfmt]
    E[Local test] --> F[Portable XS]
    F --> G[Clean and rebuild Magic XS]
    G --> H[Rust workspace and Depot]
    G --> I[Examples and HTTP]
    E --> J[Architecture and Clippy]
    K[Local Sqitch command] --> L[SQLite suite]
    K --> M[Strict and revision oracle]
    N[Documentation changes] --> O[MkDocs and Pages]
```

`tools/lib/Kataron/Dev/Hooks.pm` · `tools/lib/Kataron/Dev/RuntimeTests.pm` · `tools/lib/Kataron/Dev/Sqitch.pm` · `tools/lib/Kataron/Dev/Docs.pm` · `.github/workflows/docs.yml` · `tests/applications/depot.rs`

## 25 · Pairing implementation and interface

One implementation can pair with one interface. An opaque public declaration preserves the private layout. Conflicting layouts and fixed versus late-bound returns are diagnosed. Duplicate implementations are rejected.

```mermaid
flowchart TD
    A["Package .pm"]
    B["Public .pt"]
    C["Package identities"]
    D["Private layout"]
    E["Opaque contract"]
    F["Compatibility"]
    G["Shared layout"]
    H["InterfaceConflict"]
    I["Duplicate source"]
    J["InvalidType"]
    A --> C
    B --> C
    A --> D
    B --> E
    C --> F
    D --> F
    E --> F
    F --> G
    F --> H
    A --> I
    I --> J
```

`src/analysis/src/index/classes/layouts.rs` · `src/analysis/src/index/interfaces.rs` · `src/analysis/src/workspace/interfaces/validate.rs` · `tests/language/packages/main.rs`

## 26 · Worked example across implementations

The positive path supplies item, stores raw and reads value. The negative path reads a native field. Direct, portable and native runs print the same two lines. This demonstrates one union without a generated constructor.

```mermaid
flowchart TD
    A["lookup input"]
    B["Nonnegative id"]
    C["Negative id"]
    D["Mouse constructor"]
    E["Native constructor"]
    F["Ok of Int"]
    G["Err of Str"]
    H["Result union"]
    I["isa Ok"]
    J["unwrap to Int"]
    K["reason to Str"]
    L["Display string"]
    A --> B
    A --> C
    B --> D
    C --> E
    D --> F
    E --> G
    F --> H
    G --> H
    H --> I
    I --> J
    I --> K
    J --> L
    K --> L
```

`example/packages.pl` · `tests/language/packages/main.rs` · `perl/t/integration/compiler/runtime.t`

## 27 · Initialization evidence

See the [construction flow review](construction.md) for hook scopes and the [loop review](exits.md) for destination-specific joins.

A required input, an evaluated initializer, and a guaranteed write in a construction hook are independent ways to establish presence. The ordinary expression checker still has to validate the type of the value. A missing optional input without a producer can leave a nullable reader.

```mermaid
flowchart TD
    A["Native field"] --> C["Attribute contract"]
    B["Provider projection"] --> C
    C --> D["Named constructor input"]
    C --> E["Default or builder"]
    C --> F["Adjustment or BUILD"]
    B --> P["First input declaration"]
    P --> F
    P --> J
    D --> G["Check presence"]
    E --> G
    F --> O["Intersect normal exits"]
    O --> G
    E --> I["Check producer result"]
    F --> J["Check store"]
    G --> H["Reader result or diagnostic"]
    K["Runtime adjustment"] --> L["Validate private fields in class scope"]
    M["Resolved direct assignment"] --> N["Validate before store"]
```

`src/models/src/providers/attributes.rs` · `src/analysis/src/index/classes/initialization.rs` · `src/analysis/src/ir/arguments.rs` · `src/analysis/src/check/initialization.rs` · `src/emit/src/emit/fields.rs` · `perl/t/integration/objects/fields.t`

## 28 · Roles and dispatch

A role supplies behavior without introducing a parent into the nominal type hierarchy. Class and role declarations are collected before requirements are checked. A missing method remains a recorded lookup. The [composition review](interpolation.md#reopened-applications-before-and-target) covers package contributions across files.

```mermaid
flowchart TD
    A["Class"] --> B["Nominal ancestors"]
    A --> C["Role composition graph"]
    C --> D["Cycles or unresolved roles"]
    C --> J["Apply edge aliases and exclusions"]
    L["All package contributions"] --> C
    L --> M["Effective modifier strength"]
    M --> H
    J --> E["Method conflicts"]
    C --> F["Required methods and modifier targets"]
    B --> G["Class and role providers in order"]
    J --> G
    G --> H["Method lookup"]
    C --> K["Constructor inputs"]
    F --> H
    N["Named string conversion"] --> H
    B --> I["isa refinement"]
```

`ext/stdlib/Kataron/Provider/Declarations.pt` · `src/analysis/src/index/hierarchy/roles.rs` · `src/analysis/src/check/call/named.rs`

## 29 · Offline interface selection

A local interface wins. With no local definition, a pin selects a version-specific path. A broken pin must surface a diagnostic even when an older installed interface exists.

```mermaid
flowchart TD
    A["Imported module"] --> B{"Local interface?"}
    B -->|Yes| C["Project declaration"]
    B -->|No| D{"Interface lock entry?"}
    D -->|Exact| E["Validate path, digest and package"]
    D -->|Ranged| J["Installed version literal"]
    J --> K["Select unique release"]
    K --> E
    K --> G
    D -->|No| F["Perl include path"]
    E --> G["Selection error"]
    C --> H["Workspace"]
    E --> H
    F --> H
    I["Lock edit or provider change"] --> A
```

`src/project/src/pins.rs` · `src/project/src/perl_path.rs` · `src/lsp/src/session/watches.rs` · `tests/project/interfaces/main.rs` · `tests/clients/tools/main.rs`
