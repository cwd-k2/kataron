# Extending Kataron

For value-dependent results, see [static type operators](type-operators.md) and [rule modules](../rules/providers.md).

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

## External interfaces

Put declarations for an existing Perl module in a `.pt` file. For example, save the following as `lib/Shop/Catalog.pt`.

```perl
package Shop::Catalog;
our @EXPORT_OK = qw(product);
def Item: Type = +{ name: Str, price: Int };
sub product($id: Int): Item;
sub stock($class: Any, $id: Int): Int;
```

The corresponding `app.pl` can use the installed module directly.

```perl
use Shop::Catalog qw(product);
my $item = product(42);
my $price = $item->{price};
my $available = Shop::Catalog->stock(42);
```

Run `kataron check --strict --types app.pl`. Both `$price` and `$available` have type `Int`. Replacing the first argument to `product` with `'tea'` produces a type error at the call. Method declarations include the receiver as the first parameter.

- Use one package per interface. The checker accepts literal imports, literal `@EXPORT` and `@EXPORT_OK` lists, aliases, [static functions](syntax.md#type-functions), proofs, static implementations, [rules and goals](../rules/providers.md) and bodyless subs with every parameter and result typed. Generics and effect annotations use the usual syntax. Omit the trailing Perl module value `1;`. Executable statements, computed or literal defaults other than the optional marker, and sub bodies cause `InvalidInterface` and the file supplies no bindings.
- A declaration works without the implementation. Keep it accurate for the installed module version. Ordinary Perl still needs the real module and its actual exports. Keep type-only names out of plain Perl imports.
- Include the implementation in the same analysis to check it, for example with `kataron check --types lib app.pl`. Matching uses the qualified sub name. A plain body receives the declared argument types, including through `shift` and `@_`. Its returns and explicit effect bounds are checked. Explicit source annotations take precedence. Incompatible signatures produce `InterfaceConflict`. Duplicate interface declarations remain errors.
- Literal export lists in the interface take precedence over implementation lists. The checker never invokes `import`. Dynamic export behavior still needs an appropriate provider.

### Method receivers and optional parameters

In a `.pt` file, `__PACKAGE__` denotes an instance of the declaring package. A receiver-dependent constructor can declare `sub new($class: Str): __CLASS__;`. An opaque contract such as `def __PACKAGE__<T: Type>: Type;` introduces type parameters without promising access to storage. No executable code is installed in the package.

An implementation and its interface may each declare one package contract. An opaque interface preserves a private layout from the implementation. When both sides specify a layout, the declarations must agree. A receiver-dependent return and a fixed package return are distinct contracts, even when the declaring classes are identical.

A `.pt` declaration can expose string-keyed reads while keeping a package nominal. For example, `def __PACKAGE__<T: Type>: Type { readonly [Str]: T }` declares that a present hash entry contains a `T`. A lookup yields `T | Undef`, and `values` enumerates the present values. The key is checked as `Str`. The checker rejects direct writes, increments, deletion and taking a writable scalar reference to an entry. This contract cannot be combined with a private field layout. It does not make the object a `HashRef<T>`, freeze the returned values or enforce immutability at runtime. See [scope and tests](../reviews/argument-dispatch.md).

The optional `ext/lib/results.pt` and `ext/lib/Result/*.pt` describe the single-value `ok` and `err` API from `results` 0.006. With `-Iext/lib` the checker infers `Int` for `ok(42)->unwrap`. On a union, `is_ok` and `is_err` narrow the receiver because the method contracts give opposite Boolean refinements (`Bool { $_ }` and `Bool { !$_ }`). The method names have no special meaning. List results and dynamically chosen implementations are outside this contract.

In a declaration such as `sub get($self: __PACKAGE__, $url: Str, $options: HashRef<Any> = undef): Response;`, the trailing `= undef` marks an argument that the caller may omit. A supplied argument is checked against its own type. To accept an explicit `undef`, include `Undef` in that type. No default expression runs. Required positional arguments precede optional ones.

In a paired plain Perl body, `sub collect($tag: Str, @items: Int): Int;` guarantees one tag and zero or more integers. After consuming the tag with `shift`, another `shift` can yield `Undef`. Destructuring `my ($tag, @items) = @_` gives an array of integers. Missing positions do not insert undefined elements into that array. A scalar read of an optional positional parameter also includes `Undef` until there is evidence of its presence. After an unknown write, positional information may be lost.

### Context-dependent results

For a named sub, `@items: Str` in the final parameter position checks each remaining argument. In its body `@items` has type `Array<Str>`. Access to an arbitrary index can also return `Undef`. With `:runtime`, even later elements are checked on entry.

A bodyless sub in a `.pt` file may declare `Context<S, L>` as its entire result. For example, `sub lookup[IO](): Context<Int, Tuple<Str, Int>>;` gives an integer to a scalar caller and a string followed by an integer to a list caller. `Context<Str | Undef, Array<Str>>` permits an empty list. A variable-length list can supply a typed slurpy array. A fixed argument count still needs evidence of its length.

The list component must be `Tuple<...>` or `Array<T>`. Use `Tuple<ArrayRef<T>>` for a single array reference. Context is a calling convention restricted to interface results. Parameters, storage, runtime validators and executable sub declarations cannot use it as a value type. Both branches share the same effect annotation. A discarded result retains the effects.

### Optional interface collection

Check a client from the repository root with `kataron check --strict --types -Iext/lib tests/fixtures/ext/catalog.pl`. For the language server, add the absolute path of `ext/lib` to `PERL5LIB` before starting `kataron lsp`. The collection has no global activation or automatic version selection. Pin the upstream version separately.

| Package | Tested release | Selected coverage |
| --- | --- | --- |
| HTTP::Tiny | 0.088 in Perl 5.40.1 | Constructor, HTTP verb methods, form submission and encoding, response fields |
| HTTP::Status | HTTP-Message 7.04 | Status constants, predicates, messages and symbolic names |
| Mojo::URL | Mojolicious 9.55 | Construction, parsing, cloning, absolute URLs and serialization |
| Mojo::Util | Mojolicious 9.55 | Selected text, escaping, naming, comparison and time functions |
| Module::Runtime | 0.018 | Module names, specifications, file names and loading helpers |
| DBI, DBI::db, DBI::st | DBI 1.656 | Connection, preparation, binding, execution, transactions, errors, row and column reads |
| Plack::Request, Plack::Request::Upload, Plack::Response, Plack::Util | Plack 1.0057 | Request metadata, parameters, multipart uploads, text bodies, flat headers and buffered responses |
| Plack::Middleware::Head, Plack::Middleware::ContentLength | Plack 1.0057 | Wrapping buffered PSGI applications |
| Hash::MultiValue, HTTP::Headers::Fast | 0.16, 0.22 | Repeated values, scalar and list projections, header mutations |
| results, Result::Ok, Result::Err | 0.006 | Single-value results and predicate refinements |
| Locale::TextDomain | libintl-perl 1.35 | Singular, plural and contextual translation with selected interpolation values |
| Path::Class, Path::Class::File, Path::Class::Dir | 0.37 | Local path construction, parent access, basename and named string conversion |

The path profile takes defined components. It rejects dir(undef), which can produce no directory. Path objects preserve their class through chained calls. The local path classes declare a named string conversion. Foreign paths, file handles and filesystem operations remain outside this model.

The localization profile uses the interpolation convention below. Placeholder names and pairing remain unchecked. Calls retain IO, State and Exn. The model supplies argument grouping for bare `__` and scalar context for the first argument of `__x`. The optional declaration supplies the result types.

### Web and database clients

Run `kataron check --strict --types -Iext/lib tests/fixtures/ext/stock.psgi` for a complete request that reads a bound SQLite statement. The adjacent interface supplies the callback contract. The sample runs under Plack without a type loader. See [release assembly and measurements](../reviews/library-profiles.md).

The Web profile describes buffered text responses and string headers. Use a key with `param` or `upload`. The no-argument key enumeration overload is outside this profile. A missing key gives undef in scalar context and an empty list in list context. Hash::MultiValue preserves its element type through repeated reads. In the Web profile, `$request->query_parameters->{tag}` returns the last supplied value or undef. Use `get_all('tag')` in list context to retain every value. Flat PSGI header lookup selects the first value in scalar context, while HTTP::Headers::Fast joins repeated fields. The type system does not check alternating header pairs, legal HTTP status ranges or whether a request has a readable input stream.

The Database profile covers ordinary credentials and attribute records, numeric or text values and SQL NULL. It preserves missing handles even when a literal option enables exceptions. Use a guard before accessing a handle or a row. The string `0E0` is a successful zero count. For array-shaped bulk reads this profile accepts the default shape only. Driver objects, hash slices, selected column schemas and SQL placeholder counts need separate evidence. The [single-row audit](../audit/database.md) explains how calling context affects the result.

### Interpolation at a library boundary

An external declaration may use `Interpolated` as a complete parameter annotation, including for variadic inputs. It accepts text, numbers, undef and objects with a checked string conversion. It does not confer a storage type. Passing a path to a translation function leaves the path object intact. Passing that object to an ordinary Str parameter still fails. A wrapper can carry the same obligation to its caller when it forwards an unchanged open parameter.

A declaration such as `use overload '""' => 'stringify'` selects a method by name. The analyzer looks up the effective method and checks the receiver, undef placeholder and false swap flag against its signature. The method must return Str and declare its effects. An unresolved modifier, duplicate table, computed method or unverified effect prevents the conversion from being certified. An ordinary interpolated string also accounts for the effects of converting known objects. See the [review and limits](../reviews/interpolation.md).

### Other partial contracts

The [database profile](../audit/database.md) assumes numeric, text and NULL columns. Use `kataron check --strict --types -Iext/lib tests/fixtures/ext/database.pl`. Check the connection before dereferencing it. A scalar result may be undefined even when the call succeeded. The profile keeps IO, state and possible exceptions visible, including when the result is ignored.

These are partial contracts. Export lists may mention functions without a signature. They describe which imports are allowed. HTTP::Tiny constructor options remain open. The response status can be text or an integer. Content may be absent for HEAD, 204 or 304. Redirect entries describe previous responses with their own status and headers. The client converts it with `int` before calling the integer predicate. The low-level `request` method can return an exception hash for which only `status` was checked, so the collection makes no record guarantee for that entry point. See the [corpus comparison](../audit/perl-corpus.md#client-and-source-measurements).

### Standalone static libraries

A module that exports only static definitions can be distributed as a
single `.pt` file. For example, put the following declarations in
`lib/Local/Math.pt`.

```kataron
package Local::Math;
our @EXPORT_OK = qw(double choose);
def double($n: Int): Int = $n * 2;
def choose($n: Int): Type { if ($n == 42) { Int } else { Str } }
```

An application in the same project can import the definitions directly.

```perl
use v5.40;
use Kataron qw(:check :runtime);
use Local::Math qw(double choose);
def Answer = choose(double(21));
my $answer: Answer = 42;
say $answer;
```

For `kataron run`, `emit` and the combined check/runtime filter, a literal
nonempty import or a nonempty default export list can be resolved entirely
at compile time. Every export must resolve to a static name, the interface
must contain no Perl subroutine signatures, and the analysis set must
contain no matching `.pm`. An explicit empty list, a version check or
computed arguments preserve the runtime load. Include any implementation
with required initialization in the analysis set, or request that load
explicitly with `use Local::Math ();`.

Plain Perl and the check-only filter still pass the original imports to Perl.
They require a loadable Perl package for every `use`. Inline definitions
remain available without a separate module.

### File placement

| Input | Declaration found automatically |
| --- | --- |
| `app.pl` or `app.psgi` | `app.pt` in the same directory |
| `lib/Shop/Catalog.pm` | `lib/Shop/Catalog.pt` |
| `app.pl` containing `use Shop::Catalog` | `Shop/Catalog.pt` or `lib/Shop/Catalog.pt` |
| `bin/app.pl` containing `use Shop::Catalog` | `lib/Shop/Catalog.pt` at the project root |

A single-file check looks for a sibling with the same stem for `.pl`, `.pm`, `.psgi` and `.t`. For literal imports it tries the entry directory, its `lib/` subdirectory and the enclosing `lib/` for nested modules. Entries directly in `bin/`, `script/` or `t/` can also use the sibling `lib/`. The first matching module path wins. The same roots apply to imports in the declarations. A qualified call alone supplies no module path. Use a matching sibling, explicit inputs or a project root in that case.

Directory scans include all `.pt` files under the selected roots. The editor uses the workspace root when available and the single-file rules for loose files. The package declaration determines the namespace. Keep one declaration per function across the analysis set.

Perl's opt-in `:check` mode uses the same local lookup and also checks `@INC` for literal imports. Plain Perl execution and `:runtime` alone ignore these declarations. An interface cannot be run, emitted as Perl or materialized. Perl still needs its own module search path for the executable implementation.

### Offline release selection

Place `kataron.interfaces.lock` in the project root used by the CLI and editor. Each nonempty line pins an interface release. Three fields make the pin unconditional. Five fields add an inclusive lower and exclusive upper installed version. A hash starts a comment.

```text
Shop::Pricing Shop-API 1.4.0
Shop::Orders  Shop-API 1.4.0
```

Store the matching files under `.kataron/interfaces/Shop-API/1.4.0/Shop/Pricing.pt` and `Orders.pt` in the same directory. Keep the files and lock together under version control. Local project declarations have priority. Otherwise pinned imports resolve before the Perl include path. Only imported definitions and their dependencies are loaded. A missing pin target, package mismatch, duplicate module or conflicting versions of one distribution cause a diagnostic. Changing the lock invalidates installed declarations in the editor.

For independently versioned definitions, distribute a directory per release. For example, adapt Pricing for two incompatible upstream APIs with these alternatives in the lock.

```text
Shop::Pricing Shop-Types 3.0 v1.2.0 v1.3.0
Shop::Pricing Shop-Types 4.0 v1.3.0 v2.0.0
```

An installed `1.002_003` selects `.kataron/interfaces/Shop-Types/3.0/Shop/Pricing.pt`. A declaration of `v1.3.0` selects release 4.0. To update, add the new directory and change the lock in the same revision. Keep the pinned inputs for offline CI. A three-field pin works without installed Perl source. For ranged selection, reproduce the installed module version as well.

The reader accepts a literal package version or a direct assignment to the package version at top level, directly inside BEGIN, or as the sole expression statement in a bare block. It recognizes the methods `version->parse`, `version->new`, `version->declare` and `version->qv` and the qualified functions `version::declare` and `version::qv` with a single literal string argument. Dotted constructors interpret '.01' as v0.1.0. Short `qv` and `declare` calls require a preceding import from `version` in the same package. The default import supplies only `qv`. A visible competing sub or conflicting named import blocks selection. For example, parse('1.2') represents v1.200.0 and declare('1.2') represents v1.2.0. Numeric constructor arguments and additional visible assignments invalidate selection. Runtime aliases and overrides of version methods are outside this static model. The resolver parses at most 4 MiB of installed source per lookup, without loading the module. Computed, missing or conflicting declarations, overlapping intervals and incompatible releases fail selection. Installed::selection records the implementation path and literal version, the interface distribution and release, and the selected file. The editor watches missed search paths as well as successful matches. This is a local distribution format. No command downloads packages. Release-only pins rely on the integrity of the local directory.

#### Installing an independent interface release

The catalog layout is `DISTRIBUTION/RELEASE/Module/Name.pt`. Interface releases use portable directory names, so use a leading and trailing digit around decimal points. A publisher can supply a SHA-256 digest for each UTF-8 file. Append `sha256=` and the 64 hex digits to either form of a lock entry. Review the origin before accepting the digest. It pins bytes and makes no claim about the truth of a contract.

For example, for the exact bytes `package Pricing; sub price(): Int;` with no trailing newline, put the following line in `kataron.interfaces.lock`.

```text
Pricing Shop 1 sha256=67998e97f7003c1ff1f9d8b555214018ea382a9305c0971d2ed99ea97c39e777
```

Run `kataron vendor-interfaces ../catalog` from the project root. The command reads `../catalog/Shop/1/Pricing.pt`, checks the name, declaration syntax and content hash, and publishes the verified file under `.kataron/interfaces/Shop/1/Pricing.pt`. Installation requires digests for all entries and covers every alternative so later selection works offline. Existing matching files are reusable. A different file at the same location fails installation. Source files are limited to 4 MiB. Publication uses a hard link within the destination directory and requires filesystem support for it.

To update, review a new release and digest, edit the lock, rerun the installer and commit the new files with the lock. Installation is atomic per file. If one entry fails, earlier verified files can remain in the store. Correct the failing input and rerun the command. Previous releases remain available for rollback by restoring the lock. Both CLI and editor check a selected digest before following the imports in that file. Edited copies with a mismatching hash cannot supply signatures.

### Imported try callbacks

For a literal Try::Tiny import, a protected block followed by a catch block can have a postfix if or unless. The parser retries the imported form only when the native parser reported an error. Each callback owns its return statements and both bodies are checked. Exception effects remain uncertain. The retry respects the v5.40 native feature bundle and literal feature toggles. Computed import lists and finally chains are outside this recovery path. See the [callback comparison](../reviews/construction.md#implemented-parser-and-flow-boundaries).

### Reader and list evidence

A declared attribute reader invoked without explicit arguments can establish one value in list context even when its validator has no static type. An opaque method or replacing modifier cannot supply this guarantee. This evidence alone leaves type and effect checks open. [List result summaries](../reviews/cardinality.md#implemented-list-inference) use it to locate named arguments without evaluating their expressions again. A change to the kind of a generated method invalidates recorded lookups of that name.

### Installed declarations

A library can install `Shop/Catalog.pt` next to `Shop/Catalog.pm` on Perl's search path. A consumer only needs the usual `use Shop::Catalog`. An independent directory containing only declarations also works.

1. Kataron checks for a local interface declaring that package, including a matching sibling or an explicitly supplied file.
2. It follows literal top-level `use lib 'directory'` and `use lib qw(dir1 dir2)` directives in source order. Relative paths use the CLI working directory, an explicit `--root`, or the editor workspace root.
3. It searches the filesystem entries of `@INC` in order for the first matching `Shop/Catalog.pt`. This includes CLI `-I` directories, `PERL5LIB` and interpreter defaults. It follows literal imports inside selected declarations. Unreferenced files in those directories stay outside the analysis.

```sh
kataron check -I/path/to/lib --types app.pl
PERL5LIB=/path/to/lib kataron check --strict app.pl
PERL5LIB=/path/to/lib kataron lsp
```

The language server remembers each selected declaration and the missing candidates preceding it. File notifications refresh the selected provider after creation, deletion or a change in priority. Clients supporting dynamic registration and relative patterns can watch those exact paths outside the workspace. Other clients must send the file events themselves or reload the project. Unsaved buffers retain priority during a refresh.

The CLI and LSP query the `perl` on `PATH` using a fixed command with site customization and `PERL5OPT` disabled. The server reads this path once at startup. Restart it after changing the interpreter or environment. If Perl is unavailable, explicit include directories and `PERL5LIB` (or `PERLLIB` when unset) still work. Perl's `:check` mode receives the running interpreter's directory entries directly.

The standalone tools read declarations as data. They do not execute imports, `BEGIN` blocks or hooks in `@INC`. Dynamically computed paths and versions remain unsupported. Version selection requires explicit lock intervals. To check a module implementation too, include its source explicitly.

## Shared refinements

The module in `example/extension/NetworkTypes.pm` defines a value predicate and exports three public types. Its consumer in `example/extension/server.pl` checks inclusion and uses a fallback port. Run from the checkout root.

```sh
perl -Iexample/extension example/extension/server.pl
kataron check --strict --types example/extension/NetworkTypes.pm example/extension/server.pl
kataron run --strict --root example/extension example/extension/server.pl
```

The runner packages literal local dependencies and loads them in Perl's usual order. The type names are resolved before execution. Imports of ordinary Perl values and functions still go through the module's own import mechanism.

## Standard library calls

The checker uses the import defaults and qualified call models in [the call catalog](https://github.com/cwd-k2/kataron/tree/main/ext/stdlib/Kataron/Provider). A local contract takes precedence. An explicit empty import list disables the implicit exports. A leading module version stays outside the export list and survives emission. For example, `use Shop 1.20` requests defaults and `use Shop 1.20 ()` suppresses them. A `no` statement introduces no exports. Modules in `configured_defaults` in the provider catalog can supply defaults when passed nonempty literal configuration such as a message domain. Computed configuration gives no such evidence. The checker never calls the module's import routine.

- Imported `List::Util` block calls bind `$_` to a list element. `first` can return the element or `Undef`. `any`, `all`, `none` and `notall` return `Bool`. The analyzer propagates effects and possible writes through scalar, array and element inputs. A block can run zero times. Dynamic prototypes, arbitrary lvalue functions and exact short-circuit positions are outside this model.
- `Getopt::Long` supports literal GetOptions specifications with scalar destinations. A destination retains its earlier alternative when the option can be absent. Aliases share one value type. Callback, collection and computed forms may remain unchecked.
- The bundled `JSON::PP` model uses the 4.19 scalar prototypes for `encode_json` and `decode_json`. In 4.16, `decode_json` has no prototype and a context-sensitive producer sees list context. Use `decode_json(scalar produce())` to request scalar input on both versions. The checker does not inspect the installed module. The basic codec methods use ordinary method argument context. The analyzer recognizes simple ASCII JSON literals up to 64 KiB, including values tracked through lexical variables. Objects produce records, arrays join their element types and null produces `Undef`. A dynamic document has no inferred schema. Check its shape at the boundary before relying on its fields.
- `File::Spec` and `File::Spec::Functions` share contracts for path components and context-dependent results. The Unix model preserves `Undef` through `canonpath` and accepts an undefined base for `rel2abs` and `abs2rel`. The destination is still required. A path string supplies no evidence of filesystem existence.

The checker tracks top-level `use constant` declarations by package in source order. Numeric masks and other supported expressions can refer to earlier constants. A list constant supplies its elements in list context and its count in scalar context when it has multiple values. Arbitrary compile-time code is never executed.

For `unpack`, a literal layout can give a scalar first field, a list of fixed fields or a repeated element type. Numeric fields may be missing unless the input proves enough bytes, for example through a length guard. The checker tracks bounded `substr` slices. In mixed fixed layouts, a truncated text field still emits a string. A missing integer can shift later fields left. For example, the scalar result of `unpack("Na4", $data)` may be a string on short input or an integer with four bytes available. An input length guard can disambiguate the result. See the [binary input review](../reviews/binary-settlement.md). Dynamic layouts, unsupported combinations and expansions above 256 fields remain `Unchecked`.

A capture in a supported literal pattern is a string. A successful match can establish a numeric use of a digit group. Optional captures can still be undefined. Global matches and interpolated patterns can produce an unknown number of results.

## Object systems

The attribute model separates input keys, stored values, readers, writers and initializers. A required native `:param` without a default cannot be omitted. An optional accessor may return undef unless initialization is established. Literal defaults, closure return values and named builders are checked against the storage bound, including a lazy producer. A private slot promised by a package layout or a non-null native field must have an initialization path. Direct assignments in `ADJUST` and writes through a named receiver in `BUILD` can establish presence. The first input can be a signature parameter or a lexical introduced by a leading `my $obj = shift` or `my ($obj, $args) = @_`. The [receiver analysis](../reviews/local.md#implemented-constructor-receiver) follows the declaration through lexical scopes. Parallel copies and swaps preserve receiver and slot reference identity up to the first unknown expansion. A role's hook retains requirements on the consuming class. All normal exits, including early returns, must have established the field. A path that dies does not construct an instance. Complex indirect writes may require an explicit default.

Literal `with` and `requires` declarations for Mouse and Moo roles contribute methods, constructor keys and requirements. Composition is distinct from subclassing. A local implementation can resolve competing method names. Cycles, missing requirements and ambiguous methods are diagnosed. A Mouse application may include literal `-alias` and `-excludes` options. Each edge transforms the names exported by its input role. Moo rejects those options at runtime. Dynamic lists and unsupported options remain `Unchecked`.

Literal `before`, `after` and `around` declarations require a target in the consuming class or an ancestor. The checker inspects their callbacks. An around modifier can replace the result, so a call through it retains an unresolved obligation. A local implementation or role override stops lookup before wrappers on a hidden parent method. When a package is reopened, all its literal applications and modifiers contribute. An additive wrapper cannot restore a result that another wrapper might replace. An unresolved application also prevents using that result. Modifier effects are conservative. The analysis does not execute callbacks or infer a composed wrapper from its runtime order.


The [inventory script](https://github.com/cwd-k2/kataron/blob/main/example/extension/inventory.pl) uses a plain [Moo class](https://github.com/cwd-k2/kataron/blob/main/example/extension/LineItem.pm). Check from the repository root with the supplied manifest. No Perl module is loaded during analysis.

```sh
kataron check --strict --types --rules example/extension/kataron.rules.pt example/extension
```

| Attribute | Accepted constructor input | Successful read |
| --- | --- | --- |
| `sku` | Required `Str` | `Str`, read only |
| `quantity` | Required `Int \| Str` | `Int` after conversion and validation |
| `discount` | Optional `Int` | `Int` with a checked default |
| `note` | Optional `Str \| Undef` | `Str \| Undef` |
| `tags` | Optional `ArrayRef<Str>` | `ArrayRef<Str>` from a lazy builder. An indexed read may be absent. |

The writable quantity method takes the same input as the constructor. The provider describes the input category. The converter checks the digit format and range at runtime and can throw. The static result describes a successful return. A validator on a reference checks its contents when invoked. It cannot enforce later writes through another alias.

The [provider guide](../rules/providers.md#framework-adapters) explains how to select a constraint library and register conversion inputs. The project maps selected Types::Standard names under a canonical scalar convention. These assumptions cannot authorize skipping checks. For instance, Types::Standard rejects `'1e2'` as an integer and accepts `undef` as a boolean. Kataron's runtime makes the opposite decisions. The project omits the standard boolean mapping.

### Using the Kataron validator at runtime

```perl
use Moo;
use Kataron::Adapter::TypeTiny qw(kataron_type);
has units => (is => 'rw', isa => kataron_type('Int'), required => 1);
```

`kataron_type` creates a Type::Tiny constraint backed by the portable Kataron matcher. Pass it directly to Moo or Type::Params. For Mouse, import `mouse_type` from `Kataron::Adapter::Mouse` and write `isa => mouse_type(kataron_type('Int'))`. Wrapping an existing constraint such as `mouse_type(Int)` retains the original Type::Tiny check. The adapter is optional. It accepts primitive value names and never invokes the compiler. The example provider recognizes `Int`, `Num`, `Str`, `Bool` and `Undef` in this form. See the [object integration audit](../audit/objects.md) for supported options and exclusions.

The old `mouse_type` export from `Kataron::Adapter::TypeTiny` still delegates to the same implementation. Update the static model after changing the import. This wrapper passes the predicate only. The built-in Type::Tiny method `->mouse_type` can also transfer coercions.

### Keep an existing Type::Tiny constraint

In a module using `use Kataron ':runtime';`, import `PositiveInt` from `Types::Common::Numeric` and `tiny_check` from `Kataron::Adapter::TypeTiny`. Then write `def Units: Type = Int { tiny_check(PositiveInt, $_) };`. The base type is checked first. The adapter calls the constraint object's `check`, converts its result to a Perl boolean and propagates exceptions. It accepts parameterized and custom Type::Tiny constraints. It does not apply coercions or register a static equivalence.

The [billing migration](https://github.com/cwd-k2/kataron/tree/main/example/migration) moves a scalar result from Function::Return to a checked sub, then moves named inputs from Data::Validator to a record. It also shows the reverse direction with `:Return(kataron_type('Int'))` and `mouse_type(kataron_type('Int'))` in a validator. The [comparison](https://github.com/cwd-k2/kataron/blob/main/perl/t/integration/adoption/migration.t) uses Function::Return v0.151.0, Data::Validator 1.07, Type::Tiny 2.010001, Moo 2.005005 and Mouse v2.6.2. Arbitrary validator schemas, role behavior and return attributes are outside static inference.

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

Run `kataron check --types --json example.pl` on this fragment, use `--types --explain` for plain text, or hover over the declarations in the editor. The entry for `$req` has type `Object<HTTP::Request>` and carries `dispatchClass` with value `HTTP::Request`. The inferred object notation describes an interface, including when the value is stored in a collection. It is a display form, with no new annotation syntax. It gives no evidence about private storage. The entry for `verb` carries `requiresCalls` with `arg 1: method/0`. The index counts parameters from one and the arity excludes the receiver.

The declaration of `verb` has `resultPath` equal to `arg 1 -> method/0`. Its generic result stays open. At the call, the HTTP request interface gives `$value` type `Str`. A different receiver can have a different result. The checker does not infer purity from the return value.

```perl
package Product;
sub new   { my $class = shift; bless +{ @_ }, $class }
sub price { my $self = shift; $self->{price} }
package main;
sub amount { my $p = shift; $p->price }
my $cost = amount(Product->new(price => 1200));   # Int
my $note = amount(Product->new(price => 'ask'));  # Str
```

The simple constructor copies a literal sequence of key/value pairs. An odd argument count, a dynamic key or a list expansion does not establish a closed record. Direct fields, literal indices, callbacks and method results can compose across wrappers. Returning a temporary assigned in scalar context preserves that context. The checker retains a path only when the reachable returns agree. A write through the projected input or an overwritten temporary can invalidate it. Paths and nested evaluation are bounded to eight steps.

A caller must supply a receiver supporting the operation. A wrapper can pass the requirement to its own caller. The checker tests available signatures, including primitive argument types for explicitly annotated members. It keeps the open routine's return type and effects uncertain when the operation alone cannot establish them. Code outside the workspace may still violate the requirement. A computed member name, a reassigned input or an unknown argument expansion can leave the original call unchecked.

Bundled interfaces describe selected parts of external APIs. They can establish a class independently of storage, describe a possibly absent scalar, and require evidence for a more precise result. An explicit source contract takes precedence. Use [provider rules](../rules/providers.md) for application-specific signatures.
