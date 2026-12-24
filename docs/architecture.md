# Architecture

The Rust library is the only static checker. The Perl distribution builds its own XS extension and uses core modules. Static analysis never imports the program it reads.

| Module | Responsibility |
| --- | --- |
| xs/code.h | [CODE Magic](magic.md) and per-CV argument and result checks. Apply matched optimizations at CHECK |
| xs/proof.h | Local identity checks and shared CV inspection helpers |
| xs/optree.h and lib/Kataron/Optree.pm | Export structural OP children, fixed signature slots and PAD names for the CHECK subprocess |
| xs/witness.h | Compare Rust evidence with the finalized instructions without changing the CV |
| xs/pads.h | Bind lexical ordinals to PADNAME entries and bypass verified variable attributes |
| xs/contracts.h | Compiled type descriptors, generic bindings, nested validators and calls to the Perl matcher |
| xs/value.h | ScalarValue propagation, mutation invalidation, scalar constructors and validators |
| Kataron.xs and lib/Kataron/Keyword.pm | Lexical declaration handling and dispatch to the Perl API |
| src/syntax/surface.rs | Normalize declaration operands for Tree-sitter and map byte boundaries back to the original file |
| src/rules/source.rs | Compile inline clauses into the same theory as provider manifests |
| src/syntax.rs | Tree-sitter document, typed access to nodes, syntax recovery, byte ranges, UTF-16 and incremental edits |
| src/ir/mod.rs | Common executable instructions, operands and binding identities for a document |
| src/ir/source.rs | Lower Tree-sitter expressions and retain source sites |
| src/ir/perl.rs | Lower Perl postorder records and link complete bodies to source sites |
| src/signature/ and lib/Kataron/Syntax.pm | Inline contracts and native descriptor parsing |
| src/types/ | Value types, definitions, unions and three-way verdicts. instantiate.rs handles substitution and display.rs handles rendering |
| src/index/ | Package and function indexing. declarations.rs collects aliases and constructors, data.rs generates tagged families and their signatures |
| src/extension.rs | Library exports, explicit imports and literal names |
| src/types/effects.rs | Symbolic rows, substitution, union and inclusion under assumptions |
| src/check/effects.rs | Body traces, effect propagation and call instantiation evidence |
| src/runtime/emit.rs and schema.rs | Lower contracts and local modules using resolved declarations and storage bounds |
| src/runtime/generate.rs | Materialize scalar splices from trusted compile-time generators |
| lib/Kataron/Boundary.pm | Match descriptors and enforce runtime contracts on stock Perl |
| src/workspace/dependencies.rs | Invalidate changed providers, consumers and their previous dependency edges |
| src/runtime/mod.rs | Select eligible functions and export runtime proofs |
| src/runtime/witness.rs | Link resolved declarations to parameters and locals and check stores against their bounds |
| src/runtime/ops.rs | Encode supported expressions as instruction sequences |
| src/subtype.rs | Structural inclusion, scoped bounds and optional evidence for successful comparisons |
| src/obligation.rs | Source propositions, obligation collection and discharge after inference stabilizes |
| lib/Kataron/Rules.pm | Compile-time registration, adapter source tracking and JSON export |
| src/rules/mod.rs | Manifest validation, project closure, aliases and proof obligations |
| src/rules/logic.rs | First-order terms, positive clauses, bounded search and derivation replay |
| src/rules/project.rs | Source observations and projection of generated bindings |
| src/rules/calls.rs | Argument observations, type terms, signatures and results |
| src/check/named.rs | Named arguments in function and class calls |
| src/check/mod.rs | Parameter environments, body results and effect bounds |
| src/check/expr.rs and rules.rs | Expression traversal, stores, container access and operator results |
| src/check/expected.rs | Contextual checking of fresh literals and invariant checks for existing references |
| src/check/flow.rs | Scope, branch refinements, joins, return count and reachability |
| src/check/call.rs and patterns.rs | Calls, instantiation, callbacks and exhaustiveness |
| src/workspace.rs | File collection, cross-file resolution, analysis snapshots and invalidation |
| src/bin/kataron-check | Terminal diagnostics, project and source proof modes |
| src/bin/kataron-lsp | Document updates and editor queries including proof hover |
| lib/Kataron.pm | Import options and exports |
| lib/Kataron/Attributes.pm | Install attribute handlers and check hook ownership |
| lib/Kataron/Compiler.pm | Source registration, CHECK scheduling and the CLI bridge |
| lib/Kataron/RuntimeProof.pm | Validate proof records, resolve their source files and dispatch to XS |
| lib/Kataron/Declarations.pm | Register type definitions and install nominal constructors and extractors |
| lib/Kataron/Template.pm | Simultaneous substitution for generic aliases and tagged payloads |
| lib/Kataron/Registry.pm and Library.pm | Per-package definitions, checked constructors and compile-time imports |
| lib/Kataron/Adapter.pm | Boolean predicates, throwing Moo validators and Mouse constraints |
| lib/Kataron/Runtime.pm and Data.pm | Value validators, subroutine wrappers, scalar stores and tagged values |

## Following one signature

The frontend extracts static binders, parameters, an optional result and premises from a header. The type parser separates definitions from call substitutions. A callback can capture outer variables. The call pass specializes the signature and records obligations. The final pass attaches evidence to the same report used by the CLI and LSP. The runtime descriptor builder consumes resolved types without reparsing their source spelling.

## Two inputs to one checker

The standalone CLI and LSP lower Tree-sitter expressions to instructions with ordered inputs. At CHECK, the native backend can also supply compiled function bodies. XS walks structural children of each eligible named sub, including both arms of a branch. It exports a postorder stream with operand counts and PAD identities. A fused arithmetic write and an explicit scalar store both become assignments. No frame values are read. The compiler passes the versioned JSON in a temporary file via `--perl-ops FILE` to the same checker process.

