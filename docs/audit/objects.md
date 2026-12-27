# Generated methods and external validators

This C2 review uses [83114e5](https://github.com/cwd-k2/kataron/commit/83114e57c2671e4343391a15a00ae2ade6b0e104) as the baseline and the revision adding this page for the comparison. [The dependency lock](https://github.com/cwd-k2/kataron/blob/main/tools/deps/perl.lock) pins Moo 2.005005, Mouse v2.6.2, Type::Tiny 2.010001 (including Types::Standard and Type::Params) and Exporter::Tiny 1.006003.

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
| Same caller with an omitted quantity, reference as quantity, read-only write, wrong consumer, absent note or invalid tag | Each defect has a separate diagnostic in `tests/language/extensions.rs`. |
| Explicit import removed, shadowed or ambiguous | The generated type is lost. A different package in the same file retains its imports. A repaired snapshot agrees with full analysis. |
| Running editor switches the constraint module and restores it | The reader loses and regains its definition, the assigned variable loses and regains its hover type, and an unrelated error persists. See `tests/clients/tools/interfaces.rs`. |
| Prototype-free parse of `ArrayRef[Str], lazy => 1` | A declared unary import restores the comma boundary in the option list. Parenthesized calls with extra operands remain unsupported. A separate `Domain::Vector` provider in `tests/contracts/rules.rs` uses the same observations. |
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

## Generated writers and mapped elements

Compare [0c82aa6](https://github.com/cwd-k2/kataron/commit/0c82aa6e81eb09fc6a5006cdeda1c86016d5a9fe) with the revision adding this section. Run the following on the latter with Perl 5.40+.

```sh
cargo build --release --locked
perl tools/bin/kataron-dev projects --baseline /path/to/0c82aa6/kataron
perl tools/bin/kataron-dev accessors
```

The first command after the build retains the [plain and sparse boundary comparison](projects.md#review-of-the-17-plain-misses). The second uses [a trusted Perl generator](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/accessors.pl). The generator explicitly selects two declaration forms and interprets the exact strings `ArrayRef[Int]` and `ArrayRef[Str]` under the canonical scalar policy. It also supplies one singleton result. These are project assumptions. The checker never loads the downloaded code, runs a factory or removes a runtime validator. The original suite's 30 edits and its 13 plain detections remain a separate measure.

### App-CSV 0.08

The [pinned release](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/projects.json) includes the module and `bin/csv`. Its `BEGIN` block builds a writable attribute helper via a typeglob. The generator registers that helper only in `App::CSV`, following `use Moose`, with the exact `isa` and literal `cmd_aliases` options. The source supplies the attribute name and type. The existing object rules provide the reader, writer and constructor parameter.

The module already has two numeric argument errors at 147:51 and 150:51. The following table describes the additional evidence at the two writes to `columns`.

| Temporary variant | Mapped call at 184:25 | Existing array at 213:22 |
| --- | --- | --- |
| Original | `Num` does not establish `Int` | `ArrayRef<Num>` does not establish `ArrayRef<Int>` |
| Original result mutation | `ArrayRef<Never> \| Num` | Array of that union |
| Explicit integer conversion on both branches | Accepted | Accepted |
| Empty array reference on one branch of the integer control | `ArrayRef<Never> \| Int` | Array of that union |
| Helper name changed on the column declaration | Writer unavailable | Writer unavailable |

The original numeric result is too broad to guarantee the setter contract. There is no evidence here of an actual fractional value. Counting the two errors again for the original mutation would inflate the detection rate. The integer control isolates the injected reference and verifies both repairs. The mapped error moves from the start of `map` at column 19 to the producing call at column 25. The already materialized array keeps its own storage type.

### MooseX-App 1.43

We selected [two modules](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/accessors.json) and the valid, invalid and changed-declaration cases before reading their diagnostics. The first run exposed a missing premise. The caller in `Role/Base.pm` gets the receiver through `ParsedArgv->instance()`. The object profile alone types a direct `new` control but cannot infer the singleton's class. This case informed the class-call extension and is now regression coverage.

The additional assumption assigns `Object<MooseX::App::ParsedArgv>` via `[instance,MooseX::App::ParsedArgv]` to the result of that literal, zero-argument class call. The actual argument read from the external hints hash remains unverified. In the temporary edits below the original receiver expression stays in place.

| Edit | Result at the caller |
| --- | --- |
| Map two strings through the identity expression | Accepted |
| Return an empty array reference from the map | `TypeMismatch` at 30:40 on `[]` |
| Disable the attribute declaration while the bad call stays open | Unresolved method at 30:5 |
| Restore the declaration | Original error at 30:40 |
| Supply a nested literal directly | Error at 30:34 |
| Change the element declaration to `Int` with the valid string map open | Error at 30:40 on `$_` |
| Restore `Str` | Accepted |

The runner compares fresh CLI reports with every open LSP buffer over seven App-CSV states and twelve MooseX-App states, including both direct constructor controls. It checks exact error multisets, receiver types and retention of source declarations. Separate tests cover metadata, unknown alternatives alongside definite bad values, duplicate keys, nested maps, empty input, scalar map counts, argument checks and conflicting results. Role composition and general Moose support remain open.
