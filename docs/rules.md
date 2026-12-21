# Writing analysis rules in Perl

`Kataron::Rules` exports three primitives. `fact` gives a named assumption, `rule` gives a conclusion followed by its premises, and `goal` requests a derivation of a closed judgment. The [instance helper](constraints.md#from-instances-to-clauses) compiles type predicates to these clauses. Perl generates the theory. The CLI and LSP apply it as data. See [compilation and inference phases](phases.md).

## A complete theory

```perl
use v5.40;
use Kataron::Rules qw(fact rule goal write_rules);

fact Parse = edge(source, tree);
fact Resolve = edge(tree, index);
rule Direct = path(?x, ?y) where edge(?x, ?y);
rule Extend = path(?x, ?z) where path(?x, ?y), edge(?y, ?z);
goal path(source, index);
write_rules();
```

Save as `kataron.rules.pl` in a separate project and run `perl kataron.rules.pl` with Kataron installed. The two edges justify a direct path and an extension. Removing the second edge leaves the goal unproved. The checker has no built-in knowledge of paths.

An application can write these declarations directly after `use Kataron;`. Analyzed source files share one theory. A standalone provider can import the desired keywords with `use Kataron::Rules qw(fact rule goal);`. Declaration names begin with an uppercase letter. Arguments can be identifiers, qualified names, nonnegative integers, variables such as `?x`, or nested applications. Scalar operands such as `instance Printable($t);` work in a compile-time loop. For arbitrary nested arrays or string atoms use the term builders `add_fact`, `add_rule` and `add_goal` from `Kataron::Rules`.

In the underlying Perl API a judgment is a nonempty list beginning with a fixed relation name. Terms are strings or nested lists. Perl converts numbers to strings. In patterns a string starting with a question mark followed by more characters is a variable, scoped to one clause. Repetition requires structural equality. Every conclusion variable must occur in a premise. Facts and goals must be ground. Names are global across providers, so prefix reusable rules and private relations. Identical clauses with the same name coalesce. Conflicting definitions fail.

The engine derives consequences of positive Horn clauses until no new judgment is found. Conjunction is a list of premises. Multiple clauses can produce the same conclusion. A recursive cycle without a seed proves nothing. Absence of evidence does not imply falsity. Arbitrary Perl computation is available while building clauses. During analysis the portable operations are matching, joining premises, constructing terms, recursion and deduplication. There is no negation, cut or arbitrary executable callback in the manifest.

## Recursive type inference

The provider in `example/extension/Local/Nested.pm` restricts recursive construction to shapes demanded by the input. Its central rules are as follows.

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

The provider defines the meaning of `leaf`. Its final clause connects that relation to a function result. It infers `Int?` for `[[42]]` and `Str?` for `[[['ok']]]`. The question mark accounts for empty arrays. Omitting the demand premise from step would generate deeper arrays forever.

## Source interface

Each local analysis starts from the closed theory and observations for just one site. Observation names are reserved and cannot appear in rule heads. All positions are zero-based. The table uses schematic names for terms.

| Observation | Meaning |
| --- | --- |
| `[declaration, package, function]`, `[use, module]` | Top-level call and preceding use statements in this package segment |
| `[arg, index, value]` | Declaration argument represented by `[str, text]`, `[number, text]`, `[apply, function, ...]` or `[opaque, kind]` |
| `[pairs, offset, pairs]` | Exact suffix of unique literal keys, sorted into a list of key/value pairs. Offset must be constant in the premise. |
| `[call, qualified_name]`, `[arity, count]`, `[literal, index, text]` | Named function call, fixed argument count and literal strings |
| `[callback_effect, index, label]`, `[callback_row, index, term]` | Known callback labels and the complete symbolic row. Omitted for unknown effects. |
| `[type, index, term]` | Synthesized argument type. Unknown, Void and Never are omitted. List expansion suppresses positional observations. |

| Conclusion | Meaning |
| --- | --- |
| `[alias, module, name, expression]` | Closed type alias for signatures and explicit qw imports |
| `[define, name, types, return, minimum, origin]` | Bind a function in the current package. Types is a list including the receiver for methods. Origin identifies the source argument for navigation. |
| `[parameter, function, key, type, mode, return, origin]` | Add a required or optional named argument to a function or class call |
| `[signature, module, expression]`, `[fallback, module, expression]` | Select a signature in the module's type environment. A matching signature takes priority over the fallback. |
| `[result, term]` | Supply the result type. If a signature applies, check compatibility. |
| `[effect, label]`, `[emits, label]` | Declare an effect by fact and add a [call effect](effects.md#model-a-call-in-perl) by derivation. |
| `[recognize]`, `[reject, message]` | Mark an unmatched case Unchecked or explicitly reject the site |

Type outputs allow type-expression strings and structured terms `[array,T]`, `[hash,T]`, `[named,package]`, `[union,T,...]` and `[maybe,T]`. Observations can also include `[data,package,arg,...]` (a vacant variant slot is `_`), `[refined,name,base]`, `[record,[key,T,mode],...]` and opaque function or variable types. Distinct competing results or selected signatures are errors. Use a source premise to scope each site-specific output. New effect labels and their inference rules use the existing interface. New kinds of source observation require changes in Rust. Project relations can be defined freely.

Express static aliases with `add_fact 'count', [alias => 'Settings', 'Count', 'Int']`. Use `add_rule 'port', [signature => 'Settings', 'Str -> Count'], [call => 'Settings::get'], [literal => 0, 'port']` for literal dispatch. Explicit source annotations take priority. See `example/extension/Local/Rules.pm`.

## Framework adapters

The project provider in `example/extension/Local/Objects.pm` declares framework and wrapper names as facts. Perl loops generate exact option patterns. Separate clauses derive accessors and constructor arguments. The Rust engine never interprets framework names or attribute options. A different DSL can produce a named argument without any accessor.

```perl
use Kataron::Rules -adapter, qw(add_rule);
UNITCHECK {
    add_rule 'schema/count', [parameter => 'build', '?key', 'Int', 'required', [named => '?p'], 0],
        [use => 'Schema'], [declaration => '?p', 'column'],
        [arg => 0, [str => '?key']], [pairs => 1, [[kind => [str => 'whole']]]];
}
```

Here `column count => (kind => 'whole')` in a consumer of Schema describes a required Int argument to build. The optional `-adapter` installs an import method to include the consumer file in a saved check. For a custom import, export `include_source` and call `include_source((caller)[1])` there. See [runtime adapters](extensions.md#object-systems) for value validation.

## Proofs and trust

```sh
perl Makefile.PL && make
cargo build --locked
perl -Mblib kataron.rules.pl
target/debug/kataron-check --prove > proof.json
target/debug/kataron-check --verify proof.json
target/debug/kataron-check --strict example
```

In this checkout the goals cover reachability and a nested array. Normal checking also requires all declared goals. Each JSON certificate has a goal and an ordered list of steps. Each step contains its judgment, a rule name and zero-based premise indices into earlier steps. Facts have an empty list of premises. The last judgment must equal the goal.

Replay loads the supplied theory and reconstructs each substitution from cited premises without searching for a proof. It rejects forward references, fabricated inputs, incorrect conclusions and missing or duplicated goals. A finite witness can verify even if unrelated recursive clauses exhaust the search budget. Source-dependent conclusions are replayed internally with the current observations. Passing source paths selects [source proofs](constraints.md#checking-certificates). Uppercase project queries also receive a local `[want, goal]` input during generation and replay.

A certificate establishes derivability under the supplied axioms and clauses. A project can assert a false axiom. Review the theory and provider as trusted inputs. Replay shares term matching and substitution code with search. Neither the kernel nor the Perl implementation has been mechanically verified. This interface cannot prove arbitrary Perl behavior or add edges to [structural subtyping](constraints.md). See also [Soufflé provenance](https://www.souffle-lang.com/provenance).

## Distribution and limits

Version 2 JSON contains `version`, `rules` and optional `goals`. Each rule has `name`, `head` and `body`. Build scripts load providers with `use` and call `write_rules()` to atomically replace kataron.rules.json. Regenerate after editing providers. Only run trusted scripts.

| Consumer | Input |
| --- | --- |
| kataron-check | Current directory's kataron.rules.json plus repeatable `--rules FILE`. Pass `--no-project-rules` to suppress automatic loading. |
| use Kataron -check | The same sources plus a temporary snapshot of the compilation's registrations. No project writes. |
| kataron-lsp | Workspace root's kataron.rules.json. Send workspace/didChangeWatchedFiles or restart after rebuilding. VS Code watches this file. |

Replacement invalidates the workspace including open buffers. Removal clears the model. Invalid manifests produce InvalidRules in the editor and exit status 2 in the CLI. The combined manifest limit is 1 MiB. Each solve allows 4,096 rows and 100,000 rule and join checks. Each clause has at most 16 premises. Judgments allow 32 entries including the relation, nesting depth 24 and 8,192 total nodes plus string bytes. Exceeding a limit is an error. Proof files for replay are limited to 16 MiB.
