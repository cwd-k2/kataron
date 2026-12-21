# Type system

## Values, locations and context

A declaration constrains writes. The current value can be narrower. A condition such as `defined $x` removes Undef on the true branch. A subsequent assignment changes the current type again. A false value may still be defined, so `//` and `||` have different meanings.

```perl
sub plus_one :Sig(Int? -> Int) ($n) {
    return 1 unless defined $n;
    $n + 1
}
```

`Int?` means `Int | Undef`. This function requires one argument. Use `($n = undef)` to allow omission. A field marked `key?` can be absent. A field typed `Int?` can contain undef. These are independent properties.

| Form | Meaning |
| --- | --- |
| Int, Num | Int is a subtype of Num. Division and exponentiation produce Num in general. |
| Bool, Str, Undef | Independent types. A numeric-looking string literal is a Str. |
| Any | Explicit upper bound for values. It cannot be passed to an Int parameter without refinement. |
| Never | Control does not return normally. |
| Void | Contract for discarded results. An explicit return carrying a value is diagnosed. |
| T? | Union with Undef. Missing array elements and hash values are possible. |
| ArrayRef[T], HashRef[T] | Mutable references. The key of a Perl hash is a string. |
| {name => Str, age? => Int} | Record with a required name and optional age. |
| (Int -> Str) | Callback. Parameter types are contravariant and the result is covariant. |

For a new array literal, `my $a :Sig(ArrayRef[Num]) = [1]` is valid. Passing an existing ArrayRef[Int] to a function that can write any Num would allow insertion of 1.5, so the type parameter is invariant.

A scalar use of an array yields its length. An array reference is a single value. A contract returning T expects one T in list context. The checker catches explicit multi-value returns. An argument list containing an array of unknown length is marked Unchecked. Runtime checks preserve the caller's scalar, list or void context.

## Functions

```perl
sub id :Sig(<T> T -> T) ($x) { $x }

sub format_value :Sig((Int -> Str), Int -> Str) ($format, $n) {
    $format->($n)
}

sub version :Sig(-> Str) () { "1" }
```

Type parameters are explicitly bound and instantiated at each call. A generic body must work for its declared variables. Methods written as ordinary Perl subs include their invocant in the type list, for example `:Sig(Any, Int -> Int)` with `($self, $n)`.

The optional effect set is an upper bound. `![IO]` permits tracked input/output. `![]` requires no tracked effects. Omitting it requests inference. The initial rules cover selected builtins such as say, print, warn, die and exit, as well as known calls. Unresolved calls can prevent verification. The effect set does not prove referential transparency.

## Names and data

```perl
use v5.40;
use Typist -runtime;

BEGIN {
    typedef Port => 'Int';
    newtype UserId => 'Int';
    datatype Lookup => Found => 'UserId', Missing => '()';
}

sub describe :Sig(Lookup -> Str) ($result) {
    match($result,
        Found   => sub ($id) { "user " . UserId::coerce($id) },
        Missing => sub { "no user" },
    )
}
```

A typedef expands to its underlying type. A newtype has a unique identity and a checked constructor. The generated coerce function extracts the payload. A datatype has a fixed set of tags with zero or one payload each. A record can bundle multiple fields. Each match arm must occur once and bind the appropriate payload count. Use a typed helper for an external dependency or `BEGIN { declare read_port => '-> Int? ![IO]' }` for a static declaration.

## Refined scalars

`refine Port => 'Int', sub ($n) { 1 <= $n && $n <= 65535 }` declares a checked subset of Int. The result of `Port(443)` retains its scalar representation. See [extensions](extensions.md) for libraries, subtype claims, object systems and the limits of predicate checking.

## Runtime boundary

The runtime checks observable Perl values. Perl scalars can retain numeric and string representations, so the runtime accepts numeric strings as numbers and defined non-reference scalars as strings. Bool uses Perl's boolean flag. A generic binding compares observable categories per call. Callback contracts check for a code reference. Container checks inspect the value at the boundary. Later mutation through an alias is not intercepted. The Rust checker retains distinctions such as literal syntax that runtime values can lose.
