# Standalone Kataron and the Perl ecosystem

The standalone acceptance case below is covered by integration tests. The subsequent milestones describe planned work.
See [Tools](tools.md), [Extensions](extensions.md) and [Rule providers](rules.md)
for what works today.

First make Kataron useful for a project that owns all its code. Then ship
broad coverage for existing Perl projects in one coordinated release. Prepare
the extension mechanism during the first milestone so that library authors
can work independently once it is ready.

## 1. Make the standalone tools worth installing

A developer should be able to point the CLI or editor at an ordinary Perl
project, find a real mistake and check the fix without changing how the
project builds or runs. Adding a contract at one boundary should improve
inference in callers that have no annotations.

The CLI and LSP already share a [Rust analyzer](architecture.md) and can
read source and rule manifests without running Perl. The current
[Moo and Mouse example](extensions.md#object-systems) covers a limited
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
  Keep the [Kataron syntax](syntax.md), runtime validation
  and [Magic optimizations](magic.md) opt-in. Test the executable Perl path
  separately on its supported interpreter.

### Reproducible workspace measurement

`cargo run --locked --release --example bench_workspace -- 500` builds 500 independent provider and consumer pairs in memory. It alternates a public alias between compatible and incompatible types 40 times. Each edit must revisit exactly the changed pair. The last incremental report is compared with a complete rebuild.

One Linux release run on 1,000 files took 161 ms for initial parsing and analysis. The median update was 2.58 ms and the 95th percentile was 10.69 ms. Peak resident memory before the verification rebuild was 28,504 KiB. The valid fixture had zero diagnostics and all 20 injected mismatches were detected. This synthetic workload measures isolated edits. It does not estimate accuracy on arbitrary applications or include editor transport time.

The [real Perl library experiment](perl-corpus.md) measures original and
partially annotated releases of nine distributions, including Mojolicious,
Type-Tiny, DBI and DBIx::Class. It compares inferred types and diagnostics,
checks the historical 131 error sites and tests negative controls with
unsaved editor changes.

## 2. Make library coverage independently maintainable

Use the existing rule manifest as the starting point for a versioned
collection of external definitions. A project may supply local definitions,
a CPAN distribution may ship its own, and the community may maintain coverage
for an unchanged upstream release. All three use the same analysis path.

| Responsibility | Owner |
| --- | --- |
| Source locations, bindings, call context, argument expansion, control flow, inference and evidence checking | Shared analyzer |
| Library signatures, export policies, generated methods, predicates and effect rules | Definition authors using declarative data or Perl providers |
| Selecting compatible definitions and reporting their origin | Shared CLI and LSP project resolution |
| Running predicates, coercions and contracts | Opt-in Perl integration |

Add a general observation to the analyzer when a provider needs a missing
Perl concept. Keep package names and framework behavior in providers. A
trusted build may execute a Perl generator. Publish its data so opening a
project never runs a generator, loads a dependency or executes a `BEGIN`
block. Load only relevant definitions and their dependencies. Test the
combined selection against the [manifest and solver limits](rules.md).

Each contribution should identify the distribution, packages, supported
versions, relevant Perl features and tested configurations. Record which
symbols it covers, their documentation and any assumptions. Resolve against
the project's dependency versions, pin a reproducible selection for CI and
invalidate affected editor results when it changes. Explain missing,
ambiguous or incompatible definitions. Preserve only guarantees shared by
all possible versions, otherwise report the affected use as `Unchecked`.

Treat an external signature as an assumption with provenance. A proof may
depend on it. A successful runtime check can establish a refinement for
the checked value while its invariant holds. Neither a familiar type name
nor a provider claim alone authorizes skipping a runtime check.

### Test the extension model before scaling it

Use three small integrations to exercise different kinds of Perl behavior.

1. **Imports and blocks.** Resolve [Exporter](https://perldoc.perl.org/Exporter)
   defaults, explicit imports, tags and suppressed imports. For
   [List::Util](https://metacpan.org/pod/List::Util), account for prototypes,
   the block's implicit `$_`, aliasing and callback effects.

   ```perl
   use v5.40;
   use List::Util qw(first);

   my @ports = (80, 443);
   my $port = first { $_ > 1024 } @ports;
   say $port if defined $port;
   ```

   Even a nonempty list can have no match. For integer elements and this
   read-only predicate, allow `Int | Undef` before the guard and `Int` inside.
   Removing the import must remove its binding from editor and CLI results.

2. **Objects and validators.** Start with [Type::Tiny](https://metacpan.org/pod/Type::Tiny),
   Types::Standard and Type::Params. Read existing constraints and expose
   compatible Kataron validators back to Moo, Mouse and Moose. Check accepted
   values in both directions before sharing a type. Keep constructor inputs,
   coercion results, stored values and readers distinct. Model required keys,
   defaults, lazy builders, inheritance and roles. For native
   [class](https://perldoc.perl.org/perlclass), derive the public API from
   `:param`, `:reader`, methods and `ADJUST` where supported. Private fields
   alone imply no public accessor.

3. **Call context.** Model scalar, list and void uses of
   [DBI](https://metacpan.org/pod/DBI) calls. For `selectrow_array`, test no
   rows, SQL NULL and errors with and without `RaiseError`. A multi-column
   scalar result cannot promise the first column across drivers. Discarding
   the result still preserves database and exception effects.

The milestone is complete when a contributor can cover another module using
these capabilities, test it against upstream and publish the definitions
without a Rust change, a Kataron release or edits to the consuming project.

## 3. Deliver broad coverage together

Develop the following groups in parallel once the contribution path works.
Ship a tested default selection with the standalone tools for immediate
offline use. Allow independent definition updates after that release.
These are initial targets, not a list of supported modules.

| Area | Initial targets | Behavior to verify |
| --- | --- | --- |
| Everyday Perl | Exporter, Scalar::Util, List::Util, List::MoreUtils, Carp, Try::Tiny | Imports, guards, callbacks, exceptions and control flow |
| Testing | Test::More, Test2::Suite | Test imports, subtests and diagnostics in test files |
| Types and objects | Type::Tiny, Types::Standard, Type::Params, Moo, Mouse, Moose, Role::Tiny, Object::Pad, native class | Constraints, constructors, generated methods and composition |
| Data, files and time | JSON::PP, JSON::MaybeXS, Path::Tiny, File::Spec, DateTime | Boolean representations, null vs missing keys, context and I/O |
| Databases | DBI, DBIx::Class | Context, row shapes, generated columns and relationships |
| HTTP and web | URI, HTTP::Tiny, LWP::UserAgent, Plack, Mojolicious, Dancer2 | Responses, callbacks, routes and generated helpers |
| Asynchronous code | Future, Future::AsyncAwait, IO::Async, Mojo::Promise, AnyEvent | Completion values, failure paths and deferred effects |

### Release evidence

- Require examples of valid calls, invalid calls and unsupported dynamic
  cases per covered API. Compare expectations with real upstream versions
  in a separate integration job. Publish the tested API subset and gaps.
- Run unchanged Perl applications and their tests through the CLI and LSP
  with and without the selected definitions. Track resolved calls, remaining
  `Unchecked` sites, confirmed mistakes, false positives, cold analysis time
  and edit latency. Review regressions before expanding the default set.
- Verify that removing a definition restores the original uncertainty and
  that unrelated diagnostics stay stable. Check ordinary projects alongside
  perltidy and Perl::Critic. Document editor and formatting support for
  extended syntax separately.

Judge adoption by how much existing code gains accurate diagnostics,
navigation and completion on first use. Counts of distributions alone hide
gaps in imports, call contexts and generated APIs.
