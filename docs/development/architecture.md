# Architecture

The Rust library is the only static checker. The Perl distribution links the shared C scanner into a small XS extension. The Rust library builds that scanner independently through Cargo. The extension has no Rust dependency. Static analysis never imports the program it reads.

| Module | Responsibility |
| --- | --- |
| src/source.rs and src/workspace/load.rs | Classify source paths for CLI and editor, load project trees and order providers |
| src/workspace/providers.rs | Resolve sibling declarations and literal imports for individual CLI files, loose editor buffers and the Perl filter. Only the filter reads installed Kataron-enabled Perl implementations |
| src/workspace/perl_path.rs | Obtain Perl's directory search path, follow literal imports transitively and resolve installed interfaces after local declarations and open buffers |
| src/syntax/interface.rs and src/workspace/interfaces.rs | Validate the declaration-only surface on the shared syntax tree and exclude invalid inputs before collecting rules |
| src/index/interfaces.rs | Pair signatures with implementations by qualified name before the shared solver runs. Changes to either side trigger a fresh snapshot |
| syntax/scan.c and scan.h | Locate annotation ranges and constructor payloads for both frontends |
| xs/keywords.h | Handle lexical keywords and runtime declarations in the live Perl parser |
| xs/code.h | [CODE Magic](../reference/magic.md) and per-CV argument and result checks. Apply matched optimizations at CHECK |
| xs/proof.h | Local identity checks and shared CV inspection helpers |
| xs/optree.h and lib/Kataron/Optree.pm | Export structural OP children, fixed signature slots and PAD names at CHECK |
| xs/witness.h | Compare Rust evidence with the finalized instructions without changing the CV |
| xs/pads.h | Bind lexical ordinals to PADNAME entries and bypass verified variable attributes |
| xs/contracts.h | Compiled type descriptors, generic bindings, nested validators and calls to the Perl matcher |
| xs/value.h | ScalarValue propagation, mutation invalidation, scalar constructors and validators |
| Kataron.xs | Load the Magic block hook and expose the native runtime API |
| src/syntax/contract.rs and surface.rs | Recognize contracts at Perl syntax nodes and preserve byte offsets in the parser buffer |
| src/syntax/lexemes.rs | Share contract lexemes between name resolution and highlighting within the confirmed annotation ranges |
| src/syntax/highlight/ | Combine the Perl grammar’s highlight captures with declaration identities, lexical scopes and contract lexemes. Produce disjoint source byte ranges |
| src/bin/kataron-lsp/tokens.rs | Advertise token kinds, clip ranges, split lines and encode UTF-16 deltas for the editor |
| src/syntax/recover.rs | Retry ambiguous extended regex comments and imported catch syntax at parser errors. Require a complete parse and preserve offsets for contract anchors and editor diagnostics |
| src/check/constants.rs | Resolve package constants in declaration order. Check closed expressions through ordinary operator inference |
| src/check/field.rs | Suggest unambiguous literal field edits without changing the type judgment. The LSP translates the byte span into a UTF-16 edit |
| src/check/call/template.rs | Project literal unpack layouts into scalar and list types. Read minimum lengths from flow analysis and bound tuple expansion |
| src/rules/source.rs | Compile inline clauses into the same theory as provider manifests |
| src/syntax.rs | Tree-sitter document, typed access to nodes, syntax recovery, byte ranges, UTF-16 and incremental edits |
| src/ir/mod.rs | Common executable instructions, operands and binding identities for a document |
| src/ir/source.rs | Lower Tree-sitter expressions and retain source sites |
| src/ir/perl.rs | Lower Perl postorder records and link complete bodies to source sites |
| src/signature/ | Parse types, binders, propositions and effect expressions |
| src/types/ | Value types, definitions, unions and three-way verdicts. instantiate.rs handles substitution and display.rs handles rendering |
| src/index/ | Package and function indexing. contract.rs collects aliases and constructors, data.rs generates tagged families and their signatures |
| src/extension.rs | Library exports, explicit imports and literal names |
| src/types/effects.rs | Symbolic rows, substitution, union and inclusion under assumptions |
| src/check/effects.rs | Body traces, effect propagation and call instantiation evidence |
| src/runtime/emit.rs and schema.rs | Lower contracts and local modules using resolved declarations and storage bounds |
| src/runtime/generate.rs | Materialize scalar splices from trusted compile-time generators |
| lib/Kataron/Boundary.pm | Match descriptors and enforce runtime contracts on stock Perl |
| src/index/lookup.rs | Record exact reads of qualified names, including failed lookups |
| src/index/hierarchy.rs | Collect literal parents and MRO preferences, select an order and record reads of inherited and missing methods |
| src/index/hierarchy/order.rs | Compute depth-first and C3 linearizations independently and reject cycles or inconsistent precedence |
| src/index/generated.rs | Index static builder declarations from definitions/builders.json separately from ordinary package functions |
| src/check/call/api/catalog.rs | Decode the bundled manifests in definitions/api once. Validate result kinds, class names and minimum arities |
| src/check/call/api/callbacks.rs | Bind a known prefix of callback inputs at a registration site. The closure checker owns evaluation and effects |
| src/check/call/api/fields.rs | Identify field owners and apply branch evidence to reads and call projections |
| src/check/call/api.rs | Apply external interface facts, track receiver classes and check conditions for narrowing results |
| src/check/call/mod.rs | Schedule receiver lookup, argument evaluation, rule selection and application |
| src/check/call/special.rs | Handle calls with their own evaluation contexts, including validation and pattern matching |
| src/check/call/resolve.rs | Resolve methods, functions and callbacks and retain the selected declaration's call requirements |
| src/check/call/provider.rs | Apply project rules before and after argument typing, merge emitted effects and publish the selected function signature |
| src/check/call/fallback.rs | Handle remaining Perl operations and report unresolved calls |
| src/index/results.rs | Represent finite argument evidence, call requirements and result paths without retaining syntax nodes or caller types |
| src/check/call/demands.rs | Collect member and callback requirements, remap argument positions through wrappers and report validation failures |
| src/check/call/projection.rs | Track the origin of a result, resolve steps against already evaluated arguments and specialize the selected signature |
| src/workspace/dependencies.rs | Maintain reverse edges for symbol and module readers |
| src/workspace/inference.rs | Schedule the fixed point and finalize reports |
| src/workspace/update.rs | Select affected files, refresh providers and decide when to rebuild |
| src/check/call/dispatch.rs | Track object class separately from structural storage |
| src/check/call/arguments.rs and apply.rs | Prepare argument projections and enforce signatures |
| src/check/call/splice.rs | Project removed values by context and update the residual array and aliases |
| src/check/slices.rs | Share selector traversal between slice reads and writes |
| src/check/flow/backedge.rs | Preview resizing loops and widen changing element types at loop entry |
| src/check/flow/caught.rs | Give eval blocks and sort comparators independent returns while sharing lexical storage |
| src/check/flow/length.rs and reference.rs | Refine array bounds, string lengths and reference kinds on conditional paths |
| src/check/call/io.rs | Model stream and file operations with IO effects |
| src/check/flow/relations.rs and order.rs | Track lexical dependencies and path-specific comparisons |
| src/runtime/mod.rs | Select eligible functions and export runtime proofs |
| src/runtime/witness.rs | Link resolved declarations to parameters and locals and check stores against their bounds |
| src/runtime/ops.rs | Encode supported expressions as instruction sequences |
| src/subtype.rs | Structural inclusion, scoped bounds and optional evidence for successful comparisons |
| src/obligation.rs | Source propositions, obligation collection and discharge after inference stabilizes |
| lib/Kataron/Rules.pm | Compile-time provider registration and JSON export |
| src/rules/mod.rs | Manifest validation, project closure, aliases and proof obligations |
| src/rules/logic.rs | First-order terms, positive clauses, bounded search and derivation replay |
| src/rules/project.rs | Source observations and projection of generated bindings |
| src/rules/calls.rs | Argument observations, type terms, signatures and results |
| src/check/call/named.rs | Named arguments in function and class calls |
| src/check/mod.rs | Checker state, lexical bindings and type expectations |
| src/check/file.rs | Traverse statements in source order, restore package scopes and publish indexed definitions |
| src/check/routine.rs | Prepare captured bindings, bind parameters and summarize the body, including writes, call requirements, results and effects |
| src/check/expr/ and src/check/rules.rs | Expression traversal, stores, container access and operator results |
| src/check/expected.rs | Contextual checking of fresh literals and invariant checks for existing references |
| src/check/flow/ | Scope, branch refinements, joins, return count and reachability |
| src/check/patterns.rs | Check patterns and exhaustiveness |
| src/workspace/mod.rs | File collection, cross-file resolution, analysis snapshots and invalidation |
| src/bin/kataron-check | Terminal diagnostics, project and source proof modes |
| src/bin/kataron-lsp | Document updates and editor queries including proof hover |
| lib/Kataron.pm | Enable lexical syntax and choose opt-in checks |
| lib/Kataron/Checked.pm and src/runtime/filter.rs | Pass the remaining compilation unit to the existing checker for explicit flags |
| src/runtime/emit/native.rs | Select eligible signatures and emit private CV and lexical metadata |
| lib/Kataron/Runtime.pm | Install native plans, scalar guards and tagged scalar constructors |
| lib/Kataron/RuntimeProof.pm | Validate complete proof batches and source identity before dispatch to XS |
| example/extension/Local/Validators.pm | Delegate object validation to a checked Perl boundary |

