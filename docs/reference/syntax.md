# Kataron syntax

For [direct execution](tools.md#direct-execution), start each file with `use Kataron;` and run `perl script.pl`. Use `:runtime` for explicit validation and dictionary resolution. The CLI and LSP check this notation directly. The standalone suite exercises the examples below, with earlier type and predicate declarations in scope where needed. The [standalone runner](tools.md#running-inline-contracts) also compiles and runs the examples on Perl 5.40+. Only the computed declaration example needs an explicit materialization step. See [runtime checks](magic.md) for the guarantees at each boundary.

## Read a signature

```kataron
use v5.40;
use Kataron;

def Mapper<A: Type, B: Type, E: Effect>: Type = [E](A) -> B;

sub transform<A: Type, B: Type, E: Effect>[E](
    $xs: ArrayRef<A>,
    $f: Mapper<A, B, E>,
): ArrayRef<B> {
    [map { $f->($_) } @$xs]
}

my $double: [Pure](Int) -> Int = sub ($x: Int): Int { $x * 2 };
my $numbers = transform([1, 2, 3], $double);
```

Read `transform` from left to right. It binds two value types and one effect, propagates the callback's effect bound, takes an array reference and a callback, and returns an array reference. This call infers `A = Int`, `B = Int` and `E = Pure`. Calls retain Perl syntax.

| Position | Purpose | Example |
| --- | --- | --- |
| `<...>` | Bind static parameters or apply a static argument list | `<T: Type>`, `ArrayRef<Int>` |
| `[...]` | Bound the effects of calling a subroutine | `[IO]` |
| `(...)` | Bind or pass value arguments | `($x: T)`, `identity(42)` |
| `:` | Classify a binding or specify an implementation's result | `$x: T`, `def Box: Type -> Type` |
| `->` | Connect inputs to an output in a type, kind or implication | `[Pure](Int) -> Str` |
| `where` | State premises shared by a declaration or a group | `where IsSerializable<T>` |

The declaration keywords are `def`, `impl` and `where`. `my` and `sub` keep their Perl roles. `axiom()`, `auto_prove()`, `decide`, `validate` and `match` are built-in operations. Examples below are independent fragments and reuse names.

## Values, arrays and tuples

```kataron
my $inferred = 42;
my $n: Int = 42;
my $price: Num = 12.5;
my $name: Str = 'Alice';
my $ready: Bool = true;
my $missing: Undef = undef;
my $id: Int | Str = 42;

my @numbers: Array<Int> = (1, 2, 3);
my %scores: Hash<Int> = (Alice => 100);
my $counter: ScalarRef<Int> = \$n;
my $numbers: ArrayRef<Int> = [1, 2, 3];
my $scores: HashRef<Int> = +{ Alice => 100 };
my $index: HashRef<ArrayRef<Int>> = +{ Alice => [1, 2] };

def Entry: Type = Tuple<Int, Str>;

sub entry(): Entry { return (42, 'Alice') }

sub swap<A: Type, B: Type>($x: A, $y: B): Tuple<B, A> {
    return ($y, $x);
}

my @pair: Entry = entry();
my $pair: TupleRef<Int, Str> = [entry()];
my @entries: Array<TupleRef<Int, Str>> = ([entry()], [entry()]);

my ($i, $s) = @pair;
my ($key: Int, $label: Str) = entry();
my ($code, $text): Entry = $pair->@*;
my (undef, $second) = entry();
my ($first, @rest) = (42, 'Alice', true);
my ($word, $number) = swap(entry());
```

- `Array<T>` describes homogeneous storage. `Tuple<A, B>` describes a fixed sequence of slots in an array, argument list or list result. `swap(entry())` gets two arguments and yields `Tuple<Str, Int>`.
- `ArrayRef<T>` and `TupleRef<A, B>` each occupy one scalar slot. Preserve a nested sequence with a reference. A list assignment from `$pair` alone receives the reference as its first item. Dereference it to obtain the slots.
- Follow [Perl list semantics](https://perldoc.perl.org/perlsub). Ignore surplus items, fill missing scalar slots with `undef` and let the first array on the left consume the remainder. Here `@rest` has shape `Tuple<Str, Bool>`. Reject a missing item if its target excludes `Undef`.
- A scalar read of `@pair` gives its length. A sub with only a multiple-result contract has no declared scalar result. Diagnose a scalar use of `entry()`. Use `my ($first) = entry();` to select the first result or `[entry()]` to capture all of them.
- `Any` is the upper bound for values. `Never` describes no normal return. `Void` discards a result. `Undef` describes one value.

## Records and refinements

Use `+{ ... }` for both record types and [anonymous hashes](https://perldoc.perl.org/perlref). Use `:` between a field and its type, and Perl's `=>` between a key and its value. Bare braces delimit a body or a refinement.

Record keys can contain dot-separated identifier segments. In `+{ client.version: Str, client.trace?: Bool }`, the first field is read as `$row->{'client.version'}`. The dot belongs to the literal hash key. A nested hash requires a nested record.

`IO::Handle` denotes a Perl filehandle. A successful lexical open gives this type. Runtime matching accepts an unblessed glob with an IO slot or an instance of IO::Handle. Closing the handle does not remove its IO slot. Readability, errors and the lifetime of the open resource require separate checks.

```kataron
def Positive: Type = Int { $_ > 0 };
def Even: Type = Int { $_ % 2 == 0 };
def PositiveEven: Type = Positive & Even;
def Port: Type = Int { 1 <= $_ && $_ <= 65535 };
def NonEmpty: Type = Str { length($_) > 0 };
def NonEmptyArray<T: Type>: Type = ArrayRef<T> { scalar @$_ > 0 };
def PositiveArray: Type = ArrayRef<Int { $_ > 0 }>;
def Range: Type = +{ min: Int, max: Int } { $_->{min} <= $_->{max} };

def Identifiable: Type = +{ id: Int };
def Named: Type = +{ name: NonEmpty };
def User: Type = Identifiable & Named & +{
    email?: Str,
    nickname: Str | Undef,
    address?: Str | Undef,
    tags: ArrayRef<Str>,
    metadata: HashRef<Str>,
};

my $user: User = +{
    id       => 42,
    name     => 'Alice',
    nickname => undef,
    tags     => ['admin'],
    metadata => +{},
};

my ($id, $name) = $user->@{qw(id name)};
my ($mail) = $user->@{qw(email)};

def WithName<R: Row>: Type = +{ name: NonEmpty, ..R };

sub rename_user<R: Row>(
    $u: +{ name: NonEmpty, ..R },
    $name: NonEmpty,
): WithName<R> {
    +{ %$u, name => $name }
}
```

`$_` denotes the read-only subject of the nearest refinement. In `PositiveArray` it denotes each element. In `NonEmptyArray` it denotes the whole reference. `..R` binds the remaining field types so that `rename_user` preserves them.

| Field | May be absent | May contain `undef` |
| --- | --- | --- |
| `x: Str` | No | No |
| `x?: Str` | Yes | No |
| `x: Str \| Undef` | No | Yes |
| `x?: Str \| Undef` | Yes | Yes |

Reserve `?` for key presence. A read of `email` has type `Str | Undef` because a missing key also reads as `undef`. Use `exists` to test presence.

## Constructors and matching

```kataron
def Id: Type = Int;
package UserId {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub UserId($v: Int): UserId { bless +{value => $v}, 'UserId' }
package Some {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Some<T: Type>($v: T): Some<T> { bless +{value => $v}, 'Some' }
package None {
    def __PACKAGE__: Type;
}
sub None(): None { bless +{}, 'None' }
def Option<T: Type>: Type = Some<T> | None;
package Ok {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Ok<T: Type>($v: T): Ok<T> { bless +{value => $v}, 'Ok' }
package Err {
    def __PACKAGE__<E: Type>: Type { value: E }
    sub value($self): E { $self->{value} }
}
sub Err<E: Type>($v: E): Err<E> { bless +{value => $v}, 'Err' }
def Result<T: Type, E: Type>: Type = Ok<T> | Err<E>;
package Leaf {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Leaf<T: Type>($v: T): Leaf<T> { bless +{value => $v}, 'Leaf' }
package Branch {
    def __PACKAGE__<T: Type>: Type { value: TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>> }
    sub value($self): TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>> { $self->{value} }
}
sub Branch<T: Type>($v: TupleRef<Leaf<T> | Branch<T>, Leaf<T> | Branch<T>>): Branch<T> { bless +{value => $v}, 'Branch' }
def Tree<T: Type>: Type = Leaf<T> | Branch<T>;

my $id: UserId = UserId(42);
my $absent: Option<Int> = None();
my $tree: Tree<Int> = Branch([Leaf(1), Leaf(2)]);

sub unwrap_or<T: Type>($option: Option<T>, $fallback: T): T {
    match($option,
        Some => sub ($x) { $x->value },
        None => sub ($none) { $fallback },
    )
}
```

Each package owns its implementation. The package contract gives its instances nominal identity. The union lists the permitted results. A match handler receives the whole object. No constructor is installed by a type declaration.

### Declaring package and receiver class

`__PACKAGE__` in a type position denotes an instance of the package that contains the declaration. A return type of `__CLASS__` preserves the class used to invoke the method. Ordinary Perl expressions retain their usual meaning.

```perl
package App::User {
    def __PACKAGE__: Type { id: Int }
    sub new($class, $id: Int): __CLASS__ { bless +{ id => $id }, $class }
    sub id($self): Int { $self->{id} }
    sub copy($self): __CLASS__ { ref($self)->new($self->id) }
    sub base($self): __PACKAGE__ { __PACKAGE__->new($self->id) }
}
```

An inherited `copy` on an `App::Admin` returns an `App::Admin`. The same call to `base` returns an `App::User`. A plain hash with an integer `id` satisfies the structural type `+{ id: Int }` only. Use `def __PACKAGE__: Type;` to keep the representation opaque.

### Mouse and built-in classes

The same contract can supply type variables for literal `has` declarations and native fields. The following declarations occur in `example/packages.pl`.

```perl
package App::Result::Ok {
    use Mouse;
    def __PACKAGE__<T: Type>: Type { raw: T }
    has raw => (is => 'ro', required => 1, init_arg => 'item', reader => 'value');
    sub unwrap($self): T { $self->value }
}

class App::Result::Err {
    def __PACKAGE__<E: Type>: Type { error: E }
    field $error :param :reader;
    method reason(): E { $error }
}

def Result<T: Type, E: Type>: Type = App::Result::Ok<T> | App::Result::Err<E>;

sub lookup($id: Int): Result<Int, Str> {
    return App::Result::Err->new(error => 'missing') if $id < 0;
    return App::Result::Ok->new(item => $id);
}

sub show($r: Result<Int, Str>): Str {
    if ($r isa App::Result::Ok) { return "id=" . $r->unwrap }
    else { return $r->reason }
}
```

Run this example with Mouse installed and the Perl `class` feature enabled. The constructor takes `item`, the storage slot is `raw` and the public reader is `value`. The checker uses the corresponding roles of `:param` and `:reader` on native fields. A concrete field can also be written as `field $id: Int :param :reader;`. A conflicting explicit annotation is an error.

The true branch of `isa` selects the matching class. The remaining alternatives flow into the false branch. A missing return for a remaining class in a typed function is reported as `NonExhaustive`. Use `match` with quoted, fully qualified class names for exact package dispatch.

A method on a union can take arguments when every arm supplies an annotated or fully inferred call contract. The checker evaluates arguments once, checks each signature with its own receiver and type arguments, and requires all reachable preconditions. It joins results, accumulates effects and invalidates any storage a branch may change. An argument accepted by just one arm is insufficient. Narrow the receiver when dispatch is unresolved. An explicitly typed match handler must accept the object for its arm.

## Named and anonymous functions

```kataron
sub identity<T: Type>($x: T): T { $x }

def Identity: Type = <T: Type>[Pure](T) -> T;
my $id: Identity = sub<T: Type>($x: T): T { $x };
my $also_id: Identity = \&identity;

def Endo<T: Type>: Type = [Pure](T) -> T;
def Supplier<T: Type, E: Effect>: Type = [E]() -> T;
def Consumer<T: Type, E: Effect>: Type = [E](T) -> Void;
def Predicate<T: Type>: Type = [Pure](T) -> Bool;

sub use_identity($f: <T: Type>[Pure](T) -> T): Tuple<Int, Str> {
    return ($f->(42), $f->('Alice'));
}

sub greet($name: Str = 'World'): Str { "Hello, $name" }
```

An implementation uses `sub`. Its type omits `sub`. `Endo<Int>` fixes the argument type once. `Identity` lets each call choose its own type, including both calls inside `use_identity`. Perl defaults control argument omission. Accepting `Undef` alone keeps the argument required.

## Static functions and kinds

```kataron
def Box<T: Type>: Type = +{ value: T };
def Wrap: Type -> Type = def<T: Type> { +{ value: T } };
def Either: (Type, Type) -> Type = def<A: Type, B: Type> { A | B };

def Twice<F: Type -> Type, T: Type>: Type = F<F<T>>;
def Nested: Type = Twice<Box, Int>;
def Matrix: Type = Twice<ArrayRef, Num>;
def Inline: Type = Twice<def<T: Type> { +{ value: T } }, Int>;
my $nested: Nested = +{ value => +{ value => 42 } };

def IsPositive($n: Int): Prop = $n > 0;
def IsEven: Int -> Prop = def ($n: Int) { $n % 2 == 0 };
def IsPositiveEven($n: Int): Prop = IsPositive($n) & IsEven($n);
def IsNullable<T: Type>: Prop = IsSubtype<Undef, T>;
def IsEquivalentType<A: Type, B: Type>: Prop =
    IsSubtype<A, B> & IsSubtype<B, A>;

def IsFunctor: (Type -> Type) -> Prop = axiom();
impl IsFunctor<ArrayRef> = axiom();
```

A named `def` binds a static term. An anonymous `def` constructs one in place. `Box` and `Wrap` both have kind `Type -> Type`. The higher-kinded parameter `F` accepts the constructor `Box` before it is applied. `Matrix` expands to `ArrayRef<ArrayRef<Num>>`.

| Expression | Classification | Meaning |
| --- | --- | --- |
| `42` | `Int` | A value |
| `Int` | `Type` | A value type |
| `Box` | `Type -> Type` | A type constructor |
| `IsPositive` | `Int -> Prop` | A predicate on values |
| `IsPositive(42)` | `Prop` | A proposition |
| `p` in `def p: IsPositive(42) = auto_prove();` | `IsPositive(42)` | A proof term |
| `decide(IsPositive(42))` | `Bool` | An executable decision |
| `IO` | `Effect` | An effect bound |

`Prop` stands for proposition. A false proposition also has classification `Prop`. Its classification alone supplies no proof.

| Domain | `A \| B` | `A & B` | Order |
| --- | --- | --- | --- |
| `Type` | Union | Intersection | `IsSubtype<A, B>` |
| `Prop` | Disjunction | Conjunction | `Implies<A, B>` |
| `Effect` | Union of allowed effects | Common allowed effects | `IsSubset<A, B>` |

An intersection requires one value satisfying both types. A conjunction needs evidence for both propositions. Use `IsEqual`, `IsDisjoint` and `IsInhabited` where the domain supports the corresponding relation.

## Effects at the call boundary

```kataron
def IO: Effect = axiom();
def Network: Effect = axiom();
def FileRead: Effect = axiom();
def FileWrite: Effect = axiom();
def Exception: Effect = axiom();

def FileSystem: Effect = FileRead | FileWrite;
def External: Effect = IO | Network | FileSystem;
def Local: Effect = External - Network;
def LocalFiles: Effect = Local & FileSystem;
def WithoutNetwork: Effect -> Effect = def<E: Effect> { E - Network };

def IsOffline<E: Effect>: Prop = IsDisjoint<E, Network>;
def IsReadOnly<E: Effect>: Prop = IsDisjoint<E, FileWrite>;
def Offline: Kind = Effect { IsOffline<$_> };
def ReadOnly: Kind = Effect { IsReadOnly<$_> };
def Numeric: Kind = Type { IsSubtype<$_, Num> };
def Decidable: Kind = Prop { IsDecidable<$_> };

def Logger: Type = [IO](Str) -> Void;
def LoggerFactory: Type = [Pure](Str) -> ([IO](Str) -> Void);

sub make_logger($prefix: Str): Logger {
    sub[IO]($message: Str): Void { say "$prefix$message"; return }
}

my $log = make_logger('n=');   # Pure
$log->('42');                  # IO

sub apply<A: Type, B: Type, E: Effect>[E]($x: A, $f: [E](A) -> B): B {
    $f->($x)
}

sub logged<T: Type, E: Effect>[E | IO]($f: [E]() -> T): T {
    say 'calling';
    $f->()
}

sub compose<A: Type, B: Type, C: Type, E: Effect, F: Effect>[E | F](
    $x: A, $f: [E](A) -> B, $g: [F](B) -> C,
): C {
    $g->($f->($x))
}

sub inspect<T: Type, E: Offline & ReadOnly>[E]($f: [E]() -> T): T {
    $f->()
}
```

Omit the bound to request inference from a body. A missing bound on a bodyless declaration gives no guarantee. `[Pure]` excludes tracked effects and does not prove termination. `[AnyEffect]` imposes no restriction. `[IO]` permits IO without requiring it. `[E]` preserves the caller's bound, including `Pure`.

The union `E | F` describes possible effects without encoding order. A bound such as `[E - Exception]` requires evidence that exceptions cannot escape. A subtraction in an annotation cannot handle an exception. Declaring opaque labels with `axiom()` also needs a rule for label identity before the checker can establish disjointness.

## Refinements and contracts

```kataron
def Positive: Type = Int { $_ > 0 };
def Maximum: Type = [Pure]($x: Int, $y: Int) ->
    (Int { $_ >= $x && $_ >= $y });

sub divide($x: Num, $y: Num { $_ != 0 }): Num { $x / $y }

sub maximum($x: Int, $y: Int): (Int { $_ >= $x && $_ >= $y }) {
    $x >= $y ? $x : $y
}

sub workers($requested: Int): Positive {
    maximum($requested, 1)
}

sub clamp(
    $x: Int, $min: Int, $max: Int,
): (Int { $min <= $_ && $_ <= $max })
    where $min <= $max
{
    return $min if $x < $min;
    return $max if $x > $max;
    return $x;
}
```

Parenthesize a refined return type to distinguish its predicate from the body. The caller establishes argument refinements and `where` premises. The implementation establishes the result refinement at every normal return. A caller may then rely on it. For example, `maximum($requested, 1)` returns an integer at least one, which discharges the `Positive` requirement in `workers`.

### Runtime evidence

```kataron
def IsPort($n: Int): Prop = 1 <= $n && $n <= 65535;
def Port: Type = Int { IsPort($_) };

my $known: Port = 8080;

sub port_or_none($n: Int): Option<Port> {
    if (decide(IsPort($n))) {
        my $checked: Port = $n;
        return Some($checked);
    }
    return None();
}

sub check_port($n: Int): Result<Port, ValidationError> {
    validate<Port>($n)
}
```

A literal such as `70000` refutes the contract. An unknown input leaves an obligation open. An executable decision or a successful validation can supply evidence for that value. A recognized Perl guard can provide the same branch fact. Mutations and writes through aliases invalidate facts they may affect. Skipping a runtime check requires valid evidence at the use site.

## Prefix and postfix where

A refinement restricts one subject. `where` introduces premises for a declaration. A postfix clause follows the right-hand side of an expression declaration, or the complete signature before a subroutine body.

```kataron
def IsSerializable: Type -> Prop = axiom();

impl<T: Type> IsSerializable<ArrayRef<T>>
    = axiom()
    where IsSerializable<T>;

impl<T: Type> IsSerializable<Option<T>>
    = axiom()
    where IsSerializable<T>;

sub restricted<T: Type, E: Effect>[E]($f: [E]() -> T): T
    where IsSubset<E, IO | FileRead>
{
    $f->()
}
```

A prefix block binds its parameters once and shares its premises. These two `impl` declarations are the grouped spelling of the first two above. Use either spelling for the same rules.

```kataron
where<T: Type> (IsSerializable<T>) {
    impl IsSerializable<ArrayRef<T>> = axiom();
    impl IsSerializable<Option<T>> = axiom();
}
```

Each enclosed declaration inherits the static binders and premises. The caller or resolver must still discharge those premises after substitution. The block introduces no unconditional fact and runs no Perl branch. Here `axiom()` explicitly trusts each conditional rule. Replacing it with `auto_prove()` would require an independent derivation.

```kataron
where<T: Type> (IsSubtype<T, Num>) {
    def Vector: Type = ArrayRef<T>;
    def Matrix: Type = ArrayRef<ArrayRef<T>>;

    sub twice($x: T): Num { $x + $x }
}

where<E: Effect> (IsOffline<E> & IsReadOnly<E>) {
    sub run<T: Type>[E]($f: [E]() -> T): T { $f->() }
    sub run_twice<T: Type>[E]($f: [E]() -> T): Tuple<T, T> {
        return ($f->(), $f->());
    }
}

where<T: Type> (IsSerializable<T>) {
    where<E: Effect> (IsOffline<E>) {
        sub process[E]($x: T, $f: [E](T) -> Str): Str { $f->($x) }
    }
}
```

Nested blocks accumulate premises. In the final example, `process` is polymorphic in both `T` and `E` and requires both `IsSerializable<T>` and `IsOffline<E>`. An inner declaration can bind additional parameters, as `run` does. An ordinary Perl `if` still controls execution.

## Named terms, anonymous terms and impl

`def` makes a term available by name. An inline term needs no declaration. `impl` makes a checked term available to implicit search by its required type or proposition. The right-hand side is checked before registration so a declaration cannot justify itself.

```kataron
def Printable<T: Type>: Type = +{ display: [Pure](T) -> Str };
def Comparable<T: Type>: Type = +{ compare: [Pure](T, T) -> Int };

def int_printer: Printable<Int> = +{
    display => sub ($x: Int): Str { "$x" },
};

impl Printable<Int> = int_printer;
impl Printable<Str> = +{ display => sub ($x: Str): Str { $x } };
impl Comparable<Int> = +{
    compare => sub ($x: Int, $y: Int): Int { $x <=> $y },
};

sub render<T: Type>($printer: Printable<T>, $x: T): Str {
    $printer->{display}->($x)
}

my $text = render(int_printer, 42);
```

A dictionary supplies executable methods. A proposition such as `IsSerializable<Int>` alone supplies no serializer. The example passes the dictionary explicitly. Use `my $d = resolve<Comparable<Int>>();` to retrieve the matching implementation. Resolution compares expanded structural types. A generic head can bind its parameters from the request. Any premises are checked after substitution. Duplicate and subsumed instances are rejected when registered, and ambiguous searches fail. Declare implementations before executing a lookup in the same package.

### Proof terms

```kataron
def Positive: Type = Int { $_ > 0 };
def positive_is_int: IsSubtype<Positive, Int> = auto_prove();
impl IsSubtype<Positive, Int> = positive_is_int;

# Assume subtype_transitive is an independently checked lemma.
def positive_is_num: IsSubtype<Positive, Num> = subtype_transitive(
    positive_is_int,
    auto_prove<IsSubtype<Int, Num>>(),
);

def identity_proof<P: Prop>: (P) -> P = def ($p) { $p };
def keep_proof<P: Prop>($p: P): P { $p }

def compose_proofs<P: Prop, Q: Prop, R: Prop>:
    ((P) -> Q, (Q) -> R) -> ((P) -> R)
    = def ($f, $g) { def ($p) { $g->($f->($p)) } };

impl IsPositive(42) = auto_prove();
impl IsSerializable<Int> = axiom();
impl<A: Type, B: Type> IsSerializable<Tuple<A, B>>
    = axiom()
    where IsSerializable<A> & IsSerializable<B>;
```

| Expression | What the checker needs |
| --- | --- |
| `axiom()` | Introduce a primitive or trust a premise explicitly. Record that dependency. |
| `auto_prove()` | Construct evidence for the expected proposition and verify it. Failure leaves an open obligation. |
| `auto_prove<P>()` | Construct inline evidence with an explicit target. No implicit registration. |
| `def p: P = term;` | Check the term against `P` and bind the name `p`. |
| `impl P = term;` | Check the term against `P` and register the evidence for search. |

In a proof position `(P) -> Q` expresses implication. A proof function must pass the logical checker's restrictions, including termination. Arbitrary Perl execution, an exception or an unchecked assertion cannot discharge an obligation. Structural facts that justify removing runtime checks still require verification against the actual program.

## Computed declarations and implementation scope

```kataron
def Id: Type = Int;

BEGIN {
    my $name = 'RequestId';
    my $base = 'Int';
    def $name: Type = $base;

    for my $t (qw(Int Str Bool)) {
        impl IsSerializable<$t> = axiom();
    }
}
```

Use the same declaration grammar at file scope, inside subroutines and in phase blocks. Literal declarations need neither quotes nor `BEGIN`. The example uses `BEGIN` because Perl computes the names and operands.

The checker reads literal declarations. The computed declarations above produce `Unchecked` because the analyzer never executes `BEGIN`. Refinement inference uses selected guards and simple comparisons. Proof lambdas use anonymous `def`. Runtime dictionary methods keep `sub`. Proofs support lexical variables, abstraction and application. Use `kataron materialize input.pl > frozen.pl` on a trusted source file to record scalar splices as literal declarations. The result can be checked with `--strict` and executed with `kataron run`. Computed declarations do not grant evidence to a static editor session. An arbitrary Perl program cannot serve as a proof term. See [type imports](extensions.md), [proof obligations](constraints.md) and [runtime checks](magic.md).

## Local static definitions

A `def` inside a routine, anonymous subroutine or ordinary block becomes
visible after its declaration and ends at the closing brace. It can shadow
an outer name. Repeating the name in the same block is an error. Local
definitions are private even if an export list mentions them.

```kataron
use v5.40;
use Kataron;
def Item: Type = Int;
sub keep<T: Type>($x: T): T {
    def Item: Type = T;
    my $copy: Item = $x;
    $copy
}
my $answer: Item = keep(42);
```

The inner `Item` captures `T`. Only parameters declared by the alias itself
take explicit arguments. Package bodies and declarations directly inside
top-level compilation phases still supply package names. Prefix `where`
groups add binders and premises to their declarations.

## Type functions

A type definition can omit its result classification when its body
determines a type or a type function. The following works inline in
`.pl` and `.pm`. The definitions can also live in a separate `.pt` package.

```kataron
use v5.40;
use Kataron;
def Id = Int;
def Optional<T: Type> = T | Undef;
def optional($t: Type): Type { $t | Undef }
def Maybe = optional;
def Box = def<T: Type> { +{ value: T } };
def twice($f: Type -> Type, $t: Type): Type {
    my $once = $f->($t);
    return $f->($once);
}
def Matrix = twice(ArrayRef, Id);
def A = twice<Maybe, Int>;
def B = twice(def ($t: Type) { Box($t) }, Int);
def Pair<T: Type>($u: Type) { TupleRef<T, $u> }
my $pair: Pair<Int>(Str) = [42, 'ok'];
my $matrix: Matrix = [[42]];
my $boxed: B = +{ value => +{ value => 42 } };
my $maybe: Optional(Int) = undef;
```

`A` reduces to `Int | Undef`. Both `Box<Int>` and `Box(Int)` apply one
argument group. `Pair<Int>(Str)` has two groups and cannot be written as
`Pair(Int, Str)`. A nullary function such as `def item(): Type = Int;`
requires `item()`. Use `def Alias = item;` to preserve the function itself.

Type functions support typed parameters, immutable `my` bindings, a final
expression or a final `return`. Higher-order arguments accept unconstrained
type functions of the expected arity. A function can discard its input.
Its classification supplies no inverse. Static evaluation never calls Perl
subroutines. See also [static values](#static-values).

## Higher-order static values

A function classification describes one argument group. Arrows associate to
the right. A later group closes over the earlier parameters, so applying
only the first group can produce another function. Both the named and
anonymous forms use lexical capture.

```kataron
def add($a: Int)($b: Int): Int { $a + $b }
def twice_int($f: Int -> Int, $x: Int): Int { $f->($f->($x)) }
def plus_two = add<2>;
def Answer = twice_int(plus_two, 38);
def Same = twice_int(def ($n: Int) { $n + 2 }, 38);
```

Both results are 42. The classification of `add` is `Int -> Int -> Int`.
Writing `add(2, 38)` would require `(Int, Int) -> Int`. Function arguments
can themselves consume functions, as in `(Int -> Int) -> Int`. A computed
type may appear directly in an annotation. A function or integer cannot
occupy a type position. The reducer checks closures, calls and both
branches before running a selected expression.

The same parameter parser accepts angle groups and parenthesized groups.
A partially applied structural constructor also captures its earlier groups.

```kataron
def Plus<N: Int>($x: Int): Int { N + $x }
def Increment = Plus<1>;
def PairWith<T: Type>($u: Type) = TupleRef<T, $u>;
def WithInt = PairWith(Int);
def Mixed = WithInt<Str>;
def strip($f: Effect -> Effect, $e: Effect): Effect { $f->($e) }
def DropIO = def<E: Effect> { E - IO };
def LocalEffects = strip(DropIO, IO | State);
```

Effect functions use the same lexical environment and application checks.
Their bodies are checked at the definition site. A delayed intersection or
difference keeps its row variables until the caller supplies them.

A computed type can also appear inside a record or tuple. Component
expressions are checked with the surrounding parameters in scope.

```kataron
def choose($t: Type): Type {
    if (intrinsic::same_type($t, Int)) { Str } else { Bool }
}
def Box<T: Type> = +{ value: choose(T), original: T };
def Selected = Box(Int);
```

Here `Selected` is `+{ original: Int, value: Str }`. The test runs when
`Box` receives its argument. If an enclosing Perl subroutine supplies a
symbolic type and the comparison still depends on it, the checker rejects
the unresolved comparison. It cannot assume the negative branch.

## Static products

Parentheses with commas construct a product. The result classification
records each component. Local destructuring checks the component count and
evaluates the right-hand side once. A product occupies one argument slot.

```kataron
def split_count($n: Int): (Int, Int) = ($n / 2, $n % 2);
def restore($parts: (Int, Int)): Int {
    my ($whole, $rest) = $parts;
    $whole * 2 + $rest
}
def Restored = restore(split_count(43));
```

The same mechanism lets a static rule compute several conclusions from
one immutable input. Returning a product grants no write authority.

## Static values

Static modules and inline definitions share a bounded reducer. An `Int`
parameter requires an integer. Arithmetic checks overflow, division by zero
and out-of-range literals. Division truncates towards zero. Comparisons
return `Bool`. Both branches must type-check with the same classification.
Only the selected branch runs.

```kataron
def Double = def ($n: Int) { $n * 2 };
def select_type($n: Int): Type {
    if ($n == 42) { Int } else { Str }
}
def N = Double<21>;
def Answer = select_type(N);
```

A static module may also contain proof functions, checked evidence, effect
declarations and static implementations. A Perl routine in a `.pt` file
still needs a complete signature and must omit its body. Use an inline
declaration when the implementation and its contract belong together.

Functions can construct [rules and proof goals](../rules/providers.md)
from `Str` arguments. A `Rule` or `Goal` value is registered only when
bound unconditionally at module level. Neither form executes target Perl.
