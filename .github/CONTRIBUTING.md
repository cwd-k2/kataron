# Contributing to Kataron

Try the [first caller](../docs/try-ja.md) or [choose a typing task](../docs/guide-ja.md). Report an [analysis, tooling or interface issue](https://github.com/cwd-k2/kataron/issues/new/choose) in English or Japanese. Include only code you can share. Remove credentials, user data, absolute paths and private module names. Avoid running unfamiliar Perl just to reproduce a static finding.

## Perl hash references

Write every anonymous hash constructor with a leading plus, including empty and nested values. Use `+{}`, `+{ item => +{ id => 1 } }` and `bless +{ id => $id }, $class`. Apply this convention to Perl embedded in other languages, fixtures and documentation as well. Keep blocks, element access such as `$item->{id}`, JSON and exact matches against upstream source unchanged.

## Turn a report into a regression

1. Record the revision, command, expected judgment and actual diagnostic. Reduce the caller and provider together. Keep scalar versus list context, aliases and `use` statements that change the result.
2. Add a failing case and a nearby valid control. For example, copy the pattern in [flow_precision.rs](../tests/inference/flow_precision.rs) and run `cargo test --locked --test flow_precision count_and_last_index`. Assert the resulting type or the diagnostic site. An empty diagnostic list can still hide an unknown type.
3. For cross-file bugs, edit, repair and remove a definition in [the workspace suite](../tests/project/workspace/). Compare whole reports with a fresh analysis, including an unrelated file. For editor problems also test the live protocol in [the CLI and LSP suite](../tests/clients/tools/).
4. For a runtime disagreement, check the trusted reproduction with ordinary Perl, the supported extension and the relevant [backend tests](../tests/inference/backend.rs). State any different assumptions. Do not weaken a frozen audit to accommodate a new result.
5. Run `cargo fmt --all --check`, the relevant tests and [local verification](../docs/development/verification.md). Include evidence in the PR. The optional hooks check layout and formatting. GitHub Actions deploys documentation only.

## Contribute an interface

Start with an adjacent `.pt` and a minimal ordinary Perl client. Check it with and without the interface. Include a valid and invalid call, failure values, scalar and list contexts, mutation and exceptions where applicable. Cite the exact release and the upstream contract. Never import the analyzed application to discover a version.

For a reusable profile, add the file under [ext/lib](../ext/lib) and register it once in [profiles.json](../ext/profiles.json). Distinguish the interface revision from the CPAN version. Keep published bytes immutable. Add a client and snapshots under [tests/fixtures/ext](../tests/fixtures/ext) and its source comparison to [catalog.json](../tools/bench/corpus/catalog.json). Record unresolved implementation findings separately. A client test cannot certify an upstream implementation.

Run `cargo test --locked --test library_profiles` and `perl tools/bin/kataron-dev catalog --archives PATH` with the pinned archives. See [distribution and offline verification](../docs/reviews/library-profiles.md). Describe any untested configurations. Use declarative providers for library semantics. Propose a core change only with a library-independent Perl example.
