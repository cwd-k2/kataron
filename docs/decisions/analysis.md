# Analysis decisions

## Keep advanced type and proof features modular

Ordinary Perl inference and everyday uses of `use Kataron` should stay simple. A program that does not request an extension should need no extra annotations, imports or runtime dependencies to accommodate it.

Keep the Rust core responsible for the primitives needed to infer types and check evidence. Use [Kataron static modules](static-language-ja.md) for specialized types, logical theories and proof tactics as the language evolves. The current Perl provider API remains available during migration. A tactic may construct a proof. The checker must validate its steps against the available premises. Before adding a primitive, identify the general judgment that existing declarations and rules cannot express and explain how the checker can validate it.

Design each extension so callers can explicitly select just the names and rules they need in the smallest useful scope. For example, a module that requests equality reasoning should be able to use it without importing induction tactics. A neighboring module should gain no assumptions through that choice.

[Source proof rules](../rules/providers.md#selecting-proof-rules) in libraries with export lists follow package imports. The [proof system](../reference/constraints.md) additionally confines implication premises to their derivation. Explicit rule bundles and provider observations still share a project environment.

## Track lookups when resolving a name

Matching text creates dependencies on comments and unrelated packages. It also misses implicit lookups, such as a parent method. Record every qualified key consulted by resolution. A miss matters because a later definition can mask an inherited one. Keep module reads for imported types even when no value is called.

Retain all reads in a solve and remove them on the next refresh of that file. This can overestimate the final read set. It avoids missing a dependency that affected an intermediate inference step. Rebuild when the scope of a change cannot be bounded, including changes to the inheritance graph or global rules.

## Preserve class and storage separately

A blessed hash still supports field access. An ordinary hash with identical fields does not thereby implement the same methods. Keep class evidence on the expression and its aliases. Distinguish a fixed class from an invocant supplied by a subclass. Divergent return paths cannot establish a unique class. Stop inheritance lookup on cycles or ambiguous parents.

## Keep analysis independent of execution

The editor must be able to inspect an untrusted project. It reads source and declarative [providers](../rules/providers.md) without running imports. Execution uses the shared scanner and lightweight XS frontend. Opt-in checking invokes the analyzer separately. Inferred class evidence and external signatures cannot authorize skipping a runtime check. The [native runtime](../reference/magic.md) has its own witness validation.
