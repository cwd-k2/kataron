# External Perl integration

## Perl standard library

Edit [Operations.pm](stdlib/Kataron/Operations.pm) for pure type transformations. Run `perl tools/bin/kataron-dev operators` to regenerate [type-operators.json](models/type-operators.json) and add `--check` to verify it. See [type operators](../docs/reference/type-operators.md) for the optional project API.

[stdlib/Kataron/Perl/](stdlib/Kataron/Perl/) supplies the default builtin signatures in `.pt` files. `Rules.pm` binds ordered operations to these declarations with `add_rule` and supplies field tables with `add_fact`. See the [builtin reference](../docs/reference/perl-builtins.md) for coverage and tests.

[Time/HiRes.pt](stdlib/Time/HiRes.pt) and [Getopt/Long.pt](stdlib/Getopt/Long.pt) describe qualified module APIs. They participate only after name resolution. A `library` head can attach an operation to that qualified name. A `nominal` fact publishes resource names for annotations and completion.

[Syntax.pm](syntax/Kataron/Perl/Syntax.pm) supplies literal parser policy before semantic analysis. Only the syntax crate embeds these facts. The parser can recover operand boundaries but cannot decide which contract a call selects.

## Optional declarations

`lib/` mirrors Perl package paths. The [profile manifest](profiles.json) groups the 24 optional interfaces by release. Perl still loads the original installed modules. Check ordinary clients from the repository root.

```sh
kataron check --strict --types -Iext/lib tests/fixtures/ext/web.pl
kataron check --strict --types -Iext/lib tests/fixtures/ext/transactions.pl
kataron check --strict --types -Iext/lib tests/fixtures/ext/stock.psgi
```

| Profile | Scope |
| --- | --- |
| Web | Plack request, upload, response, utilities, Head and ContentLength middleware, Hash::MultiValue, HTTP::Headers::Fast and buffered PSGI |
| Database | DBI connection, transactions, database and statement handles, scalar cells and row fetches |
| Core | HTTP::Tiny, HTTP::Status, Mojo::URL, Mojo::Util and Module::Runtime |
| Utilities | Locale::TextDomain, Path::Class and results |

To ship selected profiles independently, create a new output directory with the following command. Its parent must exist.

```sh
perl tools/bin/kataron-dev bundle --profile Web,Database --output ../interfaces
```

The result contains a catalog and `kataron.interfaces.lock` with a digest for every file. From a consuming project, put this lock at the project root, merging entries if a lock already exists. Run `kataron vendor-interfaces /absolute/path/to/interfaces/catalog` there. Keep the lock and `.kataron/interfaces` together for offline use. The interface revision and installed library version are independent. These bundles use exact pins and do not restrict the CPAN version. See the [verification and limits](../docs/reviews/library-profiles.md).

The Web bundle uses the development revision `0.1.0_01` for the new Hash::MultiValue read contract. Install it beside an earlier `0.1.0` bundle and keep the old lock for rollback. The Kataron package itself remains at `0.1.0`.

For the editor, add the absolute path of `ext/lib` to `PERL5LIB` before starting `kataron lsp`. The collection is opt-in. A declaration alongside the corresponding `.pl` or `.pm` takes precedence. See [declaration discovery](../docs/reference/extensions.md) and the [pinned versions and audit](../docs/audit/perl-corpus.md).

## Bundled models

`models/` contains JSON consumed at build time by [kataron-models](../src/models/). These files describe default imports, value-dependent behavior, callbacks, projections and generated accessors. They are active without an include path. Keep public, version-specific signatures in `lib/` or alongside their source.

Use [project rules](../docs/rules/providers.md) for local inference or proof facts. See the [architecture](../docs/development/architecture.md) for the boundary between model interpretation and checking.
