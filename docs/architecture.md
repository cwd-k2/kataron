# Architecture

The Rust library is the only static checker. The Perl distribution builds its own XS extension and uses core modules. Static analysis never imports the program it reads.

| Module | Responsibility |
| --- | --- |
| xs/code.h | [CODE Magic](magic.md) and per-CV argument and result checks. Apply matched optimizations at CHECK |
| xs/proof.h | Local identity checks and shared CV inspection helpers |
| xs/witness.h | Compare Rust evidence with the finalized instructions without changing the CV |
| xs/pads.h | Bind lexical ordinals to PADNAME entries and bypass verified variable attributes |
| xs/contracts.h | Compiled type descriptors, generic bindings, nested validators and calls to the Perl matcher |
| xs/value.h | ScalarValue propagation, mutation invalidation, scalar constructors and validators |
| Kataron.xs and lib/Kataron/Keyword.pm | Lexical declaration handling and dispatch to the Perl API |
| src/syntax/surface.rs | Normalize declaration operands for Tree-sitter and map byte boundaries back to the original file |
| src/rules/source.rs | Compile inline clauses into the same theory as provider manifests |
| src/syntax.rs | Tree-sitter document, typed access to nodes, syntax recovery, byte ranges, UTF-16 and incremental edits |
| src/signature/ and lib/Kataron/Syntax.pm | Static and runtime parsers for :T and declaration strings, tested against a common corpus |
| src/types/ | Value types, definitions, unions and three-way verdicts. instantiate.rs handles substitution and display.rs handles rendering |
| src/index/ | Package and function indexing. declarations.rs collects aliases and constructors, data.rs generates tagged families and their signatures |
| src/extension.rs | Library exports, explicit imports and literal names |
| src/types/effects.rs | Symbolic rows, substitution, union and inclusion under assumptions |
| src/check/effects.rs | Body traces, effect propagation and call instantiation evidence |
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

The Perl compiler delivers the text of `:T` to the package attribute hook. With `-runtime`, the Perl parser turns this into validators. The Rust analyzer reads the same text from the syntax tree. It separates named definitions from per-call substitutions. Input positions introduce variables and the result and requirements reuse them. A callback keeps its enclosing variables. The call pass specializes the signature, checks the arguments and records obligations. The final pass attaches evidence to the same report used by the CLI and LSP.

## From a lexical declaration to a PAD slot

The checker records storage bounds in each file's `Report.storage`, keyed by the declaration's starting byte. Flow analysis tracks the current value type separately. A read or write points to its resolved definition. The proof encoder uses that location to select a parameter or local ordinal, so it can reuse the checker's binding and type decisions.

At CHECK, Perl validates the required fields of the complete response before dispatching individual functions. XS builds a temporary map between local ordinals and PAD offsets while inspecting each CV. Only a complete match allows installation. The CV retains a snapshot of the matched metadata. The temporary map is discarded before normal execution.

## Declaration boundary

The XS extension uses [wrap_keyword_plugin](https://perldoc.perl.org/perlapi#wrap_keyword_plugin) with lexical hints. It accepts declarations in statement position in any enabled lexical scope. The lexer reads a restricted operand and [parse_fullstmt](https://perldoc.perl.org/perlapi#parse_fullstmt) compiles a helper import immediately for static declarations. A scalar splice instead compiles a registration call executed by the enclosing block. Perl parses the predicate following `where` in a refinement. The hook delegates ordinary calls and hash keys to Perl. No source filter or application-wide text replacement runs in Perl. The keyword API is experimental. Rebuild and test against each supported interpreter.

The standalone frontend checks candidate ranges against statement boundaries and lexically scoped imports. It handles the development syntax by introducing literal operands in a private parser buffer. The editor retains original text and UTF-16 positions. Documents containing declarations are reparsed on edit. Changing an inline rule rebuilds the theory across the workspace. Explicit instances and rule names are trusted inputs, just like manifest entries.

## Reanalysis

The [project rules](rules.md) are immutable during analysis. See [compilation and inference phases](phases.md) for the order of evaluation. Replacing them invalidates all cached declarations and diagnostics. The library pass reads self-contained type libraries first. An edit to a library rebuilds the snapshot, including its consumers. The initial declaration pass collects declarations before checking bodies. Inferred results and effects are propagated with a bounded iteration. Each edit updates the syntax tree. When file declarations and resolved exports including definition locations are unchanged, only that file's report is replaced. Other changes rebuild the workspace snapshot. Function bodies are the source of return and effect constraints. Symbol locations identify declarations independently of spelling.

The parser adapter currently exposes nodes to the expression walker. Type relations and operator rules do not depend on Tree-sitter. The CLI and editor share these rules, source ranges and diagnostic codes. A separate execution of Perl to reconstruct an OP tree is unnecessary.

## Development policy

Keep a single current grammar. When syntax or APIs change, migrate implementations, examples, documentation and tests together. Test the behavior of current programs and the invariants of the current grammar. Remove superseded paths and fixtures, including tests whose sole purpose is to reject a previous spelling.

## Validation

Run `mise run test` or the explicit commands in the README. The Perl and Rust parsers share t/fixtures/types.json. Operator fixtures specify inputs and results independently of the parser. Rust integration tests start both binaries over real process boundaries and exercise CHECK, UTF-16 positions and stale changes. Perl tests cover scalar stores, result count, argument checks and constructor dispatch.

Sources include [Perl context](https://perldoc.perl.org/perldata#Context), [attributes](https://perldoc.perl.org/attributes), [Perl operators](https://perldoc.perl.org/perlop), the [Perl grammar](https://github.com/tree-sitter-perl/tree-sitter-perl) and the [language server protocol](https://microsoft.github.io/language-server-protocol/).
