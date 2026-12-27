# Kataron development tools

Use `perl tools/bin/kataron-dev help` from the repository root. This entry point is private to the checkout. It resolves input and output paths relative to the caller. Shipped commands are documented in the [CLI reference](../docs/reference/tools.md).

| Command | Responsibility |
| --- | --- |
| `hooks` | Set the repository-local Git hooks path to `tools/hooks`. See [Git hooks](../docs/development/verification.md#git-hooks). |
| `layout` | Check tracked paths and literal Rust includes. Stage moves before running it. |
| `architecture` | Check the workspace graphs, Perl dependencies, XS boundaries and generated descriptor bindings. |
| `perl` | Build or verify the isolated Magic v2 interpreter under `local/perl`. |
| `contract` | Generate the Rust, Perl and XS bindings from `perl/contract.json`. Use `--check` for a read-only comparison. |
| `test-deps` | Prepare the Magic interpreter and build the verified archives in `tools/deps/perl.lock`. Use `--archives DIR` for offline input. |
| `test-portable` | Clean MakeMaker products and run the portable suite with the invoking Perl. |
| `sqitch-adoption` | Add application contracts in stages in a private export from `--source DIR`, check callers and run the original line list and plan tests. Requires a Perl with `isa` and the Sqitch test dependencies. |
| `sqitch` | Export the pinned commit from `--source DIR`, compare shared edits, preserve the strict report and execute the upstream suite with SQLite. |
| `test-native` | Build XS and run all native tests with the locked test libraries. Requires the local interpreter and debug CLI. Accepts `--archives DIR`. |
| `rules` | Generate example rules in a fresh Perl compilation phase. Use `--output PATH` for a disposable copy. |
| `checkout` | Exercise the CGI over loopback with concurrent retries and competing purchases. |
| `docs` | Highlight Kataron examples with the language server, then build the temporary Markdown tree with MkDocs. |
| `plack` | Check [Plack and Parcel Desk](../docs/reviews/streaming.md) in stages, inject defects, replay editor changes and run request, persistence and HTTP delivery tests. Requires Plack prerequisites, DBI, DBD::SQLite, HTTP::Request::Common and Test::TCP. |
| `libraries` | Check original and annotated releases, retained findings, guarded copies, consumers and incorrect returns. |
| `scripts` | Check standalone scripts, audited diagnostics, annotations and short-read controls. |
| `accessors` | Check [generated writers](../docs/audit/objects.md#generated-writers-and-mapped-elements) and replay mapped inputs, changed element types and removed declarations. |
| `projects` | Compare [small applications](../docs/audit/projects.md) in ordinary Perl and with one annotated boundary. Replay defects and repairs in the LSP. |
| `interfaces` | Check adjacent, paired and include-path interfaces against pinned releases. |
| `catalog` | Verify the profile inventory, five strict client snapshots and recorded differences with pinned upstream sources. |
| `bundle --profile Web,Database --output ../interfaces` | Export selected [interface profiles](../ext/README.md) and a digest lock to a new directory. Omit the profile list for all four. |
| `database` | Exercise live scalar, list and void calls with DBI 1.656 and DBD::Sponge. |
| `boundary` | Replay a checkout client across CLI and LSP edits, provider removal and repair. |
| `editor` | Time break/repair pairs in consumers and providers through the language server. |

## Dependencies

Use Perl 5.36+ for the tool suite. Example rules, accessors and checkout require Perl 5.40+. Build XS with that same interpreter for checkout. Architecture checks use Git and Cargo. Corpus probes use Archive::Tar, tar with xz support and curl for online downloads. The documentation build uses MkDocs 1.6 and Material. Its highlighting uses the same semantic token legend as the editor.

The corpus and docs commands default to `target/release/kataron`. Build with `cargo build --release --locked` or select an executable with `--binary PATH`. Use a build with the default LSP feature for docs, editor and library LSP checks.

```sh
prove -Itools/lib tools/t
perl tools/bin/kataron-dev libraries --archives /path/to/downloads --lsp --runs 2
perl tools/bin/kataron-dev libraries --survey --baseline /path/to/previous/kataron --requirements-audit target/changes.csv
perl tools/bin/kataron-dev scripts --archives /path/to/downloads
perl tools/bin/kataron-dev accessors
perl tools/bin/kataron-dev projects --baseline /path/to/previous/kataron
```

With `--archives DIR` every archive must exist there and match its digest. Online probes use the [XDG cache](../docs/development/layout.md#generated-files-and-caches). These probes pass upstream sources to the checker as data. They never execute the upstream Perl.

## Adding a tool

Register a command and its options in `bin/kataron-dev`. Implement `run($options)` in a module under `lib/Kataron/Dev/`. The dispatcher loads only the selected module. Keep I/O, archive verification and JSON-RPC framing in the shared modules. Keep corpus-specific extraction, execution, audit comparison, repair controls and each suite in `Corpus/`. Store release pins and edits as JSON under `bench/corpus/`, with reviewed observations under `audit/`. Add negative cases to `t/` and keep transient output outside tracked source directories.

The checks under `Architecture.pm` use Cargo metadata for declared dependencies and Cargo trees for resolved production graphs. Source checks cover selected imports and patterns. Rust visibility and tests enforce the semantic API boundaries. See the [architecture guide](../docs/development/architecture.md) for ownership.

### Local preview package

`perl tools/bin/kataron-dev preview --output ../kataron-preview` builds the locked release CLI with LSP, runs the bundled first example and stages the executable, license, example, revision and SHA-256 inventory in a new directory. The parent directory must exist. Add `--vscode` to build a VSIX using Node.js and npm in a temporary checkout of the extension files. This requires dependencies from the npm cache or registry. The command never installs globally or publishes a release. An existing destination is rejected. The executable targets the build host. The checksums detect accidental changes and are not a signature.
