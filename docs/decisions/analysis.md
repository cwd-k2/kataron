# Analysis decisions

## Track lookups when resolving a name

Matching text creates dependencies on comments and unrelated packages. It also misses implicit lookups, such as a parent method. Record every qualified key consulted by resolution. A miss matters because a later definition can mask an inherited one. Keep module reads for imported types even when no value is called.

Retain all reads in a solve and remove them on the next refresh of that file. This can overestimate the final read set. It avoids missing a dependency that affected an intermediate inference step. Rebuild when the scope of a change cannot be bounded, including changes to the inheritance graph or global rules.

## Preserve class and storage separately

A blessed hash still supports field access. An ordinary hash with identical fields does not thereby implement the same methods. Keep class evidence on the expression and its aliases. Distinguish a fixed class from an invocant supplied by a subclass. Divergent return paths cannot establish a unique class. Stop inheritance lookup on cycles or ambiguous parents.

## Keep analysis independent of execution

The editor must be able to inspect an untrusted project. It reads source and declarative [providers](../rules/providers.md) without running imports. Execution uses the shared scanner and lightweight XS frontend. Opt-in checking invokes the analyzer separately. Inferred class evidence and external signatures cannot authorize skipping a runtime check. The [native runtime](../reference/magic.md) has its own witness validation.
