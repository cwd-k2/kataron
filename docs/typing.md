# Typing rules and boundaries

## Two directions of information

Synthesis asks which type an expression produces in the current environment. Checking asks whether the expression fits a supplied type. Kataron uses both directions. The storage contract of a variable and its current value can differ.

```perl
my $price :T(Num?) = 0;
$price = 1.5;
$price = undef;
```

All three writes are valid. The current value starts as Int, changes to Num and ends as Undef. An unannotated lexical tracks its assignments without promising a permanent storage contract. A scalar without an initializer starts as undef. A declaration alone supplies no evidence that a value was assigned.

| Observation | Result |
| --- | --- |
| `defined $x` on a known nullable value | Remove Undef on the true branch. The false branch has Undef. |
| A true `$x` test | Remove Undef. A false test can also mean zero or the empty string. |
| `$x // $fallback` | Keep defined values including zero. Join the fallback when absence is possible. |
| Conditional with one diverging branch | Only the returning branch supplies a value. |
| Unresolved call | Emit Unchecked, invalidate narrowing of directly passed variables and mark effects uncertain. |

A union is flattened and deduplicated. Never is neutral and Any absorbs known value types. Int disappears in the presence of Num. The checker does not try to decide arbitrary predicate implications. Unknown propagates through ordinary joins and cannot serve as proof of a closed subtype claim.

## Fresh construction and sharing

```perl
my $scores :T({[Num]}) = { a => [1, 2] };
my $ids :T([Int]) = [1, 2];
my $bad :T({[Num]}) = { a => $ids };  # TypeMismatch
```

In the first line both containers are fresh. Check each integer against Num and allocate the array at that type. The last line creates a fresh hash containing an existing reference. Permitting a later write of 1.5 through that reference would invalidate the declared element type of ids. The same restriction applies when a reference is passed to a function. The checker retains per-element types during synthesis so checking a nested literal does not repeat its side effects.

| Form | Compatibility |
| --- | --- |
| Ordinary values | Reflexivity, Int below Num, refinements below their declared base |
| Union as input | Every alternative must fit |
| Union as destination | A matching alternative suffices |
| Shared mutable array or hash | Invariant element type |
| Shared record | Required fields must exist. Shared field types are invariant and optionality must agree. Absent optional fields can leave an alias check unresolved. |
| Callback | Equal parameter count, contravariant parameters, covariant result and compatible effect upper bound |

## Calls and effects

An annotated function supplies argument types to its body. An unannotated function starts with unknown parameter types. Return and effect information propagates across files by bounded iteration. No global inference of argument types from all callers is assumed.

Kataron [implicitly quantifies](generics.md) the input variables of each outer signature. Polymorphism is rank one. [Constraints](constraints.md) on the outer signature are assumed in the body and proved at each resolved call. Earlier arguments can determine the parameter types of a later inline callback. The first informative occurrence of a variable fixes its binding. Later uses are checked against it. A callback inside a generic body shares the outer parameters. Their identities are rigid. The checker does not search for a principal solution across overloads or reorder evaluation.

See [effect polymorphism](effects.md) for row variables, upper bounds and proof traces. The effect set includes IO for say, print and warn, and Exn for die and exit. The latter also produce Never. Signatures can name further effects for modeled calls. An absent bound requests inference, while an explicit empty bound forbids tracked effects. Missing effect information can leave a check unresolved. This analysis does not prove purity, termination or absence of mutation.

## Perl context and execution

A scalar use of an array supplies its length. An array reference is one value. A function returning T promises one T in list context. Returning multiple explicit values violates that contract. Unknown list expansion can prevent arity checking. A void-context caller ignores the result of any function. A declared Void result cannot be consumed as a value. The marker `'()'` in a data declaration denotes a constructor without a payload.

The CLI and LSP read source without loading Perl modules. Plain `use Kataron` enables annotations and declaration helpers. Explicit constructors check their payloads. Use `-check` to run the CLI at CHECK or `-runtime` to check scalar stores, calls to named subs and [eligible annotated closures](magic.md#function-boundaries).

The runtime can observe numeric strings as numbers and defined non-reference scalars as strings. An integer or floating-point payload also counts as numeric when a dualvar has nonnumeric display text. Bool uses Perl's boolean flag. A generic variable tracks observable categories per call. For callbacks the runtime validates a code reference. Container checks occur at the boundary. Later mutation through another alias is outside their scope. See [Perl contexts](https://perldoc.perl.org/perldata#Context) and [subroutine attributes](https://perldoc.perl.org/perlsub#Subroutine-Attributes).

## Grammar

```ebnf
signature = function [ "where" condition { "," condition } ]
condition = parameter "<:" value | effects "<:" effects | predicate
predicate = name "(" argument { "," argument } ")"
argument  = value | effects
claim     = value "<:" value | effects "<:" effects | predicate
function  = [ value { "," value } ] "->" (value | "Void") [ effects ]
effects   = "!" (parameter | "[" [ item { "," item } ] "]")
item      = uppercase identifier | ".." parameter
value     = member { "|" member }
member    = atom [ "?" ]
atom      = name | name "(" value { "," value } ")" | "[" value "]" | "{" value "}" | record
          | "(" value ")" | "(" function ")"
record    = "{" [ field { "," field } [ "," ".." parameter ] ] "}"
field     = name [ "?" ] ":" value
parameter = lowercase identifier other than "where"
```

Names use ASCII identifiers. Type variables start with lowercase letters. Type and predicate names start with uppercase letters. Application of `?` binds more tightly than union. A colon following the first key selects record syntax inside braces. The empty brace form denotes a record. Source nesting is bounded at 48 type levels. Generic expansion has an additional depth and node budget. Both parsers consume the cases in `t/fixtures/types.json`. Rust also parses the canonical rendering of every valid fixture again.
