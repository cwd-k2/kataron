# Type notation

Start by annotating the boundary that matters. An ordinary lexical can keep its inferred type. A stored value that must satisfy a contract on later writes can carry its own annotation. Perl still supplies parameter names, defaults and evaluation context.

```perl
use v5.40;
use Kataron;

sub port_or_default :T(Int? -> Int) ($port = undef) {
    $port // 8080
}

my $port = port_or_default(0);
my $ports :T([Int]) = [$port, 443];
```

The attribute has one spelling for a named sub and a lexical scalar. Inside it, brackets describe the shape of a value. A colon separates a field from its type. Outside it, Perl's fat comma supplies data to a constructor or declaration helper. The identifiers below are reference labels, never source syntax.

## A. Values and control

| ID | Form | Contract |
| --- | --- | --- |
| A1 | `Int`, `Num` | Integers fit numeric positions. Division and exponentiation generally produce Num. |
| A2 | `Str`, `Bool` | Text and booleans. A quoted numeric literal is statically a Str. |
| A3 | `Undef` | One value, undef. |
| A4 | `Any` | Explicit upper bound for values. A consumer of Int needs more evidence. |
| A5 | `Never` | No normal return, for instance die. A diverging branch contributes no value to a join. |
| A6 | `Void` | Result contract only. Discard the result. An explicit return with a value is an error. |
| A7 | `Unknown`, `Unchecked` | Internal lack of type information and a diagnostic for an unresolved check. Neither is a built-in annotation. |

## B. Composition

| ID | Form | Meaning |
| --- | --- | --- |
| B1 | `Int \| Str`, `(Int \| Str)?` | Alternatives, grouping and nullable values. `T?` abbreviates the union of T and Undef. |
| B2 | `[Int]` | Mutable array reference. An indexed read has type `Int?`. |
| B3 | `{Int}` | Mutable hash reference with string keys. A lookup has type `Int?`. |
| B4 | `{id: Int, name?: Str}` | Record with a required id and an optional name. Other fields can be present. `{}` requires no fields. |
| B5 | `[Int?]`, `[Int]?`, `{[Int]}` | Nullable elements, nullable reference and map of arrays respectively. |
| B6 | `{id: Int, ..r}` | Bind and preserve a [record tail](generics.md#open-record-rows). |

The position of the question mark determines exactly what can be missing.

| Declaration | Key absent | Key present with undef | Key present with 1 |
| --- | --- | --- | --- |
| `{x: Int}` | Error | Error | OK |
| `{x?: Int}` | OK | Error | OK |
| `{x: Int?}` | Error | OK | OK |
| `{x?: Int?}` | OK | OK | OK |

These cases describe fresh literals. An optional key and a required nullable key both yield `Int?` when read. Their writes and construction requirements differ.

## C. Functions

| ID | Form | Meaning |
| --- | --- | --- |
| C1 | `my $n :T(Int) = 1` | Constrain scalar writes. Native arrays and hashes do not accept this attribute. |
| C2 | `sub add :T(Int, Int -> Int) ($a, $b)` | Parameter types followed by the result. `:T(-> Str)` takes no arguments. Include an ordinary method's invocant explicitly. |
| C3 | `:T(Int? -> Int) ($n = undef)` | The type admits undef. Perl's default makes the argument omissible. Removing the default keeps it required. |
| C4 | `(Int -> Str)` | Callback value. For a scalar use `my $f :T((Int -> Str))`. The outer parentheses delimit the attribute. |
| C5 | `a, (a -> b) -> b` | Implicitly quantified input variables. A fresh instantiation is made per call. |
| C6 | `![]`, `![IO, Exn]` | Upper bound on tracked effects. Omit the bound for inference. |

```perl
sub apply :T(a, (a -> b) -> b) ($x, $f) { $f->($x) }
my $n = apply(2, sub ($x) { $x + 1 });
```

The first argument sets a to Int. The callback is checked with an Int parameter. Its result sets b to Int. The generic function body has to work for arbitrary a and b. The example in `example/types.pl` also covers literal checking and alias expansion.

### C7. Constrained polymorphism

`a -> Num where a <: Num` binds a parameter with a numeric upper bound. `a -> Str where Printable(a)` requires evidence for a project predicate. See [constraints and proofs](constraints.md).

### C8. Effect polymorphism

`(-> a !e) -> a !e` forwards the callback's effect row. `![IO, ..e]` adds IO. A caller can be required to prove `!e <: ![IO]` or a predicate over the row. See [effects and proofs](effects.md).

## D. Names and data

Put type definitions directly in a top-level BEGIN before use. A forward declaration is a Perl sub declaration at package level. See the [keyword index](keywords.md).

| ID | Form | What it adds |
| --- | --- | --- |
| D1 | `type Row => '{id: Int}'` | Transparent alias with the same representation and type identity. |
| D2 | `refine Port => 'Int', sub ($n) { 1 <= $n && $n <= 65535 }` | Predicate-checked subset. A successful Port construction preserves the scalar. |
| D3 | `newtype UserId => 'Int'` | Nominal wrapper with a checked constructor and `UserId::unwrap($id)`. |
| D4 | `data Lookup => Found => 'UserId', Missing => '()'` | Closed set of tagged constructors. Each carries zero or one value. Use a record to bundle fields. |
| D5 | `match($value, Found => sub ($id) { ... }, Missing => sub { ... })` | Exhaustive elimination. Each arm occurs once with the corresponding payload count. |
| D6 | `sub read_port :T(-> Int? ![IO]);` | Trusted forward declaration outside BEGIN. No body is installed. |
| D7 | `type qw(Box a) => '{value: a}'` | Transparent [type family](generics.md), applied as `Box(Int)`. |
| D8 | `data qw(Result a e) => Ok => 'a', Err => 'e'` | Tagged family, applied as `Result(Int, Str)`. |

```perl
use v5.40;
use Kataron -runtime;

BEGIN {
    newtype UserId => 'Int';
    data Lookup => Found => 'UserId', Missing => '()';
}

sub describe :T(Lookup -> Str) ($result) {
    match($result,
        Found   => sub ($id) { "user " . UserId::unwrap($id) },
        Missing => sub { "no user" },
    )
}
```

A union suffices when only the set of possible values matters. Use tagged data when two cases can carry the same representation and the caller must distinguish them. A type alias only names a shape. A refinement requires construction evidence and can be used at its base type. A newtype requires explicit extraction.

## E. Inference and evidence

| ID | Operation | Scope |
| --- | --- | --- |
| E1 | Synthesis and checking | Infer expressions, check fresh values against a destination, retain invariant mutable aliases. |
| E2 | Control flow | Narrow with defined and truth tests, join live branches and track subsequent stores. |
| E3 | `prove 'Port <: Num'`, `prove 'Printable(Int)'` | Discharge a structural or project proposition during static checking. |
| E4 | `instance`, `fact`, `rule`, `goal` | Define predicate instances or a project theory and require derivations relative to it. |
| E5 | `Kataron::Library`, `Kataron::Adapter` | Share aliases and refinements, expose runtime predicates and object constraints. |
| E6 | `-check`, `-runtime` | Run the analyzer at CHECK, or install value validators. Can be combined. |

See [typing rules](typing.md), [extensions](extensions.md), [project inference](rules.md) and [phase ordering](phases.md).
