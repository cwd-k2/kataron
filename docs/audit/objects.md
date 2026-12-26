# Generated methods and external validators

This C2 review uses [83114e5](https://github.com/cwd-k2/typist/commit/83114e57c2671e4343391a15a00ae2ade6b0e104) as the baseline and the revision adding this page for the comparison. [The dependency lock](https://github.com/cwd-k2/typist/blob/develop/tools/deps/perl.lock) pins Moo 2.005005, Mouse v2.6.2, Type::Tiny 2.010001 (including Types::Standard and Type::Params) and Exporter::Tiny 1.006003.

## What a declaration establishes

A literal attribute and a constraint with known provenance can supply a constructor parameter and an accessor. Optionality of the constructor key is independent of the reader result. A missing, uninitialized attribute can return undef. A successful read following a checked default or lazy initialization has the stored type. An exception prevents the read from completing. For writable attributes a registered conversion can have a wider input category than its output. Type predicates, the digit restriction on the example converter and the bodies of default callbacks are runtime obligations.

The [project rules](../rules/providers.md#framework-adapters) match exact, order-independent options for `ro` and `rw`. Supported combinations have an `isa` with one of the following forms of initialization.

- No flag, `required => 0` or `required => 1`.
- A default subroutine, or a named builder with `lazy => 1`.
- A required key and a converter registered for that framework and stored type.

The project chooses canonical `Int`, `Num`, `Str` and `Undef` categories for Types::Standard. This is an assumption about application values. For instance, a numeric-looking string is still a string literal to the static checker. The [adapter](../reference/extensions.md#using-the-kataron-validator-at-runtime) preserves the chosen runtime validator. It does not cast the scalar. The two validation policies are deliberately tested on values where they disagree.

## Evidence and counterexamples

| Check | Observable result |
| --- | --- |
| Unannotated inventory client with the project manifest | All eight declarations have the types in the [example](../reference/extensions.md#object-systems). The script prints `MUG 3 0 stock 5`. |
| Same caller with an omitted quantity, reference as quantity, read-only write, wrong consumer, absent note or invalid tag | Each defect has a separate diagnostic in `tests/extensions.rs`. |
| Explicit import removed, shadowed or ambiguous | The generated type is lost. A different package in the same file retains its imports. A repaired snapshot agrees with full analysis. |
| Running editor switches the constraint module and restores it | The reader loses and regains its definition, the assigned variable loses and regains its hover type, and an unrelated error persists. See `tests/tools.rs`. |
| Prototype-free parse of `ArrayRef[Str], lazy => 1` | A declared unary import restores the comma boundary in the option list. Parenthesized calls with extra operands remain unsupported. A separate `Domain::Vector` provider in `tests/rules.rs` uses the same observations. |
| Five primitive validators on thirteen scalar and reference inputs | Type::Tiny, Type::Params and Mouse agree with the portable matcher for each wrapped primitive. Direct Types::Standard checks reject `'1e2'` for Int and allow undef for Bool. |
| Actual framework constructors and writers | Invalid coercion leaves the previous value intact. Bad eager defaults fail on construction. Bad lazy results fail on demand. See `perl/t/native/contracts/type_tiny.t`. |

This profile does not derive a class hierarchy from `extends`, compose roles, evaluate arbitrary imports or validators, infer conversion bodies, or model Moose. It does not connect a static proof to a runtime check bypass. Recursive expressions are bounded by the observation depth. Unrecognized options and duplicate keys in an attribute declaration cannot select an option profile.

## Reproduction

Run from the checkout. Static checks consume the checked-in manifest. Only the last two commands need the optional Perl dependencies.

```sh
cargo build --locked
cargo test --locked --test rules --test extensions --test tools
target/debug/kataron check --strict --types --rules example/extension/kataron.rules.json example/extension
perl tools/bin/kataron-dev test-native
PERL5LIB="$(perl tools/bin/kataron-dev test-deps | tail -1)" local/perl/bin/perl -Iexample/extension example/extension/inventory.pl
```
