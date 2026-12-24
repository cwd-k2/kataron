# Magic v2 on develop

This branch targets a development build of Perl 5.45.6. Its XS code depends on the interpreter's Magic v2 API and the layout of its signature and return ops. Use an isolated installation. The standalone Rust analyzer and language server have no Perl build dependency.

## Build and run

On Linux with a C toolchain, make, curl, sha256sum and tar, run the following from the repository root. The bootstrap checks the CPAN tarball digest and installs under `local/perl`.

```sh
sh tools/build-perl.sh
export PATH="$PWD/local/perl/bin:$PATH"
perl -V:version -V:usevaluemagic -V:taint_support
cargo build --locked
export KATARON_CHECK_BIN="$PWD/target/debug/kataron-check"
perl Makefile.PL && make && make test
perl -Mblib example/magic.pl
perl -Mblib tools/bench-magic.pl
```

Both configuration switches must report `define`. The interpreter needs `-Dusedevel -Dusevaluemagic` and taint support compiled in. Running programs under taint mode is optional. A standard 5.45.6 build can expose the C API while silently omitting propagation. Makefile.PL refuses that configuration. The `use v5.40` statements in examples select a Perl feature bundle. The binary extension needs the interpreter described above.

## Function boundaries

```perl
use v5.40;
use Kataron -runtime;

newtype UserId = Int;
sub unpack_id :T({id: a} -> a) ($record) { return $record->{id} }
sub choose :T(Bool, a, a -> a) ($flag, $left, $right) { $flag ? $left : $right }
sub positive :T(Int -> Bool) ($n) { $n > 0 }
sub forward :T(UserId -> UserId) ($id) { $id }

my $external = choose(positive(41), UserId(41), UserId(0));
my $copy = forward(unpack_id({id => $external}));
my $increment = sub :T(Int -> Int) ($n) { $n + 1 };
say $increment->(UserId::unwrap($copy));
```

Use `Kataron::Magic::native(\&unpack_id)` to check whether a CV carries a compiled contract. The block hook attaches CODE Magic while compiling a subroutine under `-runtime`. The attribute handler resolves aliases and builds a plan from the same signature parser as the Perl validator. A cloned closure shares the plan and keeps its own captured variables.

The native path requires a fixed Perl signature with required positional parameters. The compiler checks the body and optimized ops before installing local dispatch pointers. Optional and slurpy signatures, jumps via `goto`, substitutions, `defer` and `try` can require a wrapper. Named functions fall back to the Perl validator. An unsupported anonymous runtime contract fails at compilation.

- **Entry.** Perl's `multiparam` binds arguments and checks arity. XS checks the resulting pad slots. Generic calls dynamically scope one binding table across arguments, typed locals and results. Perl restores the previous table on return or exception.
- **Types.** XS handles primitives, scalar newtypes, type variables, code references, arrays, records without a row variable and monomorphic unions. A record checks the declared fields and permits extra keys. The plan calls the Perl matcher for individual subtrees such as hash maps, tied containers, open rows, refinements, tagged data and unions in generic signatures. The latter can try an alternative without retaining bindings from a failed branch.
- **Exit.** XS checks both `leavesub` and explicit `return` ops. The current return mark excludes loop temporaries. A return inside an `eval` belongs to that block. Scalar callers consume the last result, list callers require one result, and void callers skip the result check. A `Void` contract discards the result. A tied result is fetched once. Before invoking a predicate, the runtime snapshots the returned scalar so that reassignment of the source slot cannot substitute a different result. This is a shallow copy.

## Skipping redundant checks

`Kataron::Magic::elision(\&forward)` reports the evidence used to omit the result check, or `undef` when there is none. The compiler examines the finalized op chain between parameter binding and the ordinary exit.

| Evidence | Verified shape |
| --- | --- |
| `parameter` | A parameter flows directly to the exit. The simple input and result contracts are equal or the result is `Any`. |
| `constant` | An immutable, nonmagical scalar literal passes its result contract at compile time. |
| `branches` | Both alternatives of a ternary or a conditional early return independently satisfy one of the rules above. |
| `rust` | The checker proved the result and the compiled function matched the returned evidence during CHECK. |

For example, `Kataron::Magic::elision(\&choose)` reports `branches`. The condition must read a parameter directly or use `defined` on it. Direct truth tests on `Any` or a type variable can call an overloaded operator, so these keep their checks. A write, a call, a composite contract, an unrecognized instruction or one unproven arm keeps the exit check for the entire subroutine.

Perl always enforces arity. Both alternatives must satisfy their input contracts even when only one will be used. When a proven body has one type variable, the argument checks compare categories in a single temporary scalar. A lone generic argument needs no category check. More complex bodies use the dynamically scoped binding table.

## Rust return proofs

