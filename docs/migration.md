# Migration

## Constraints and proofs

Replace `assert_subtype 'S' => 'T'` with `prove 'S <: T'` inside BEGIN. An unmet condition is now Unproven. Use `where` for a condition that depends on function parameters. Replace type_rule and call_rule with alias facts and signature clauses as shown in [source bindings](rules.md#source-interface). Rebuild manifests and regenerate proof files. The unused --no-color option has been removed.

## Compact notation on develop

Update Perl modules, the CLI, the language server and providers together. The public grammar has changed.

| Previous | Current |
| --- | --- |
| `:Sig(Int -> Int)` | `:T(Int -> Int)` |
| `ArrayRef[HashRef[Int]]` | `[{Int}]` |
| `{id => Int, name? => Str}` | `{id: Int, name?: Str}` |
| `typedef`, `datatype` | `type`, `data` |
| `UserId::coerce($id)` | `UserId::unwrap($id)` |

Change type strings inside rules and aliases as well as attributes. Preserve fat commas in Perl values and declaration arguments. Put type declarations directly in BEGIN before use. Regenerate typist.rules.json with `perl -Ilib typist.rules.pl`. The outer manifest format remains v2. See the [notation index](types.md) and [typing rules](typing.md).

## Migrating from the Perl-only branch

This branch deliberately changes the public syntax and toolchain. The [last pre-migration tree](https://github.com/cwd-k2/typist/tree/ee60cb4d1c284026da73af3da751093359d1675e) contains the earlier checker, test suite and design proposal. Keep the old tools paired with old code until a package has migrated.

| Before | Now |
| --- | --- |
| `:sig((Int, Int) -> Int)` | `:T(Int, Int -> Int)` |
| `:sig(() -> Int)` | `:T(-> Int)` |
| `:sig(<T>(T) -> T)` | `:T(<T> T -> T)` |
| `Maybe[Str]` | `Str?` |
| `Array[Int]` | `[Int]` |
| `HashRef[Str, Int]` | `{Int}` |
| Double | Num after reviewing precision constraints |
| Implicit method receiver | Include the receiver explicitly in the parameter list |
| Omitted effect bound | Infer tracked effects. Use an explicit empty set to require none. |
| Perl scripts in bin | Install the two native commands with Cargo |

1. Convert public signatures and declarations. Preserve Perl's native parameter defaults.
2. Review Bool arithmetic, numeric conversions, mutable aliases and list returns. Constructors for tagged data take one type expression per payload, or `'()'` for no payload.
3. Run `typist-check --verbose` with the modules that define dependencies. Inspect Unchecked separately from contradictions.
4. Run the application tests with runtime checking for boundary code. Use `--strict` on files whose unresolved cases have been reviewed.

## Scope of this development version

The new language covers common typed Perl with signatures. The prior general intersection types, type classes, higher-kinded types, rank-2 quantification, GADTs, protocol states, polymorphic effect rows, effect handlers and struct generator are outside this version. Use records, tagged data or newtypes where their semantics actually fit. The former Perl::Critic policies and PPI interfaces are not installed.

The CLI parses literal declarations in each file. It cannot evaluate generated symbols or arbitrary imports. Use explicit qualified calls or simple qw imports. Dynamic dispatch, Perl prototypes, overloaded operators, list flattening, alias mutation, regex captures, tied variables and complex loops have partial coverage. Unchecked indicates a known gap. Absence of a diagnostic is not proof that all Perl behavior was modeled. The source checker is independent of Perl's own syntax and runtime tests.

## Moving from built-in object recognition

Moo and Mouse declarations now need a [project rule provider](rules.md#framework-adapters). Add the provider to the build script and regenerate typist.rules.json at the project root. Existing runtime adapters remain usable. Without matching rules the static checker reports the calls as Unchecked.

## Rule manifests v2

Regenerate version 1 manifests with `perl -Ilib typist.rules.pl`. Replace field_rule with [ordinary clauses](rules.md#framework-adapters) over declaration observations. Move registration to BEGIN, UNITCHECK or an import during initial compilation. CHECK closes the registry. Rebuild a stale project manifest before combining it with live registrations. See [phase ordering](phases.md).
