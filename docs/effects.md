# Effects and proof obligations

A function's result describes the value returned. Its effect row bounds the operations performed when calling it. Constructing a callback does not perform the callback's effects.

| Signature fragment | Meaning |
| --- | --- |
| `-> Int` | Infer effects from the body. A bodyless declaration supplies no bound. |
| `-> Int ![]` | No tracked effects are allowed. |
| `-> Int ![IO, Exn]` | At most IO and Exn. Order and repetition do not matter. |
| `(a -> b !e) -> b !e` | The callback binds an effect variable shared with the result. |
| `![Audit, ..e]` | Union of Audit and the effects in e. |
| `![..e, ..f]` | Union of two previously bound rows. |
| `where !e <: ![IO]` | Require a structural subset at the call. |
| `where Offline(!e)` | Require a project derivation about the entire row. |

## Propagate a callback's effects

```perl
sub apply :T(a, (a -> b !e) -> b !e) ($x, $f) {
    $f->($x)
}

sub quiet :T(-> Int ![]) () {
    apply(1, sub ($n) { $n + 1 })
}

sub logged :T(-> Int ![IO]) () {
    apply(1, sub ($n) { say $n; $n + 1 })
}
```

Each call binds `!e` afresh. Changing the bound of logged to `![]` produces EffectMismatch. A callback with unknown effects cannot establish a fresh binding, even if a second argument has a known row.

A callback input can bind a single tail. For `![IO, ..e]`, inference removes the listed labels from the actual row before collecting the remainder. Several inputs mentioning the same variable contribute a union. Independent variables can be combined in a result. Scope is the outer signature, just as for [type variables](generics.md).

## Check a bound or a project policy

```perl
BEGIN { prove '![IO] <: ![IO, Exn]' }

sub limited :T((-> Int !e) -> Int ![IO] where !e <: ![IO]) ($f) {
    $f->()
}
```

Inside limited the checker uses the bound as an assumption. A call must establish it with the actual effect set. Cyclic bounds alone cannot justify a smaller set. Function subtyping uses the same inclusion judgment. Projects cannot add arbitrary structural inclusions.

A predicate can express a stricter policy. In a provider module, use `instance` to list acceptable rows or build a derived policy.

```perl
use Kataron::Rules qw(effect instance rule);

BEGIN {
    effect qw(Network Audit);
    instance 'Offline(![])';
    instance 'Offline(![Audit])';
    instance 'Cacheable(!e) where Offline(!e)';

    rule 'service/remote', [emits => 'Network'],
        [call => 'Service::lookup'], [literal => 0, 'remote'];
    rule 'audit/remote', [emits => 'Audit'], [emits => 'Network'];
}
```

The first two instances enumerate exact rows. Other sets require their own evidence. A policy such as Offline is a trusted project definition. A predicate name alone has no built-in meaning.

## Model a call in Perl

The complete provider in `example/extension/Local/Effects.pm` also supplies signatures for an external function. For the literal `'remote'`, the first rule observes the qualified name and the argument. The second derives Audit from Network. For `'cached'`, neither rule fires. A fallback signature allows both effects for dynamic keys.

`effect` registers uppercase labels used in `emits` conclusions. IO and Exn are built in. Literal annotations can name labels directly. An emission adds to the callee's bound, including an explicit source contract. It cannot remove an effect, provide a missing result type or make an unknown implementation pure. Provide an explicit signature for external code whose contract is known.

Use `[callback_effect => 0, 'IO']` to inspect a known label on argument zero or `[callback_row => 0, '?row']` for its entire known row. The term for `![Audit, IO]` is `['effects', ['Audit', 'IO']]`. Labels are sorted, followed by any symbolic tails encoded as `'..e'`. Absence of a fact gives no evidence of absence. Rules can use the [other call observations](rules.md#source-interface) in the same derivation.

## Generate and check evidence

Run from the checkout root.

```sh
cargo build --locked
perl -Ilib kataron.rules.pl
target/debug/kataron-check --strict --prove example/extension/effects.pl > effects.json
target/debug/kataron-check --strict --verify effects.json example/extension/effects.pl
KATARON_CHECK_BIN=target/debug/kataron-check perl -Ilib -Iexample/extension example/extension/effects.pl
```

The example prints 42. The certificate includes direct claims, instantiated requirements, effect substitutions, provider derivations and the effects inferred for known bodies. A body trace records immediate operations and their union. An explicit bound adds an inclusion step. Callback bodies have separate traces. The analyzer records known effects over the modeled source. A body with unresolved effects cannot certify an explicit bound. An unannotated body with unresolved effects supplies no body certificate.

Verification reconstructs current source observations, validates provider derivations and compares the complete ordered effect traces. It rechecks structural inclusion and replays predicate clauses with the current assumptions. Stale, omitted or altered traces fail. In the editor, hover over the call for the instantiated effect or the last rule of its derivation.

## Limits

IO covers the modeled print, say and warn calls. Exn covers die and exit. Further labels depend on trusted signatures and providers. An empty row does not prove termination, absence of mutation or purity of arbitrary Perl code. Effect checks run statically. Runtime contracts validate ordinary values. They do not intercept operations. This system uses finite sets and union, with no effect handlers or multiplicities.
