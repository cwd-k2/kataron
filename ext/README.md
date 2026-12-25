# External Perl declarations

`lib/` mirrors Perl package paths. These optional `.pt` files describe selected public calls in HTTP::Tiny, HTTP::Status, Mojo::URL, Mojo::Util and Module::Runtime. Perl still loads the original installed modules.

From the repository root, check the [consumer](../tests/fixtures/ext/catalog.pl) using the collection.

```sh
kataron check --strict --types -Iext/lib tests/fixtures/ext/catalog.pl
```

For the editor, add the absolute path of `ext/lib` to `PERL5LIB` before starting `kataron lsp`. The collection is opt-in. A declaration alongside the corresponding `.pl` or `.pm` takes precedence. See [declaration discovery](../docs/reference/extensions.md) and the [pinned versions and audit](../docs/audit/perl-corpus.md).
