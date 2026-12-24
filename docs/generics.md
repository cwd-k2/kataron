# Generics

A declaration binds static parameters between its name and its effect annotation. A call infers fresh arguments. Each parameter is rigid while checking the body.

```kataron
def Pair<A: Type, B: Type>: Type = +{ first: A, second: B };
sub swap<A: Type, B: Type>[Pure]($p: Pair<A, B>): Pair<B, A> {
    +{ first => $p->{second}, second => $p->{first} }
}
my $a = swap(+{ first => 42, second => 'x' });
my $b = swap($a);
say $b->{first};
```

The first call infers `A = Int` and `B = Str`. The second reverses the substitution. Type parameters do not leak into subsequent declarations.

## Where variables come from

| Binder | Ranges over | Example use |
| --- | --- | --- |
| `T: Type` | Value types | `ArrayRef<T>` |
| `F: Type -> Type` | Unary type constructors | `F<T>` |
| `F: (Type, Type) -> Type` | Binary type constructors | `F<Int, Str>` |
| `E: Effect` | Sets of effects | `[E](Int) -> Int` |
| `R: Row` | Record tails | `+{ id: Int, ..R }` |
| `P: Prop` | Propositions in a proof term | `(P) -> P` |

```kataron
def Apply<F: (Type, Type) -> Type, A: Type, B: Type>: Type = F<A, B>;
def Pair<A: Type, B: Type>: Type = TupleRef<A, B>;
my $item: Apply<Pair, Int, Str> = [42, 'Lin'];
```

Constructors are checked by arity. A constructor passed as an argument must be free of outstanding premises. For a constrained alias, the checker specializes the requirements at each use.

## Open record rows

```kataron
sub keep<R: Row>[Pure]($row: +{ id: Int, ..R }): +{ id: Int, ..R } {
    $row
}
my $row = keep(+{ id => 7, title => 'Kataron' });
my $title: Str = $row->{title};
```

The row binds the fields left over after `id`. Repeated occurrences require the same tail. Losing the title would violate the promised result.

See [effect parameters](effects.md), [constraints](constraints.md) and [generic results](syntax.md#constructors-and-matching).
