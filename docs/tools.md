# CLI and editor

## Commands

- `kataron-check` recursively scans the current directory, including tests. Pass files, directories or `--root DIR` to specify the analysis set. Directories include .pl, .pm and .t files. Symlinks within them, hidden directories, build products and local dependencies are skipped.
- `--root DIR` also selects the directory for the project manifest. Use `-` to add standard input. With just `-` the checker reads no other source files.
- `--types` lists inferred declarations and positions. Combine with `--json` to include the `types` array. Standard input and `--types` are available in static check mode.
- `--explain` prints proof steps and links call errors to the callee declaration where available. With `--json` it adds an `evidence` array. Diagnostics can also include an `origin`.
- `--format FILE` prints source with spacing normalized after colons and commas in simple annotation ranges. Complex expressions, quoted text, comments and multiline ranges are left alone.
- `--verbose` includes unverified expressions. `--strict` makes each such diagnostic an error. Exit status 0 means no reported errors, 1 means diagnostics failed the check, 2 means a usage or I/O failure.
- `--json` emits a single object with files, errors, unchecked and diagnostics. Lines and columns start at one. Columns count UTF-16 code units. End positions are exclusive.

The [rule provider guide](rules.md) covers compile-time registration, `--rules FILE`, `--no-project-rules` and editor synchronization. See [compilation and inference](phases.md) for staging and [proofs](rules.md#proofs-and-trust) for `--prove` and `--verify`.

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

Use `--verbose` during adoption and `--strict` to require all reported checks to succeed. JSON and the language server expose unchecked sites even when the CLI hides hints. Static analysis inserts no casts or runtime guards. Use the standalone runner for inline contracts.

## Running inline contracts

```sh
kataron-check --strict --explain --root lib app.pl
kataron-check --emit-perl --root lib app.pl > compiled.pl
perl compiled.pl
kataron-check --run --root lib app.pl -- first-argument
```

Each output or execution mode takes one entry file or `-`. Add `--root` for local modules. The CLI checks the selected workspace, compiles literal local `use` dependencies into an in-memory Perl loader, and embeds the contract evaluator. Generated Perl requires Perl 5.40+ and core modules. The original program may require additional dependencies. Use `--strict` to refuse unresolved checks. The default permits `Unchecked` sites and rejects definite errors. An unresolved static proof is an error.

`--run` executes trusted code, inherits standard input when reading a file, and passes arguments after `--` directly to Perl. It removes the generated temporary source on normal exit. When reading the program from `-`, standard input is consumed by the source itself. The editor and `--emit-perl` run no project code.

Use `--native` with `--run` or `--emit-perl` to target [Magic v2](magic.md). Both modes check the source by default. Native boundary tests can add `--runtime-only` to exercise failing calls. This mode still rejects syntax errors and invalid declarations, skips static enforcement of calls and results, and disables Rust proof installation. It cannot be combined with `--strict`.

`--materialize` is a separate, trusted build step. For computed type names, bases and axiom operands, it runs Perl compilation including imports, BEGIN and CHECK code. It substitutes the recorded strings into the original declarations and prints a new source file. It preserves the surrounding phase blocks, so their other side effects can run again during execution. Use deterministic generators. Check the output independently.

The runner checks annotated arguments, callback arguments and results, consumed returns, annotated stores and resolved element writes. Unobserved writes from external code, ties, overloading and native code can change a referenced value between checks. Runtime type variables compare observable Perl categories. They cannot recover the source type of a dual-valued scalar. Logical proofs and effect constraints are static. The runtime cannot enforce an arbitrary effect policy.

## Proofs

`kataron-check --prove FILE` emits a source certificate. Replay with `kataron-check --verify proof.json FILE`. Omitting the source paths selects project goals. See [constraints and proofs](constraints.md).

## Editor

Configure a Perl language client to run `kataron-lsp` over stdio. The VS Code extension accepts an absolute executable path in `kataron.server.path`. Build the extension from editors/vscode with `npm ci --ignore-scripts` and `npm run build`. The server accepts UTF-16 incremental changes, ignores stale versions, and publishes diagnostics on edits. It provides hover, definitions, references, rename, completion, document symbols, signature help, inlay hints, document formatting and semantic tokens for annotations. Type parameters participate in rename and completion within their declaring scope. Diagnostics can include the location and type of the called subroutine.

Renames cover resolved symbols. Review the edit before applying it. Literal `qw` import and export lists participate in rename. Dynamic names and interpolation can require separate edits. Completion and signature help are lexical suggestions. The bundled client watches Perl source files and the rule manifest. Clients can send `workspace/didChangeWatchedFiles` for closed dependencies. Open buffers take precedence over disk changes.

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

When switching a checkout to Kataron, rebuild the binaries and editor bundle, update module imports and regenerate `kataron.rules.json` with `perl -Ilib kataron.rules.pl`. The installed commands, environment variable and watched file all use the Kataron name.
