# Type reference

## Values and storage

| Type | Meaning |
| --- | --- |
| `Int`, `Num`, `Str`, `Bool` | Integer, number, string and Boolean. `Int` is included in `Num`. |
| `Undef` | The value `undef` |
| `Any` | A known upper bound on every value |
| `Never` | No normal result |
| `Void` | Discarded result, valid in return position |
| `Array<T>`, `Hash<T>` | Native array and hash storage |
| `ArrayRef<T>`, `HashRef<T>`, `ScalarRef<T>` | References occupying one scalar slot |
| `Tuple<A, B>` | Two list positions |
| `TupleRef<A, B>` | One reference to a fixed pair |
| `+{ id: Int, email?: Str }` | A record with an optional key |
| `+{ id: Int, ..R }` | An open record with a named tail |
| `[E](A) -> B` | A callback with an effect bound |
| `Int { $_ > 0 }` | A refinement of an integer |

An unresolved expression is displayed as `Unchecked`. It supplies no positive evidence for a narrower type. A variable declared as `Any` also needs evidence before use as an integer.

## Containers and context

```kataron
def Scores: Type = Array<Int>;
my @scores: Scores = (2, 3);
my $scores: ArrayRef<Int> = [2, 3];

sub entry[Pure](): Tuple<Int, Str> { return (42, 'Lin') }
my ($id: Int, $name: Str) = entry();
my $pair: TupleRef<Int, Str> = [entry()];
```

Aliases retain their storage form. A native array cannot initialize the scalar slot of an array reference by changing its type annotation. See [list context](syntax.md#values-arrays-and-tuples).

## Unions, intersections and presence

`A | B` accepts either member. `A & B` requires both. The checker simplifies `Int & Num` to `Int` and `Int & Str` to `Never`. A mutable shared field must preserve its storage type under both views.

| Field | Can be absent | Can hold undef |
| --- | --- | --- |
| `name: Str` | No | No |
| `name?: Str` | Yes | No |
| `name: Str \| Undef` | No | Yes |
| `name?: Str \| Undef` | Yes | Yes |

Use `exists` to test key presence and `defined` to test the observed value. A write through an alias can invalidate either observation.

## Identity

`def Id: Type = Int;` shares the representation and identity of `Int`. Use `data UserId = UserId(Int);` for a distinct identity, then use [match](syntax.md#constructors-and-matching) to extract its payload. A refinement restricts accepted values without creating a separate constructor.
