# Module ownership

Use this index to locate a change. Paths are relative to the directory in each heading.
For package dependencies and the lifetime of an analysis, see [Architecture](architecture.md).
For a worked trace, see [入力から診断まで](data-flow-ja.md).

## Syntax and scanning in `src/syntax`

| Module | Responsibility |
| --- | --- |
| `native/scan.c` and `native/scan.h` | Locate annotation ranges and package declarations for both frontends |
| `src/captures.rs` | Extract lexical captures without exposing parser nodes to callers |
| `src/contract.rs` and `src/surface.rs` | Recognize contracts at Perl syntax nodes and preserve byte offsets in the parser buffer |
| `src/literal_rules.rs` | Collect literal terms with the base grammar without loading Perl or the semantic checker |
| `src/surface/policy.rs` | Interpret bootstrap facts and lexical imports for source recovery |
| `src/lexemes.rs` | Share contract lexemes between name resolution and highlighting within the confirmed annotation ranges |
| `src/lib.rs` | Tree-sitter document, typed access to nodes, syntax recovery, byte ranges, UTF-16 and incremental edits |
| `src/recover.rs` | Retry ambiguous extended regex comments and imported catch syntax at parser errors. Require a complete parse and preserve offsets for contract anchors and editor diagnostics |
| `src/scanner.rs` | Translate the C ABI to safe Rust operations and manage scanner buffers |

## Logic and types in `.`

| Module | Responsibility |
| --- | --- |
| `src/logic/src/lib.rs` | First-order terms, positive clauses, bounded search and derivation replay |
| `src/types/src/` | Value types, definitions, unions and three-way verdicts. `instantiate.rs` handles substitution and `display.rs` handles rendering |
| `src/types/src/reduction/builder.rs` | Validate register operands, parameter groups and captured environments before publishing a function |
| `src/types/src/reduction/mod.rs` | Apply checked functions with a shared budget across nested calls and type substitutions |
| `src/types/src/reduction/primitive.rs` and `src/types/src/reduction/template.rs` | Evaluate primitive operations and instantiate rule atoms without executing source text |
| `src/types/src/effects.rs` | Symbolic rows, substitution, union and inclusion under assumptions |
| `src/types/src/subtype.rs` | Structural inclusion, scoped bounds and optional evidence for successful comparisons |

## In-memory analysis and declarations in `src/analysis/src`

| Module | Responsibility |
| --- | --- |
| `index/scopes.rs` | Record lexical regions and binder identities for the report |
| `extension.rs` | Library exports, explicit imports and literal names |
| `index/bindings.rs` and `index/link.rs` | Bind static declarations and link executable routines in separate phases |
| `index/annotations.rs` | Resolve annotations in package and lexical binder scope, preserving implicit slots |
| `report.rs` | Provide read-only queries over diagnostics, symbols, storage and proofs |
| `index/` | Package and function indexing. `contract.rs` collects aliases, `classes.rs` binds package identities, `classes/layouts.rs` owns private representations, `classes/attributes.rs` reads fields and `classes/members.rs` merges member projections with provider results |
| `index/generated.rs` | Index static builder declarations from `ext/stdlib/Kataron/Provider/Declarations.pt` separately from ordinary package functions |
| `index/hierarchy.rs` | Collect literal parents and MRO preferences, select an order and record reads of inherited and missing methods |
| `index/hierarchy/order.rs` | Compute depth-first and C3 linearizations independently and reject cycles or inconsistent precedence |
| `index/interfaces.rs` | Pair signatures with implementations by qualified name before the shared solver runs. Changes to either side trigger a fresh snapshot |
| `index/lookup.rs` | Record exact reads of qualified names, including failed lookups |
| `index/results.rs` | Represent finite argument evidence, call requirements and result paths without retaining syntax nodes or caller types |
| `ir/mod.rs` | Common executable instructions, operands and binding identities for a document |
| `ir/perl.rs` | Lower Perl postorder records and link complete bodies to source sites |
| `ir/arguments.rs` | Interpret parameter consumption from lowered calls for indexing, constructor recognition and body analysis |
| `ir/source.rs` | Lower Tree-sitter expressions and retain source sites |
| `signature/contract/functions.rs` | Parse parameter groups, bind structural types and resolve constructors |
| `signature/contract/effects.rs` | Resolve effect atoms and use the common reducer for row expressions |
| `signature/contract/goals.rs` | Parse logical formulas into judgments. The checker discharges them later |
| `signature/` | Parse types, binders, propositions and effect expressions |
| `source.rs` | Classify source paths and expose shared literal and symbol operations |
| `workspace/checked.rs` | Provide scoped queries on solved programs without exposing the mutable index |
| `workspace/dependencies.rs` | Track shared and routine-local reads and traverse reverse dependencies |
| `workspace/inference.rs` | Schedule the fixed point and finalize reports |
| `extension/validate.rs` and `workspace/interfaces.rs` | Validate the declaration-only surface on the shared syntax tree and exclude invalid inputs before collecting rules |
| `workspace/bindings.rs` | Resolve type exports and the rule environment before linking |
| `workspace/mod.rs` | In-memory documents, cross-file resolution, analysis snapshots and invalidation |
| `workspace/update.rs` | Select affected files, refresh providers and decide when to rebuild |

