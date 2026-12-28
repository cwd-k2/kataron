# Architecture review

See the [review of responsibility and data flow](../reviews/architecture-ja.md) for a worked example.
The [builtin migration audit](../reviews/builtin-boundaries-ja.md) compares three revisions and records counterexamples for storage updates, argument evaluation and name resolution.
The [Rust semantics review](../reviews/rust-semantics-ja.md) records which decisions still live in Rust, with examples of divergent static and runtime results.

Review the affected boundary with each change. At each milestone, step back and review how the whole system has evolved. During a long milestone, do this when a feature spanning several components lands. Review sooner if unrelated changes keep touching the same files or a workaround starts spreading.

## With each change

- Identify the component that owns the decision, the consumers that need its result and the lifetime of any new state. Check the [architecture](architecture.md) and [repository layout](layout.md) before choosing a location.
- Fix a defect where the information first becomes wrong or disappears. For example, if a field type disappears after assignment, compare the analysis result with CLI output and editor hover. If analysis lost the type, repair propagation there. Keep display formatting in the clients.
- Reuse an existing interface when it expresses the required behavior. Split a module when its responsibilities change independently. Introduce a shared abstraction only when its consumers agree on the invariant.
- For a [type or proof extension](../decisions/analysis.md#keep-advanced-type-and-proof-features-modular), compare a caller that opts in with a neighboring scope that does not. Check that the latter keeps its inferred types, diagnostics and dependencies. Remove the import and verify that an incremental check drops proofs that depended on it and agrees with a fresh check.
- Test the behavior at its owner and through an affected consumer. Include a counterexample. When a boundary changes, update its documentation and the relevant dependency checks in the same change.

## Whole-system review

Compare the current tree with the last review or milestone. Start from the dependency diagram, then trace real programs through the implementation. Include components outside the recent diff.

| Trace | Look for |
| --- | --- |
| Plain Perl and a library declaration through inference, CLI and LSP | Repeated lookup or inference, library-specific branches in general rules, stale results after an edit |
| An annotated program through direct execution, portable checks and Magic v2 | Unrequested dependencies, duplicated contract semantics, state that survives its owner |
| A type judgment through proof generation, replay and runtime optimization | Assumptions that survive a changed premise or reach a consumer without validation |
| A clean checkout through build, tests, examples and packaging | Hidden local dependencies, misplaced fixtures, generated files edited by hand, development tools leaking into shipped code |

For each finding, describe a concrete failure or a change that has become unnecessarily difficult. Remove obsolete paths, move the decision to its owner or narrow the interface. Keep behavior-preserving moves separate from semantic fixes. Run the [relevant checks](verification.md) and repeat the trace that exposed the problem. Passing hooks alone cannot establish that responsibilities are well placed.

## Record the outcome

Summarize the revision, paths reviewed, findings and verification in the milestone notes or commit message. Use `docs/reviews/` for a detailed review and `docs/decisions/` for lasting trade-offs. For deferred work, record the affected component, the reason for deferral and the condition for revisiting it. Revisit those items at the start of the next review.

Judge the result by whether a concrete change can now be made in its owning component while other consumers continue to work. File counts, module sizes and diagnostic totals are clues for investigation, never completion criteria.
