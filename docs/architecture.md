# Architecture

The Rust library is the only static checker. The Perl distribution uses core modules and runs independently. Static analysis never imports the program it reads.

| Module | Responsibility |
| --- | --- |
| src/syntax.rs | Tree-sitter document, typed access to nodes, syntax recovery, byte ranges, UTF-16 and incremental edits |
| src/signature.rs and lib/Typist/Syntax.pm | Static and runtime parsers for :T and declaration strings, tested against a common corpus |
| src/types.rs | Type representation, unions, subtyping, substitution and three-way verdicts |
| src/index.rs | Declaration pass for packages, subs, constructors and aliases |
| src/extension.rs | Library exports, explicit imports and literal names |
| src/subtype.rs | Structural inclusion, scoped bounds and optional evidence for successful comparisons |
| src/obligation.rs | Source propositions, obligation collection and discharge after inference stabilizes |
| lib/Typist/Rules.pm | Compile-time registration, adapter source tracking and JSON export |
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
| src/bin/typist-check | Terminal diagnostics, project and source proof modes |
| src/bin/typist-lsp | Document updates and editor queries including proof hover |
| lib/Typist.pm | Import options, attribute handlers, Perl declarations and CHECK bridge |
| lib/Typist/Registry.pm and Library.pm | Per-package definitions, checked constructors and compile-time imports |
| lib/Typist/Adapter.pm | Boolean predicates, throwing Moo validators and Mouse constraints |
| lib/Typist/Runtime.pm and Data.pm | Value validators, subroutine wrappers, scalar stores and tagged values |

## Reanalysis

The [project rules](rules.md) are immutable during analysis. See [compilation and inference phases](phases.md) for the order of evaluation. Replacing them invalidates all cached declarations and diagnostics. The library pass reads self-contained type libraries first. An edit to a library rebuilds the snapshot, including its consumers. The initial declaration pass collects declarations before checking bodies. Inferred results and effects are propagated with a bounded iteration. Each edit updates the syntax tree. When file declarations and resolved exports including definition locations are unchanged, only that file's report is replaced. Other changes rebuild the workspace snapshot. Function bodies are the source of return and effect constraints. Symbol locations identify declarations independently of spelling.

The parser adapter currently exposes nodes to the expression walker. Type relations and operator rules do not depend on Tree-sitter. The cli and editor share these rules, source ranges and diagnostic codes. A separate execution of Perl to reconstruct an OP tree is unnecessary.

## Validation

Run `mise run test` or the explicit commands in the README. The fixture in t/fixtures records variable types, expressions and expected results independently of the parser. Rust integration tests start both binaries over real process boundaries and exercise CHECK, UTF-16 positions and stale changes. Perl tests cover scalar stores, result count, argument checks and constructor dispatch.

Sources include [Perl context](https://perldoc.perl.org/perldata#Context), [attributes](https://perldoc.perl.org/attributes), [Perl operators](https://perldoc.perl.org/perlop), the [Perl grammar](https://github.com/tree-sitter-perl/tree-sitter-perl) and the [language server protocol](https://microsoft.github.io/language-server-protocol/).
