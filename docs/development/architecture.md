# Architecture

Start with the [module index](modules.md) for file ownership or [入力から診断まで](data-flow-ja.md) for concrete examples.

The [package review and structural diagrams](../reviews/packages.md) trace source discovery, binding, inference, execution, incremental changes and verification.

Use the [architecture review guide](architecture-review.md) to check how these responsibilities change during development.

The Rust library is the only static checker. The Perl distribution links the shared C scanner into a small XS extension. The Rust library builds that scanner independently through Cargo. The extension has no Rust dependency. Static analysis never imports the program it reads.

## Integration boundaries

Use `Kataron::Provider::<Name>` for static rule modules and `Kataron::Adapter::<Name>` for conversions the application actually calls. Keep both in Kataron's namespace. Use the same stable integration name in both families when they refer to the same library. `TypeTiny` is the existing short name for Type::Tiny. Spell upstream package names exactly in import observations. Avoid automatic removal of namespace separators and avoid adapters that perform no conversion.

Editor integration belongs in the LSP capability negotiation and the client. An external checker owns its own process, configuration, diagnostics and suppressions. The optional [companion check](https://github.com/cwd-k2/kataron/blob/main/tools/lib/Kataron/Dev/Companion.pm) exercises Perl Navigator, Perl::Critic and perltidy outside production code.

## Build boundaries

The design goal is a single analysis of an in-memory program. Input discovery, editor queries, code generation and protocol handling can change independently. The application owns I/O. The solver owns the index and the fixed point. Consumers borrow the results.

Cargo builds one executable and nine libraries. Arrows follow direct workspace dependencies. The dashed edge belongs to the default `lsp` feature.

```mermaid
flowchart TD
    T[kataron-tools] -. lsp .-> L[kataron-lsp]
    T --> P[kataron-project]
    T --> E[kataron-emit]
    T --> A[kataron]
    L --> P
    L --> D[kataron-editor]
    L --> A
    D --> A
    P --> A
    E --> A
    A --> S[kataron-syntax]
    A --> M[kataron-models]
    A --> Y[kataron-types]
    A --> G[kataron-logic]
    Y --> G
```

| Package | Location | Responsibility |
| --- | --- | --- |
| `kataron-tools` | Root package, `src/cli/` | Command routing, static diagnostics, trusted generator and Perl process execution |
| `kataron-lsp` | `src/lsp/` | Stdio protocol, URI and UTF-16 conversion, buffer versions, project sessions and published edits |
| `kataron-project` | `src/project/` | Input files, sibling declarations, Perl search paths and bounded static rule reads |
| `kataron-editor` | `src/editor/` | Byte-based hover, signatures, hints, completion, references, rename and highlighting |
| `kataron-emit` | `src/emit/` | Portable and native Perl lowering, generator templates and runtime proof encoding |
| `kataron` | `src/analysis/` | In-memory indexing, inference, checking, proof obligations and incremental invalidation |
| `kataron-models` | `src/models/` | Embedded static library sources and literal class projections, with no Cargo dependencies |
| `kataron-syntax` | `src/syntax/` | Documents, parser recovery, lexical captures, formatting and byte ranges |
| `kataron-types` | `src/types/` | Type algebra, structural inclusion and effect evidence |
| `kataron-logic` | `src/logic/` | Terms, clause evaluation and certificate replay |

Run `mise run layout` to check the permitted edges from Cargo metadata, actual CLI and server dependency graphs and selected internal module boundaries. Add a package only when an interface and independent consumers justify a new boundary. Keep the tightly coupled inference scheduler, dependency graph and incremental state together. The [verification guide](verification.md) covers isolated builds.

## Analysis lifetime

```mermaid
flowchart TD
    Files[Files and search paths] --> Project[Project reader]
    Project --> Workspace[In-memory workspace]
    Buffers[Unsaved buffers] --> Workspace
    Workspace --> Validate[Validate interfaces]
    Validate --> Bind[Bind imports and static declarations]
    Bind --> Rules[Local axioms]
    Rules --> Link[Link routines and interfaces]
    Bind --> Link
    Link --> Contracts[Explicit contracts]
    Link --> IR[Routine instructions]
    Contracts --> Solve[Shared solver]
    IR --> Solve
    Solve --> Reports[Reports]
    Solve --> View[Borrowed Checked view]
    Solve --> Snapshot[Incremental snapshot]
    View --> Perl[Perl and runtime witnesses]
    Reports --> CLI[Diagnostics and certificates]
    Snapshot --> Editor[Editor queries]
    Snapshot -->|affected readers| Solve
```

`Workspace::analyze` returns reports. `analyze_with` gives a consumer a read-only `Checked` view during the same solve. The view ties the source, resolved functions, constructors, package names, instructions and reports to one analysis lifetime. `Checked::annotations` provides explicit source signatures, variable contracts, validation types and dictionary selections. Both the checker and emitter use these facts. A result inferred for a partially annotated function cannot introduce a runtime guard.

The binding pass visits providers in dependency order. Each provider supplies type names and export locations to its consumers. Source axioms reuse those bindings. If a derived manifest alias changes the import environment, binding runs again under the new rules. Linking proceeds in file order for deterministic duplicate diagnostics. IR lowering, cycle detection and runtime witness selection all visit the same declaration sites.

A `Document` holds an immutable, reference-counted revision. An edit detaches only the modified revision. The filtered view for a malformed interface replaces its input with an empty document while retaining the original for editor ranges. Unaffected syntax trees and text remain shared. `Snapshot::update` checks the identity of all other inputs before trusting a single-file edit hint. A second pending change routes through the batch comparison. The edited declaration set is reused for the local and affected-file passes when its import environment remains valid.

A snapshot owns both inputs and results. Navigation and field grouping accept only this pair. The editor reads the solved revision even while the session is preparing a draft. `Report` exposes slices and position queries. Invalidation uses the structured convergence state, independent of diagnostic wording. The CLI includes `inferenceComplete: false` in JSON on budget exhaustion.

Only `snapshot` preserves the original declaration index and incremental bookkeeping. Every mode uses the same checking and final reporting pass. Source certificate replay supplies evidence to this pass. Project proof replay validates derivations without saturating the input theory.

## Execution boundaries

```mermaid
flowchart TD
    Perl[perl script.pl] --> Import[Kataron.pm]
    Import -->|plain| XS[XS syntax hooks]
    Import -->|explicit checks| Filter[kataron perl-filter]
    Filter --> Solve[Shared analysis]
    Solve -->|check only| XS
    Solve -->|runtime| Contracts[Runtime descriptors]
    Contracts --> Portable[Perl boundary]
    Contracts --> Native[Magic hooks when supported]
    XS --> Run[Perl execution]
    Portable --> Run
    Native --> Run
```

The syntax library keeps Tree-sitter nodes and the unsafe scanner interface private. Its captures describe source spans. The analysis library associates those spans with declarations and checked results. Public library signatures belong in `.pt` interfaces. Add a rule to the type algebra only when its meaning is independent of Perl syntax and project discovery.

MakeMaker and Cargo each compile `src/syntax/native/scan.c` for their own target. They share the scanner source and cursor helpers. Neither build loads the other target. Only a Magic-capable Perl enables `perl/xs/magic/`. The VS Code extension communicates with the server over stdio. See [verification](verification.md) for independent build and test commands.

## Library contracts and project rules

Use [external declarations](../reference/extensions.md) for public signatures and [provider rules](../rules/providers.md) for project-specific facts. See [repository layout](layout.md) for installation and fixture boundaries.

The syntax crate reads literal import and operand facts from `ext/syntax/` before building the semantic tree. The analyzer reads public names from the bundled prelude before resolving signature types. Neither step depends on the final call table. See [the audit and revised data flow](../reviews/builtin-resolution-ja.md).

The [Perl standard library](../reference/perl-builtins.md) owns builtin signatures, effect rows, field tables and ordered programs declared as static `Rule` values. The loader checks each program against its declaration before use. The analyzer records the resolved plan at the call site so branch analysis can reuse its evidence. The models crate embeds the sources. Analysis lowers them once and applies the selected operations to live argument and storage facts. The CLI and language server share this table.

[Static functions](../reference/type-operators.md) share a bounded reduction engine. The standard library loads its embedded modules in an empty environment. Project modules import these definitions by name and have no authority to modify the embedded call plans or waive runtime checks.

```mermaid
flowchart TD
    A["Inline definitions and .pt modules"] --> B["Lexical and package bindings"]
    C["Embedded Meta definitions"] --> B
    B --> D["Typed static functions"]
    B --> E["Rules and goals"]
    F["Perl source observations"] --> G["Local rule database"]
    E --> G
    G --> H["Result application"]
    D --> H
    G --> I["Proof replay"]
    H --> J["Shared analysis report"]
    I --> J
```

The optional `ext/lib/` collection follows the same discovery rules as other `.pt` files. The models crate embeds the static sources. The analysis crate links `Kataron/Provider/*.pt` to return types, callback positions, imports, dispatch and postconditions. Analysis applies these facts to concrete expressions and gives explicit source signatures precedence. Model data cannot supply runtime proofs.

### Static application

A function value pairs a checked signature with its body and lexical
environment. Every callable uses the same typed instruction body.
Structural definitions retain a symbolic type for inference. When used as
functions they substitute its parameters in one checked instruction.
An application consumes one group. An additional group returns a closure.
The analysis crate resolves names and chooses operand slots. The types
crate checks operand shapes, closure environments, products and result
classifications before publishing the program. Effect functions retain
the same lexical bindings as type and value functions. Calls, mapping,
branches and callbacks during substitution share one reduction budget.
A failed callback aborts static instantiation before a type test can
observe an incomplete result.

```mermaid
flowchart TD
    A["Structural type abstraction"] --> V["Function value"]
    B["Named or anonymous computation"] --> V
    V --> C["Check argument group"]
    C --> E["Checked instructions"]
    E --> D["Type substitution"]
    D -->|Callback| C
    D --> R["Static value"]
    E --> R
    R -->|Function| C
    R -->|Type| T["Contract"]
    R -->|Rule or goal| G["Registration checks"]
```

## Module ownership

The [module index](modules.md) maps implementation decisions to files. Use the
[Japanese walkthrough](data-flow-ja.md) to follow the same input across CLI,
editor, checker and runtime boundaries.

## Data flow in scripts

- `src/analysis/src/check/ambient.rs` supplies implicit storage and the scalar and list results of a stream read. A lexical binding wins over an ambient input. The syntax frontend reports the enclosing subroutine for implicit argument selection.
- `src/analysis/src/check/captures.rs` projects supported literal regexes into positional slots. List assignment and flow guards consume the same description. A new match invalidates earlier numbered captures in its scope.
- `src/analysis/src/check/arrays.rs` locates the operand of array dereferences for reads and mutations. The alias layer updates the underlying container. A hash's inferred element type summarizes writes across the body. Presence of a particular key is a separate flow fact.
- `src/analysis/src/check/flow/nested.rs` reuses body analysis to propagate captured, initially undefined scalar types along visible sibling calls. The preview has its own report and a bounded work queue. A declaration cannot execute its body in the enclosing flow. Unresolved dispatch and external entry points still limit the analysis.
- `src/analysis/src/check/call/library` handles value-dependent external calls after ordinary name resolution. Option writes and literal data shapes are independent of package lookup and editor presentation.

## Following one signature

The frontend extracts static binders, parameters, an optional result and premises from a header. The type parser separates definitions from call substitutions. A callback can capture outer variables. The call pass specializes the signature and records obligations. The final pass attaches evidence to the same report used by the CLI and LSP. The runtime descriptor builder consumes resolved types without reparsing their source spelling.

## Two inputs to one checker

The standalone CLI and LSP lower Tree-sitter expressions to instructions with ordered inputs. At CHECK, the native backend can also supply compiled function bodies. XS walks structural children of each eligible named sub, including both arms of a branch. It exports a postorder stream with operand counts and PAD identities. A fused arithmetic write and an explicit scalar store both become assignments. No frame values are read. To replay an exported operation stream, pass the versioned JSON to `kataron check --perl-ops FILE` alongside the original sources.

Rust reconstructs instructions from the stream and associates operands with exact source locations. It checks the file, qualified name, signature, declarations, attributes, operators and operand order before choosing an entire body. Matched lexicals use CV-local PAD indices in the flow environment. The same checker handles expression types, calls, refinements, joins and returns for both inputs. The runtime proof writer consumes that program and the final report. Installing an optimization still requires a separate match against the live executable ops.

The compiled subset includes required positional signatures, scalar declarations and writes, simple literals, anonymous arrays and hashes, multiple return operands, arithmetic, comparisons, `defined`, `length`, `uc`, direct calls within a package, conditional blocks, guards, ternaries and returns. Unsupported ops, ambiguous shadowing and mismatches such as constant folding fall back to source for the whole sub. Source-only constructs such as method calls and container access use syntax adapters. Saved source is still parsed for declarations, project rules, diagnostics, source alignment and fallback. This is not an OP-only file checker.

`Report::compiled()` lists linked functions. With `--verbose`, the CLI prints these names on stderr with a `[Perl OP/PAD]` marker. See `tests/execution/ir.rs` for parity checks against live Perl and for stale input cases.

## From a lexical declaration to a PAD slot

The checker records storage bounds in each file's `Report::storage_types()`, keyed by the declaration's starting byte. Flow analysis tracks the current value type separately. A read or write points to its resolved definition. The proof encoder uses that location to select a parameter or local ordinal, so it can reuse the checker's binding and type decisions.

At CHECK, Perl validates the required fields of the complete response before dispatching individual functions. XS builds a temporary map between local ordinals and PAD offsets while inspecting each CV. Only a complete match allows installation. The CV retains a snapshot of the matched metadata. The temporary map is discarded before normal execution.

## Declaration boundary

Rust parses all source contracts, including those used by native execution. A temporary buffer masks annotation ranges without changing byte offsets. Tree-sitter verifies their positions and the editor retains the original text. Literal declarations go to the index. Only explicit materialization runs a trusted generator.

### Optional object integration

`src/analysis/src/rules/observations.rs` collects package-local imports and literal expression shapes. `rules/project.rs` binds validated conclusions in the declaring package. The static modules under `ext/stdlib/Kataron/Provider/` supply explicit rule sets. Project mappings stay in project sources. The shared attribute model is independent of the Moo and Mouse registrations. `Kataron::Provider::TypeTiny` links imported constraints to the selected attribute rules. At runtime, `Kataron::Adapter::TypeTiny` supplies predicates and `Kataron::Adapter::Mouse` wraps them for Mouse. Moo accepts Type::Tiny directly. The default loader has no dependency on providers, adapters or frameworks. See the [integration review](../audit/objects.md).

### Runtime descriptor ownership

`perl/contract.json` defines descriptor tags, field order, record pairs and packed native payloads. The final field may be optional (`?`) or a nonempty sequence (`*`). Run `perl tools/bin/kataron-dev contract` after editing it. Commit the resulting Rust constructors, Perl accessors and XS header together. Builds consume checked-in sources independently. The generated version and digest let installed modules reject incompatible emitters and XS builds before installing contracts.

The same file defines which primitive types support slot attributes, Rust witnesses and scalar constructors independently. For example, `Undef` supports a slot check but cannot authorize a Rust witness. The policy generator also pairs syntax nodes with the Perl opcodes that require inline Perl checks. Rust examines the current function's syntax tree and skips nested subroutines. XS checks its actual compiled instructions before installing hooks. Keep both checks when adding a new operation. Exercise positive and negative cases in `perl/t/integration/objects/dispatch.t`.

The emitter uses resolved signatures. Standalone output embeds the portable boundary and its descriptor accessors. The native adapter supplies value categories, brands and primitive checks. An unsupported fast path delegates its subtree to the same matcher. Callback and tuple semantics stay in Perl.

| Lifetime | Owner and release |
| --- | --- |
| Compilation scope | A generated `BEGIN` stores a pending plan in lexical hints. The code attribute consumes it once. Aborted scopes discard unused plans. |
| Function | XS attaches the prepared contract to the CV. A field hash forgets optree names when the CV dies. |
| Call | Each invocation supplies its own generic bindings. Failed union alternatives leave the caller's bindings intact. |
| Variable | Primitive slots carry private attributes for proof matching. Other typed scalars own their descriptors and captured bindings through the tie, including escaped references. |
| Package | The stash owns hooks and constructors. The interpreter registry holds weak references. A chained or replaced scalar hook cannot authorize proof elision. |

The architecture check compares generated sources and checks explicit package references, XS includes, callbacks and scanner/Magic separation. Its rules live in `tools/lib/Kataron/Dev/Architecture/Runtime.pm`. Computed symbols and behavior during compilation require the runtime tests.

## Reanalysis

The LSP decodes an entire edit batch before committing it. The session restores the disk revision on close and chooses a document update or provider refresh. The project library compares imports, literal search paths and the package declared by an interface. Rebuilding the search set must preserve open buffers. The session publishes diagnostics from the solved snapshot with the editor version. Watch registration and publication of interface errors have independent state.

The workspace collects declarations once. The solver checks all selected bodies, then schedules readers of changed definitions, including recursive readers. A producer also runs again when a change affects parameter binding, widening or receiver classification. See the [adoption review](../reviews/adoption.md). It retains lookups from intermediate rounds, including misses. A stable pass already contains the body symbols, diagnostics and obligations. Later changes revoke that report. Finalization resolves navigation links, finishes obligations and checks cycles. See the [list and incremental review](../reviews/cardinality.md) for dependencies by routine and the widening fallback. CLI analysis, proof replay and editor updates use this same solver.

A field owner can be a return type declared in a bodyless interface. Navigation follows that declaration. A rename touching any installed declaration fails before edits are returned.

For a single edit the update pass starts from the changed file. A watcher rescan or an edit hint covering only part of a revision uses the [batch path](../reviews/construction.md#batch-revision-review). Snapshot::refresh compares the original input documents before interface masking and folds all changed identities into one reverse dependency traversal. When the declarations are stable, it can first compare the new inferred interface with the previous one. A changed interface or a possible cycle requires a fresh solve over the transitive readers of old and new names. Module edges also reach consumers that only import types. The update discards obsolete reads before collecting new ones. Shared edits compare old and new dispatch origins, nominal lineage and proof predicates, including unsatisfied requests. Non-predicate program changes and ambiguous providers can require a full rebuild. See the [revision diagram](../reviews/construction.md#implemented-incremental-analysis). See [design decisions](../decisions/analysis.md) and [verification](verification.md).

## Standalone execution and invalidation

The syntax frontend records annotation ranges alongside the Perl tree. The index resolves package names, constructor arities, conditional aliases and dictionary heads. Each use supplies fresh arguments. Generic dictionaries must match the complete requested type after substitution. A second candidate fails resolution. User-defined rules remain in source declarations or manifests.

The checker keeps storage contracts separate from current facts. A direct reference or alias shares its source origins. Branch joins retain possible origins. A write updates the affected slots and invalidates dependent facts. Unresolved calls invalidate escaped references. The analysis distinguishes tuple results from array references and selects the appropriate result for a recognized `wantarray` branch.

The emitter uses resolved types and original ranges to generate Perl. The descriptor builder and runtime matcher share the same vocabulary with the Perl fallback used by XS. A direct projection can reuse a checked parameter, including a generic or compound value. A forwarding function can reuse a result from a known local sub when the live code reference matches the checked definition and the result contract agrees. A changed callee takes the checked path. The XS proof installer independently checks live operations for attribute contracts.

Symbolic effect intersection and difference are decided pointwise, including a fresh label for all labels not mentioned in the query. The bounded search supports at most 14 independent effect variables and has a work budget. Exceeding either limit leaves the obligation unproved. Logical disjunction and implication are checked against scoped premises. Source replay reconstructs obligations, checks the submitted disjunction branch and scopes implication premises to their child. Atomic judgments still share the canonical evidence builder with proof generation.

## Call selection

A call has one receiver evaluation and one argument evaluation. A special form owns its evaluation context. For ordinary calls the checker resolves the callee first so it can type callbacks against the expected parameters. Project rules that consume typed observations run again on the collected values. An explicit source signature takes precedence over provider selection.

| Target | Meaning |
| --- | --- |
| Open | No selected signature or result. A library model or fallback may still apply |
| Rejected | A provider recognized the call but supplied no matching result or signature. Emit a diagnostic without treating it as a built-in |
| Result | A provider derived a result without a signature. Effects remain uncertain |
| Checked | Apply the signature, including arity, substitutions, obligations and writes. Check any provider result against the return type |

The source declaration owns parameter names and structural requirements throughout resolution. The checker borrows these from the index. Receiver-dependent changes to the signature and write set stay local to the call. A bundled interface can supply dispatch information even when a source body supplies the storage type.

## Call identity and control flow

- `src/analysis/src/index/objects.rs` projects literal imports and generated accessor locations from `ext/stdlib/Kataron/Provider/Declarations.pt`. The bundled provider models a single Mojo::Base parent and literal `has` declarations. Computed names stay unresolved. `src/analysis/src/index/hierarchy.rs` searches each class in order, preferring a source method over a generated binding at the same level. A default value alone cannot justify a getter type.
- `src/analysis/src/check/call/dispatch.rs` tracks fixed classes and the symbolic invocant independently of record storage. It instantiates a self return at the method caller. Ordinary calls propagate fixed results. This models the first argument convention within a Perl package. It cannot prove that every unannotated subroutine is used as a method.
- `src/analysis/src/check/call/arguments.rs` collects value evidence before contextual typing of callback bodies. `src/analysis/src/check/flow/callback.rs` records captured writes at closure creation and joins them at invocation or handoff. A callback may never execute. A concrete incompatible path survives an unknown return on another path. The model does not schedule asynchronous callbacks.
- `src/analysis/src/check/flow/relations.rs` keys facts by declaration identity. The branch merge shares the set of bindings initialized on one edge. Definedness of one of these bindings can establish initialization of a companion only if that companion is definitely defined on the same edge. A later store invalidates dependent facts.
- `src/editor/src/fields.rs` links field owners and corresponding nested projections from checked source locations. The LSP adapter converts results into UTF-16 positions, completions, hints and workspace edits. It never re-infers expression types.

## Package contract ownership

| Responsibility | Owner |
| --- | --- |
| Framework option interpretation | `models/src/providers/attributes.rs` receives literal observations and opaque source handles |
| Projection to storage, constructor keys and methods | `analysis/src/index/classes/attributes.rs` and `members.rs` |
| Evidence that a slot is populated | `analysis/src/index/classes/initialization.rs` |
| Type of a default, builder or write | `analysis/src/check/initialization.rs` and ordinary expression checking |
| Composition distinct from inheritance | `analysis/src/index/hierarchy/roles.rs` |
| Alternative method calls | `analysis/src/check/call/union.rs` shares application and invalidation rules with single calls |
| Snapshot reuse after declaration relinking | `analysis/src/workspace/shared.rs` |
| Private field checks in executable Perl | `emit/src/emit/fields.rs` consumes checked storage bounds |
| Pinned external declarations | `project/src/pins.rs` validates intervals and release selections shared by editor and CLI. `project/src/version.rs` extracts inert literals. `syntax/src/version.rs` compares their numeric components for release bounds and language features |

### Linked API contracts

See the [standard rule data flow](data-flow-ja.md#standard-rule-flow) for the declaration boundaries. The API catalog uses literal rules in `Core.pt`, `Database.pt`, `Testing.pt`, `Types.pt` and `Web.pt`. The signature parser checks their result contracts. The compiler validates each projection against the available input positions and their classifications. The catalog and the call checker use the same static function application code.

The provider signatures in `ext/stdlib/Kataron/Provider/Signatures.pt`
use the ordinary signature parser. `Bindings.pt` maps a qualified function,
prototype or method to a signature. Open method fallbacks must have a fixed
arity and unknown effects. Local declarations and selected provider rules
take precedence. Pure projections such as the definedness of a canonical
path are functions in `Kataron::Perl::Scalar`. The linker checks argument
positions and classifications before any call is analyzed.

```mermaid
flowchart TD
  S["Signatures.pt"] --> L["Contract linker"]
  B["Bindings.pt"] --> L
  F["Static functions"] --> L
  R["Resolved call"] --> D{"Source implementation?"}
  D -->|Yes| I["Source signature"]
  D -->|No| A["Select contract and evaluate inputs once"]
  L --> A
  A --> P["Pure result projection"]
  A --> W["Checked writes and effect observations"]
```