## Checking and evidence in `src/analysis/src`

| Module | Responsibility |
| --- | --- |
| `prelude.rs` | Collect semantic clauses and provide nominal names before linking signatures |
| `signature/contract/reduction.rs` | Compile typed static expressions and check both branches |
| `application.rs` | Bind typed inputs to the shared static reducer and distinguish unavailable observations from errors |
| `stdlib/policy.rs` | Link operator declarations and event effects |
| `rules/operators.rs` | Check static operator applications against call evidence |
| `stdlib/layout.rs` | Parse counts, repeated groups and modifiers against the supplied alphabet |
| `stdlib/` | Lower the bundled Perl declarations and literal facts and rules to an immutable table |
| `stdlib/rules/plan.rs` | Check positions, input conventions and intermediate shapes before publishing a plan |
| `check/call/standard/edit.rs` and `check/call/standard/edit/implicit.rs` | Capture destinations and apply one sequence transfer to explicit arrays, implicit arrays or argument rows |
| `check/call/library.rs` and `check/call/external.rs` | Observe resolved receivers and evaluated arguments, preserve prototype binding and apply API contracts |
| `check/call/standard/pairs.rs` | Decode specification and destination pairs according to the supplied suffix table |
| `check/call/standard/steps.rs` | Apply the selected operations to per-call values, evidence and pending writes |
| `check/call/standard.rs` | Evaluate operands under the selected builtin contract and apply its result and effects |
| `check/cardinality.rs` | Relate list segments to argument positions and named options, then specialize the list result at calls |
| `check/call/api.rs` | Apply external interface facts, track receiver classes and check conditions for narrowing results |
| `check/call/api/callbacks.rs` | Bind a known prefix of callback inputs at a registration site. The closure checker owns evaluation and effects |
| `check/call/api/fields.rs` | Identify field owners and apply branch evidence to reads and call projections |
| `check/call/arguments.rs` and `check/call/apply.rs` | Prepare argument projections and enforce signatures |
| `check/call/demands.rs` | Collect member and callback requirements, remap argument positions through wrappers and report validation failures |
| `check/call/dispatch.rs` | Track object class separately from structural storage |
| `check/call/fallback.rs` | Handle remaining Perl operations and report unresolved calls |
| `check/call/library.rs` | Apply linked contracts to evaluated arguments. Literal JSON projection lives in `stdlib/json.rs` |
| `check/call/locations.rs` | Capture locations, apply output writes and record success evidence |
| `check/call/mod.rs` | Schedule receiver lookup, argument evaluation, rule selection and application |
| `check/call/named.rs` | Named arguments in function and class calls |
| `check/call/projection.rs` | Track the origin of a result, resolve steps against already evaluated arguments and specialize the selected signature |
| `check/call/provider.rs` | Apply project rules before and after argument typing, merge emitted effects and publish the selected function signature |
| `check/call/resolve.rs` | Resolve methods, functions and callbacks and retain the selected declaration's call requirements |
| `check/call/special.rs` | Handle calls with their own evaluation contexts, including validation and pattern matching |
| `stdlib/layout/project.rs` | Project output slots from layout fields and byte evidence with a bounded expansion |
| `check/constants.rs` | Resolve package constants in declaration order. Check closed expressions through ordinary operator inference |
| `check/effects.rs` | Body traces, effect propagation and call instantiation evidence |
| `check/expected.rs` | Contextual checking of fresh literals and invariant checks for existing references |
| `check/expr/` | Expression traversal, stores, container access and operand evidence |
| `stdlib/policy/operator.rs` | Validate typed observations and reduce unary and binary results and operand constraints |
| `check/field.rs` | Suggest unambiguous literal field edits without changing the type judgment. The LSP translates the byte span into a UTF-16 edit |
| `check/file.rs` | Traverse statements in source order, restore package scopes and publish indexed definitions |
| `check/lists.rs` | Evaluate sequences and project values by Perl context |
| `check/unpack.rs` | Consume the fixed prefix and the open tail, pad scalar slots and bind list assignments |
| `check/aggregate.rs` | Resolve subscript roots, field contracts, reads and probes |
| `check/flow/alias.rs` | Track reference copies, rebindings, storage bounds and escapes |
| `check/flow/destination.rs` | Capture storage paths and bounds, follow shared prefixes and publish array and record writes |
| `check/flow/backedge.rs` and `check/flow/iteration.rs` | Separate initialization from repeated transfers, join record aliases and distinguish loop exits |
| `check/flow/store.rs` | Select affected slots and distinguish possible from definite writes before changing evidence |
| `check/flow/path.rs` | Resolve nested keys once and rebuild each target from its own fields |
| `check/flow/records.rs` | Represent presence separately from present values. Check all known field contracts |
| `check/record_reads.rs` and `check/call/records.rs` | Summarize guarded reads in the callee and specialize them at a call |
| `check/flow/` | Scope, branch refinements, joins, return count and reachability |
| `check/flow/mutation.rs` | Invalidate scalar evidence, distinguish rebinding from mutation and publish writes to captured slots |
| `check/flow/backedge.rs` | Preview resizing loops and widen changing element types at loop entry |
| `ir/iteration.rs` and `index/classes/initialization/loops.rs` | Share lexical loop structure and separate normal, next, redo and last paths for construction |
| `check/flow/caught.rs` | Give eval blocks and sort comparators independent returns while sharing lexical storage |
| `check/flow/length.rs` and `check/flow/reference.rs` | Refine array bounds, string lengths and reference kinds on conditional paths |
| `check/flow/relations.rs` and `check/flow/order.rs` | Track lexical dependencies and path-specific comparisons |
| `check/mod.rs` | File-level dependencies, lexical bindings and the current inference frame |
| `check/body.rs` | Define what a subroutine, closure or shared block inherits and what can escape. Separate parameter evidence, flow facts, callbacks, predicates and expression identities |
| `check/results.rs` | Join reachable returns, preserve common projections and separate scalar and list exits |
| `check/patterns.rs` | Check patterns and exhaustiveness |
| `check/routine.rs` | Prepare captured bindings, bind parameters and summarize the body, including writes, call requirements, results and effects |
| `check/slices.rs` | Share selector traversal between slice reads and writes |
| `obligation/atomic.rs` | Shared atomic judgments and their evidence |
| `obligation/replay.rs` | Check submitted branches, premise scopes and child ranges |
| `obligation.rs` | Source propositions, obligation collection and discharge after inference stabilizes |
| `rules/calls.rs` | Argument observations, type terms, signatures and results |
| `rules/mod.rs` | Manifest validation, project closure, aliases and proof obligations |
| `rules/modules.rs` | Link static rules, goals and explicitly selected providers |
| `rules/theory.rs` | Project imported proof predicates into package environments and record dependencies on premises |
| `rules/project.rs` | Source observations and projection of generated bindings |
| `rules/source.rs` | Compile inline and provider clauses into the same theory |

