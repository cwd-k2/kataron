# Writing analysis rules in Perl

This page describes the current API. The [static language design](../decisions/static-language-ja.md) and [notation proposal](../decisions/notation-ja.md) describe the planned migration.

A trusted provider builds a finite collection of facts, rules and goals. Static tools consume the saved manifest as data. Use [inline declarations](../reference/constraints.md#from-instances-to-clauses) for a proposition that fits directly into the type system.

## A complete theory

```perl
use v5.40;
use Kataron::Rules qw(add_fact add_rule add_goal write_rules);

BEGIN {
    add_fact 'Parse', [edge => 'source', 'tree'];
    add_fact 'Resolve', [edge => 'tree', 'index'];
    add_rule 'Direct', [path => '?x', '?y'], [edge => '?x', '?y'];
    add_rule 'Extend', [path => '?x', '?z'], [path => '?x', '?y'], [edge => '?y', '?z'];
    add_goal [path => 'source', 'index'];
}
write_rules();
```

Run the provider with `perl -Iperl/lib` from a checkout or with the Perl modules installed. The first edge yields a direct path. The second extends it. Removing the second edge leaves the requested goal unproved.

In the underlying Perl API a judgment is a nonempty list beginning with a fixed relation name. Terms are strings or nested lists. Perl converts numbers to strings. In patterns a string starting with a question mark followed by more characters is a variable, scoped to one clause. Repetition requires structural equality. Every conclusion variable must occur in a premise. Facts and goals must be ground. Names are global across providers, so prefix reusable rules and private relations. Identical clauses with the same name coalesce. Conflicting definitions fail.

The engine derives consequences of positive Horn clauses until no new judgment is found. Conjunction is a list of premises. Multiple clauses can produce the same conclusion. A recursive cycle without a seed proves nothing. Absence of evidence does not imply falsity. Arbitrary Perl computation is available while building clauses. During analysis the portable operations are matching, joining premises, constructing terms, recursion and deduplication. There is no negation, cut or arbitrary executable callback in the manifest.

## Recursive type inference

The provider in `example/extension/Local/Leaves.pm` restricts recursive construction to shapes demanded by the input. Its central rules are as follows.

```perl
use Kataron::Rules qw(add_fact add_rule);
BEGIN {
    add_fact "scalar/$_", [scalar_type => $_] for qw(Int Str Num Bool);
    add_rule 'descend', [need => '?x'], [need => [array => '?x']];
    add_rule 'base', [leaf => '?x', '?x'], [scalar_type => '?x'];
    add_rule 'step', [leaf => [array => '?x'], '?y'],
        [need => [array => '?x']], [leaf => '?x', '?y'];
}
UNITCHECK {
    my $call = [call => 'Local::Nested::first_leaf'];
    add_rule 'recognize first_leaf', ['recognize'], $call;
    add_rule 'request shape', [need => '?shape'], $call, [type => 0, '?shape'];
    add_rule 'nullable leaf', [result => [maybe => '?t']],
        $call, [arity => 1], [type => 0, '?shape'], [leaf => '?shape', '?t'];
}
```

The provider defines the meaning of `leaf`. Its final clause connects that relation to a function result. It infers `Int | Undef` for `[[42]]` and `Str | Undef` for `[[['ok']]]`. The union accounts for empty arrays. Omitting the demand premise from step would generate deeper arrays forever.

## Source interface

Each local analysis starts from the closed theory and observations for just one site. Observation names are reserved and cannot appear in rule heads. All positions are zero-based. The table uses schematic names for terms.

| Observation | Meaning |
| --- | --- |
| `[declaration, package, function]`, `[use, module]` | Top-level call and preceding use statements in the current package |
| `[imported, module, name]` | A unique explicit literal import preceding this site. A local sub or a conflicting explicit import removes this observation. Dynamic requests do not grant it. |
| `[arg, index, value]` | Declaration argument represented by `[str, text]`, `[number, text]`, `[bareword, name]`, `[array_literal, ...]`, `[apply, function, ...]` or `[opaque, kind]` |
| `[pairs, offset, pairs]` | Exact suffix of unique literal keys, sorted into a list of key/value pairs. Offset must be constant in the premise. |
| `[call, qualified_name]`, `[arity, count]`, `[literal, index, text]` | Named function call, fixed argument count and literal strings |
| `[class_call, package, method, count]` | Literal class dispatch to an existing unannotated source method with an unresolved result. Count excludes the receiver and must be statically known. |
| `[callback_effect, index, label]`, `[callback_row, index, term]` | Known callback labels and the complete symbolic row. Omitted for unknown effects. |
| `[type, index, term]` | Synthesized argument type. Unknown, Void and Never are omitted. List expansion suppresses positional observations. |

| Conclusion | Meaning |
| --- | --- |
| `[alias, module, name, expression]` | Closed type alias for signatures and explicit qw imports |
| `[unary_import, module, name]` | Ground provider fact for a scalar unary prototype. When matching `pairs`, only the first operand of an unparenthesized call to that import belongs to it. Explicit parentheses always win. |
| `[define, name, types, return, minimum, origin]` | Bind a function in the current package. Types is a list including the receiver for methods. Origin identifies the source argument for navigation. |
| `[parameter, function, key, type, mode, return, origin]` | Add a required or optional named argument to a function or class call |
| `[signature, module, expression]`, `[fallback, module, expression]` | Select a signature in the module's type environment. A matching signature takes priority over the fallback. |
| `[result, term]` | Supply the result type. If a signature applies, check compatibility. |
| `[effect, label]`, `[emits, label]` | Declare an effect by fact and add a [call effect](../reference/effects.md#model-a-call-in-perl) by derivation. |
| `[recognize]`, `[reject, message]` | Mark an unmatched case Unchecked or explicitly reject the site |

Type outputs allow type-expression strings and structured terms `[array,T]`, `[hash,T]`, `[named,package]`, `[instance,package]`, `[union,T,...]` and `[maybe,T]`. Observations can also include `[data,package,arg,...]` (a vacant variant slot is `_`), `[refined,name,base]`, `[record,[key,T,mode],...]` and opaque function or variable types. Distinct competing results or selected signatures are errors. Use a source premise to scope each site-specific output. New effect labels and their inference rules use the existing interface. New kinds of source observation require changes in Rust. Project relations can be defined freely.

Express static aliases with `add_fact 'count', [alias => 'Settings', 'Count', 'Int']`. Use `add_rule 'port', [signature => 'Settings', '[Pure](Str) -> Count'], [call => 'Settings::get'], [literal => 0, 'port']` for literal dispatch. Explicit source annotations take priority. See `example/extension/Local/Rules.pm`.

Use `[instance,package]` to describe an object returned by a factory. A `[named,package]` term denotes a named type. A declaration in that same package can resolve its own name to the local receiver type. A class call from a different package needs the explicit instance term.

## Framework adapters

Load `Kataron::Provider::Moo` or `Kataron::Provider::Mouse` in the trusted generator. Each enables its own framework and reuses `Kataron::Provider::Attributes` for constructor parameters and accessors. The existing `Kataron::Provider::Objects` bundle enables both. Add `Kataron::Provider::TypeTiny` for Type::Tiny validator expressions. Generating rules does not require any of the frameworks or runtime adapters. The example project in `example/extension/Local/Objects.pm` supplies mappings and conversion assumptions.

```perl
use Kataron::Rules qw(add_fact add_rule);
use Kataron::Provider::Moo ();
use Kataron::Provider::TypeTiny ();
UNITCHECK {
    add_fact 'warehouse/units', [tiny_export => 'Warehouse::Checks', 'Units', 'Int'];
    add_rule 'warehouse/parse',
        [object_input => 'Moo', [apply => 'parse_units'], 'Int', 'Int | Str'],
        [imported => 'Warehouse::Checks', 'parse_units'];
}
```

This describes `use Warehouse::Checks qw(Units parse_units)` followed by `has units => (is => 'rw', isa => Units, coerce => parse_units(), required => 1)`. The converter accepts strings or integers and the validator checks the resulting integer. The generator author is responsible for testing these assumptions. Unregistered converters leave the declaration unchecked. A different DSL can produce a named argument without any accessor.

```perl
use Kataron::Rules qw(add_rule);
UNITCHECK {
    add_rule 'schema/count', [parameter => 'build', '?key', 'Int', 'required', [named => '?p'], 0],
        [use => 'Schema'], [declaration => '?p', 'column'],
        [arg => 0, [str => '?key']], [pairs => 1, [[kind => [str => 'whole']]]];
}
```

Here `column count => (kind => 'whole')` in a consumer of Schema describes a required Int argument to build. Load this provider in the manifest build script. Include the consumer module in the workspace or pass its directory with `--root`. See [runtime adapters](../reference/extensions.md#object-systems) for value validation.

## Proofs and trust

```sh
cargo build --locked
perl tools/bin/kataron-dev rules
target/debug/kataron prove --rules example/extension/kataron.rules.json > target/proof.json
target/debug/kataron verify --rules example/extension/kataron.rules.json target/proof.json
target/debug/kataron check --strict --rules example/extension/kataron.rules.json example
```

The generator writes only `example/extension/kataron.rules.json`. Open that directory as the editor workspace for automatic loading. Its goals cover reachability and a nested array. Normal checking also requires all declared goals. Each JSON certificate has a goal and an ordered list of steps. Each step contains its judgment, a rule name and zero-based premise indices into earlier steps. Facts have an empty list of premises. The last judgment must equal the goal.

Replay loads the supplied theory and reconstructs each substitution from cited premises without searching for a proof. It rejects forward references, fabricated inputs, incorrect conclusions and missing or duplicated goals. A finite witness can verify even if unrelated recursive clauses exhaust the search budget. Source-dependent conclusions are replayed internally with the current observations. Passing source paths selects [source proofs](../reference/constraints.md#checking-certificates). Uppercase project queries also receive a local `[want, goal]` input during generation and replay.

A certificate establishes derivability under the supplied axioms and clauses. A project can assert a false axiom. Review the theory and provider as trusted inputs. Replay shares term matching and substitution code with search. Neither the kernel nor the Perl implementation has been mechanically verified. This interface cannot prove arbitrary Perl behavior or add edges to [structural subtyping](../reference/constraints.md). See also [Soufflé provenance](https://www.souffle-lang.com/provenance).

## Distribution and limits

Version 2 JSON contains `version`, `rules` and optional `goals`. Each rule has `name`, `head` and `body`. Build scripts load providers with `use` and call `write_rules()` to atomically replace kataron.rules.json. Regenerate after editing providers. Only run trusted scripts.

| Consumer | Input |
| --- | --- |
| kataron check | Current directory's kataron.rules.json plus repeatable `--rules FILE`. Pass `--no-project-rules` to suppress automatic loading. |
| kataron lsp | Workspace root's kataron.rules.json. Send workspace/didChangeWatchedFiles or restart after rebuilding. VS Code watches this file. |

Replacement invalidates the workspace including open buffers. Removal clears the model. Invalid manifests produce InvalidRules in the editor and exit status 2 in the CLI. The combined manifest limit is 1 MiB. Each solve allows 4,096 rows and 100,000 rule and join checks. Each clause has at most 16 premises. Judgments allow 32 entries including the relation, nesting depth 24 and 8,192 total nodes plus string bytes. Exceeding a limit is an error. Proof files for replay are limited to 16 MiB.

## Project-specific attribute helpers

A project can describe a helper installed by a factory without loading the factory. Register it during rule generation and supply a separate interpretation of each supported validator.

```perl
use v5.40;
use Kataron::Rules qw(add_rule write_rules);
use Kataron::Provider::Attributes ();

UNITCHECK {
    Kataron::Provider::Attributes::attribute_helper('Cart', 'My::DSL', 'option', 'rw', 'label');
    add_rule 'cart/ints', [object_constraint => 'My::DSL', [str => 'Ints'], [array => 'Int']],
        [object_candidate => 'My::DSL', [str => 'Ints']];
    add_rule 'cart/current', [result => [instance => 'Cart']],
        [class_call => 'Cart', 'current', 0];
}
write_rules();
```

This profile accepts `option ids => (label => 'ids', isa => 'Ints')` in `Cart` after `use My::DSL`. The first four arguments are the owning package, framework, helper name and mode (`ro` or `rw`). Each remaining argument names a mandatory literal string option assumed to have no bearing on storage or validation. Keys may appear in any order. Additional, duplicate or computed options cannot establish a binding. The generated optional constructor parameter and nullable reader share the existing object profile. Only `rw` accepts a write. Register a helper only when these assumptions describe its real behavior.

The last rule supplies the successful result of `Cart->current()`. The checker retains the source's argument checks and effects. It consults this observation only for a literal class receiver with an unresolved return after local specialization, outside recursion and catalog overrides. An explicit signature, a scalar receiver, a call to `Cart::current()` or an unresolved list length cannot select that result. Conflicting results produce `InvalidDerivation`. A project that makes no such assumption can omit this rule. The [writer review](../audit/objects.md#generated-writers-and-mapped-elements) records where the two kinds of evidence were necessary.
