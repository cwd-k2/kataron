# Magic v2 on develop

This branch targets a development build of Perl 5.45.6. Its XS code depends on the interpreter's Magic v2 API and the layout of its signature and return ops. Use an isolated installation. The standalone Rust analyzer and language server have no Perl build dependency.

## Build and run

On Linux with a C toolchain, make, curl, sha256sum and tar, run the following from the repository root. The bootstrap checks the CPAN tarball digest and installs under `local/perl`.

```sh
sh tools/build-perl.sh
export PATH="$PWD/local/perl/bin:$PATH"
perl -V:version -V:usevaluemagic -V:taint_support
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
sub forward :T(UserId -> UserId) ($id) { $id }

my $external = choose(!!1, UserId(41), UserId(0));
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
| `parameter` | A parameter flows directly to the exit. The simple input and result contracts are equal, the result is `Any`, or an `Int` flows to `Num`. |
| `constant` | An immutable, nonmagical scalar literal passes its result contract at compile time. |
| `branches` | Both alternatives of a ternary or a conditional early return independently satisfy one of the rules above. |

For example, `Kataron::Magic::elision(\&choose)` reports `branches`. The condition must read a parameter directly or use `defined` on it. Direct truth tests on `Any` or a type variable can call an overloaded operator, so these keep their checks. A write, a call, a composite contract, an unrecognized instruction or one unproven arm keeps the exit check for the entire subroutine.

Perl always enforces arity. Both alternatives must satisfy their input contracts even when only one will be used. When a proven body has one type variable, the argument checks compare categories in a single temporary scalar. A lone generic argument needs no category check. More complex bodies use the dynamically scoped binding table.

Acceptance by the standalone Rust analyzer alone never disables checks. Effect bounds and proof obligations remain static. Recheck hook order and optimized ops before changing interpreter versions or combining op rewriters.

## Nominal scalars

An Int or Str newtype, including a transparent alias resolving to one, is an ordinary non-reference scalar. The constructor validates the base, then attaches ScalarValue Magic with the package-qualified name and a snapshot of the payload. Other bases still use a checked reference wrapper. Tagged data remains a separate representation.

- Signed integer snapshots use the inline Magic key. Numeric text, dualvars, strings and large unsigned integers keep a shared scalar snapshot. Propagation searches for an existing value and a reusable mutation watcher in one pass.
- Copying a value carries its identity into arguments, returns, arrays and hash values. The constructor and extractor are XSUBs with their own CODE Magic. Extraction leaves the source intact. A plain signed integer can be returned directly in a fresh scalar. If other magic is present, the extractor copies the scalar and removes only Kataron's magic. This preserves taint and fetches tied input once.
- An ordinary scalar with equal contents or a different nominal type fails the contract. Generic bindings include the nominal identity. Primitive contracts require explicit extraction.
- Propagation skips Perl's temporary operator annotations. Arithmetic and concatenation produce ordinary values in the tested cases. An associated ScalarVar post-write hook invalidates the identity after an in-place change. Typed variable assignments still use `tie` to reject a bad write before replacing the previous value.
- A scalar is visible to ordinary Perl operators. The contract cannot prevent arbitrary untyped Perl or third-party XS from changing it. Do not rely on an identity surviving serialization, hash keys, or foreign conversions. Reconstruct a validated value on entry.

## Measurements

Linux x86-64, threaded Perl 5.45.6 with Value Magic and `-O2`. Both builds used the same interpreter and CPU affinity. Run the current `tools/bench-magic.pl 150000` with each checkout's own `perl -Mblib`. Each run warms up once and takes the median of seven timed samples per operation. Cells show the median of three alternating runs in process CPU ns/op. The baseline is `9eb2005`.

| Operation | 0.202 | 0.203 |
| --- | ---: | ---: |
| Unannotated increment | 100.4 | 118.0 |
| Checked Int increment | 142.8 | 152.0 |
| Generic identity | 99.7 | 94.9 |
| Generic conditional return | 473.3 | 195.5 |
| Generic ternary | 533.4 | 220.8 |
| Early return with arithmetic | 152.4 | 154.4 |
| Record containing an array of three integers | 229.5 | 227.8 |
| Generic array head | 526.8 | 383.7 |
| UserId assignment | 99.5 | 101.8 |
| UserId extraction | 189.6 | 92.0 |
| Checked UserId identity | 438.6 | 443.2 |
| UserId construction and extraction | 344.3 | 210.2 |

The two generic selections avoid a second check and a per-call hash. Repeated type variables in arrays reuse the bound category. Integer extraction avoids creating a temporary branded copy. Ordinary assignment still requires value magic and sometimes a new watcher. Its measured ranges overlap (99.0–114.9 and 101.7–131.3 ns/op). The arithmetic return remains checked. Small differences also occurred in the unannotated control. These timings exclude compilation, memory use and static analysis.

See the [5.45.6 Magic API](https://perldoc.perl.org/5.45.6/perlapi#Magic-v2), [subroutine construction](https://github.com/Perl/perl5/blob/v5.45.6/op.c#L12457) and [value propagation experiments](https://github.com/Perl/perl5/blob/v5.45.6/ext/XS-APItest/t/magicv2-value.t).
