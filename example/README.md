# Examples

Start with [first](first/) and the [walkthrough](../docs/try-ja.md) to try an external contract without changing Perl source.

Run these commands from the repository root after [installing Kataron](../README.md#install-and-run).

```sh
kataron check --strict --rules example/extension/kataron.rules.json example
perl example/generics.pl
```

The [daily scripts](daily/) cover TSV input, command-line options, JSON and collections. [Checkout](checkout/) demonstrates a multi-file application with inventory, shipping, validation and HTTP requests.

[Parcel desk](parcel/) includes an in-memory Plack app, a persistent PSGI service and an HTTP delivery worker. All annotations live in adjacent declarations.

[Depot](depot/) is a complete warehouse application with purchasing, reservations, delivery events, payments, returns and a transactional journal.

| Program | Demonstrates | Output |
| --- | --- | --- |
| [angles.pl](ext/angles.pl) | External Math::Trig signatures | 90 |
| [ports.pl](ports.pl) | Defaults and `Undef` | 0 and 8080 |
| [types.pl](types.pl) | Structural types and callbacks | 3 |
| [generics.pl](generics.pl) | Type parameters and results | 42 and 0 |
| [fold.pl](fold.pl) | Effect-polymorphic traversal of a recursive tree | 42, 12 and `2:3:7` |
| [logic.pl](proofs/logic.pl) | Higher-order proofs, recursive rules and scoped assumptions | Five source certificates with `kataron prove` |
| [result.pl](result.pl) | Nested matching | user 42 and no user |
| [magic.pl](magic.pl) | Checked projections and nominal data | 42 |
| [server.pl](extension/server.pl) | Imported refinements | 443 and 8080 |
| [constraints.pl](extension/constraints.pl) | Recursive evidence | value: 42 and 42 |
| [effects.pl](extension/effects.pl) | Effect polymorphism and open rows | 42 |
| [settings.pl](extension/settings.pl) | Literal-dependent results | localhost:8080 and 8080 |
| [nested.pl](extension/nested.pl) | A recursive inference rule | 42 and ok |

Run extension examples from the checkout root. The included rule manifest covers the provider-defined relations.

```sh
perl -Iexample/extension example/extension/server.pl
kataron run --strict --root example/extension example/extension/server.pl
```

The [proof examples](../docs/reference/constraints.md#worked-proofs) include a four-bit adder built from NAND gates and a river-crossing puzzle. Both ship as self-contained rule manifests.

The optional [object adapter](extension/objects.pl) also needs Moo and Mouse.
