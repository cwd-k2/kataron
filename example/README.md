# Examples

## Try your own data

From the repository root with Perl 5.36+, run either command without installing Kataron.

```sh
git diff --numstat HEAD~1 HEAD | perl example/tools/review.pl
perl -Iexample/tools/access/lib example/tools/access/summary.pl < example/tools/access/sample.log
```

| Task | What the checker can catch | Entry point |
| --- | --- | --- |
| Measure a Git diff and enforce a line budget | Adding a path to a line count | [Plain Perl](tools/review.pl) |
| Count responses by status, keeping unknown sizes separate | A [contract](tools/access/lib/AccessLog.pt) that incorrectly promises a byte count | [Access log summary](tools/access/summary.pl) |
| Check PNG dimensions against a pixel budget | A header too short to contain the width and height | [PNG inspection](tools/png/budget.pl) |
| Match split payments to invoices and list discrepancies | Reading a third column after checking for only two | [Typed reconciliation](tools/reconcile/check.pl) |

[入力形式・出力例・壊して試す手順](tools/) · [First three tools](../docs/reviews/field-tools.md) · [PNG checks and Depot settlement](../docs/reviews/binary-settlement.md)

## Learn one feature at a time

Start with [first](first/) and the [walkthrough](../docs/try-ja.md) to try an external contract without changing Perl source.

Run these commands from the repository root after [installing Kataron](../README.md#install-and-run).

```sh
kataron check --strict --rules example/extension/kataron.rules.json example
perl example/generics.pl
```

The [daily scripts](daily/) isolate TSV input, command-line options, JSON and collections. The table below lists the small language examples.

| Program | Demonstrates | Output |
| --- | --- | --- |
| [angles.pl](ext/angles.pl) | External Math::Trig signatures | 90 |
| [ports.pl](ports.pl) | Defaults and `Undef` | 0 and 8080 |
| [types.pl](types.pl) | Structural types and callbacks | 3 |
| [generics.pl](generics.pl) | Type parameters and exhaustive `match` | 42 and 0 |
| [fold.pl](fold.pl) | Effect-polymorphic traversal of a recursive tree | 42, 12 and `2:3:7` |
| [logic.pl](proofs/logic.pl) | Higher-order proofs, recursive rules and scoped assumptions | Five source certificates with `kataron prove` |
| [result.pl](result.pl) | Narrowing a package union with `isa` | user 42 and no user |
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

[Move billing checks one at a time](migration/) from Data::Validator and Function::Return. Compare four implementations against the same orders, keep Type::Tiny constraints during the transition and run the final version independently.

## Run a complete workflow

- [Checkout](checkout/) combines inventory, shipping, validation and HTTP requests.
- [Plack requests](../tests/fixtures/ext/web.pl) compare the latest value with the list of all repeated values. Run `kataron check --strict --types -Iext/lib tests/fixtures/ext/web.pl` and then `perl tests/fixtures/ext/web.pl` with Plack installed. The first value for `tag` is red and the last is blue. The [stock endpoint](../tests/fixtures/ext/stock.psgi) uses the same profile with SQLite.
- [Parcel desk](parcel/) includes an in-memory Plack app, a persistent PSGI service and an HTTP delivery worker. All annotations live in adjacent declarations.
- [Depot](depot/) handles purchasing, reservations, delivery events, payments, returns and a transactional journal.
