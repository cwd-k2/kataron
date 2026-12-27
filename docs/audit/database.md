# Contextual results and DBI

For the expanded connection, transaction and statement profiles see the [web and database review](../reviews/library-profiles.md). The historical comparison below covers single-row queries.

Baseline [ace5e52](https://github.com/cwd-k2/kataron/commit/ace5e52877dd7039683419e39bd0ac602b77bbcb). The comparison uses the revision introducing this page. The source pin is DBI 1.656 in `tools/bench/corpus/releases.json`. The runtime probe uses its bundled DBD::Sponge driver. See the [DBI documentation](https://metacpan.org/pod/DBI#selectrow_array).

## Contract and counterexamples

The declaration describes a pair of results from one operation. Scalar context selects the first type. List context expands the second into zero or more positions. A fixed tuple contributes its exact width. A homogeneous list can be empty. Dropping the value still observes the operation's effects. A reference to an array is one scalar value.

| Evidence | Expected judgment | Regression test |
| --- | --- | --- |
| A generic function returns a list of its argument type | Separate calls retain their own type. An unannotated forwarding routine preserves both projections. | `interfaces::context::contextual_results_specialize_per_use_and_check_both_implementation_arms` |
| The body uses wantarray | A bad scalar branch, tuple slot or repeated element fails against the paired declaration. | Same test, including repairs |
| A return expression is an array reference | A reference occupies one list position. An array expression expands. Both ternary and early-return forms must distinguish these cases. | `interfaces::context::list_results_distinguish_an_array_reference_from_its_contents` |
| An unbounded list feeds another call | A fixed-arity consumer has an unresolved length obligation. A repeated parameter checks the element and all subsequent explicit arguments. | `interfaces::context::flattened_arguments_retain_element_contracts_and_possible_arity` |
| A declared result changes in an unsaved interface | Both hovers change and the incompatible consumer fails. Closing the overlay restores the original types. | `tools::interfaces::context_changes_in_open_interfaces_recompute_both_projections` |
| A select result may be absent | An unguarded integer use fails. A defined guard still admits both text and numbers. | `interfaces::providers::database_rows_keep_missing_values_and_effects` |

An expansion of unknown length ends the fixed positional prefix. Check explicit contracts and inferred receiver requirements on that prefix. Evaluate the suffix without assigning it a definite slot. For example, the two DBI calls to `trace` with `split` retain the requirement on the invocant, even though the number of values from `split` is unknown. The `splice` inside `HTTP::Headers::push_header` likewise supplies a variable number of values. See `interfaces::context::an_unknown_spread_keeps_obligations_on_the_fixed_prefix`.

The call checker keeps an untyped positional prefix separate from an explicit slurpy array. A repeated type applies to every argument in its suffix. The portable runtime checks each element with the same generic environment, including when the native backend delegates that signature to Perl. The default execution mode still skips type checks. See `perl/t/integration/compiler/parity.t`.

## Measurements

The ordinary database client has seven declarations. Without declarations the built-in model gives a handle class, and the three row calls are unresolved. With the optional declarations, seven types are complete, the handle includes the possibility of connection failure and the three unchecked diagnostics disappear. The field read and destructured variables admit missing values. Adding the upstream DBI.pm preserves the exact client type map.

The same source file implements multiple packages. Check it once with all three interfaces. For this file alone, pairing changes 86 unchecked diagnostics to 89 and introduces two unproved effect bounds. Driver selection and connection dispatch are dynamic in `connect_cached` at line 581 and `connect` at 594. Their declared effects are external assumptions. The audit compares the additional obligations by file, line, column, code and message in both the paired and combined runs. No application diagnostic is allowed.

The optional profile assumes ordinary numeric, string and NULL columns. It does not parse SQL or infer schema, driver-specific objects, immutable handle attributes or exception freedom. Even if a constructor specifies RaiseError, handlers and later handle mutations can change failure behavior. Use a local interface for nonstandard conversions and callbacks.

## Runtime observations

The probe runs each case in scalar, list and void context with RaiseError both disabled and enabled. A driver hook verifies execution even for a discarded result. The failing case uses a statement for which Sponge cannot determine the number of fields.

| Input | Scalar | List |
| --- | --- | --- |
| Two rows | First row's value | First row only |
| One NULL | undef | One undef |
| No rows | undef | Empty |
| Failure with RaiseError off | undef and a driver error | Empty and a driver error |
| Failure with RaiseError on | Exception | Exception |
| Two columns | No fixed choice of first or last column | Both columns in order |

## Reproduction

Run the static checks from the repository root. The catalog tool uses only the pinned source files. It never loads DBI into the checker.

```sh
cargo test --locked --test interfaces --test tools
cargo build --locked --release
target/release/kataron check --strict --types -Iext/lib tests/fixtures/ext/database.pl
perl tools/bin/kataron-dev catalog
```

The separate runtime probe needs a trusted installation of DBI 1.656 with DBD::Sponge on the invoking Perl's include path. Run `perl tools/bin/kataron-dev database`. It opens no network connection. The unmodified client prints `MUG 1800 MUG 1800`.
