# CLI and editor

## Commands

- `kataron-check` scans lib, or the current directory if there is no lib. Pass files, directories or `--root DIR` to specify the analysis set. Directories include .pl, .pm and .t files. Symlinks within them, hidden directories, build products and local dependencies are skipped.
- `--verbose` includes unverified expressions. `--strict` makes each such diagnostic an error. Exit status 0 means no reported errors, 1 means diagnostics failed the check, 2 means a usage or I/O failure.
- `--json` emits a single object with files, errors, unchecked and diagnostics. Lines and columns start at one. Columns count UTF-16 code units. End positions are exclusive.
- `use Kataron -check;` checks files that opt in during the current compilation. Set KATARON_CHECK_BIN to a specific executable to run an uninstalled build. Source must be present on disk. Dynamic declarations cannot be recovered from running code.
- `use Kataron -runtime;` checks the supplied arguments of named subs and [eligible annotated closures](magic.md#function-boundaries), their consumed results, and assignments to annotated scalars. Both options can be combined. A void-context call does not inspect a discarded result.

The [rule provider guide](rules.md) covers compile-time registration, `--rules FILE`, `--no-project-rules` and editor synchronization. See [compilation and inference](phases.md) for staging and [proofs](rules.md#proofs-and-trust) for `--prove` and `--verify`.

## Proofs

`kataron-check --prove FILE` emits a source certificate. Replay with `kataron-check --verify proof.json FILE`. Omitting the source paths selects project goals. See [constraints and proofs](constraints.md).

## Editor

Configure a Perl language client to run `kataron-lsp` over stdio. The VS Code extension accepts an absolute executable path in `kataron.server.path`. Build the extension from editors/vscode with `npm ci --ignore-scripts` and `npm run build`. The server accepts UTF-16 incremental changes, ignores stale versions, and publishes diagnostics on edits. It provides hover, definitions, references, rename, completion, document symbols, signature help and inlay hints.

Renames cover resolved symbols. Review the edit before applying it. Dynamic names, quoted import lists and interpolation can require separate edits. Completion and signature help are lexical suggestions. The client should reopen the workspace after external changes to closed dependencies.

## Diagnostics

| Code | Inspect |
| --- | --- |
| `InvalidType`, `InvalidSignature` | Spelling, type arguments and [variable scope](generics.md#where-variables-come-from) |
| `SignatureArity`, `ArityMismatch` | Parameter count in the definition or arguments at a call |
| `TypeMismatch`, `MissingField` | Expected and inferred types, missing keys and [mutable sharing](typing.md#fresh-construction-and-sharing) |
| `InvalidArm`, `NonExhaustive` | Tag names, duplicates and missing alternatives |
| `RowMismatch` | Unresolved or inconsistent record tails |
| `EffectMismatch` | Effects allowed by the signature |
| `InvalidClaim`, `Unproven` | Location and shape of a claim, missing assumptions or evidence |
| `InvalidRules`, `InvalidDerivation` | Manifest schema and conflicting derived bindings |
| `Unchecked` | A check the analyzer could not settle. Review with `--verbose` or fail with `--strict`. |

## Coverage

The analyzer reads literal declarations, qualified names and simple qw imports. Supply the files that define the types you consume. Dynamic dispatch, prototypes, operator overloading, list flattening, alias mutation, regex captures and complex loops have partial coverage. A clean report covers only the checks the analyzer can express. Run Perl syntax checks and application tests separately.

When switching a checkout to Kataron, rebuild the binaries and editor bundle, update module imports and regenerate `kataron.rules.json` with `perl -Mblib kataron.rules.pl`. The installed commands, environment variable and watched file all use the Kataron name.
