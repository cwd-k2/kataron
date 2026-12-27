# Effect polymorphism

A subroutine's bound specifies which tracked effects may escape a call. Leaving the bound out requests inference when a body is available. An unavailable body with no bound supplies no guarantee. `[Pure]` allows no tracked effects. `[AnyEffect]` leaves the row unrestricted.

```kataron
sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B {
    $f->($x)
}
sub report($n: Int): Int { say $n; $n }
my $a: Int = apply(20, sub ($n) { $n + 1 });
my $b: Int = apply($a, \&report);
```

The first callback has an empty row. The second contributes `IO`. Repeated uses of an effect parameter accumulate the union of observed effects. Unknown callback effects leave the bound unverified.

## Inferred and required purity

```kataron
sub twice($n: Int): Int { $n * 2 }
sub announce($n: Int): Int { say $n; twice($n) }
my $double = sub ($n: Int): Int { twice($n) };
sub checked[Pure]($n: Int): Int { twice($n) }
```

`kataron check --types` reports `[Pure]` for `twice` and `$double`, and `[IO]` for `announce`. Replacing `twice` with `announce` in `checked` violates the explicit bound. Without that bound, `checked` would infer `[IO]`.

Inference includes calls across modules and recursive calls. A bodyless declaration, an unresolved call or a callback type such as `(Int) -> Int` supplies no purity guarantee. Use `[Pure](Int) -> Int` to require one. Use `[E](Int) -> Int` with `E: Effect` to propagate the caller's effects. Creating a closure and invoking it have separate effects.

## Mutable arguments and caught exits

Writing an element of a record through an incoming scalar reference or a tracked alias contributes `State`. A fresh lexical record can be modified locally. Replacing a scalar with a fresh record separates that referent from old aliases. Catching a throw with block `eval` removes the caught exception from the escaping effects. Writes made before the throw can still be visible when execution resumes. See the [scope of the record argument](../audit/guarded-returns.md#a-mutable-record-fragment-with-caught-exceptions). Arbitrary indirect writes and dynamically dispatched effects remain open.

## Set operations

| Expression | Meaning |
| --- | --- |
| `E \| IO` | Effects from either set |
| `E & IO` | Effects common to both |
| `E - Network` | Effects outside Network |
| `IsSubset<E, IO>` | Inclusion obligation |
| `IsDisjoint<E, Network>` | Absence of a shared label |

```kataron
def Network: Effect = axiom();
sub offline<T: Type, E: Effect>[E - Network]($f: [E]() -> T): T
    where IsDisjoint<E, Network>
{
    $f->()
}
my $answer = offline(sub { 42 });
```

Subtracting a label from a type never handles an effect at runtime. The implementation must establish the bound. Symbolic inclusion uses local assumptions and a [bounded decision procedure](../development/architecture.md#standalone-execution-and-invalidation).

## Model a call in Perl

In `example/extension/Local/Effects.pm`, a provider gives `Service::lookup` a fallback of `[Network | Audit](Str) -> Int`. A literal key selects a narrower base signature. The remote case derives Network and a separate rule derives Audit. The resulting bound still includes both labels. The checker records the provider steps alongside effects inferred from the body.

Run `kataron check --explain --rules example/extension/kataron.rules.json example/extension/effects.pl` from the checkout root. See [rules](../rules/providers.md) and [certificates](constraints.md#checking-certificates).
