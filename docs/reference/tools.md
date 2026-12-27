# CLI and editor

## Commands

Install one executable with `cargo install --locked --path .`. Run `kataron --help` to list the commands in that build and `kataron check --help` for command-specific options. Place options after the command name.

| Invocation | Purpose |
| --- | --- |
| `kataron check [PATH ...]` | Analyze files, directories or standard input |
| `kataron run FILE [-- ARGS...]` | Check and run a trusted program |
| `kataron emit FILE` | Write executable Perl to standard output |
| `kataron fmt FILE` | Print formatted annotations without changing the file |
| `kataron materialize FILE` | Execute trusted declaration generators and print the result |
| `kataron prove [PATH ...]` | Produce certificates for sources or project goals |
| `kataron verify PROOF.json [PATH ...]` | Replay certificates against sources or project rules |
| `kataron runtime-proofs PATH ...` | Export a JSON evidence batch for the native runtime |
| `kataron vendor-interfaces [--root DIR] CATALOG` | Copy and verify [locked declarations](extensions.md#offline-release-selection) from a local directory |
| `kataron lsp` | Serve editor requests over stdio with the default build |

Use `-` for standard input with `check`, `run`, `emit`, `fmt` and `materialize`. Formatting and materialization each read one document independently of project rules. A build with `--no-default-features` omits the language server.

### Checking projects

- `kataron check` recursively scans the current directory, including tests. Pass files, directories or `--root DIR` to specify the analysis set. Directories include `.pl`, `.pm`, `.psgi`, `.t` and [external interfaces](extensions.md#external-interfaces) in `.pt` files. Individual files also discover [sibling and imported declarations](extensions.md#file-placement). Symlinks within directories, hidden directories, build products and local dependencies are skipped.
- `-I DIR` or `-IDIR` adds a directory to [Perl's search path](extensions.md#installed-declarations) for imported `.pt` files. Repeat it to search several directories in order. With `kataron run` the same options reach Perl.
- `--root DIR` also selects the directory for the project manifest. Use `-` to add standard input. With just `-` the checker can still resolve installed interfaces for literal imports.
- `--types` lists inferred declarations and positions. Combine with `--json` to include the `types` array. Use `--types` with `check` only.
- `--explain` prints proof steps and links call errors to the callee declaration where available. With `--json` it adds an `evidence` array. Diagnostics can also include an `origin`.
- `kataron fmt FILE` prints source with spacing normalized after colons and commas in simple annotation ranges. Complex expressions, quoted text, comments and multiline ranges are left alone.
- `--verbose` includes unverified expressions. `--strict` makes each such diagnostic an error. Exit status 0 means no reported errors, 1 means diagnostics failed the check, 2 means a usage or I/O failure.
- `--json` emits a single object with root, files, errors, unchecked and diagnostics. Lines and columns start at one. Columns count UTF-16 code units. End positions are exclusive.

The [rule provider guide](../rules/providers.md) covers compile-time registration, `--rules FILE`, `--no-project-rules` and editor synchronization. See [compilation and inference](../development/phases.md) for staging and [proofs](../rules/providers.md#proofs-and-trust) for `kataron prove` and `kataron verify`.

## Gradual adoption

Start with ordinary Perl. The analyzer infers simple argument requirements from operations and calls, generalizes projections such as `sub identity ($x) { $x }`, and follows local module calls. Add [annotations](syntax.md) to selected boundaries. The following negative example deliberately produces a type mismatch.

```kataron
sub twice($n: Int): Int { $n * 2 }
my $n: Int = external();
my $copy = $n;
$n = 21;
my $ok = twice($n);
twice('bad');
```

The unresolved call and unverified initializer produce `Unchecked`. Both initial bindings stay unverified. The checked write restores the known type for subsequent reads of `$n`. The last call is a type error even in the default mode. `Any` is a top type. A function accepting `Any` still needs evidence to return its argument as `Int`. An unknown value supplies no such evidence.

The JSON `unchecked` count measures diagnostics. The type display also uses
`Unchecked` for missing type information, including inside a type such as
`ArrayRef<Unchecked>`. One unknown input can affect many checks or none.
A zero count under `--strict` does not imply that every inferred declaration
has a complete type.

For example, a subroutine can accept a name or a numeric key.

```perl
sub read_key {
    my ($key) = @_;
    return $key + 1 if $key =~ /^-?[0-9]+$/;
    return $key;
}
```

The match establishes a numeric use on its success path. It leaves the
overall parameter domain open. Run `kataron check --types --explain` to
see the tests on the parameter. The same information appears on declaration
hover and in the optional `guardedUses` array under `--types --json`. A test
describes a use of the variable within the body. It imposes no precondition
on callers and cannot justify a later read after reassignment.

Use `--verbose` during adoption and `--strict` to require all reported checks to succeed. JSON and the language server expose unchecked sites even when the CLI hides hints. Static analysis inserts no casts or runtime guards. Use the standalone runner for inline contracts.

### Strict checks in a mixed project

Load the whole project so the checker can see callers outside the feature. Then select which code must be strict. For example, from the project directory:

```sh
kataron check --root . --strict-path lib/Billing --strict-sub Invoice::total
```

- `--strict-path PATH` selects a loaded file or the loaded files under a directory. Paths are relative to the working directory. The selector does not load additional files.
- `--strict-sub Package::name` selects the signature and body of a named subroutine, including one in a lexical block. Use `main::name` in a script. A forward declaration alone does not match.
- Repeat either option to take the union. Each must match at least one loaded target. A missing target exits with status 2.
- Inside the selection, `Unchecked` fails the check. Outside it, definite errors still fail and `Unchecked` remains advisory. Incomplete workspace inference fails a scoped check. Selectors affect CLI reporting only. The editor still shows the original diagnostics.

To keep existing errors visible without blocking unrelated work, save a report **before** adding the feature. Keep the same inputs, checker version and rules between runs. In a shell with `set -e`, allow exit 1 for the reference run only. Review the report before adopting it.

```sh
kataron check --root . --json > before.json || test "$?" = 1
# After adding the new module
kataron check --root . --strict-path lib/Billing --baseline before.json
```

With `--baseline`, **every new diagnostic** outside the selection also fails, including a new `Unchecked` or a mismatch in an unchanged caller. Inside the selection, even a matching old diagnostic fails. The CLI compares the file, full source range, code and message once per occurrence. Files inside the recorded root move with the checkout. Other paths stay absolute. Moving a line or changing the message may require reviewing a finding again. A matching diagnostic does not establish that the underlying code is safe.

For source edits, optionally record with `kataron check --root . --json --baseline-moves > before.json` and compare with `kataron check --root . --baseline-moves --baseline before.json --strict-path lib/Billing`. The comparison requires a report recorded with this option. Each eligible diagnostic carries a digest of the package and original top-level statement, relative byte offsets and a uniqueness flag. Matching still requires the same file, code and message. A unique, byte-identical statement can move. Repeated statements require matching coordinates too. An edited statement needs review even at its old coordinates. Findings without an anchor use exact positions. The digest identifies text, not its dependencies. Continue reviewing behavior changes and running application tests. Omitting the option when comparing restores ordinary position matching.

The summary counts existing findings. `--verbose` lists them as `[existing]`. JSON retains them as hints with `existing: true` and counts only blocking diagnostics in `errors`. The `unchecked` count includes all unresolved sites. Use a report with a `root` from a filesystem run. These options are specific to `check`, cannot be combined with global `--strict` and never change runtime validation, inference or proof generation.

## Direct execution

Place `use Kataron;` before the first annotation in each Perl file. Run it with `perl script.pl` after installing the [Perl extension](../index.md). The XS keyword hook handles annotated `my` and `sub`, including closures, generics, effects and `where`. It skips static definitions and proofs, installs executable predicates, and supports `match` and `decide`. It leaves normal Perl argument binding, evaluation order, phases and module loading in place. `no Kataron;` disables the syntax hook in the current lexical scope.

To annotate one subroutine in an existing module, put the import inside a block. Its syntax and Perl features stay in that block. The named subroutine remains available through the same package.

```perl
package Invoice;
use strict;
use warnings;
sub unit_price { 21 }

{
    use Kataron;
    sub total($count: Int): Int { unit_price() * $count }
}

1;
```

Save this as `lib/Invoice.pm`. With the extension installed, `perl -Ilib -MInvoice -e 'print Invoice::total(2)'` prints `42`. The caller needs no Kataron import. There is no generated file to run or deploy. Run `kataron check lib` separately for static diagnostics.

For checks during Perl compilation, move the import to the top of the file and select flags below. Set up any `use lib` paths first.

| Import | Static errors | Runtime contracts | Requirements |
| --- | --- | --- | --- |
| `use Kataron;` | No | No | Perl extension |
| `use Kataron ':check';` | Yes | No | Extension and checker |
| `use Kataron ':runtime';` | Declaration errors only | Yes | Extension and checker |
| `use Kataron qw(:check :runtime);` | Yes | Yes | Extension and checker |

Each flagged import invokes `kataron perl-filter` at compile time on the rest of the compilation unit. Put `kataron` on `PATH` or set `KATARON_BIN` to the executable path without arguments. Use one flagged import per file. Literal Kataron providers are read from filesystem entries in `@INC`. With `:check`, the checker reads sibling declarations and looks for `Foo/Bar.pt` in local module directories and then `@INC` for `use Foo::Bar;`. Perl still loads the modules and each module chooses its own flags. The checker reads `kataron.rules.json` from the working directory when present. Use the CLI with `--root` for a project-wide check, including ordinary Perl dependencies.

`validate<T>($x)` and `resolve<T>()` require runtime descriptors or dictionaries. Calling either without `:runtime` raises a missing-type-information error. Defining a function that contains either operation is allowed. With `:runtime`, validation returns `Ok` or `Err` according to the value. Dictionary lookup uses the same resolution as the CLI. A stock Perl build uses the portable checks. [Magic v2](magic.md) adds native guards. Enabling both flags also permits verified check elimination during CHECK.

## Running inline contracts

```sh
kataron check --strict --explain --root lib app.pl
kataron emit --root lib app.pl > compiled.pl
perl compiled.pl
kataron run --root lib app.pl -- first-argument
```

Each output or execution mode takes one entry file or `-`. Add `--root` for local modules. The CLI checks the selected workspace, compiles literal local `use` dependencies into an in-memory Perl loader, and embeds the contract evaluator. Generated Perl requires Perl 5.40+ and core modules. The original program may require additional dependencies. Use `--strict` to refuse unresolved checks. The default permits `Unchecked` sites and rejects definite errors. An unresolved static proof is an error.

`kataron run` executes trusted code, inherits standard input when reading a file, and passes arguments after `--` directly to Perl. It removes the generated temporary source on normal exit. When reading the program from `-`, standard input is consumed by the source itself. The editor and `kataron emit` run no project code.

Use `--native` with `kataron run` or `kataron emit` to target [Magic v2](magic.md). Both modes check the source by default. Native boundary tests can add `--runtime-only` to exercise failing calls. This mode still rejects syntax errors and invalid declarations, skips static enforcement of calls and results, and disables Rust proof installation. It cannot be combined with `--strict`.

`kataron materialize` is a separate, trusted build step. For computed type names, bases and axiom operands, it runs Perl compilation including imports, BEGIN and CHECK code. It substitutes the recorded strings into the original declarations and prints a new source file. It preserves the surrounding phase blocks, so their other side effects can run again during execution. Use deterministic generators. Check the output independently.

The runner checks annotated arguments, callback arguments and results, consumed returns, annotated stores and resolved element writes. Unobserved writes from external code, ties, overloading and native code can change a referenced value between checks. Runtime type variables compare observable Perl categories. They cannot recover the source type of a dual-valued scalar. Logical proofs and effect constraints are static. The runtime cannot enforce an arbitrary effect policy.

## Proofs

`kataron prove FILE` emits a source certificate. Replay with `kataron verify proof.json FILE`. Omitting the source paths selects project goals. See [constraints and proofs](constraints.md).

## Editor

Configure a Perl language client to run `kataron lsp` over stdio. The VS Code extension requires VS Code 1.82 or later and accepts the absolute path to `kataron` in `kataron.server.path`. The extension passes `lsp` as a separate argument. Build the extension from editors/vscode with `npm ci --ignore-scripts` and `npm run build`. The server accepts UTF-16 incremental changes, ignores stale versions, and publishes diagnostics on edits. It provides hover, definitions, references, rename, completion, document symbols, signature help, inlay hints, document formatting and semantic tokens for both Perl and Kataron. Type parameters participate in rename and completion within their declaring scope. Diagnostics can include the location and type of the called subroutine.

For an unknown record field the server can suggest a `quickfix` code action. A literal identifier of at least three ASCII characters must have exactly one candidate a single insertion, deletion, substitution or adjacent transposition away. The edit preserves surrounding quotes. It cannot make a failing program type-check until applied. Dependent operations may also report errors while the key is misspelled.

Renames cover resolved symbols. The server rejects renames that would modify an installed interface. Review the edit before applying it. Literal `qw` import and export lists participate in rename. Dynamic names and interpolation can require separate edits. Completion and signature help are lexical suggestions. The bundled client watches Perl sources, `.pt` declarations and the rule manifest. Clients can send `workspace/didChangeWatchedFiles` for closed dependencies. Open buffers take precedence over disk changes.

### Sharing an editor

Set `initializationOptions.mode` to `"companion"` in the LSP initialize request or use the VS Code setting `"kataron.server.mode": "companion"`. Omit it for the default `full` profile. The companion profile publishes diagnostics with source `kataron` and advertises inlay hints, semantic tokens and quick fixes. It does not register hover, completion, signature help, symbol lookup, references, rename, definitions or formatting. Restart the connection to change profiles. The analysis and CLI results are the same.

Use [Perl Navigator alongside Kataron](https://github.com/cwd-k2/kataron/blob/main/editors/vscode/README.md#using-perl-navigator) on plain Perl sources. Run Perl::Critic and perltidy on those sources, excluding Kataron interface files. The Kataron server never launches those tools.

### Record fields

Completion after an arrow or a nested projection uses the inferred receiver, including optional fields. Hover over an inferred local’s inlay hint to inspect the initializer expressions and their types. Field definition, references and rename follow literal keys, named record declarations, assignments, projections and resolved call boundaries in the workspace. The same spelling on an unrelated record stays separate. A known dynamic key, a missing declaration or a conflicting sibling prevents rename. Generated code, string interpolation and consumers outside the workspace can still require manual edits.

### Semantic highlighting

The VS Code client enables semantic highlighting for the Kataron language mode and respects existing settings for Perl. Your theme chooses the colors. To use the checkout demo colors, merge the [dark palette](https://github.com/cwd-k2/kataron/blob/main/editors/vscode/examples/dark.json) into your VS Code `settings.json`. The selectors apply only to Perl. To disable the feature, set `editor.semanticHighlighting.enabled` to `false` under `[perl]` or `[kataron]` as appropriate.

In `my $price = $order->{item}{price};`, both keys are properties. The destination is a variable declaration. In `shipping($subtotal)`, `shipping` is a function, while in `$order->{quote}{shipping}` it is a property. Hover shows the inferred type independently of the color. For example, a dynamic key such as `$key` in `$item->{$key}` is a variable even when the checker cannot identify the selected field.

The server supports `textDocument/semanticTokens/full` and `textDocument/semanticTokens/range`. It distinguishes keywords, types, type parameters, namespaces, functions, methods, parameters, variables, properties, enum members, operators, numbers, strings, regular expressions and comments. Clients can also style declarations and built-in functions via the `declaration` and `defaultLibrary` modifiers.

## Diagnostics

| Code | Inspect |
| --- | --- |
| `OverlappingImpl` | Multiple implementations with overlapping dictionary types |
| `InvalidType`, `InvalidSignature` | Spelling, type arguments and [variable scope](generics.md#where-variables-come-from) |
| `SignatureArity`, `ArityMismatch` | Parameter count in the definition or arguments at a call |
| `TypeMismatch`, `MissingField` | Expected and inferred types, missing keys and [mutable sharing](typing.md#fresh-construction-and-sharing) |
| `UnknownField`, `ResultCount` | Record key or number of values in a list context |
| `InvalidArm`, `NonExhaustive` | Tag names, duplicates and missing alternatives |
| `RowMismatch` | Unresolved or inconsistent record tails |
| `EffectMismatch` | Effects allowed by the signature |
| `InvalidClaim`, `Unproven` | Location and shape of a claim, missing assumptions or evidence |
| `InvalidRules`, `InvalidDerivation` | Manifest schema and conflicting derived bindings |
| `Unchecked` | A check the analyzer could not settle. Review with `--verbose` or fail with `--strict`. |

## Coverage

The analyzer reads literal declarations, qualified names and simple qw imports. Supply the files that define the types you consume. Dynamic dispatch, prototypes, operator overloading, list flattening, alias mutation, regex captures and complex loops have partial coverage. A clean report covers only the checks the analyzer can express. Run Perl syntax checks and application tests separately.

When switching a checkout to Kataron, rebuild the executable and editor bundle, update module imports and regenerate the example manifest `example/extension/kataron.rules.json` with `perl tools/bin/kataron-dev rules`. The installed commands, environment variable and watched file all use the Kataron name.