Rust reconstructs instructions from the stream and associates operands with exact source locations. It checks the file, qualified name, signature, declarations, attributes, operators and operand order before choosing an entire body. Matched lexicals use CV-local PAD indices in the flow environment. The same checker handles expression types, calls, refinements, joins and returns for both inputs. The runtime proof writer consumes that program and the final report. Installing an optimization still requires a separate match against the live executable ops.

The compiled subset includes required positional signatures, scalar declarations and writes, simple literals, anonymous arrays and hashes, multiple return operands, arithmetic, comparisons, `defined`, `length`, `uc`, direct calls within a package, conditional blocks, guards, ternaries and returns. Unsupported ops, ambiguous shadowing and mismatches such as constant folding fall back to source for the whole sub. Source-only constructs such as method calls and container access use syntax adapters. Saved source is still parsed for declarations, project rules, diagnostics, source alignment and fallback. This is not an OP-only file checker.

`Report.compiled` lists linked functions. With `--verbose`, the CLI prints these names on stderr with a `[Perl OP/PAD]` marker. See `tests/ir.rs` for parity checks against live Perl and for stale input cases.

## From a lexical declaration to a PAD slot

The checker records storage bounds in each file's `Report.storage`, keyed by the declaration's starting byte. Flow analysis tracks the current value type separately. A read or write points to its resolved definition. The proof encoder uses that location to select a parameter or local ordinal, so it can reuse the checker's binding and type decisions.

At CHECK, Perl validates the required fields of the complete response before dispatching individual functions. XS builds a temporary map between local ordinals and PAD offsets while inspecting each CV. Only a complete match allows installation. The CV retains a snapshot of the matched metadata. The temporary map is discarded before normal execution.

## Declaration boundary

The XS extension uses [wrap_keyword_plugin](https://perldoc.perl.org/perlapi#wrap_keyword_plugin) with lexical hints. It accepts declarations in statement position in any enabled lexical scope. The lexer reads a restricted operand and [parse_fullstmt](https://perldoc.perl.org/perlapi#parse_fullstmt) compiles a helper import immediately for static declarations. A scalar splice instead compiles a registration call executed by the enclosing block. Perl parses the predicate following `where` in a refinement. The hook delegates ordinary calls and hash keys to Perl. No source filter or application-wide text replacement runs in Perl. The keyword API is experimental. Rebuild and test against each supported interpreter.

The standalone frontend checks candidate ranges against statement boundaries and lexically scoped imports. It handles the development syntax by introducing literal operands in a private parser buffer. The editor retains original text and UTF-16 positions. Documents containing declarations are reparsed on edit. Changing an inline rule rebuilds the theory across the workspace. Explicit instances and rule names are trusted inputs, just like manifest entries.

## Reanalysis

The [project rules](rules.md) are immutable during analysis. Replacing them invalidates cached declarations and diagnostics. The index collects declarations before checking bodies. Inferred signatures and writes propagate with bounded iteration. A local change that preserves declarations and dependencies can replace one report. The dependency algorithm below covers changes that also affect consumers.

## Development policy

Keep a single current grammar. When syntax or APIs change, migrate implementations, examples, documentation and tests together. Test the behavior of current programs and the invariants of the current grammar. Remove superseded paths and fixtures, including tests whose sole purpose is to reject a previous spelling.

## Validation

Run `mise run test` or the explicit commands in the README. The Perl and Rust parsers share t/fixtures/types.json. Operator fixtures specify inputs and results independently of the parser. Rust integration tests start both binaries over real process boundaries and exercise CHECK, UTF-16 positions and stale changes. Perl tests cover scalar stores, result count, argument checks and constructor dispatch.

Sources include [Perl context](https://perldoc.perl.org/perldata#Context), [attributes](https://perldoc.perl.org/attributes), [Perl operators](https://perldoc.perl.org/perlop), the [Perl grammar](https://github.com/tree-sitter-perl/tree-sitter-perl) and the [language server protocol](https://microsoft.github.io/language-server-protocol/).

## Standalone execution and invalidation

The syntax frontend records annotation ranges alongside the Perl tree. The index resolves package names, constructor arities, conditional aliases and dictionary heads. Each use supplies fresh arguments. Generic dictionaries must match the complete requested type after substitution. A second candidate fails resolution. User-defined rules remain in source declarations or manifests.

The checker keeps storage contracts separate from current facts. A direct reference or alias shares its source origins. Branch joins retain possible origins. A write updates the affected slots and invalidates dependent facts. Unresolved calls invalidate escaped references. The analysis distinguishes tuple results from array references and selects the appropriate result for a recognized `wantarray` branch.

The emitter uses resolved types and original ranges to generate Perl. The descriptor builder and runtime matcher share the same vocabulary with the Perl fallback used by XS. A direct projection can reuse a checked parameter, including a generic or compound value. A forwarding function can reuse a result from a known local sub when the live code reference matches the checked definition and the result contract agrees. A changed callee takes the checked path. The XS proof installer independently checks live operations for attribute contracts.

An edit first attempts a local recheck. If signatures or call dependencies change, the workspace walks the connected component of both the old and new provider graphs. These graphs include unresolved reads so a new declaration can correct an earlier diagnostic. Global rules, compiled input and ambiguous definitions can trigger a complete rebuild.

Symbolic effect intersection and difference are decided pointwise, including a fresh label for all labels not mentioned in the query. The bounded search supports at most 14 independent effect variables and has a work budget. Exceeding either limit leaves the obligation unproved. Logical disjunction and implication are checked against scoped premises. Source replay reconstructs the same obligations and proof steps.
