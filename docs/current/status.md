# Current standalone support

The CLI and editor check ordinary Perl without building the project. The [language reference](../reference/syntax.md) describes the optional contracts. The [roadmap](../roadmap/ecosystem.md) keeps unimplemented integrations separate.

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

Use the [corpus audit](../audit/perl-corpus.md) to evaluate diagnostic coverage and the [editor review](../reviews/editor.md) for latency. Ordinary unmodified distributions still have unresolved calls. Strict checking is appropriate for boundaries whose inputs and effects are known.
