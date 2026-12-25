# Architecture

The Rust library is the only static checker. The Perl distribution links the shared C scanner into a small XS extension. The Rust library builds that scanner independently through Cargo. The extension has no Rust dependency. Static analysis never imports the program it reads.

## Build boundaries

Cargo owns a single workspace, lockfile and target directory. The root package keeps the single `kataron` executable and its end-to-end tests together. The four library packages own their unit and contract tests. Changes to the editor protocol can be built without recompiling the type algebra.

| Package | Location | Direct workspace dependencies | Responsibility |
| --- | --- | --- | --- |
| `kataron-logic` | `crates/logic` | None | Terms, clause evaluation and certificate replay |
| `kataron-types` | `crates/types` | `kataron-logic` | Type algebra, structural inclusion and effect evidence |
| `kataron-syntax` | `crates/syntax` | None | Document edits, byte ranges, syntax recovery and lexical captures |
| `kataron` | `crates/analysis` | All three libraries above | Typing, proof obligations, project state, semantic editor features and Perl emission |
| `kataron-tools` | Repository root | `kataron` | CLI and LSP adapters. The default `lsp` feature enables the server and its protocol tests |

The syntax library keeps Tree-sitter nodes and the unsafe scanner interface private. Its captures describe source spans. The analysis library associates those spans with declarations and checked results. A library model belongs in `definitions/` or in an explicit `.pt` interface. Add a rule to the type algebra only when its meaning is independent of Perl syntax and project discovery.

MakeMaker and Cargo each compile `crates/syntax/native/scan.c` for their own target. They share the scanner source and cursor helpers. Neither build loads the other target. Only a Magic-capable Perl enables `xs/magic/`. The VS Code extension communicates with the server over stdio. See [verification](verification.md) for independent build and test commands.

## Choosing where a library contract belongs

| Location | Consumer | Contents |
| --- | --- | --- |
| `definitions/perl.json` | Call analysis | Default imports, builtin operations, functions and methods |
| `definitions/api/` | API model loader | Bundled facts for core, web, database, testing and type libraries, including callback parameters, predicates and fields |
| `definitions/objects.json` | Object index | Import options, inheritance and accessor conventions for object providers |
| `definitions/builders.json` | Generated method index | Conventions for methods created from literal names or grouped fields |
| `interfaces/lib/` | Project and installed interface discovery | Optional `.pt` declarations organized by Perl package path |
| `kataron.rules.pl` and `kataron.rules.json` | Rule provider and project loader | A Perl program that writes the project manifest, and the static facts and clauses loaded by analysis |

`crates/analysis/src/definitions.rs` embeds the JSON models at build time. A change here requires rebuilding Kataron. The checker never searches for a project directory named `definitions`. Prefer a [declaration file](../reference/extensions.md) for an external module's public signatures. Put it beside a module, install it on Perl's search path, or pass `-Iinterfaces/lib` to opt into the repository collection. Use [provider rules](../rules/providers.md) for project-specific relationships.

## Module ownership

Paths in each table are relative to the indicated directory.

### Syntax and scanning in `crates/syntax`

| Module | Responsibility |
| --- | --- |
| `native/scan.c` and `native/scan.h` | Locate annotation ranges and constructor payloads for both frontends |
| `src/captures.rs` | Extract lexical captures without exposing parser nodes to callers |
| `src/contract.rs` and `src/surface.rs` | Recognize contracts at Perl syntax nodes and preserve byte offsets in the parser buffer |
| `src/lexemes.rs` | Share contract lexemes between name resolution and highlighting within the confirmed annotation ranges |
| `src/lib.rs` | Tree-sitter document, typed access to nodes, syntax recovery, byte ranges, UTF-16 and incremental edits |
| `src/recover.rs` | Retry ambiguous extended regex comments and imported catch syntax at parser errors. Require a complete parse and preserve offsets for contract anchors and editor diagnostics |
| `src/scanner.rs` | Translate the C ABI to safe Rust operations and manage scanner buffers |

### Logic and types in `.`

| Module | Responsibility |
| --- | --- |
| `crates/logic/src/lib.rs` | First-order terms, positive clauses, bounded search and derivation replay |
| `crates/types/src/` | Value types, definitions, unions and three-way verdicts. instantiate.rs handles substitution and display.rs handles rendering |
| `crates/types/src/effects.rs` | Symbolic rows, substitution, union and inclusion under assumptions |
| `crates/types/src/subtype.rs` | Structural inclusion, scoped bounds and optional evidence for successful comparisons |

