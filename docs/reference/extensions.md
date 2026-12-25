# Extending Kataron

## Share types in the standalone checker

Use one package per module. Put public names in literal Exporter lists. The static checker reads these declarations without calling `import`. A list can also contain exported functions.

```kataron
package Local::Types;
use Kataron;
use Exporter 'import';
our @EXPORT = qw(Id);
our @EXPORT_OK = qw(User Box);
def Id: Type = Int;
def User: Type = +{ id: Id };
def Box<T: Type>: Type = +{ value: T };
def Internal: Type = Str;
1;
```

In another file in the same project, request the names you need.

```kataron
use Kataron;
use Local::Types qw(User Box);
my $row: Box<User> = +{ value => +{ id => 42 } };
```

| Form | Visible short names |
| --- | --- |
| `use Local::Types;` | `Id` |
| `use Local::Types qw(Id User);` | `Id`, `User` |
| `use Local::Types 'User', 'Box';` | `User`, `Box` |
| `use Local::Types ();` | None |

All four forms allow public qualified names such as `Local::Types::User`. `Internal` stays private. A module can re-export an imported type by listing its short name. Conflicting short names produce a diagnostic. Use qualified names to disambiguate. Include providers and consumers in the same workspace. Use literal `qw` lists for exports and acyclic dependencies. Import names can also be single- or double-quoted literals without interpolation. Dynamic export policies and tags are outside this static subset.

These examples use [standalone syntax](syntax.md). A package switch starts a separate short-name scope. Explicit requests for missing or private symbols in a known export list are errors. The [standalone runner](tools.md#running-inline-contracts) follows literal local imports and removes type-only entries from the Perl import request.

## Shared refinements

The module in `example/extension/NetworkTypes.pm` defines a value predicate and exports three public types. Its consumer in `example/extension/server.pl` checks inclusion and uses a fallback port. Run from the checkout root.

```sh
perl -Iexample/extension example/extension/server.pl
kataron-check --strict --types example/extension/NetworkTypes.pm example/extension/server.pl
kataron-check --strict --run --root example/extension --rules kataron.rules.json example/extension/server.pl
```

The runner packages literal local dependencies and loads them in Perl's usual order. The type names are resolved before execution. Imports of ordinary Perl values and functions still go through the module's own import mechanism.

## Object systems

`example/extension/Local/Objects.pm` is a Perl provider for a small subset of Moo and Mouse declarations. It recognizes literal attribute names and option patterns. One rule produces a method signature, another a named constructor parameter. A read-only attribute gets a getter. A writable attribute also accepts an updated value. An optional attribute can return undef.

The provider owns these framework conventions. The shared analyzer supplies source observations, checks named arguments, resolves methods and records definition sites. The included manifest suffices for static analysis. Actually running the framework example requires its optional modules. Dynamic option lists and arbitrary validators need their own rules. See the [provider interface](../rules/providers.md#source-interface).