Use `use Kataron -check, -runtime;` in a saved file. To check an existing program that already uses `-runtime`, run the following with the matching checker built above.

```sh
"$KATARON_CHECK_BIN" --runtime-proofs example/magic.pl
perl -Mblib -MKataron=-check example/magic.pl
```

For `positive`, the checker emits `Bool Int : p0 i0 gt`. The result and input contracts come first. The operation reads parameter zero, reads the literal integer zero and performs a numeric greater-than comparison. After CHECK, `Kataron::Magic::elision(\&positive)` returns `rust`. Arity and input checks still run.

1. Rust uses the final inferred expression type and the existing subtype solver with no extra assumptions. A diagnostic in the function excludes it. Any checker error prevents the batch from being published.
2. The existing CHECK subprocess sends versioned JSON directly to Perl. Perl validates the required fields of every record before installing any proof. The checker executable is trusted. There is no saved proof cache or second checker invocation. The standalone `--prove` and `--verify` commands continue to handle source obligations separately.
3. Perl matches the canonical file and qualified function name. XS compares the installed contract, parameter slots, literal values, stock dispatch pointers and final executable sequence. Only the local `leavesub` pointer changes. A mismatch keeps the runtime check. Calls during BEGIN execute before this optimization.

The supported subset is a named, fixed-arity function on `Int`, `Num`, `Str` and `Bool` with one expression or one final return. It includes direct projection, numeric and string comparisons, `defined`, `length`, logical negation and addition, subtraction or multiplication returning `Num`. Operands are direct parameters or small decimal integer constants. Arithmetic returning `Int` retains validation because Perl may promote the result. The Rust solver owns widening such as `Int` to `Num`, so `-runtime` alone now keeps that check. Calls, mutable containers, user predicates and type variables stay outside this export. Effects and source obligations remain static.

## Lexical scalars and PAD slots

In a saved file, combine both options to match a local declaration against
the compiled function during CHECK.

```perl
use v5.40;
use Kataron -check, -runtime;

sub scale :T(Int -> Num) ($n) {
    my $x :T(Num) = $n;
    my $factor = 3;
    $x = $x * $factor;
    return $x
}

say scale(14);
use Data::Dumper ();
say Data::Dumper::Dumper(Kataron::Magic::pads(\&scale));
```

`pads` returns a snapshot in declaration order, or an empty array reference
when no mapping was installed. Each entry relates a source name and
zero-based byte offset (`start`) to the CV's actual pad index (`slot`).
`inferred` describes the initializer. `declared` is the storage bound, or
undef for an unannotated local. For example, the initial value of `$x` is
an Int, while the variable accepts any Num. Temporary slots can separate
consecutive declarations. The CV stores its own copy of these fields.
Editing the input records or the returned snapshot cannot change that copy.
No live scalar or stack frame is saved.