## Data flow in scripts

- `check/ambient.rs` supplies implicit storage and the scalar and list results of a stream read. A lexical binding wins over an ambient input. The syntax frontend reports the enclosing subroutine for implicit argument selection.
- `check/captures.rs` projects supported literal regexes into positional slots. List assignment and flow guards consume the same description. A new match invalidates earlier numbered captures in its scope.
- `check/arrays.rs` locates the operand of array dereferences for reads and mutations. The alias layer updates the underlying container. A hash's inferred element type summarizes writes across the body. Presence of a particular key is a separate flow fact.
- `check/flow/nested.rs` reuses body analysis to propagate captured, initially undefined scalar types along visible sibling calls. The preview has its own report and a bounded work queue. A declaration cannot execute its body in the enclosing flow. Unresolved dispatch and external entry points still limit the analysis.
- `check/call/library` handles value-dependent external calls after ordinary name resolution. Option writes and literal data shapes are independent of package lookup and editor presentation.

## Following one signature

The frontend extracts static binders, parameters, an optional result and premises from a header. The type parser separates definitions from call substitutions. A callback can capture outer variables. The call pass specializes the signature and records obligations. The final pass attaches evidence to the same report used by the CLI and LSP. The runtime descriptor builder consumes resolved types without reparsing their source spelling.

