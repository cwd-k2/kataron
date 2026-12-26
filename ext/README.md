# External Perl integration

## Optional declarations

`lib/` mirrors Perl package paths. These optional `.pt` files describe selected public calls in HTTP::Tiny, HTTP::Status, Mojo::URL, Mojo::Util, Module::Runtime and DBI. Perl still loads the original installed modules.

From the repository root, check the [consumer](../tests/fixtures/ext/catalog.pl) using the collection.

```sh
kataron check --strict --types -Iext/lib tests/fixtures/ext/catalog.pl
```

The [DBI client](../tests/fixtures/ext/database.pl) uses the same include path. Its three interfaces assume ordinary scalar columns. See [context-dependent return types](../docs/reference/extensions.md#context-dependent-results) and [runtime verification](../docs/audit/database.md).

For the editor, add the absolute path of `ext/lib` to `PERL5LIB` before starting `kataron lsp`. The collection is opt-in. A declaration alongside the corresponding `.pl` or `.pm` takes precedence. See [declaration discovery](../docs/reference/extensions.md) and the [pinned versions and audit](../docs/audit/perl-corpus.md).

## Bundled models

`models/` contains JSON consumed at build time by [kataron-models](../src/models/). These files describe default imports, value-dependent behavior, callbacks, projections and generated accessors. They are active without an include path. Keep public, version-specific signatures in `lib/` or alongside their source.

Use [project rules](../docs/rules/providers.md) for local inference or proof facts. See the [architecture](../docs/development/architecture.md) for the boundary between model interpretation and checking.
