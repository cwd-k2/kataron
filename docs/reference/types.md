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

### Numeric evidence

`Int` describes whole values. It does not prescribe the internal Perl scalar representation. Decimal notation such as `3.00` and `2.5e1` can establish an integer using the exact scale of the literal. The decimal and exponent check is conservative beyond 15 integral digits. Division yields `Num`. A quoted `'123'` has type `Str`. A digit guard can justify arithmetic, while an explicit `Int` contract still requires conversion. Validate the whole input before using `int`, which truncates fractions.

When unpacking a fixed list such as `my ($offset, $unit) = qw(-1 ms)`, both values remain `Str`. Only the first supports arithmetic. A later assignment replaces the evidence for that slot.

The opt-in Perl runtime checks the current scalar value. It accepts integral numeric strings at an `Int` boundary and rejects fractions, infinities and NaN. Plain `use Kataron;` leaves these checks disabled.

## Containers and context

```kataron
def Scores: Type = Array<Int>;
my @scores: Scores = (2, 3);
my $scores: ArrayRef<Int> = [2, 3];

sub entry(): Tuple<Int, Str> { return (42, 'Lin') }
my ($id: Int, $name: Str) = entry();
my $pair: TupleRef<Int, Str> = [entry()];
```

Aliases retain their storage form. A native array cannot initialize the scalar slot of an array reference by changing its type annotation. See [list context](syntax.md#values-arrays-and-tuples).

In `my ($first, @rest) = @$items`, an empty input gives `$first` the value `undef` and leaves `@rest` empty. For an `ArrayRef<Int>` input, the types are `Int | Undef` and `Array<Int>`. An input that actually contains undefined elements keeps them in the tail type.

A successful `while (my ($key, $value) = each %rows)` establishes that a pair was returned. The value can still be undefined if the hash stores undefined values. Outside the guard, a read must account for exhaustion.

## Unions, intersections and presence

`A | B` accepts either member. `A & B` requires both. The checker simplifies `Int & Num` to `Int` and `Int & Str` to `Never`. A mutable shared field must preserve its storage type under both views.

| Field | Can be absent | Can hold undef |
| --- | --- | --- |
| `name: Str` | No | No |
| `name?: Str` | Yes | No |
| `name: Str \| Undef` | No | Yes |
| `name?: Str \| Undef` | Yes | Yes |

Use `exists` to test key presence and `defined` to test the observed value. A write through an alias can invalidate either observation.

For an unannotated subroutine beginning with parameter unpacking and `return unless defined $input`, a known defined argument can exclude that early exit. A single-return block and `return if !defined $input` also work. An explicit `return undef` is allowed. Testing truth instead of definedness would also reject zero and the empty string, so it supplies no such guarantee.

An unannotated wrapper that immediately returns the call can pass this condition to its own caller, even if it reorders parameters. A second nullable exit, an intervening assignment, an ambiguous argument position or a later argument that could change an earlier one prevents specialization. An omitted argument supplies no evidence. See [guarded scalar returns](../audit/guarded-returns.md) for the scope of the argument.

### Record reads at direct calls

A reader can infer a result separately for each record. A guard with `exists` establishes presence, while `defined` also excludes `undef`. Only reachable return values contribute to the result. For example, multiplying an integer price by an omitted quantity with a default of `1` yields `Int`. Passing a fractional quantity yields `Num`. An annotated reader may accept a stored record whose required field supplies an optional one. The checker must establish that the body only reads the record. Returning the record or writing through a copy keeps the mutable storage rules. See the [examples and limits](../reviews/record-reads.md).

## Forwarded inputs and text conversion

A plain subroutine whose entire body is `return target(@_)` or `target(@_)` can carry the target's fixed arity and input types to its callers. The target must resolve to a source declaration or another such forwarder. The supported slots are `Int`, `Num`, `Bool`, `Str` and open inputs. Extra statements, conditional forwarding, optional or variadic slots, generic parameters, requirements and known parameter mutations exclude this rule. Result and effect inference still inspect the wrapper body.

A pattern, the text input to `split`, a file test, `print` or `say` can stringify a plain array or hash reference. A known reference can produce an `Unchecked` hint at the operand or a corresponding call argument. A direct use of an unchanged open parameter can propagate through unambiguous calls before a control-flow decision. This observation imposes no `Str` constraint. Numbers, explicit interpolation and known objects do not trigger this hint. See the [application examples](../audit/projects.md#first-missing-premise).

## Mapped elements

For a fresh array reference passed to an `ArrayRef<Int>` parameter, `[map { $_ ? $unknown : [] } @rows]` can yield two independent findings. The checker reports the unverified value at `$unknown` and a type mismatch at `[]`. It uses the types recorded while evaluating the callback. List items and the two arms of a final conditional can be checked separately. An empty list contributes no values. A `grep` predicate selects input elements and a scalar `map` returns a count. Neither supplies mapped elements to this check. Once a mutable array reference has been stored, its own storage type applies.

## Identity

`def Id: Type = Int;` shares the representation and identity of `Int`. Use `package UserId { def __PACKAGE__: Type { value: Int } }` for a distinct identity. Construct the value in Perl and expose the operations callers need. A [match](syntax.md#constructors-and-matching) arm receives that object. A refinement restricts accepted values without creating a separate constructor.

## Lookup evidence

For `HashRef<Int | Undef>`, `exists $h->{$k}` establishes membership only. `defined $h->{$k}` also removes the undefined alternative for that lookup. Reassigning the key or deleting through an alias invalidates the fact. For `ArrayRef<Int>`, an integer index with both `$i >= 0` and `$i < @$xs` is in range. Each array needs its own upper bound. A resize can invalidate it. The rules do not infer that all indices are nonnegative.