## Two inputs to one checker

The standalone CLI and LSP lower Tree-sitter expressions to instructions with ordered inputs. At CHECK, the native backend can also supply compiled function bodies. XS walks structural children of each eligible named sub, including both arms of a branch. It exports a postorder stream with operand counts and PAD identities. A fused arithmetic write and an explicit scalar store both become assignments. No frame values are read. To replay an exported operation stream, pass the versioned JSON to `kataron-check --perl-ops FILE` alongside the original sources.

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

- `src/index/objects.rs` projects literal imports and generated accessor locations from `definitions/objects.json`. The bundled provider models a single Mojo::Base parent and literal `has` declarations. Computed names stay unresolved. `src/index/hierarchy.rs` searches each class in order, preferring a source method over a generated binding at the same level. A default value alone cannot justify a getter type.
- `src/check/call/dispatch.rs` tracks fixed classes and the symbolic invocant independently of record storage. It instantiates a self return at the method caller. Ordinary calls propagate fixed results. This models the first argument convention within a Perl package. It cannot prove that every unannotated subroutine is used as a method.
- `src/check/call/arguments.rs` collects value evidence before contextual typing of callback bodies. `src/check/flow/callback.rs` records captured writes at closure creation and joins them at invocation or handoff. A callback may never execute. A concrete incompatible path survives an unknown return on another path. The model does not schedule asynchronous callbacks.
- `src/check/flow/relations.rs` keys facts by declaration identity. The branch merge shares the set of bindings initialized on one edge. Definedness of one of these bindings can establish initialization of a companion only if that companion is definitely defined on the same edge. A later store invalidates dependent facts.
- `src/syntax/fields.rs` links field owners and corresponding nested projections from checked source locations. The LSP adapter converts results into UTF-16 positions, completions, hints and workspace edits. It never re-infers expression types.
