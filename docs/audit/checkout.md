# Checked boundaries and Perl list callbacks

This review compares [97b50d6](https://github.com/cwd-k2/kataron/commit/97b50d67d4345669fa0b20a00f6fe4c857322c2d) with the revision introducing this file. Use the same fixtures and pinned archives in both runs. Optional declarations are loaded only in tests that explicitly request them.

## Evidence for the checked subset

The checks below describe the supported cases of [A1](../roadmap/overview.md). A missing derivation cannot authorize runtime check removal. An unchecked result can coexist with a definite type error elsewhere in the same file.

| Premises | Permitted conclusion | Invalidation or missing evidence | Executable checks |
| --- | --- | --- | --- |
| An initializer satisfies its declared bound | Reads can rely on that value | An unknown initializer leaves the read unchecked. A parameter of type `Any` cannot be returned as `Int` without evidence. | `workspace::evidence::changed_premises_cannot_reuse_an_old_judgment`, `invariants::nested_bound` |
| A guard holds for the current storage and the callback only reads it | The narrowed value survives the call | A possible store joins the old and written types. Include branches ending in return. A known empty input has no callback stores. | `flow_precision::aliased_callback_requires_effect_and_storage_evidence`, `flow_precision::callback_stores_survive_exiting_branches_but_require_a_possible_invocation` |
| A generic is instantiated independently at each call | The result preserves that call's argument type | An existing writable reference cannot widen through generic identity. Unknown arguments supply no witness. Record presence alone does not imply a defined value. | `workspace::evidence::changed_premises_cannot_reuse_an_old_judgment`, `notation::context_flows_into_fresh_literals_but_does_not_widen_aliases`, `invariants::absent_fields_are_not_disjoint` |
| Call context and effects are known | Use the corresponding projection and propagate effects even when a result is discarded | An unknown callback cannot satisfy a pure bound. A block's return belongs to its own call frame for a prototype callback. | `invariants::call_context`, `flow_precision::list_blocks_follow_the_import_and_preserve_context`, `perl/t/integration/compiler/parity.t` |
| Current premises derive the proposition and a runtime proof is closed | The proved judgment may be used within its scope | Change or remove a premise and recompute. An invalid proof or an unresolved external call cannot supply an elision. | `workspace::evidence::changed_premises_cannot_reuse_an_old_judgment`, `constraints::source_replay_recovers_inputs_and_checks_the_complete_obligation_set`, `runtime::export_only_closed_proofs_from_the_final_report` |

The workspace tests compare complete incremental reports against fresh analysis on each edit. The evidence is limited to the tested fragment. A2 still requires a formal evaluation relation, store invariant and proof.

## Following a value

The previously unresolved `first` block now gets its element from list context. Selection returns the possible element including writes or `Undef` for no match. The four predicate operations return `Bool`. The signature comes from the resolved import. Changing the import invalidates it. The name alone is insufficient.

For B1, see `workspace::dispatch::adding_and_removing_an_override_rechecks_external_receivers`, `workspace::dispatch::projected_member_result_tracks_edits_even_if_the_wrapper_signature_is_open`, `daily::specialization::direct_positions_specialize_per_call_without_a_signature`, the callback tests above and `workspace::evidence::callback_evidence_is_lexical_and_reversible`. The latter also keeps an independent type error visible. These examples are development cases, excluded from any future blind evaluation.

The checkout test copies the real Pricing module and an external Warehouse declaration into an isolated project. It keeps one editor session alive and starts a fresh checker for each state. It checks exact diagnostic codes and positions, hovers for price, match and total, and navigation to the declaration. With the original checker the match was unchecked and the item price lost its type. The new checker retains the input type on the read-only path.

| Edit | Expected observation |
| --- | --- |
| Open or repair | Price and total are `Int`. Match is `Int \| Undef`. The lookup resolves to Warehouse.pt. |
| Misspell the field | Unknown field at the access and unchecked argument at the pricing call |
| Write a string via the topic | Match admits a string. Pricing rejects the item. |
| Change the provider amount to a string | The numeric comparison and pricing argument both fail. |
| Delete the declaration | Lookup and pricing argument become unchecked. The old definition disappears. The declared quote result still gives an integer total. |

The execution fixture uses a local Warehouse stand-in. It checks a total of 4200 JPY including shipping. The separate HTTP test exercises persistent stock and duplicate requests.

## External providers

The [five pinned interfaces](../reference/extensions.md#optional-interface-collection) retain their [catalog results](perl-corpus.md#client-and-source-measurements). Compare the exact declaration maps in `tests/fixtures/ext/catalog.raw.json` and `catalog.types.json`. Adding upstream source preserves the typed client. The interface tests also remove and restore each provider individually and compare every incremental report with a new workspace analysis. Unsupported operations stay unchecked.

Review of additional implementation obligations when the corresponding declaration is present, by upstream line number.

| Source | Evidence still required |
| --- | --- |
| HTTP::Status | Return of the status lookup at 145 |
| HTTP::Tiny | Receiver capabilities and response returned by the call at 267 |
| Mojo::URL | Constructor dispatch and parse at 50, object results at 50 and 66. More precise dispatch also resolves previously unknown accessors. |
| Mojo::Util | String arguments at 251, 436 and 573 and return at 500 |
| Module::Runtime | No additional obligations |

## Reproduce

Build the local Perl runtime first as described in the development instructions. Run the Perl checkout with the interpreter used to build XS.

```sh
cargo test --locked --workspace
cargo build --locked --release
perl tools/bin/kataron-dev boundary
perl tools/bin/kataron-dev checkout
perl tools/bin/kataron-dev catalog
target/release/kataron check --strict --no-project-rules --types tests/fixtures/daily example/daily
perl tools/bin/kataron-dev libraries --runs 1
perl tools/bin/kataron-dev editor --edits 6 --budget-ms 100
```
