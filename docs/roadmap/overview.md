# Kataron roadmap

Kataron should reject a broken contract, infer useful types in an ordinary Perl script and let a library author describe an API independently. When these goals conflict, preserve the validity of the type judgment first, then improve inference, then expand coverage.

The [current support page](../current/status.md) describes shipped behavior. The milestones below are plans. The starting point is [e04114e](https://github.com/cwd-k2/typist/commit/e04114e7994ac07aacb35160c08269c0e814717f).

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

The following are proposed B1 review targets on the [fixed corpus](../audit/perl-corpus.md#client-and-source-measurements). Aim for roughly 10% fewer unresolved checks and 5% fewer partial declarations in the first review. These targets do not change existing CI limits.

| Measurement | Starting value | B1 target at most |
| --- | ---: | ---: |
| Unresolved methods across 921 modules | 4,560 | 4,100 |
| Declarations with unknown components out of 33,290 | 23,769 | 22,500 |
| Unverified requirements at calls | 304 | 270 |
| Library `Unchecked` diagnostics | 8,426 | 7,500 |
| Script `Unchecked` diagnostics across 21 programs | 1,309 | 1,150 |

Keep the bundled definitions, input versions, flags and include paths fixed for an inference comparison. Disable project rules and exclude optional interfaces. Report changed sites in both directions, including lost declarations, newly introduced `Any`, and complete routine results. Review changes to the 72 library and 136 script errors individually. A missing diagnostic needs a demonstrated correction. Moving uncertainty from a callee to a caller earns no credit.

B1 closes when the targets hold together, the changed sites have been reviewed and the paired positive and negative tests pass. If a soundness correction raises a count, retain the correction and document the difference.

**B2. Test generalization.** Reserve unseen scripts and multi-module applications before tuning. Compare ordinary source, sparse boundary annotations and deliberately invalid variants. Report results separately from B1. Require detection of every seeded defect in the supported subset, no unexplained regressions and agreement between CLI and editor after edits. Keep the [daily scripts](../current/status.md#daily-scripts) clean in strict mode, including their inferred declarations.

## C. External libraries

**C1. Make coverage reproducible.** Begin with HTTP::Tiny, HTTP::Status, Mojo::URL, Mojo::Util and Module::Runtime. Record versions, supported symbols, omissions and assumptions. Check the same client without declarations, with declarations and with declarations plus upstream source. Keep the catalog client at 14 of 14 complete variables with declarations. For each covered API family test valid, invalid and unsupported uses. Remove the interface and confirm that no stale type survives. Review any new obligations inside the implementation separately.

**C2. Cover three distinct Perl behaviors.** Exercise Exporter and List::Util for imports and aliased blocks, Type::Tiny and Moo for validation and generated methods, and DBI for call context, missing rows, NULL and errors. Follow the [integration plan](ecosystem.md#test-the-extension-model-before-scaling-it). Keep package-specific behavior in declarations or providers. Demonstrate another module using the same capabilities without changing Rust.

**C3. Select and update definitions independently.** Verify version selection, conflicts, provenance and invalidation in CLI and LSP. A clean workspace must reproduce the same selection offline. Defer CPAN packaging. See [distribution and coverage](ecosystem.md).

## Joint acceptance

After A1, B1 and C1, exercise one checkout path with an ordinary Perl client, a typed application boundary and an external dependency. Track the amount from a response field through a variable to the order total. Test a missing field, a wrong type, a callback write and a removed declaration. Verify the diagnostic site, hover, definition and repair against a fresh CLI run. Keep the existing [HTTP checkout](../current/status.md#checkout-example) and [editor latency checks](../reviews/editor.md) passing.

Record each review in the [audit](../audit/perl-corpus.md) with source and checker revisions, exact commands, before and after results, reviewed losses and remaining assumptions. Update [current support](../current/status.md) only after the corresponding checks pass. Continue A2, B2 and C2 independently wherever their prerequisites hold.
