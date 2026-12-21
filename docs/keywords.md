# Keywords and API

Kataron uses one Perl attribute, imported subs and a small grammar inside type expressions. Perl retains its own keywords, including `sub`, `my`, `use`, `BEGIN`, `UNITCHECK` and `CHECK`.

## Application code

`use Kataron` installs the following helpers in the importing package. Put type declarations and proof requests directly in a top-level BEGIN block. Use `match` in expressions.

| Form | Purpose | Example |
| --- | --- | --- |
| `:T` | Function contract | `sub id :T(a -> a) ($x) { $x }` |
| `:T` | External signature with no body | `sub lookup :T(Str -> Int?);` |
| `:T` | Scalar storage contract | `my $n :T(Int) = 0;` |
| `type` | Transparent name | `type Scores => '[Int]';` |
| `type` | Parameterized alias | `type qw(Box a) => '{value: a}';` |
| `newtype` | Distinct wrapper and extractor | `newtype UserId => 'Int';` |
| `refine` | Checked subset | `refine Positive => 'Int', sub ($x) { $x > 0 };` |
| `data` | Tagged constructors | `data qw(Option a) => Some => 'a', None => '()';` |
| `match` | One handler per constructor | `match($v, Some => sub ($x) { $x }, None => sub { 0 })` |
| `prove` | Closed static obligation, requires `-check` in Perl | `prove 'Int <: Num';` |

A forward declaration is a trusted static contract for a function supplied elsewhere. It does not generate a body or wrap a future definition. Annotate the definition itself when it is in the analysis set. An explicit constructor such as `UserId(1)` is checked even without `-runtime`. Extract its value with `UserId::unwrap($id)`.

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
| `Kataron::Rules` | `-adapter`, `include_source` | Add a consuming source file to CHECK |
| `Kataron::Rules` | `rules_json`, `write_rules` | Serialize the current theory or publish a manifest |

In a low-level rule, `'?x'` denotes a term variable. Inside a signature, `x` denotes a type variable and `x?` admits undef. See [constraints](constraints.md) for the translation.
