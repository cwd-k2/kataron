# Generics

Start type names with an uppercase letter and type variables with a lowercase letter. Write the same variable twice to require a relationship between the two positions.

```perl
sub id    :T(a -> a) ($x) { $x }
sub first :T([item] -> item?) ($xs) { $xs->[0] }
sub apply :T(a, (a -> b) -> b) ($x, $f) { $f->($x) }
```

The first signature means “for every type a, given an a, return an a”. Each call chooses a fresh substitution. In `apply(2, sub ($n) { 'ok' })`, the first argument fixes `a` to Int and the callback result fixes `b` to Str.

## Where variables come from

| Position | Binds | Can refer to |
| --- | --- | --- |
| Named function, including a forward declaration | Lowercase type names in inputs, including nested callback results | The same variables in the result, requirements and body |
| Callback | No separate quantifier | The enclosing signature |
| Scalar annotation | Nothing | Parameters of the surrounding function |
| `type`, `data` | Ordered parameters in the head | Those parameters in the definition |
| `instance` | Variables in the conclusion | The same variables in its premises |
| `prove` | Nothing | Closed types only |

A field label, effect name or Perl parameter never binds a type variable. `a -> b`, `{a: Int} -> a` and `a -> a where Show(b)` are errors. The spelling `int` in input position introduces a variable. Use `Int` for the built-in integer type. The word `where` is reserved in type-variable positions.

## Definitions and applications

```perl
use v5.40;
use Kataron -runtime;

type Pair(a, b) = {first: a, second: b};
data Result(a, e) = Ok(a) | Err(e);

sub swap :T(Pair(a, b) -> Pair(b, a)) ($p) {
    +{first => $p->{second}, second => $p->{first}}
}

sub or_else :T(Result(a, e), a -> a) ($r, $fallback) {
    my $default :T(a) = $fallback;
    match($r, Ok => sub ($x) { $x }, Err => sub ($error) { $default })
}

my $result :T(Result(Int, Str)) = Ok(42);
say or_else($result, 0);
```

Write `Pair(a, b)` to bind parameters in the definition and `Pair(Int, Str)` to apply the family. In `Ok(a) | Err(e)`, each constructor takes a single payload. Use a bare name for an empty case. An alias expands transparently, including inside a callback or another alias. All arguments must be supplied and each parameter name must be unique.

Tagged data retains its family identity. `Ok(42)` fixes the success type to Int and leaves the error slot vacant. A destination can fill the vacant slot. The checker displays a vacant slot as `_`. This is diagnostic notation. Occupied slots are invariant. A match on `Result(Int, Str)` gives the success handler an Int and the error handler a Str. Both handlers are required.

## Open record rows

```perl
sub keep :T({id: Int, ..r} -> {id: Int, ..r}) ($x) { $x }

my %entry = (id => 1, title => 'Kataron');
my $row = keep(\%entry);
my $title :T(Str) = $row->{title};
```

An ordinary `{id: Int}` contract allows other keys but only promises id. Here `..r` captures the remaining known fields, their types and optionality. Returning a fresh `{id => 1}` loses the tail and fails. A call can also supply a hash reference literal directly. Passing a bare hash to a Perl function flattens it into arguments.

A row variable must first appear in an input. It follows at least one explicit field and is last inside its braces. Reuse it with the same set of explicit keys. Repeated inputs must agree on the tail. The body can only access keys known by name. A variable bound this way has no relationship to a type variable `r` or an effect variable `!r`.

The checker recognizes literal key/value initializers of lexical hashes referenced with `\%name`. Dynamic lists, arbitrary mutation through aliases and general row extension or subtraction are outside this subset. At runtime the validator compares the keys and observable value categories of the tail within one call.

## Requirements and runtime checks

```perl
sub twice :T(a -> Num where a <: Num) ($n) { $n + $n }
```

The body can use the numeric bound. Returning an arbitrary Num as `a` would be unsound for an Int caller. The [proof checker](constraints.md) discharges the bound at each resolved call.

The runtime checks observable Perl categories per invocation and checks the selected payload of an applied data type. A callback is checked as a code reference. [CODE Magic](magic.md#function-boundaries) shares the active invocation's bindings across arguments, typed locals and consumed results. Recursive calls get fresh bindings. Returning early or throwing an exception restores the caller's bindings. A closure invoked after its defining call has returned cannot recover that dynamic environment. Use the static checker for lexical scope and [effect checks](typing.md#calls-and-effects).