### Project and declarations in `crates/analysis/src`

| Module | Responsibility |
| --- | --- |
| `definitions.rs` | Embed the bundled model data for schema-specific consumers |
| `extension.rs` | Library exports, explicit imports and literal names |
| `index/` | Package and function indexing. contract.rs collects aliases and constructors, data.rs generates tagged families and their signatures |
| `index/generated.rs` | Index static builder declarations from definitions/builders.json separately from ordinary package functions |
| `index/hierarchy.rs` | Collect literal parents and MRO preferences, select an order and record reads of inherited and missing methods |
| `index/hierarchy/order.rs` | Compute depth-first and C3 linearizations independently and reject cycles or inconsistent precedence |
| `index/interfaces.rs` | Pair signatures with implementations by qualified name before the shared solver runs. Changes to either side trigger a fresh snapshot |
| `index/lookup.rs` | Record exact reads of qualified names, including failed lookups |
| `index/results.rs` | Represent finite argument evidence, call requirements and result paths without retaining syntax nodes or caller types |
| `ir/mod.rs` | Common executable instructions, operands and binding identities for a document |
| `ir/perl.rs` | Lower Perl postorder records and link complete bodies to source sites |
| `ir/source.rs` | Lower Tree-sitter expressions and retain source sites |
| `signature/` | Parse types, binders, propositions and effect expressions |
| `source.rs` and `workspace/load.rs` | Classify source paths for CLI and editor, load project trees and order providers |
| `workspace/dependencies.rs` | Maintain reverse edges for symbol and module readers |
| `workspace/inference.rs` | Schedule the fixed point and finalize reports |
| `workspace/interfaces/validate.rs` and `workspace/interfaces.rs` | Validate the declaration-only surface on the shared syntax tree and exclude invalid inputs before collecting rules |
| `workspace/mod.rs` | File collection, cross-file resolution, analysis snapshots and invalidation |
| `workspace/perl_path.rs` | Obtain Perl's directory search path, follow literal imports transitively and resolve installed interfaces after local declarations and open buffers |
| `workspace/providers.rs` | Resolve sibling declarations and literal imports for individual CLI files, loose editor buffers and the Perl filter. Only the filter reads installed Kataron-enabled Perl implementations |
| `workspace/update.rs` | Select affected files, refresh providers and decide when to rebuild |

### Checking and evidence in `crates/analysis/src`

| Module | Responsibility |
| --- | --- |
| `check/call/api.rs` | Apply external interface facts, track receiver classes and check conditions for narrowing results |
| `check/call/api/callbacks.rs` | Bind a known prefix of callback inputs at a registration site. The closure checker owns evaluation and effects |
| `check/call/api/catalog.rs` | Decode the bundled manifests in definitions/api once. Validate result kinds, class names and minimum arities |
| `check/call/api/fields.rs` | Identify field owners and apply branch evidence to reads and call projections |
| `check/call/arguments.rs` and `check/call/apply.rs` | Prepare argument projections and enforce signatures |
| `check/call/demands.rs` | Collect member and callback requirements, remap argument positions through wrappers and report validation failures |
| `check/call/dispatch.rs` | Track object class separately from structural storage |
| `check/call/fallback.rs` | Handle remaining Perl operations and report unresolved calls |
| `check/call/io.rs` | Model stream and file operations with IO effects |
| `check/call/mod.rs` | Schedule receiver lookup, argument evaluation, rule selection and application |
| `check/call/named.rs` | Named arguments in function and class calls |
| `check/call/projection.rs` | Track the origin of a result, resolve steps against already evaluated arguments and specialize the selected signature |
| `check/call/provider.rs` | Apply project rules before and after argument typing, merge emitted effects and publish the selected function signature |
| `check/call/resolve.rs` | Resolve methods, functions and callbacks and retain the selected declaration's call requirements |
| `check/call/special.rs` | Handle calls with their own evaluation contexts, including validation and pattern matching |
| `check/call/splice.rs` | Project removed values by context and update the residual array and aliases |
| `check/call/template.rs` | Project literal unpack layouts into scalar and list types. Read minimum lengths from flow analysis and bound tuple expansion |
| `check/constants.rs` | Resolve package constants in declaration order. Check closed expressions through ordinary operator inference |
| `check/effects.rs` | Body traces, effect propagation and call instantiation evidence |
| `check/expected.rs` | Contextual checking of fresh literals and invariant checks for existing references |
| `check/expr/` and `check/rules.rs` | Expression traversal, stores, container access and operator results |
| `check/field.rs` | Suggest unambiguous literal field edits without changing the type judgment. The LSP translates the byte span into a UTF-16 edit |
| `check/file.rs` | Traverse statements in source order, restore package scopes and publish indexed definitions |
| `check/flow/` | Scope, branch refinements, joins, return count and reachability |
| `check/flow/backedge.rs` | Preview resizing loops and widen changing element types at loop entry |
| `check/flow/caught.rs` | Give eval blocks and sort comparators independent returns while sharing lexical storage |
| `check/flow/length.rs` and `check/flow/reference.rs` | Refine array bounds, string lengths and reference kinds on conditional paths |
| `check/flow/relations.rs` and `check/flow/order.rs` | Track lexical dependencies and path-specific comparisons |
| `check/mod.rs` | Checker state, lexical bindings and type expectations |
| `check/patterns.rs` | Check patterns and exhaustiveness |
| `check/routine.rs` | Prepare captured bindings, bind parameters and summarize the body, including writes, call requirements, results and effects |
| `check/slices.rs` | Share selector traversal between slice reads and writes |
| `obligation.rs` | Source propositions, obligation collection and discharge after inference stabilizes |
| `rules/calls.rs` | Argument observations, type terms, signatures and results |
| `rules/mod.rs` | Manifest validation, project closure, aliases and proof obligations |
| `rules/project.rs` | Source observations and projection of generated bindings |
| `rules/source.rs` | Compile inline clauses into the same theory as provider manifests |

