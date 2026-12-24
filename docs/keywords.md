# Keywords and operations

Kataron declarations use ordinary Perl statement boundaries. The compiler recognizes inline contracts in a source file or editor buffer. A literal declaration requires no string quoting or phase block.

| Form | Meaning |
| --- | --- |
| `def Id: Type = Int;` | Transparent alias |
| `def Box<T: Type>: Type = +{ value: T };` | Type constructor |
| `data UserId = UserId(Int);` | Nominal family and constructor |
| `def Network: Effect = axiom();` | Primitive effect label |
| `def IsPositive($n: Int): Prop = $n > 0;` | Value predicate |
| `impl Printable<Int> = axiom();` | Trusted fact available to search |
| `where<T: Type> (Printable<T>) { ... }` | Shared static parameters and premises |
| `my $id: Id = 42;` | Storage contract |
| `sub id<T: Type>[Pure]($x: T): T { $x }` | Generic subroutine |

A type parameter exists only inside its binder. Static application uses angle brackets. Value arguments use parentheses. A single colon introduces a classification. Double colons qualify a name.

## Operations

| Form | Result |
| --- | --- |
| `match($value, Some => sub ($x) { $x }, None => sub { 0 })` | Select and check an exhaustive family of arms |
| `decide(IsPositive($n))` | Evaluate a predicate and refine the success branch |
| `validate<Port>($n)` | Produce a checked result using the in-scope result constructors |
| `resolve<Show<Int>>()` | Select a unique dictionary |
| `auto_prove()` | Ask the checker for evidence of the expected proposition |
| `axiom()` | Introduce a trusted primitive or premise |

## Computed declarations

A computed declaration is [materialized](tools.md#running-inline-contracts) explicitly. A literal one is indexed directly. The [syntax reference](syntax.md#computed-declarations-and-implementation-scope) includes a generator that produces a named alias and three instances.