The checker's version 2 response contains a `functions` array. A function
with a `pads` list carries a whole-body witness for its stores. For example,
`p0 my $x T(Num) ; i3 my $factor - ; l0 l1 multiply set l0 ; l0` uses
parameter zero, the constant 3 and two local ordinals. Rust uses the final
expression types and the subtype solver. XS matches the running CV's
parameter positions, [PAD names](https://perldoc.perl.org/5.45.6/perlapi#CvPADLIST),
attribute operands, reads and destinations. A multiplication can write
directly into a lexical instead of using a separate store op.

Only after the complete instruction sequence matches does XS bypass the
[run-time attribute call](https://perldoc.perl.org/5.45.6/attributes) for
each verified declaration. Perl still introduces, initializes, assigns and
clears the lexical. The function keeps its entry and result checks.
`Kataron::Magic::elision` reports only result checks. Calls before CHECK
still take the ordinary path.

The optimization covers straight-line bodies of named, typed subs with
fixed positional signatures, including empty signatures. Locals must have
simple ASCII names, a supported initializer and at most one primitive
`:T(Int)`, `:T(Num)`, `:T(Str)` or `:T(Bool)` attribute. Typical sources
are parameters, earlier locals, small integer literals, comparisons,
`length` and arithmetic stored as Num. Further writes must target annotated
locals and every write must be proved. Integer arithmetic can promote, so
an inferred Int alone cannot justify an Int store.

A mismatch leaves **all** the declarations in that CV unchanged. Escaped
references, captures, shadowing, branches, recursive calls, unknown code,
generic or compound contracts, taint mode and other scalar attribute
handlers fall back. Top-level lexicals also retain the original behavior.
For these cases `tie` protects the old value when an assignment fails.
[ScalarVar post_set](https://perldoc.perl.org/5.45.6/perlapi#struct-ScalarVarMagicFunctions)
runs after a write and cannot supply this guarantee. As with return proofs,
the trusted code includes the checker and the Perl interpreter. Replacing
attribute handlers after CHECK or editing the pad or optree through
external XS is outside this model.

## Nominal scalars

An Int or Str newtype, including a transparent alias resolving to one, is an ordinary non-reference scalar. The constructor validates the base, then attaches ScalarValue Magic with the package-qualified name and a snapshot of the payload. Other bases still use a checked reference wrapper. Tagged data remains a separate representation.

- Signed integer snapshots use the inline Magic key. Numeric text, dualvars, strings and large unsigned integers keep a shared scalar snapshot. Propagation searches for an existing value and a reusable mutation watcher in one pass.
- Copying a value carries its identity into arguments, returns, arrays and hash values. The constructor and extractor are XSUBs with their own CODE Magic. Extraction leaves the source intact. A plain signed integer can be returned directly in a fresh scalar. If other magic is present, the extractor copies the scalar and removes only Kataron's magic. This preserves taint and fetches tied input once.
- An ordinary scalar with equal contents or a different nominal type fails the contract. Generic bindings include the nominal identity. Primitive contracts require explicit extraction.
- Propagation skips Perl's temporary operator annotations. Arithmetic and concatenation produce ordinary values in the tested cases. An associated ScalarVar post-write hook invalidates the identity after an in-place change. Assignments that require a dynamic check use `tie` to reject a bad write before replacing the previous value.
- A scalar is visible to ordinary Perl operators. The contract cannot prevent arbitrary untyped Perl or third-party XS from changing it. Do not rely on an identity surviving serialization, hash keys, or foreign conversions. Reconstruct a validated value on entry.

### Repeated integer stores

For a direct lexical assignment in void context inside an eligible subroutine, CODE Magic can specialize the local `padsv_store` instruction. Two valid signed integers of the same nominal type can reuse the destination's existing value and watcher nodes. The payload and inline snapshot change together. Other aliases to the destination observe the store.

Initial binding, different brands, taint mode, tied variables, read-only values, extra magic, strings, unsigned integers and dualvars take Perl's regular route. Ordinary untagged assignments at a specialized site pay a dispatch check. The interpreter and its global op table remain unchanged.

## Measurements

```sh
perl -Mblib tools/bench-runtime.pl
perl -Mblib -MKataron=-check tools/bench-runtime.pl
```

### Local initialization and reassignment in 0.205

The two local cases run 20,000 calls per sample. Both have the same input
and result contracts. The typed case initializes a Num from an Int,
multiplies it by two into the same slot and returns it. On Linux x86-64,
threaded Perl 5.45.6 with Value Magic and `-O2`, three alternating runs
gave these process CPU timings per call. Each run used one warmup and the
median of seven samples. Startup and CHECK are excluded.

| Mode | Median | Range of run medians |
| --- | ---: | ---: |
| Typed local with `-runtime` (tie) | 26,221 ns | 26,139–29,814 ns |
| Typed local with both options (matched) | 197 ns | 179–302 ns |
| Plain local with both options | 193 ns | 188–211 ns |

This measures the entire call, including the attribute handling avoided in
the matched case. It does not isolate the cost of a single STORE.

### Return checks and ID copies in 0.204

Linux x86-64, threaded Perl 5.45.6 with Value Magic and `-O2`. The baseline is `e363fdc`. Each build used the same script, interpreter and CPU affinity. Each run warmed up once and took the median of seven samples of 500,000 iterations. Cells show the median of five alternating runs in process CPU ns/op. The copy loops alternate two distinct values and count both assignments. Compilation and checker startup are excluded.

| Operation | 0.203 runtime | 0.204 runtime | 0.204 check + runtime |
| --- | ---: | ---: | ---: |
| Plain integer copy | 19.1 | 20.9 | 20.1 |
| Repeated signed ID copy | 110.4 | 35.4 | 34.0 |
| Integer comparison | 162.8 | 196.4 | 144.7 |
| String length | 191.0 | 187.9 | 143.2 |
| Multiplication returning Num | 149.0 | 155.8 | 137.3 |

The ID copy ranges separated (107.1–115.3 vs 30.5–45.2 ns/op with runtime alone). The plain copy median rose by 1.8 ns. Function timings varied across runs, including the two runtime-only builds. Compare the two 0.204 columns to isolate the effect of return checks. The benchmark exercises only a small subset of Perl assignments. Use `tools/bench-magic.pl` for the broader call and constructor suite.

See the [5.45.6 Magic API](https://perldoc.perl.org/5.45.6/perlapi#Magic-v2), [subroutine construction](https://github.com/Perl/perl5/blob/v5.45.6/op.c#L12457) and [value propagation experiments](https://github.com/Perl/perl5/blob/v5.45.6/ext/XS-APItest/t/magicv2-value.t).