### Editor and emission in `crates/analysis/src`

| Module | Responsibility |
| --- | --- |
| `editor/fields.rs` | Resolve owner and field identities across declarations and uses |
| `editor/highlight/` | Combine the Perl grammar’s highlight captures with declaration identities, lexical scopes and contract lexemes. Produce disjoint source byte ranges |
| `runtime/emit.rs` and `runtime/schema.rs` | Lower contracts and local modules using resolved declarations and storage bounds |
| `runtime/emit/native.rs` | Select eligible signatures and emit private CV and lexical metadata |
| `runtime/filter.rs` | Select the requested checks and generate the rest of the compilation unit |
| `runtime/generate.rs` | Materialize scalar splices from trusted compile-time generators |
| `runtime/mod.rs` | Select eligible functions and export runtime proofs |
| `runtime/ops.rs` | Encode supported expressions as instruction sequences |
| `runtime/witness.rs` | Link resolved declarations to parameters and locals and check stores against their bounds |

### Tools and runtime in `.`

| Module | Responsibility |
| --- | --- |
| `Kataron.xs` | Load the Magic block hook and expose the native runtime API |
| `example/extension/Local/Validators.pm` | Delegate object validation to a checked Perl boundary |
| `lib/Kataron.pm` | Enable lexical syntax and choose opt-in checks |
| `lib/Kataron/Boundary.pm` | Match descriptors and enforce runtime contracts on stock Perl |
| `lib/Kataron/Checked.pm` | Validate import flags and exchange source with the checker subprocess |
| `lib/Kataron/Rules.pm` | Compile-time provider registration and JSON export |
| `lib/Kataron/Runtime.pm` | Install native plans and scalar attribute hooks |
| `lib/Kataron/Runtime/Descriptor.pm` | Compile fixed descriptors and manage branded scalar constructors |
| `lib/Kataron/Runtime/Scalar.pm` | Check writes to tied scalar slots through the shared boundary matcher |
| `lib/Kataron/RuntimeProof.pm` | Validate complete proof batches and source identity before dispatch to XS |
| `src/main.rs` and `src/cli/command.rs` | Provide the executable entry point, subcommand registry and help |
| `src/cli/options.rs` and `src/cli/report.rs` | Validate CLI modes, render reports and apply exit status policy |
| `src/cli` | Terminal diagnostics, project and source proof modes |
| `src/lsp/protocol.rs` and `src/lsp/session.rs` | Convert protocol locations and manage project updates, overlays and publication |
| `src/lsp/tokens.rs` | Advertise token kinds, clip ranges, split lines and encode UTF-16 deltas for the editor |
| `src/lsp` | Document updates and editor queries including proof hover |
| `tools/bench/corpus/lsp_wire.py` | Frame batch and interactive JSON-RPC exchanges for the corpus probes |
| `xs/keywords.h` | Handle lexical keywords and runtime declarations in the live Perl parser |
| `xs/magic/code.h` | [CODE Magic](../reference/magic.md) and per-CV argument and result checks. Apply matched optimizations at CHECK |
| `xs/magic/contracts.h` | Compiled type descriptors, generic bindings, nested validators and calls to the Perl matcher |
| `xs/magic/optree.h` and `lib/Kataron/Optree.pm` | Export structural OP children, fixed signature slots and PAD names at CHECK |
| `xs/magic/pads.h` | Bind lexical ordinals to PADNAME entries and bypass verified variable attributes |
| `xs/magic/proof.h` | Local identity checks and shared CV inspection helpers |
| `xs/magic/value.h` | ScalarValue propagation, mutation invalidation, scalar constructors and validators |
| `xs/magic/witness.h` | Compare Rust evidence with the finalized instructions without changing the CV |

