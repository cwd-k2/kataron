# Ecosystem roadmap

This page expands track C of the [Kataron roadmap](overview.md). The [optional collection](../reference/extensions.md#optional-interface-collection) is the starting point for C1. The extension cases below belong to C2, and independent distribution belongs to C3. CPAN packaging remains deferred.

The [local catalog installer](../reference/extensions.md#installing-an-independent-interface-release) supports immutable offline releases and selection by installed versions. Publishing a shared catalog, gathering upstream release evidence and operating a remote update channel remain open.

The [interpolation review](../reviews/interpolation.md) checks named overloads across two external interfaces. Test alternate releases and aliases before extending that evidence to other conversion paths.

The [Plack trial](../reviews/plack.md) now includes [streaming, filehandle responses and HTTP delivery](../reviews/streaming.md). The [experimental Web and Database profiles](../reviews/library-profiles.md) now support offline assembly, a middleware chain and an SQLite-backed client. The [named lookup trial](../reviews/argument-dispatch.md) now distinguishes a required key from key enumeration. Test more argument-dependent APIs and mutable aliases. Resolve the seven caller obligations in the initial narrow profile, the separate source findings in the broader profile and the DBI effect obligations. Test more servers, disconnects and a second Plack release before claiming broad compatibility.

## Make library coverage independently maintainable

Use [local and installed .pt interfaces](../reference/extensions.md#installed-declarations) and the existing rule manifest as the starting point for a versioned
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
combined selection against the [manifest and solver limits](../rules/providers.md).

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

The [object integration audit](../audit/objects.md) records the verified constraint mappings, optional adapters, constructor and reader contracts, and outstanding composition cases.

The [contextual results audit](../audit/database.md) covers the DBI 1.656 scalar-column profile and its limitations.

The milestone is complete when a contributor can cover another module using
these capabilities, test it against upstream and publish the definitions
without a Rust change, a Kataron release or edits to the consuming project.

## Deliver broad coverage together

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
