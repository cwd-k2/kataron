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

## Standard library calls

The checker uses the import defaults and qualified call models in [perl.json](https://github.com/cwd-k2/typist/blob/develop/definitions/perl.json). A local contract takes precedence. An explicit empty import list disables the implicit exports.

- `Getopt::Long` supports literal GetOptions specifications with scalar destinations. A destination retains its earlier alternative when the option can be absent. Aliases share one value type. Callback, collection and computed forms may remain unchecked.
- `JSON::PP` supports the encode and decode functions and the basic codec methods. The analyzer recognizes simple ASCII JSON literals up to 64 KiB, including values tracked through lexical variables. Objects produce records, arrays join their element types and null produces `Undef`. A dynamic document has no inferred schema. Check its shape at the boundary before relying on its fields.
- `File::Spec` and `File::Spec::Functions` share contracts for path components and context-dependent results. A path string supplies no evidence of filesystem existence.

The checker tracks top-level `use constant` declarations by package in source order. Numeric masks and other supported expressions can refer to earlier constants. A list constant supplies its elements in list context and its count in scalar context when it has multiple values. Arbitrary compile-time code is never executed.

For `unpack`, a literal layout can give a scalar first field, a list of fixed fields or a repeated element type. Numeric fields may be missing unless the input proves enough bytes, for example through a length guard. The checker tracks bounded `substr` slices. Dynamic layouts, unsupported combinations and expansions above 256 fields remain `Unchecked`.

A capture in a supported literal pattern is a string. A successful match can establish a numeric use of a digit group. Optional captures can still be undefined. Global matches and interpolated patterns can produce an unknown number of results.

## Object systems

`example/extension/Local/Objects.pm` is a Perl provider for a small subset of Moo and Mouse declarations. It recognizes literal attribute names and option patterns. One rule produces a method signature, another a named constructor parameter. A read-only attribute gets a getter. A writable attribute also accepts an updated value. An optional attribute can return undef.

The provider owns these framework conventions. The shared analyzer supplies source observations, checks named arguments, resolves methods and records definition sites. The included manifest suffices for static analysis. Actually running the framework example requires its optional modules. Dynamic option lists and arbitrary validators need their own rules. See the [provider interface](../rules/providers.md#source-interface).

## Dispatch and contextual inputs

Literal parent lists use depth-first lookup by default. An explicit C3 setting selects C3 for the complete ancestry of the receiver. A next::method call uses C3 even under default dispatch. Dynamic parent lists and inconsistent orders may leave inherited methods unresolved. Generated accessors require a matching provider in the lineage. The builder definition selects either the first name or the names after the group argument.

The bundled API catalogs use zero-based positions for listener arguments after the receiver and for columns of literal callback tables. A listener may receive the concrete receiver as its first input. A table contract applies only to a package array declaration in the named package. A lexical array, a list expansion before the callback or a callback with its own contract cannot acquire that contextual type. An open parameter list stays open beyond the known prefix.

Optional field contracts apply on a proven branch. A registered predicate may establish a backing field that a getter projects. Stores invalidate the fact, and joining paths keeps only shared evidence. A positive CODE reference test establishes that a value is callable. It leaves the result and effects unknown.

## Inferred call requirements

An unannotated Perl routine can require a particular operation without naming a class.

```perl
use HTTP::Request::Common qw(GET);
my $req = GET('https://example.test');
sub verb { my $r = shift; $r->method }
my $value = verb($req);
```

Run `kataron-check --types --json example.pl` on this fragment, use `--types --explain` for plain text, or hover over the declarations in the editor. The entry for `$req` has type `Object<HTTP::Request>` and carries `dispatchClass` with value `HTTP::Request`. The inferred object notation describes an interface, including when the value is stored in a collection. It is a display form, with no new annotation syntax. It gives no evidence about private storage. The entry for `verb` carries `requiresCalls` with `arg 1: method/0`. The index counts parameters from one and the arity excludes the receiver.

The declaration of `verb` has `resultPath` equal to `arg 1 -> method/0`. Its generic result stays open. At the call, the HTTP request interface gives `$value` type `Str`. A different receiver can have a different result. The checker does not infer purity from the return value.

```perl
package Product;
sub new   { my $class = shift; bless { @_ }, $class }
sub price { my $self = shift; $self->{price} }
package main;
sub amount { my $p = shift; $p->price }
my $cost = amount(Product->new(price => 1200));   # Int
my $note = amount(Product->new(price => 'ask'));  # Str
```

The simple constructor copies a literal sequence of key/value pairs. An odd argument count, a dynamic key or a list expansion does not establish a closed record. Direct fields, literal indices, callbacks and method results can compose across wrappers. Returning a temporary assigned in scalar context preserves that context. The checker retains a path only when the reachable returns agree. A write through the projected input or an overwritten temporary can invalidate it. Paths and nested evaluation are bounded to eight steps.

A caller must supply a receiver supporting the operation. A wrapper can pass the requirement to its own caller. The checker tests available signatures, including primitive argument types for explicitly annotated members. It keeps the open routine's return type and effects uncertain when the operation alone cannot establish them. Code outside the workspace may still violate the requirement. A computed member name, a reassigned input or an unknown argument expansion can leave the original call unchecked.

Bundled interfaces describe selected parts of external APIs. They can establish a class independently of storage, describe a possibly absent scalar, and require evidence for a more precise result. An explicit source contract takes precedence. Use [provider rules](../rules/providers.md) for application-specific signatures.
