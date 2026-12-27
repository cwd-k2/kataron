# Repository layout

Start with the consumer of a file. A new language feature belongs in its owning package. A demonstration, test case and measurement of that feature each have a separate home.

## Tracked inputs

| Owner | Contents |
| --- | --- |
| Repository root | Workspace manifest and lockfile, project entry README, license, ignore policy and mise task entry point |
| `src/` | The executable and [workspace libraries](architecture.md#build-boundaries). Shared C scanner sources live in `src/syntax/native/` |
| `perl/` | MakeMaker distribution, Perl modules, XS source and its `t/` suite. It consumes the scanner from the same checkout |
| `editors/<client>/` | Client source, dependency lockfile, packaging and editor-specific documentation |
| `ext/syntax/` | Literal bootstrap policy embedded only by the syntax frontend |
| `ext/stdlib/` | Embedded [Perl builtin contracts](../reference/perl-builtins.md), module interfaces, type operator sources and literal Kataron rules |
| `ext/models/` | Bundled API and class conventions and the generated type operator manifest. The models library validates and embeds this JSON |
| `ext/lib/` | Optional external Perl declarations. Follow the module path, for example `Mojo/URL.pt`. Implementation files stay with their upstream project |
| `example/` | Runnable applications with their own input modules, contracts and project rules |
| `tests/` | [Rust integration suites](https://github.com/cwd-k2/kataron/tree/main/tests) grouped by behavior, shared drivers, inputs, expected outputs and Lean proofs. Package-specific tests live with their Rust package |
| `tools/` | Development and release utilities, pinned test dependencies under `deps/`, tooling tests, documentation build configuration, benchmarks and reviewed corpus expectations |
| `docs/` | User reference, architecture, development policy, reviews, decisions, roadmap and audit evidence |
| `.github/workflows/` | Documentation deployment |

Keep the root small. For a new top-level owner, document its responsibility here and change `tools/lib/Kataron/Dev/Layout.pm` in the same review. Run `mise run layout` or the [direct checks](verification.md#integration-from-a-checkout) after staging changes. The pre-commit hook checks staged paths and rejects unowned roots, misplaced external contracts, sample manifests outside examples or fixtures, and selected build products. The checker also flags direct embeds of development files, optional .pt declarations and misplaced model data. Update the permitted dependency directions in `tools/lib/Kataron/Dev/Architecture.pm` and the architecture diagram together when adding a package. The architecture check reads Cargo metadata including optional and build dependencies, then checks resolved production graphs with and without the server.

## Test directories

Select the boundary you want to exercise. The [suite index](https://github.com/cwd-k2/kataron/blob/main/tests/README.md) maps directories to Cargo targets and follows an example from inference through incremental updates to the editor.

- Rust integration suites live in `tests/<area>/<name>.rs` or `tests/<area>/<name>/main.rs`. Register each target explicitly as `[[test]]` in the root manifest. The target name stays the same when a suite gains sibling modules. Add each sibling with `mod name;` in its entry point.
- Share helpers across targets in `tests/common/`. Keep helpers used by only one target with that suite. Inputs under `tests/fixtures/` may also be executed by Perl and corpus tools. The [Lean check](../reviews/record-reads.md#scope-of-verification) has its own entry point in `tests/proofs/`.
- MakeMaker runs the distribution tests in `perl/t/`. Put end-to-end cases under `integration/applications/` for programs, `integration/adoption/` for migration, `integration/objects/` for dispatch and object frameworks, or `integration/compiler/` for compiler and runtime interactions. See the [runtime test instructions](verification.md#runtime-tests).
- Tooling tests live in `tools/t/`. After staging a move, run `perl tools/bin/kataron-dev architecture` to compare the tracked Rust tests with Cargo metadata and check sibling declarations. Use `prove -Itools/lib tools/t` to check repository links and test infrastructure.

## Development tools

`tools/bin/kataron-dev` owns command selection and option parsing. Its private `Kataron::Dev` modules live in `tools/lib/`. Production Perl installations never add this path to the module search path. Put [local Git entry points](verification.md#git-hooks) under `tools/hooks/`. Place tests in `tools/t/`, pinned data and benchmarks under `tools/bench/`, and compilation-phase examples under `tools/examples/`. Put documentation build configuration under `tools/docs/`. The [developer commands](verification.md#integration-from-a-checkout) exercise both the ownership policy and its negative tests.

## Contracts and fixtures

- Put an application's declarations next to its source or in its own module search path. A reusable external signature can go into the opt-in collection under `ext/lib/`. See [library integration](../reference/extensions.md).
- Put project-specific proof rules in that project's `kataron.rules.json`. The sample manifest in `example/extension/` is checked in so the editor can analyze the example without running Perl. Its generator belongs to `tools/`. Regenerate it with `mise run rules`. A regression test checks the generated bytes.
- Keep the workspace root free of sample rules. A root-level manifest would silently change unrelated checks. Select the sample explicitly with `--rules example/extension/kataron.rules.json` or open its directory as a project.
- Production packages may share runtime sources. Development utilities and examples may depend on product code. Keep development inputs out of shipped executables. The [architecture guide](architecture.md) describes compilation boundaries and embedded analysis models.

## Generated files and caches

| Output | Location and lifetime |
| --- | --- |
| Rust builds and documentation site | `target/` and `target/site/`. Rebuild locally |
| XS objects, generated Makefile and modules | `perl/` and `perl/blib/`. Remove with `make -C perl realclean` before switching Perl versions |
| Development interpreter | `local/perl/`, an ignored installation bound to its configured prefix |
| Native test dependencies | `local/test-deps/`, keyed by interpreter ABI and `tools/deps/perl.lock` |
| Editor dependencies and bundles | Client-local `node_modules/`, `out/` and VSIX files |
| Verified upstream downloads | `$XDG_CACHE_HOME/kataron/archives/<sha256>/<name>`, shared between development checkouts |
| Test workspaces and executable temporary scripts | Per-run temporary directories or files. No persistent program-source cache |

The archive cache follows the [XDG Base Directory Specification](https://specifications.freedesktop.org/basedir/latest/). An unset, empty or relative cache root falls back to `$HOME/.cache`. The tools check the pinned digest on every read and publish verified downloads by atomic replacement. Cache writes are optional. With `--archives DIR`, corpus tools read only that directory, with no download or cache fallback. Removing the managed archive cache is safe.

Keep raw release trees, transient benchmark output and generated certificates out of Git. Only reviewed, reproducible expectations belong in `tools/bench/corpus/audit/`. Put the interpretation and source provenance in `docs/audit/`.