## Data flow in scripts

- `crates/analysis/src/check/ambient.rs` supplies implicit storage and the scalar and list results of a stream read. A lexical binding wins over an ambient input. The syntax frontend reports the enclosing subroutine for implicit argument selection.
- `crates/analysis/src/check/captures.rs` projects supported literal regexes into positional slots. List assignment and flow guards consume the same description. A new match invalidates earlier numbered captures in its scope.
- `crates/analysis/src/check/arrays.rs` locates the operand of array dereferences for reads and mutations. The alias layer updates the underlying container. A hash's inferred element type summarizes writes across the body. Presence of a particular key is a separate flow fact.
- `crates/analysis/src/check/flow/nested.rs` reuses body analysis to propagate captured, initially undefined scalar types along visible sibling calls. The preview has its own report and a bounded work queue. A declaration cannot execute its body in the enclosing flow. Unresolved dispatch and external entry points still limit the analysis.
- `crates/analysis/src/check/call/library` handles value-dependent external calls after ordinary name resolution. Option writes and literal data shapes are independent of package lookup and editor presentation.

## Following one signature

The frontend extracts static binders, parameters, an optional result and premises from a header. The type parser separates definitions from call substitutions. A callback can capture outer variables. The call pass specializes the signature and records obligations. The final pass attaches evidence to the same report used by the CLI and LSP. The runtime descriptor builder consumes resolved types without reparsing their source spelling.

## Two inputs to one checker

The standalone CLI and LSP lower Tree-sitter expressions to instructions with ordered inputs. At CHECK, the native backend can also supply compiled function bodies. XS walks structural children of each eligible named sub, including both arms of a branch. It exports a postorder stream with operand counts and PAD identities. A fused arithmetic write and an explicit scalar store both become assignments. No frame values are read. To replay an exported operation stream, pass the versioned JSON to `kataron check --perl-ops FILE` alongside the original sources.

Rust reconstructs instructions from the stream and associates operands with exact source locations. It checks the file, qualified name, signature, declarations, attributes, operators and operand order before choosing an entire body. Matched lexicals use CV-local PAD indices in the flow environment. The same checker handles expression types, calls, refinements, joins and returns for both inputs. The runtime proof writer consumes that program and the final report. Installing an optimization still requires a separate match against the live executable ops.

The compiled subset includes required positional signatures, scalar declarations and writes, simple literals, anonymous arrays and hashes, multiple return operands, arithmetic, comparisons, `defined`, `length`, `uc`, direct calls within a package, conditional blocks, guards, ternaries and returns. Unsupported ops, ambiguous shadowing and mismatches such as constant folding fall back to source for the whole sub. Source-only constructs such as method calls and container access use syntax adapters. Saved source is still parsed for declarations, project rules, diagnostics, source alignment and fallback. This is not an OP-only file checker.

`Report.compiled` lists linked functions. With `--verbose`, the CLI prints these names on stderr with a `[Perl OP/PAD]` marker. See `tests/ir.rs` for parity checks against live Perl and for stale input cases.

## From a lexical declaration to a PAD slot

The checker records storage bounds in each file's `Report.storage`, keyed by the declaration's starting byte. Flow analysis tracks the current value type separately. A read or write points to its resolved definition. The proof encoder uses that location to select a parameter or local ordinal, so it can reuse the checker's binding and type decisions.

