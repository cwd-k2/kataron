# Keywords and API

Kataron uses one attribute, declaration keywords and ordinary Perl calls. This development syntax is provisional. Perl retains its own keywords, including `sub`, `my`, `use`, `BEGIN`, `UNITCHECK` and `CHECK`.

## Application code

After `use Kataron`, use the same declarations in any statement block. Put definitions before their first use. Separate the keyword and its first operand with a space or tab. Declarations can continue across lines and contain comments. End each one with a semicolon. The same application syntax appears in definitions, attributes and proofs. Use `match` in expressions.

| Form | Purpose | Example |
| --- | --- | --- |
| `:T` | [Function or closure contract](magic.md#function-boundaries) | `sub id :T(a -> a) ($x) { $x }` |
| `:T` | External signature with no body | `sub lookup :T(Str -> Int?);` |
| `:T` | Scalar storage contract | `my $n :T(Int) = 0;` |
| `type` | Transparent name | `type Scores = [Int];` |
| `type` | Parameterized alias | `type Box(a) = {value: a};` |
| `newtype` | Nominal type and extractor | `newtype UserId = Int;` |
| `refine` | Checked subset | `refine Positive = Int where sub ($x) { $x > 0 };` |
| `data` | Tagged constructors | `data Option(a) = Some(a) \| None;` |
| `match` | One handler per constructor | `match($v, Some => sub ($x) { $x }, None => sub { 0 })` |
| `prove` | Closed static obligation, requires `-check` in Perl | `prove Int <: Num;` |
| `effect` | Register effect labels | `effect Network, Audit;` |
| `instance` | Type or effect predicate | `instance Printable([a]) where Printable(a);` |
| `fact` | Named assumption | `fact Input = edge(a, b);` |
| `rule` | Named Horn clause | `rule Direct = path(?x, ?y) where edge(?x, ?y);` |
| `goal` | Closed term query | `goal path(a, b);` |

A forward declaration is a trusted static contract for a function supplied elsewhere. It does not generate a body or wrap a future definition. Annotate the definition itself when it is in the analysis set. An explicit constructor such as `UserId(1)` is checked even without `-runtime`. Extract its value with `UserId::unwrap($id)`.

## Computed declarations

```perl
use v5.40;
use Kataron -check, -runtime;

type Id = Int;
refine Positive = Id where sub ($n) { $n > 0 };
BEGIN {
    my $name = 'RequestId';
    my $base = 'Int';
    type $name = $base;
    for my $t (qw(Int Str)) {
        instance Printable($t);
    }
}
prove Printable(Int);
prove RequestId <: Num;
```

The grammar is the same at file scope, in a subroutine and in phase blocks. A literal declaration takes effect when Perl compiles it, even in a branch that never runs. The importing lexical scope enables the syntax. The registered types and constructors belong to the package. Inline rules join the workspace theory. A refinement predicate is a Perl closure and runs on construction. A bare variant has no payload. Call it as `None()` in an expression. Hash literals and `match` arguments use Perl's fat comma.

A scalar such as `$name` or `$base` in a declaration operand supplies text when the statement executes. Use `BEGIN` to compute and register it during initial compilation. Assign more complex expressions to scalars first. The value enters the declaration parser as data and is never compiled as Perl. A scalar inside the predicate body is an ordinary Perl variable. The proposition in `prove` must be static.

The CLI and LSP read literal declarations without executing Perl. For computed rules and closed aliases such as `RequestId`, the CHECK bridge passes live registrations to the checker. For standalone analysis, publish a [manifest](rules.md) with `write_rules` from the provider build. The alias manifest supports self-contained, non-parameterized types. Other computed families, constructors and refinements have runtime registration only. Use literal declarations for these when static visibility is required.

## Type expressions

| Form | Read as |
| --- | --- |
| `Int Num Str Bool Undef Any Never Void` | [Built-in types](types.md). Void is restricted to results. |
| `a`, `item` | [Type variable](generics.md) |
| `Pair(a, b)` | Type application in a value position |
| `[a]`, `{a}`, `{id: Int}` | Array reference, hash reference, record |
| `a?`, `x?: a` | Nullable value, optional record field |
| `Int \| Str`, `(Int \| Str)?` | Union and grouping |
| `a, b -> b`, `(a -> b)` | Function shape and callback value. Result variables must already be bound. |
| `{id: Int, ..r}` | [Open row](generics.md#open-record-rows) preserving the remaining fields |
| `![]`, `![IO, Exn]` | Upper bound on tracked effects |
| `!e`, `![IO, ..e]` | [Effect variable and union](effects.md) |
| `!e <: ![IO]`, `Offline(!e)` | Effect inclusion and a project requirement |
| `where` | Requirements after the result and optional effects |
| `a <: Num`, `Printable(a)` | Structural inclusion and project predicate |

## Extensions

Import only the helpers you use. See [libraries and validators](extensions.md) and [writing rules](rules.md).

| Module | Import or helper | Purpose |
| --- | --- | --- |
| `Kataron` | `-check`, `-runtime` | [Checking modes](index.md#choose-when-to-check) |
| `Kataron::Library` | `type`, `refine` | Define a package of explicitly importable types |
| `Kataron::Adapter` | `predicate`, `moo_isa`, `mouse_isa` | Build runtime validators |
| `Kataron::Rules` | `effect` | Register labels for `emits` rule conclusions |
| `Kataron::Rules` | `instance` | Declare a fact or a conditional type predicate |
| `Kataron::Rules` | `fact`, `rule` | Register named clauses |
| `Kataron::Rules` | `goal` | Request a closed project judgment |
| `Kataron::Rules` | `add_fact`, `add_rule`, `add_goal` | Register Perl arrays of terms programmatically |
| `Kataron::Rules` | `add_effect`, `add_instance` | Register computed labels or a predicate expression |
| `Kataron::Rules` | `-adapter`, `include_source` | Add a consuming source file to CHECK |
| `Kataron::Rules` | `rules_json`, `write_rules` | Serialize the current theory or publish a manifest |

In a rule, `?x` denotes a term variable. Inside a signature, `x` denotes a type variable and `x?` admits undef. See [constraints](constraints.md) for the translation.
