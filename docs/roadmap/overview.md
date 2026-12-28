# Kataron roadmap

Kataron should reject a broken contract, infer useful types in an ordinary Perl script and let a library author describe an API independently. When these goals conflict, preserve the validity of the type judgment first, then improve inference, then expand coverage.

The [current support page](../current/status.md) describes shipped behavior. The milestones below are plans. The starting point is [e04114e](https://github.com/cwd-k2/kataron/commit/e04114e7994ac07aacb35160c08269c0e814717f).

The [checkout review](../audit/checkout.md) records executable evidence for A1, B1 and C1 and the first List::Util cases of C2. The joint test includes removal and repair in a running editor. Formal soundness and a shared release channel remain open.

The [DBI review](../audit/database.md) covers context-sensitive declarations, typed list arguments and runtime observations for C2. The [object review](../audit/objects.md) covers literal Moo and Mouse declarations and Type::Tiny validation. The [object model](../reference/extensions.md#object-systems) supports literal role composition and inherited members. [Version ranges](../reference/extensions.md#offline-release-selection) select pinned declarations using literal installed versions. Dynamic composition, computed versions and broad upstream compatibility tests remain open.

## Adoption goals

Kataron has two independent acceptance cases. Both use the same type judgments. They differ in which code a team commits to checking strictly. Neither case has passed at project scale yet.

Both cases must work directly from the same `.pl` and `.pm` files that developers edit, check and ship. After installing the Perl extension, ordinary annotations must work with `perl`, `perl -c`, `use`, `require` and `prove` without a transpilation step, generated source tree or checker on the production path. Keep source locations intact. Static analysis can run separately in the editor and CI. Measure the additional dependencies and startup cost of opt-in runtime contracts separately.

### Build a medium-sized application

[Depot](../current/status.md#depot) exercises a complete order lifecycle across 55 modules with strict checking, persistent state and supplier and carrier files. Its larger benchmark includes synthetic consumers. Keep the two measurements separate.

Use a complete application with multiple entry points, shared modules, persistence and external calls. An initial test size is 10,000–50,000 lines of application code across 50–200 modules. Record the actual size separately from dependencies and tests.

- Run the application's own tests and strict checking in CI. Require complete inference, no type errors and no unresolved obligations inside the typed application. Inspect exported types for unknown components. Replacing unknowns with `Any` does not establish a contract.
- Trace external data through validation, domain logic, storage and output. Exercise polymorphic collections, mutable aliases, callbacks, effects and exceptions together. Check that missing data, a bad element and an unexpected write each fail at the appropriate boundary.
- Change a shared type used by many modules. Verify all affected consumers, restore the type and compare incremental diagnostics and symbols with fresh analysis. Record cold time, peak memory, files rechecked and edit p95. The [one-consumer benchmark](../reviews/editor.md) cannot establish this result.

### Add one feature to a large Perl application

The [prove trial](../current/status.md#prove-plugin) covers the full host suite and a mixed-file addition. The [Test-More trial](../current/status.md#partial-adoption) exercises scoped checks and caller regressions against an existing library. For the application milestone, choose an existing application with an upstream test suite. Keep the existing entry point, build and deployment process. Implement a new feature in Kataron and call it from ordinary Perl. Let it call an existing untyped service. Start with a module and separately test an addition within a mixed file. Existing callers must be able to use the feature without importing Kataron themselves.

| Change to test | Required outcome |
| --- | --- |
| Annotate one existing subroutine in place | Run the unchanged callers and tests before, during and after adoption. Keep the package name, public API and lexical behavior of neighboring Perl code intact. |
| An unrelated legacy module already contains unresolved calls | Keep those findings visible. The feature can pass CI without annotating unrelated modules. |
| The feature introduces a type error or an unresolved obligation inside the selected scope | Fail CI even when the rest of the file or project remains untyped. Report the affected expression in the editor. |
| The new code consumes an unknown service result | Require evidence before treating it as a domain value. Exercise a malformed response at runtime. A declaration alone cannot justify skipping validation. |
| An existing Perl caller passes an invalid value to the new API | Report a statically visible mismatch at the caller. Reject an invalid dynamic argument before the feature writes state. |
| A change to the typed API breaks an unchanged caller | Fail the feature check even when the diagnostic is outside the edited files. Compare against the same checkout before the change. |
| A dependency, declaration or guard changes | Invalidate affected conclusions and proofs. The editor and CI must agree after removal and repair. |
| The team expands coverage or rolls back the feature | Check a second module without weakening the first. Restore the original behavior and test results on rollback. |

Track pre-existing findings separately from regressions. A net count can conceal one newly broken caller behind an unrelated repair. Test the transition from the original checkout, through the addition and a breaking edit, to repair and rollback. Report the source changes required outside the feature and any added runtime dependencies.

## Status after the generated writer review

Keep the three tracks and their ordering. Separate evaluation of contract enforcement from evaluation of inference on unchanged Perl. The [third review](../audit/projects.md#third-application-review) detected all 30 injected defects across the combined suite with one boundary per project. In plain Perl all ten bad uses were detected, but only three of the other 20 edits. A boundary can specify intent that no caller or operation in the program establishes.

| Track | Evidence in hand | Remaining acceptance work |
| --- | --- | --- |
| A | A1 has executable checks for the reviewed subset. A2 has [scalar and restricted mutable record fragments](../audit/guarded-returns.md) and interpreter comparisons. | The [path model](../reviews/record-reads.md#scope-of-verification) covers reference copies, caught prefixes and stable loop entries. Connect the concrete alias analysis to these hypotheses, including replacements through shared parents and nested loop back edges, before generalizing to A3. Maintain runtime and proof invalidation tests throughout. |
| B | The [17 plain misses](../audit/projects.md#first-missing-premise) have paired controls. The [writer review](../audit/objects.md#generated-writers-and-mapped-elements) checks two applications with explicit provider evidence. | Preserve diagnostics across mapped outputs and test call-site evidence for numeric helpers in a fresh project. Measure unassisted inference separately. |
| C | C1 has five reproducible client comparisons. C2 covers the reviewed list, object and database behaviors. | Retain literal role and inherited generated-method tests. Verify independently distributed updates beyond [local version ranges](../reference/extensions.md#installed-declarations). |

The [medium application trial](../audit/sqitch.md) exposed unresolved contracts in a new project. The [conversion and list context comparison](../audit/sqitch.md#conversion-and-list-context) separates fewer mismatches from a loss of inferred precision. The [list analysis](../reviews/adoption.md) preserves multiple segments and unmodified argument tails through direct forwarding wrappers. The [incremental adoption trial](../audit/sqitch.md#typing-one-application-module) checks one application module and the changes needed at its existing caller. Further work includes transformed wrappers, branch conditions beyond direct truth and definedness tests, numeric evidence for parsed text and incremental linking of shared declarations. Keep the strict gate open until one application meets every condition.

## How to judge progress

Define the expected behavior and its counterexamples before changing the analyzer. Keep the reasoning and the tests together. Use [corpus measurements](../audit/perl-corpus.md#client-and-source-measurements) to locate changes for review. Aggregate counts cannot establish completion. A soundness fix may legitimately expose more uncertainty. Retain the fix and explain the changed sites.

## Work that can start together

| Track | First work | What must wait |
| --- | --- | --- |
| A. Type system | Audit the rules that turn assumptions into verified facts. Add counterexamples to the existing invariant and proof tests. | A new guarantee needs a rule, a stated scope and tests for its failure cases. |
| B. Inference | Trace unresolved methods and partial return types on unchanged Perl. Improve propagation using existing rules. | A stronger conclusion about mutation, polymorphism or effects needs the corresponding A rule. |
| C. External libraries | Test the five existing interfaces against pinned releases. Add signatures expressible today. | A new Perl construct needs a general model in B and a justification in A before a provider can rely on it. |

All three tracks can start now. Dependencies apply to individual capabilities. For example, a new URL accessor can ship independently. An aliasing callback in a list operation needs a rule for invalidating refinements, a model of callback inputs and writes, and finally an external signature. A counterexample blocks the affected guarantee across all three tracks. Keep unrelated work moving.

## A. Type system

**A1. Establish the guarantees of the checked subset.** For each row below record the premises, the conclusion, what invalidates it and the expected behavior when evidence is missing. Start with valid, invalid and unresolved examples for every row.

| Rule family | Counterexample to retain |
| --- | --- |
| Gradual typing and subtyping | A declared storage bound cannot certify an unknown initializer. `Any` cannot establish `Int`. |
| Mutation and flow | A write through an alias or callback can invalidate a guard. An existing writable array cannot acquire a wider element type through another reference. |
| Polymorphism and records | Reusing one mutable value at incompatible instantiations must fail. Missing, optional and present-but-undefined fields differ. |
| Calls and effects | An unresolved callback cannot imply purity. A list result cannot guarantee one scalar result in every context. |
| Proofs and trust | A changed premise invalidates a dependent proof. An external claim alone cannot authorize skipping a runtime check. |

A1 closes when the matrix has executable tests, known counterexamples in scope are fixed or explicitly excluded from verification, and every affected judgment has a regression test. Preserve definite errors alongside unresolved expressions. Exercise both a fresh analysis and edits that remove evidence.

**A2. Give the core a formal account.** Specify a small language of values, functions, records, mutable locations and calls. State typing, evaluation, store invariants and the roles of exceptions and explicit dynamic boundaries. Establish preservation and progress for the stated fragment. Separate trusted axioms and external assumptions. Map each rule to actual checker behavior and test generated small programs against Perl on supported operations. Publish the argument, counterexamples and exclusions. Passing tests alone cannot establish the theorem.

**A3. Keep guarantees valid through execution.** Extend the argument and tests to effect polymorphism, refinements and certificate replay. Reject tampered or stale evidence. Compare portable checks and [Magic v2](../reference/magic.md) on supported contracts, including invalidation after writes. An optimization must preserve observable results and failures. Keep ordinary `use Kataron;` lightweight and execution checks opt-in.

## B. Inference on ordinary and annotated Perl

**B1. Follow a result into its use.** Group failures by the first point where information disappears. Start with receivers, inherited calls, argument projections, callbacks and scalar versus list context. For each change test a call, its result, a field or element and a variable assigned from it. Include a second call at a different type, a broken use and its repair. Retain unresolved results for genuinely dynamic cases.

| Case | Evidence for completion |
| --- | --- |
| Receiver and inherited method | Resolve the defining method and resulting field. An override changes the result, and removing it restores the inherited behavior. |
| Parameter projected into a record | Calling the same unannotated wrapper with an integer and a string preserves the corresponding field type at each use. An incompatible consumer fails at the call. |
| Callback and mutation | A read-only callback preserves a valid guard. An aliased write invalidates it before the next read. An unknown callback cannot establish purity. |
| Call context | Scalar and list callers get their respective results. Discarding a result preserves effects. |
| Missing evidence | Removing a definition invalidates dependent conclusions. An unrelated type error remains visible. Restoring the definition restores the original result. |

B1 closes when these behaviors have reproducible tests, changed judgments have been reviewed and the results follow from general Perl rules. Repeat the cases with renamed packages and different field names. Reject fixes that hard-code a fixture, widen a type to `Any` without justification, drop a declaration, suppress a diagnostic or merely transfer an unresolved requirement to a caller.

For an inference comparison, keep bundled definitions, input versions, flags and include paths fixed. Disable project rules and exclude optional interfaces. Review gained and lost information at matching source locations, including changes to result types and diagnostics that disappear. Record the reason and a regression test for each distinct change in behavior.

**B2. Test generalization.** Reserve unseen scripts and multi-module applications before tuning. Compare ordinary source, sparse boundary annotations and deliberately invalid variants. Report results separately from B1. Require detection of every seeded defect in the supported subset, no unexplained regressions and agreement between CLI and editor after edits. Keep the [daily scripts](../current/status.md#daily-scripts) clean in strict mode, including their inferred declarations.

The [first B2 application review](../audit/projects.md) covers three discovery projects and two reserved projects. One reserved project motivated a further correction. All five are now regression cases. The [second review](../audit/projects.md#second-application-review) adds three applications. All nine new boundary defects were detected. Five remained undetected without contracts. The [third review](../audit/projects.md#third-application-review) adds two multi-module distributions. A separate three-file test edits only a guard behind an argument-reordering wrapper. The held-out cases did not distinguish the two analyzer revisions. B2 remains open.

The [boundary review](../audit/projects.md#review-of-the-17-plain-misses) keeps the two evaluations separate. Direct and forwarded contracts must reject the same invalid input. In ordinary Perl, report hard errors, new conversion hints and unresolved cases separately. Keep the valid controls and the full editor replay.

The [App-CSV and MooseX-App checks](../audit/objects.md#generated-writers-and-mapped-elements) cover generated setters, invalid elements, repairs and removal of declaration evidence. The real singleton call required an additional result assumption, so MooseX-App is now a regression case. Both applications still expose uncertainty. In particular, knowing that a helper returns a number does not prove an integer result. For the next B2 comparison, reserve a new client before tuning. Check integral, fractional and unknown arguments to the same numeric helper. Preserve unknown and fractional cases when specializing the result of an integral call.

Record both outcomes and every change to errors or hints. Continue to select evaluation inputs and edits before inspecting their diagnostics. A project used for tuning moves to regression coverage.

## C. External libraries

**C1. Make coverage reproducible.** Begin with HTTP::Tiny, HTTP::Status, Mojo::URL, Mojo::Util and Module::Runtime. Record versions, supported symbols, omissions and assumptions. Check the same client without declarations, with declarations and with declarations plus upstream source. Check the catalog client's expected types by variable name, including the response record, the status union and the body assigned from a field. Loading the implementation alongside its interface must preserve the client's public types. For each covered API family test valid, invalid and unsupported uses. Remove the interface and confirm that no stale type survives. Review any new obligations inside the implementation separately.

**C2. Cover three distinct Perl behaviors.** Exercise Exporter and List::Util for imports and aliased blocks, Type::Tiny and Moo for validation and generated methods, and DBI for call context, missing rows, NULL and errors. Follow the [integration plan](ecosystem.md#test-the-extension-model-before-scaling-it). Keep package-specific behavior in declarations or providers. Demonstrate another module using the same capabilities without changing Rust.

**C3. Select and update definitions independently.** Verify version selection, conflicts, provenance and invalidation in CLI and LSP. A clean workspace must reproduce the same selection offline. Defer CPAN packaging. See [distribution and coverage](ecosystem.md).

## Joint acceptance

Use the checkout example as a focused regression for both [adoption goals](#adoption-goals). Report the two application-scale results separately.

After A1, B1 and C1, exercise one checkout path with an ordinary Perl client, a typed application boundary and an external dependency. Track the amount from a response field through a variable to the order total. Test a missing field, a wrong type, a callback write and a removed declaration. Verify the diagnostic site, hover, definition and repair against a fresh CLI run. Keep the existing [HTTP checkout](../current/status.md#checkout-example) and [editor latency checks](../reviews/editor.md) passing.

Record each review in the [audit](../audit/perl-corpus.md) with source and checker revisions, exact commands, before and after results, reviewed losses and remaining assumptions. Update [current support](../current/status.md) only after the corresponding checks pass. Continue A2, B2 and C2 independently wherever their prerequisites hold.
