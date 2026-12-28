# External Perl integration

## Perl standard library

Define general type transformations in [Meta](stdlib/Kataron/Meta/) and Perl-specific policies in [Perl](stdlib/Kataron/Perl/). The analyzer links the embedded source directly. See [type operators](../docs/reference/type-operators.md).

[stdlib/Kataron/Perl/](stdlib/Kataron/Perl/) supplies the default builtin signatures in `.pt` files. `Rules.pt` binds ordered operations to these declarations and supplies field tables through static `Rule` values. See the [builtin reference](../docs/reference/perl-builtins.md) for coverage and tests.

[Time/HiRes.pt](stdlib/Time/HiRes.pt) and [Getopt/Long.pt](stdlib/Getopt/Long.pt) describe qualified module APIs. They participate only after name resolution. A `library` head can attach an operation to that qualified name. A `nominal` fact publishes resource names for annotations and completion.

[Syntax.pt](syntax/Kataron/Perl/Syntax.pt) supplies literal parser policy before semantic analysis. Only the syntax crate embeds these facts. The parser can recover operand boundaries but cannot decide which contract a call selects.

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

`stdlib/Kataron/Provider/` supplies imports, returns, callback inputs and method projections as literal Kataron rules. The models crate embeds these sources. Analysis resolves their types and function references before use. Keep public, version-specific signatures in `lib/` or alongside their source.

Use [project rules](../docs/rules/providers.md) for local inference or proof facts. See the [architecture](../docs/development/architecture.md) for the boundary between model interpretation and checking.
