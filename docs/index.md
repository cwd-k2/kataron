# Typist

Start with a contract at a function boundary. Perl's signature supplies parameter names and defaults. The attribute supplies types in the same order.

```perl
use v5.40;
use Typist;

sub greet :T(Str? -> Str) ($name = undef) {
    "Hello, " . ($name // "guest")
}

say greet();
say greet("0");
```

Run `typist-check file.pl` to check source. No BEGIN block in the project is executed by the CLI or the editor. Running Perl itself, including `perl -c`, can execute compile-time code.

## Commands

- `typist-check` scans lib, or the current directory if there is no lib. Pass files, directories or `--root DIR` to specify the analysis set. Directories include .pl, .pm and .t files. Symlinks within them, hidden directories, build products and local dependencies are skipped.
- `--verbose` includes unverified expressions. `--strict` makes each such diagnostic an error. Exit status 0 means no reported errors, 1 means diagnostics failed the check, 2 means a usage or I/O failure.
- `--json` emits a single object with files, errors, unchecked and diagnostics. Lines and columns start at one. Columns count UTF-16 code units. End positions are exclusive.
- `use Typist -check;` checks files that opt in during the current compilation. Set TYPIST_CHECK_BIN to a specific executable to run an uninstalled build. Source must be present on disk. Dynamic declarations cannot be recovered from running code.
- `use Typist -runtime;` checks the supplied arguments of named subs, their consumed results, and assignments to annotated scalars. Both options can be combined. A void-context call does not inspect a discarded result.

The [rule provider guide](rules.md) covers compile-time registration, `--rules FILE`, `--no-project-rules` and editor synchronization. See [compilation and inference](phases.md) for staging and [proofs](rules.md#proofs-and-trust) for `--prove` and `--verify`.

## Proofs

`typist-check --prove FILE` emits a source certificate. Replay with `typist-check --verify proof.json FILE`. Omitting the source paths selects project goals. See [constraints and proofs](constraints.md).

## Editor

Configure a Perl language client to run `typist-lsp` over stdio. The VS Code extension accepts an absolute executable path in `typist.server.path`. Build the extension from editors/vscode with `npm ci --ignore-scripts` and `npm run build`. The server accepts UTF-16 incremental changes, ignores stale versions, and publishes diagnostics on edits. It provides hover, definitions, references, rename, completion, document symbols, signature help and inlay hints.

Renames cover resolved symbols. Review the edit before applying it. Dynamic names, quoted import lists and interpolation can require separate edits. Completion and signature help are lexical suggestions. The client should reopen the workspace after external changes to closed dependencies.

See the [type system](types.md) for data types and contracts and the [migration notes](migration.md) for known limits.
