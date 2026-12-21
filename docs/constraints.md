# Constraints and proofs

A proposition has three uses. A provider gives a rule for deriving it. A function signature requires it from the caller and makes it available inside the body. A source assertion asks the checker to establish it at a particular location.

| Form | Role | Where it runs |
| --- | --- | --- |
| `instance Printable(Int)` | A trusted fact about a type | Provider compilation |
| `instance Printable([a]) where Printable(a)` | A conditional derivation | Provider compilation |
| `:T(a -> Str where Printable(a))` | An assumption in the body and an obligation at every resolved call | Source analysis |
| `prove Printable([Int])` | A closed obligation with local type names | Literal declaration, checked after inference |
| `prove ![IO] <: ![IO, Exn]` | [Effect inclusion](effects.md) | Same obligation pass |
| `prove Int <: Num` | A structural type inclusion | Same obligation pass |
| `goal Printable(array(Int))` | A closed query in the portable theory | Manifest loading |

## A complete provider and consumer

The provider `example/extension/Local/Printable.pm` defines a relation over types. A separate provider module allows the application and the manifest build to load the same rules.

```perl
package Local::Printable;
use v5.40;
use Kataron::Rules qw(instance);

instance Printable(Int);
instance Printable(Str);
instance Printable([a]) where Printable(a);
1;
```

Load the provider with `use Local::Printable ();` in both the build script and the consuming application. Rebuild with `perl -Mblib kataron.rules.pl` after modifying the provider. The standalone CLI and editor read declarative rules directly from analyzed files. Use the manifest for modules outside that set and for rules generated with Perl. The Perl CHECK bridge can also supply live registrations without a manifest.

```perl
use v5.40;
use Kataron -check;
use Local::Printable ();

prove Printable([[Int]]);
prove (Num -> Int) <: (Int -> Num);

sub display :T(a -> Str where Printable(a)) ($x) { "value: $x" }
sub label   :T(a -> Str where Printable(a)) ($x) { display($x) }
sub twice   :T(a -> Num where a <: Num) ($x) { $x + $x }

say label(42);
say twice(21);
```

The two explicit propositions, the call to display inside label and the two top-level calls generate five obligations. A call to `label(1.5)` would require Printable(Num). The provider supplies no such fact. The checker reports Unproven. Changing the provider to include that fact changes the theory. No printing method is installed by instance.

## What gets proved

For an environment of assumptions Γ and a function with type parameters a, input S, output T and condition P, infer a substitution σ from the arguments. Check the arguments against σS. The call requires Γ ⊢ σP. The result has type σT when the checks succeed. The function body is checked with its parameters rigid under Γ extended by P. A condition on a type parameter never licenses manufacturing a value of that parameter from a value of its upper bound.

For example, a body with `a <: Num` may pass `a` to a numeric operation. It cannot return the literal 1 wherever `a` is promised. A caller passing Int establishes the bound by integer inclusion. A caller passing Str fails. In the body of label the variable `a` has no known concrete type. The local assumption Printable(a) justifies the call to display. It disappears when the checker leaves label.

| Judgment | Evidence |
| --- | --- |
| `S <: T` | Structural inclusion using the same relation as ordinary assignment. The trace records only successful branches. |
| `P(T, ...)` | A derivation by named project clauses with the current predicate assumptions. |
| Fresh literal fits a destination | Contextual construction. A fresh array can be built at a wider element type. This supplies no subtyping rule for existing mutable arrays. |
| `refine` constructor succeeds | A value passed a runtime predicate. Static analysis can use the declared base on the normal return path. |

Structural rules cover unions, refinement elimination, mutable containers, records and function variance with effect bounds. A structural claim must have positive evidence. Unknown type information, an unresolved effect comparison or a missing aliasing guarantee cannot discharge a requirement. The reserved operator `<:` cannot be installed by project clauses. A predicate named Subtype would be an ordinary project relation.

Requirements follow any effect upper bound. Separate multiple conditions with commas, as in `a, b -> b ![] where a <: b, Pair(a, b)`. A signature bound must start with a bound parameter. A closed prove statement can compare arbitrary supported value types. An outer signature binds [variables from its inputs](generics.md) and supplies the requirements for its body. There is no nested universal quantification, runtime dictionary passing, method resolution or type-level function evaluation.

## From instances to clauses

An uppercase predicate name takes one or more type arguments. The instance shorthand accepts primitive types, type parameters, arrays, homogeneous hashes, closed effect sets and whole effect variables. Use the [term interface](rules.md#source-interface) for richer patterns. Every parameter in a premise must occur in the conclusion. Conditional instances take predicate premises. Structural bounds are checked by the source type checker.

The array instance expands to two ordinary Horn clauses. A request for Printable([a]) requests Printable(a). The first request combined with evidence for Printable(a) derives Printable([a]). This avoids constructing every possible array type in advance. A self-dependent instance has no evidence unless a separate fact or assumption supplies it. Unbounded generation is subject to [inference limits](rules.md#distribution-and-limits).

The logical distinction between a request and a proof matters. The request is a query input called `want`. A provider is trusted to give sound clauses. Raw clauses can assert arbitrary project facts. Claims about structural inclusion remain independent of those declarations.

## Checking certificates

```sh
perl Makefile.PL && make
cargo build --locked
perl -Mblib kataron.rules.pl
target/debug/kataron-check --prove example/extension/constraints.pl > source.json
target/debug/kataron-check --verify source.json example/extension/constraints.pl
target/debug/kataron-check --prove > project.json
target/debug/kataron-check --verify project.json
```

With source paths, the CLI exports each explicit prove, instantiated where obligation and [effect trace](effects.md#generate-and-check-evidence) in a map keyed by canonical file path. Each entry contains a byte range, proposition and ordered steps. Supply the same files at verification. Moving a file or changing a range can require regeneration. A successful check covers the current obligations, not the identity of the source text. Use `--strict` to reject unrelated Unchecked diagnostics as well.

Source verification runs the normal declaration and inference passes to reconstruct the expected obligations and their lexical assumptions. It recomputes the canonical structural derivation and compares the submitted steps. For project predicates it replays the cited clauses with the reconstructed inputs. The supplied certificate cannot introduce assumptions. Missing obligations, extra obligations, wrong sites, circular references and incorrect conclusions fail. In the editor, hover over a proved call or claim to see its instantiated goal and final reason.

Without source paths the commands operate on manifest goals alone. This replay path loads the clauses without running search. Both paths trust the current project declarations, the source front end and the proof checker. They do not prove Perl predicates, termination or whole-program correctness. `-runtime` parses constraints and validates ordinary observable values. It never runs a project proof or substitutes for static checking.

## Design boundary

The common abstraction is a judgment under assumptions with checkable evidence. The correspondence between propositions and types motivates treating a requirement as an input to checking. Kataron retains a restricted language of propositions. Perl values do not inhabit arbitrary propositions. Neither proof terms as application data nor a dependent type theory are implemented. For background see [propositions and proofs](https://lean-lang.org/theorem_proving_in_lean4/Propositions-and-Proofs/) and [proof checking kernels](https://lean-lang.org/doc/reference/latest/External-Kernels/).