## Input and output packages in `src/`

| Module | Responsibility |
| --- | --- |
| `project/src/load.rs` | Read a source or a recursive directory tree |
| `project/src/imports.rs` | Read import names and literal search roots. Compare revisions without performing I/O |
| `project/src/perl_path.rs` | Resolve installed interfaces after local declarations and unsaved buffers. Track each selected file and earlier lookup misses |
| `project/src/providers.rs` | Find siblings and local imports. Only the Perl filter follows installed Kataron-enabled implementations |
| `project/src/rules.rs` | Read bounded files for the shared rule parser and replay verifier |
| `lsp/src/session/buffers.rs` | Validate the version and apply each UTF-16 edit to a private draft |
| `lsp/src/session/sources.rs` | Commit a validated revision, restore closed files and overlay edits before resolving providers |
| `lsp/src/session/mod.rs` | Select the analysis update and coordinate publication |
| `lsp/src/session/diagnostics.rs` | Encode reports and publish or clear project errors independently of watcher registration |
| `lsp/src/session/watches.rs` | Translate provider dependencies into client file registrations and release obsolete registrations |
| `analysis/src/stdlib/catalog/lookup.rs` | Expose read-only queries over linked provider tables |
| `analysis/src/stdlib/providers.rs` | Link class conventions, option vocabularies and generated members |
| `analysis/src/stdlib/environment.rs` | Link ambient variable and expression contracts |
| `analysis/src/ir/adapter.rs` | Validate the shared OP/PAD reader and evidence writer vocabulary |
| `analysis/src/stdlib/api.rs` | Check API observations and write projections against signatures, then bind functions, prototypes, methods and fallbacks |
| `analysis/src/stdlib/projection.rs` | Check static functions against the classification of each available observation |
| `analysis/src/stdlib/catalog.rs` and `models/src/providers.rs` | Keep linked API contracts separate from class declaration shapes |
| `editor/src/inspect.rs` and `editor/src/completion.rs` | Select signatures, explanations, hints and completion candidates |
| `editor/src/navigation.rs` | Resolve bindings and validate all rename targets before returning edits |
| `editor/src/fields.rs` | Resolve owner and field identities across declarations and uses |
| `editor/src/highlight/` | Combine the Perl grammar’s highlight captures with declaration identities, lexical scopes and contract lexemes. Produce disjoint source byte ranges |
| `emit/src/emit.rs` | Validate the analysis and walk a compilation unit in source order |
| `emit/src/edits.rs` | Apply byte-based edits for the emitter and generator, ordering closers, statement setup and openers at shared offsets |
| `emit/src/emit/bundle.rs` | Assemble local module loading, standalone runtime sources and proof metadata |
| `emit/src/emit/subroutine.rs` | Select a calling convention and emit entry checks, including projection and forwarding optimizations |
| `emit/src/emit/returns.rs` | Guard explicit returns and fallthrough values inside the original Perl frame. Nested functions, eval blocks and sort comparators own their exits |
| `emit/src/emit/assignment.rs` | Check declaration and assignment boundaries using analyzed storage types |
| `emit/src/emit/terms.rs` | Emit checked dictionaries, predicates and validation calls. Erase static type computations |
| `emit/src/schema.rs` | Project resolved types into the generated wire format |
| `emit/src/emit/native.rs` | Select eligible signatures and emit private CV and lexical metadata |
| `emit/src/filter.rs` | Select the requested checks and generate the rest of the compilation unit |
| `emit/src/generate.rs` | Materialize scalar splices from trusted compile-time generators |
| `emit/src/lib.rs` | Select eligible functions and export runtime proofs |
| `emit/src/ops.rs` | Encode supported expressions as instruction sequences |
| `emit/src/witness.rs` | Link resolved declarations to parameters and locals and check stores against their bounds |