At CHECK, Perl validates the required fields of the complete response before dispatching individual functions. XS builds a temporary map between local ordinals and PAD offsets while inspecting each CV. Only a complete match allows installation. The CV retains a snapshot of the matched metadata. The temporary map is discarded before normal execution.

## Declaration boundary

Rust parses all source contracts, including those used by native execution. A temporary buffer masks annotation ranges without changing byte offsets. Tree-sitter verifies their positions and the editor retains the original text. Literal declarations go to the index. Only explicit materialization runs a trusted generator.

Both emitters use the same resolved signatures and descriptors. Native output contains private attributes that link a CV or lexical slot to generated metadata. The source checker rejects these attributes in user input. The XS block hook prepares eligible CVs during Perl compilation. At CHECK the runtime can install a verified witness. Complex signatures such as tuple returns and callback parameters use the shared Perl boundary.

## Reanalysis

The workspace collects declarations once. The solver checks all selected bodies, then schedules a changed definition and the files that read it. It retains lookups from intermediate rounds, including misses. After stabilization a final pass produces symbols, diagnostics, obligations and navigation links. CLI analysis, proof replay and editor updates use this same solver.

The update pass starts from the changed file. When the declarations are stable, it can first compare the new inferred interface with the previous one. A changed interface or a possible cycle requires a fresh solve over the transitive readers of old and new names. Module edges also reach consumers that only import types. The update discards obsolete reads before collecting new ones. Global inputs and ambiguous providers can require a full rebuild. See [design decisions](../decisions/analysis.md) and [verification](verification.md).

## Standalone execution and invalidation

The syntax frontend records annotation ranges alongside the Perl tree. The index resolves package names, constructor arities, conditional aliases and dictionary heads. Each use supplies fresh arguments. Generic dictionaries must match the complete requested type after substitution. A second candidate fails resolution. User-defined rules remain in source declarations or manifests.

The checker keeps storage contracts separate from current facts. A direct reference or alias shares its source origins. Branch joins retain possible origins. A write updates the affected slots and invalidates dependent facts. Unresolved calls invalidate escaped references. The analysis distinguishes tuple results from array references and selects the appropriate result for a recognized `wantarray` branch.

The emitter uses resolved types and original ranges to generate Perl. The descriptor builder and runtime matcher share the same vocabulary with the Perl fallback used by XS. A direct projection can reuse a checked parameter, including a generic or compound value. A forwarding function can reuse a result from a known local sub when the live code reference matches the checked definition and the result contract agrees. A changed callee takes the checked path. The XS proof installer independently checks live operations for attribute contracts.

Symbolic effect intersection and difference are decided pointwise, including a fresh label for all labels not mentioned in the query. The bounded search supports at most 14 independent effect variables and has a work budget. Exceeding either limit leaves the obligation unproved. Logical disjunction and implication are checked against scoped premises. Source replay reconstructs the same obligations and proof steps.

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

- `crates/analysis/src/index/objects.rs` projects literal imports and generated accessor locations from `definitions/objects.json`. The bundled provider models a single Mojo::Base parent and literal `has` declarations. Computed names stay unresolved. `crates/analysis/src/index/hierarchy.rs` searches each class in order, preferring a source method over a generated binding at the same level. A default value alone cannot justify a getter type.
- `crates/analysis/src/check/call/dispatch.rs` tracks fixed classes and the symbolic invocant independently of record storage. It instantiates a self return at the method caller. Ordinary calls propagate fixed results. This models the first argument convention within a Perl package. It cannot prove that every unannotated subroutine is used as a method.
- `crates/analysis/src/check/call/arguments.rs` collects value evidence before contextual typing of callback bodies. `crates/analysis/src/check/flow/callback.rs` records captured writes at closure creation and joins them at invocation or handoff. A callback may never execute. A concrete incompatible path survives an unknown return on another path. The model does not schedule asynchronous callbacks.
- `crates/analysis/src/check/flow/relations.rs` keys facts by declaration identity. The branch merge shares the set of bindings initialized on one edge. Definedness of one of these bindings can establish initialization of a companion only if that companion is definitely defined on the same edge. A later store invalidates dependent facts.
- `crates/analysis/src/editor/fields.rs` links field owners and corresponding nested projections from checked source locations. The LSP adapter converts results into UTF-16 positions, completions, hints and workspace edits. It never re-infers expression types.
