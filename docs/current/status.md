# Current standalone support

The CLI and editor check ordinary Perl without building the project. The [language reference](../reference/syntax.md) describes the optional contracts. The [roadmap](../roadmap/ecosystem.md) keeps unimplemented integrations separate.

## Daily scripts

Run `kataron-check --strict --no-project-rules --types fixtures/daily example/daily`. Nine ordinary Perl programs, [their annotated counterparts](https://github.com/cwd-k2/typist/tree/develop/example/daily) and the typed cost calculation must produce zero errors, zero hints and no declaration containing `Unchecked`. The test suite also checks inferred types and deliberately incorrect programs. A clean exit alone cannot establish useful coverage.

| Input | Evidence checked |
| --- | --- |
| File and standard input | Successful open, possible EOF in scalar context, line lists, loop-local line and topic |
| TSV and frequency tables | Decimal guard, accumulation, written keys, optional lookup, key iteration |
| Arrays and dates | Map and filter elements, capture positions, optional groups and match scope |
| Arguments and options | Top-level shift, defaults, validation and possible writes by GetOptions |
| JSON and paths | Known object keys, array elements and File::Spec arguments |
| Typed arithmetic | Inferred effects, explicit argument and result types, direct Perl execution |

`cargo test --locked --test daily` runs eleven input cases for the nine plain scripts. `make test` runs the same eleven cases with the annotated programs and one additional calculation with the checker unavailable. Each paired example also has a negative static test. `cargo test --locked --test tools daily_json` checks hover, a misspelled key inside an array dereference and the repair. See [library coverage](../reference/extensions.md#standard-library-calls).

## Checkout example

The [checkout example](https://github.com/cwd-k2/typist/tree/develop/example/checkout) separates a Perl CGI endpoint from typed pricing functions. A receipt script reads nested fields from the item and quote and supplies a default for a missing tracking number. All three files pass strict checking. The runtime test exercises the same query interface for seven cases covering paid and free delivery, the last available item, insufficient stock, an unknown SKU, zero quantity and an unexpected price override.

## Notation coverage

The [original design](https://github.com/cwd-k2/typist/blob/5caf16db2e0f1d5a56fe41164bc384ea7f5e2003/docs/provisional-syntax.md) and the [language reference](../reference/syntax.md) each contain 15 examples. The original examples were checked with earlier declarations in scope, including the explicit `[Pure]` annotations. The current examples are exercised by the reference tests. Type inference can supply omitted effects.

Ordinary `use Kataron;` reads the syntax and leaves type checks off. Executable validation and dictionary lookup need `:runtime`. A computed declaration in a trusted generator must be materialized for strict static analysis. An editor session cannot obtain evidence by running `BEGIN`. The [proof rules](../reference/constraints.md) restrict which expressions establish obligations.

## Acceptance case

The CLI and LSP already share a [Rust analyzer](../development/architecture.md) and can
read source and rule manifests without running Perl. The current
[Moo and Mouse example](../reference/extensions.md#object-systems) covers a limited
set of literal attribute declarations. Neither a custom interpreter nor a
framework adapter should be a prerequisite for the standalone experience.

The first acceptance case is `fixtures/standalone`. Run `kataron-check --strict --types --root fixtures/standalone`. Run `cargo test --locked --test standalone` for inference and contract checks and `cargo test --locked --test tools standalone_` for CLI and LSP integration. Neither suite requires a custom interpreter.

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

The analyzer follows literal package names, quoted imports, `qw` lists and static Exporter defaults. An explicit empty import list suppresses defaults. A literal single parent can supply an inherited method. A constructor returning a known `bless` result can retain both its class and storage shape. Dynamic inheritance, computed imports, run-time code generation and arbitrary dispatch may remain `Unchecked`.

A successful test of a file path cannot guarantee that a later lookup will succeed. The checker retains `Undef` for a fresh `-s` lookup. Use `my $size = -s $file // die $!` when failure must stop execution. Zero is a valid size.

The [released script audit](../audit/scripts.md) reports results on 21 upstream programs, including four annotation experiments. Use the [corpus audit](../audit/perl-corpus.md) to evaluate diagnostic coverage and the [editor review](../reviews/editor.md) for latency. Ordinary unmodified distributions still have unresolved calls. Strict checking is appropriate for boundaries whose inputs and effects are known.
