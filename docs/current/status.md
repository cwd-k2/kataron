# Current standalone support

The CLI and editor check ordinary Perl without building the project. The [language reference](../reference/syntax.md) describes the optional contracts. The [roadmap](../roadmap/overview.md) sets milestones for the type system, inference and external libraries.

The [shared path comparison](../audit/guarded-returns.md#shared-paths-and-loop-entries) covers plain record copies through nested fields, writes carried to later loop iterations and references saved before a caught exception. The [Lean model](../reviews/record-reads.md#scope-of-verification) states which alias hypotheses have been checked.

The [construction review](../reviews/construction.md) covers normal hook exits, role transformations, installed versions and incremental invalidation. The [follow-up review](../reviews/exits.md) compares loop transfers, dispatch evidence, version literals and export invalidation with the target design. The [conversion and context review](../reviews/interpolation.md) covers parallel assignment, list results, role contributions across files and conversion effects. The [list and incremental review](../reviews/cardinality.md) covers input-dependent list positions, alias invalidation and retained solver reports. The [adoption review](../reviews/adoption.md) covers multiple variable segments, argument forwarding, loop aliases and solver scheduling. The [Sqitch trial](../audit/sqitch.md) is still failing strict checking. The smaller Depot application passes separately.

The [gradual adoption review](../reviews/gradual.md) covers a seven-method Sqitch module, its untyped caller, optional and repeated arguments, and comparing moved findings. The selected module passes with a guard in the caller. Whole-application strict checking remains open.

The [Plack review](../reviews/plack.md) and [streaming follow-up](../reviews/streaming.md) cover the first 21 strict library routines and the original text journal. The [storage and dependency review](../reviews/ownership.md) covers the 21-file client with SQLite, two PSGI entries and a delivery worker. In a temporary Plack copy a guarded size query and two named handlers remove the file-size mismatch and resolve two of seven new constructor and utility obligations. The upstream distribution remains unchanged.

The [preview review](../reviews/preview.md) covers onboarding, the VS Code client, mutable record writes across exceptions, count guards and interface reuse. The [task guide](../guide-ja.md) includes executable examples of sum types and effect propagation.

The [record read review](../reviews/record-reads.md) covers unannotated arithmetic on hash references, shared storage, and comparisons with PSC on small programs and CPAN edits.

## External libraries

The CLI and LSP accept local and [installed declarations](../reference/extensions.md#installed-declarations). The [interface checks](../audit/perl-corpus.md#external-interface-checks) exercise 21 signatures with and without upstream source. [Offline release selection](../reference/extensions.md#offline-release-selection) supports exact pins and installed version ranges. The installer copies independently versioned declarations from a local catalog. Remote updates and broader upstream compatibility tests remain on the [roadmap](../roadmap/ecosystem.md).

The [optional interface collection](../reference/extensions.md#optional-interface-collection) has 24 files across four independently selectable profiles. The [web and database review](../reviews/library-profiles.md) covers 71 client declarations, a buffered PSGI application using SQLite and the Parcel Desk trial with shared declarations. The [argument and hash read review](../reviews/argument-dispatch.md) extends these to 74 declarations. All five catalog clients pass strict checking. Pairing the broad profiles with upstream source still reports 17 errors and 97 unchecked sites in the four Plack files and two unproven effect bounds in DBI. These client profiles are experimental.

The [checkout review](../audit/checkout.md) follows an ordinary Perl client through an external declaration and typed pricing. Run `perl tools/bin/kataron-dev boundary` to compare CLI diagnostics and LSP edits, including writes through a list callback.

## Partial adoption

[Scoped checks](../reference/tools.md#strict-checks-in-a-mixed-project) keep the entire workspace in the analysis. Use `--strict-path` for a module or directory and `--strict-sub` for one function. A previous JSON report can distinguish legacy findings from regressions in unchanged callers. The [CLI tests](https://github.com/cwd-k2/kataron/blob/main/tests/clients/gradual.rs) include a repair that offsets a new error in the total count, a relocated checkout and an unresolved call in a neighboring subroutine.

In a trial against [Test-More at 38b0e20](https://github.com/Test-More/test-more/tree/38b0e20ff712d39e01e443a4d736ef73bf0a2c06), the unmodified `lib` tree contained 200 files. The checker reported 983 unresolved sites and four type mismatches. These counts describe findings, not confirmed upstream defects.

A separate typed module added `Test2::EventLabel::label(Str, Int)`, joining its inputs with the existing `Test2::Util::ipc_separator()`. An ordinary Perl caller passed `("checkout", 42)`. Checking both additions alongside `lib` with the original report as baseline retained all 987 findings and reported zero new errors. Changing the second parameter to `Str` produced one error at the unchanged caller. Restoring `Int` reproduced the original mixed report. Direct execution printed `checkout~42` on Perl 5.40.1. The four upstream Util test files passed 74 tests.

This trial covers a small addition alongside a real library. The [large application acceptance case](../roadmap/overview.md#add-one-feature-to-a-large-perl-application) still requires a production feature and the application's full suite.

The [mixed-module test](https://github.com/cwd-k2/kataron/blob/main/perl/t/integration/adoption/gradual.t) runs an unchanged Perl caller before, during and after annotating one subroutine. The [direct execution path](../reference/tools.md#direct-execution) uses the Perl extension with the checker unavailable. Plain `use Kataron;` reads annotations without enforcing them. To validate dynamic inputs at runtime, `use Kataron ':runtime';` also requires the checker at compile time. The test verifies that an invalid argument from a plain caller fails before the first write.

### Prove plugin

The [test partition plugin](https://github.com/cwd-k2/kataron/tree/main/example/prove) integrates with the existing `prove` entry point using a local interface and an ordinary plugin module. The two new files pass strict checking without a baseline, overrides or unknown declaration components.

The host trial used Test-Harness 3.52 from Perl 5.45.6. Its original 48 Perl modules contain 13,687 lines including documentation. The existing report had nine errors and 444 unresolved sites. These are analyzer findings, not verified upstream defects. The plugin and interface increased the file count to 50 with no new findings. Replacing the integer shard number with a string introduced a type mismatch. Repair and removal reproduced the respective reports byte for byte.

The unmodified host suite passed 12,072 tests in 58 files before addition, after addition, in a second trial moving the numeric parser into a lexical Kataron block in App::Prove.pm, and after rollback. Two workers also ran 188 and 187 upstream Test-More files at revision 38b0e20. Both passed, including upstream skips. The trial checks a new feature inside an existing application. Its host lines do not count towards the strict application size goal.

## Depot

[Depot](https://github.com/cwd-k2/kataron/tree/main/example/depot) handles purchasing, reservations, invoicing, shipment scans, returns and settlements. Three Perl entry points share 55 modules. All 58 files pass `kataron check --strict --types --no-project-rules example/depot` with complete inference, no diagnostics and no declaration containing `Unchecked` or `Any`. No baseline or scoped checks are used.

The [integration suite](https://github.com/cwd-k2/kataron/blob/main/perl/t/integration/applications/depot.t) posts real batches with the checker unavailable. It covers concurrent writers, malformed feeds, rejected stock movements, partial returns and replay after restart. [Static tests](https://github.com/cwd-k2/kataron/blob/main/tests/applications/depot.rs) inject a changed shared type, a misspelled field inside an interpolated string, a fractional write, an effect in a pure function and a missing field. Each edit and repair compares diagnostics and symbols against fresh analysis.

The budget report allocates whole units in SKU order and records unfunded demand. An exhaustive match projects a purchase offer or a deferred line into a table row. The report is read-only. Tests exercise zero funds, partial and exact funding, invalid inputs, incoming goods, suspended items and a missing match arm. The current strict run includes 836 declarations.

The [incoming payment workflow](../reviews/binary-settlement.md) exports open receivables at a journal revision. Posting checks the revision again under the writer lock and rejects duplicate transfer IDs, invalid orders and overpayments before publication.

The warehouse sources contain 1,926 lines including blank lines and comments. Tests, libraries outside the application and demonstration input are excluded. The optional scale test adds 120 synthetic tariff modules in memory. These consume the real item and order contracts with different threshold schedules. They are not part of the shipped application.

| Release build, one local run | Application | Application plus synthetic consumers |
| --- | ---: | ---: |
| Source files | 58 | 178 |
| Source lines | 1,926 | 11,586 |
| Cold load and solve | 151 ms | 524 ms |
| Shared model edit, files checked | 50 | 170 |
| Shared model edit, p95 | 148 ms | 663 ms |
| Invoice report edit, files checked | 3 | 3 |
| Invoice report edit, p95 | 14 ms | 13 ms |
| Process peak RSS | 63 MiB | 147 MiB |

Run `cargo run --release --locked --example bench_depot` and repeat with `-- 120`. Each edit series alternates a break and a repair twenty times in total. Timings include parsing and updating the snapshot. The process peak includes the separate fresh checks. These are observations on one Linux host, not latency guarantees. The larger workload tests dependency fan-out. A fully handwritten application of 10,000 lines remains an open [scale criterion](../roadmap/overview.md#build-a-medium-sized-application).

## Small projects

The [B2 review](../audit/projects.md#review-of-the-17-plain-misses) checks 30 deliberate defects across ten distributions and 40 files. Ordinary Perl produces a hard error in 13 cases and an advisory about possible reference stringification in five more. Twelve cases have neither finding. One annotated boundary per distribution detects all 30 as errors. In a [separate App-Rad client](../audit/projects.md#forwarded-boundary-in-app-rad), a fixed argument contract also reaches callers through a direct `@_` wrapper. Run `perl tools/bin/kataron-dev projects` to compare both versions and replay edits in a running language server.

The [generated writer review](../audit/objects.md#generated-writers-and-mapped-elements) is an independent opt-in comparison. Selected declarations in App-CSV and MooseX-App supply element types to fresh mapped arguments. When a callback returns several values the checker can locate the offending expression even alongside an unknown item. A trusted provider must specify the helper and validator semantics. MooseX-App also needs a class-call result for its singleton. Run `perl tools/bin/kataron-dev accessors` to reproduce the 19 editor states.

## Daily scripts

The [command-line tools review](../reviews/field-tools.md) compares ordinary Perl, an external log parser contract and an annotated invoice reconciliation script. It includes producer checks, invalid input and edits that must fail static checking.

Run `kataron check --strict --no-project-rules --types tests/fixtures/daily example/daily`. Nine ordinary Perl programs, [their annotated counterparts](https://github.com/cwd-k2/kataron/tree/main/example/daily) and the typed cost calculation must produce zero errors, zero hints and no declaration containing `Unchecked`. The test suite also checks inferred types and deliberately incorrect programs. A clean exit alone cannot establish useful coverage.

| Input | Evidence checked |
| --- | --- |
| File and standard input | Successful open, possible EOF in scalar context, line lists, loop-local line and topic |
| TSV and frequency tables | Decimal guard, accumulation, written keys, optional lookup, key iteration |
| Arrays and dates | Map and filter elements, capture positions, optional groups and match scope |
| Arguments and options | Top-level shift, defaults, validation and possible writes by GetOptions |
| JSON and paths | Known object keys, array elements and File::Spec arguments |
| Typed arithmetic | Inferred effects, explicit argument and result types, direct Perl execution |

`cargo test --locked --test daily` runs eleven input cases for the nine plain scripts. `make -C perl test` runs the same eleven cases with the annotated programs and one additional calculation with the checker unavailable. Each paired example also has a negative static test. `cargo test --locked --test tools daily_json` checks hover, a misspelled key inside an array dereference and the repair. See [library coverage](../reference/extensions.md#standard-library-calls).

## Checkout example

The [checkout example](https://github.com/cwd-k2/kataron/tree/main/example/checkout) separates a Perl CGI endpoint from typed pricing functions. A receipt script reads nested fields from the item and quote and supplies a default for a missing tracking number. The order endpoint and order module share pricing with the quote endpoint. All five files must pass strict checking.

Run from the repository root after building the CLI and Perl extension.

```sh
target/release/kataron check --strict --types example/checkout
cargo test --locked --test backend
cargo test --locked --test tools field_operations
make -C perl test
perl tools/bin/kataron-dev checkout
```

The HTTP test starts a temporary loopback server, forwards each request to a fresh Perl process and checks status, JSON and ledger contents. Four identical POSTs produce one creation and three successful retries. Two mugs cost 4,200 yen including shipping. Four competing orders for the remaining six mugs produce one sale at 10,800 yen and three conflicts. GET after each sale reads the persisted amount. The CGI suite also checks truncated input, an attempted price override, corrupt history and a failed staging write.

For manual use, set `CHECKOUT_DIR` to a private directory with an empty `orders.tsv`. The CGI interpreter needs `-Iexample/checkout/lib` and a built Kataron installation or `-Mblib=perl`. Send a body such as `id=order001&sku=MUG&qty=2` in this field order with a form content type, matching byte length and no query string. GET takes `id=order001`. Reuse of a key with changed input returns 409. The ledger and temporary file share a filesystem. The lock is independent of the replaced file. This single-SKU fixture assumes cooperative local writers, with no authentication, payment processing or power-loss durability guarantee.

See the [external corpus audit](../audit/perl-corpus.md#client-and-source-measurements) for coverage outside the examples.

## Notation coverage

The [original design](https://github.com/cwd-k2/kataron/blob/5caf16db2e0f1d5a56fe41164bc384ea7f5e2003/docs/provisional-syntax.md) and the [language reference](../reference/syntax.md) each contain 15 examples. The original examples were checked with earlier declarations in scope, including the explicit `[Pure]` annotations. The current examples are exercised by the reference tests. Type inference can supply omitted effects.

Ordinary `use Kataron;` reads the syntax and leaves type checks off. Executable validation and dictionary lookup need `:runtime`. A computed declaration in a trusted generator must be materialized for strict static analysis. An editor session cannot obtain evidence by running `BEGIN`. The [proof rules](../reference/constraints.md) restrict which expressions establish obligations.

## Acceptance case

The CLI and LSP already share a [Rust analyzer](../development/architecture.md) and can
read source and rule manifests without running Perl. The current
[Moo and Mouse example](../reference/extensions.md#object-systems) covers a
[tested subset](../audit/objects.md) of Type::Tiny constraints, conversions, defaults and lazy builders. Neither a custom interpreter nor a
framework adapter should be a prerequisite for the standalone experience.

The first acceptance case is `tests/fixtures/standalone`. Run `kataron check --strict --types --root tests/fixtures/standalone`. Run `cargo test --locked --test standalone` for inference and contract checks and `cargo test --locked --test tools standalone_` for CLI and LSP integration. Neither suite requires a custom interpreter.

- Start with unmodified source, without `use Kataron`, XS or a project build.
  Resolve local calls across files. Show inferred signatures and definitions
  in the editor and report the same errors at the same sites in CI.
- Check a producer and consumer of structured data. Catch an incorrect field
  access or argument, narrow a possibly undefined value after a guard and
  distinguish a returned list from an array reference. Keep unresolved
  dynamic calls visible as `Unchecked` and continue checking independent code.
- Add one explicit contract. Follow its types, callback effects and proof
  obligations across the boundary. Explain the failed obligation and its
  source. After an edit, compare editor diagnostics with a fresh CLI run.
- Document static installation separately from running extended syntax.
  Keep the [Kataron syntax](../reference/syntax.md), runtime validation
  and [Magic optimizations](../reference/magic.md) opt-in. Test the executable Perl path
  separately on its supported interpreter.

## Limits of inference

The analyzer follows literal package names, quoted imports, `qw` lists and static Exporter defaults. An explicit empty import list suppresses defaults. For literal parents, method lookup uses Perl’s default depth-first order or an explicit C3 order. The next::method lookup uses C3. A fixed call on an implicit parameter can become a [requirement on callers](../reference/extensions.md#inferred-call-requirements). A call can also specialize a result obtained through an argument, a field, a literal array index, a callback or a chain of methods. The CLI and editor show how the result depends on the input. A constructor returning a known `bless` result can retain both its class and storage shape. Dynamic inheritance, computed imports, run-time code generation and arbitrary dispatch may remain `Unchecked`.

A successful test of a file path cannot guarantee that a later lookup will succeed. The checker retains `Undef` for a fresh `-s` lookup. Use `my $size = -s $file // die $!` when failure must stop execution. Zero is a valid size.

The [released script audit](../audit/scripts.md) reports results on 21 upstream programs, including four annotation experiments. Use the [corpus audit](../audit/perl-corpus.md) to evaluate diagnostic coverage and the [editor review](../reviews/editor.md) for latency. Ordinary unmodified distributions still have unresolved calls. Strict checking is appropriate for boundaries whose inputs and effects are known.