## Tools and runtime in `.`

| Module | Responsibility |
| --- | --- |
| `perl/Kataron.xs` | Register the syntax plugin and optional Magic block hook |
| `perl/xs/source.xsi` and `perl/xs/source.h` | Pause the byte stream at candidate data markers and replay the accepted source one line at a time |
| `perl/xs/magic.xsi` | Bind Perl calls to the optional Magic v2 implementation |
| `example/extension/Local/Validators.pm` | Delegate object validation to a checked Perl boundary |
| `perl/lib/Kataron.pm` | Enable lexical syntax and choose opt-in checks |
| `perl/lib/Kataron/Boundary.pm` | Enforce call, callback and result contracts and dispatch by package |
| `perl/lib/Kataron/Boundary/Matcher.pm` | Match descriptors, committing generic and row bindings only after success |
| `perl/lib/Kataron/Boundary/Value.pm` | Classify Perl values and test primitive types |
| `perl/lib/Kataron/Checked.pm` | Choose import mode and coordinate source capture and replacement |
| `perl/lib/Kataron/Compiler.pm` | Own the compiler process, byte streams and exit protocol |

| `perl/lib/Kataron/Runtime.pm` | Enable lexical runtime hints and expose the emitter entry points |
| `perl/lib/Kataron/Runtime/Plans.pm` | Consume pending plans from lexical compilation hints and attach each CV plan once |
| `perl/lib/Kataron/Runtime/Boundary.pm` | Adapt the common matcher to native brands, categories and constructors |
| `perl/lib/Kataron/Runtime/Registry.pm` | Track live CV names and weak references to package hooks and constructors per interpreter |
| `perl/lib/Kataron/Runtime/Attributes.pm` | Install package attribute hooks, preserving existing handlers |
| `perl/lib/Kataron/Runtime/Descriptor.pm` | Compile fixed descriptors for native matching |
| `perl/lib/Kataron/Runtime/Variants.pm` | Register explicit branded scalar constructors |
| `perl/lib/Kataron/Runtime/Scalar.pm` | Check writes to tied scalar slots through the shared boundary matcher |
| `perl/lib/Kataron/Runtime/Proof.pm` | Check source identity and hook ownership before dispatch to XS |
| `perl/lib/Kataron/Runtime/Proof/Response.pm` | Decode and validate the entire proof batch before any installation |
| `src/main.rs` and `src/cli/command.rs` | Provide the executable entry point, subcommand registry and help |
| `src/cli/inputs.rs` | Prepare ordered project inputs and separate project proof replay from source analysis |
| `src/cli/options.rs` and `src/cli/report.rs` | Validate CLI modes, render reports and apply exit status policy |
| `src/cli/filter.rs` | Validate the private Perl byte-stream protocol and load providers |
| `src/cli/execute.rs` | Start the requested Perl interpreter for execution or materialization |
| `src/cli` | Terminal diagnostics, project and source proof modes |
| `src/lsp/src/protocol.rs` and `src/lsp/src/session/` | Convert protocol locations. The session coordinates versioned buffers, source discovery and diagnostic publication in separate modules |
| `src/lsp/src/tokens.rs` | Advertise token kinds, clip ranges, split lines and encode UTF-16 deltas for the editor |
| `src/lsp` | Document updates and editor queries including proof hover |
| `tools/lib/Kataron/Dev/LSP.pm` | Frame batch and interactive JSON-RPC exchanges for the corpus probes |
| `perl/xs/keywords.h` | Handle lexical keywords and runtime declarations in the live Perl parser |
| `perl/xs/magic/code.h` | [CODE Magic](../reference/magic.md) and per-CV argument and result checks. Apply matched optimizations at CHECK |
| `perl/xs/magic/contracts.h` | Compiled type descriptors, generic bindings, nested validators and calls to the Perl matcher |
| `perl/xs/magic/optree.h` and `perl/lib/Kataron/Runtime/Optree.pm` | Export structural OP children, fixed signature slots and PAD names at CHECK |
| `perl/xs/magic/pads.h` | Bind lexical ordinals to PADNAME entries and bypass verified variable attributes |
| `perl/xs/magic/proof.h` | Local identity checks and shared CV inspection helpers |
| `perl/xs/magic/value.h` | ScalarValue propagation, mutation invalidation, scalar constructors and validators |
| `perl/xs/magic/witness.h` | Compare Rust evidence with the finalized instructions without changing the CV |
