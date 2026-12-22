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
sub forward :T(UserId -> UserId) ($id) { $id }

my $external = UserId(41);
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

| Evidence | Condition | Checks retained |
| --- | --- | --- |
| `parameter` | The body reads the sole parameter's pad slot directly and its simple contract matches the result. | Perl arity and the input contract. The exact generic identity `a -> a` needs only arity. |
| `constant` | The body returns one immutable, nonmagical scalar literal that passes its contract at compile time. | Perl arity and input contracts. |

A branch, write, call, composite result or unrecognized op sequence keeps the exit check. Acceptance by the standalone Rust analyzer alone never disables checks. Effect bounds and proof obligations remain static. Recheck hook order and optimized ops before changing interpreter versions or combining op rewriters.

## Nominal scalars

An Int or Str newtype, including a transparent alias resolving to one, is an ordinary non-reference scalar. The constructor validates the base, then attaches ScalarValue Magic with the package-qualified name and a snapshot of the payload. Other bases still use a checked reference wrapper. Tagged data remains a separate representation.

- Signed integer snapshots use the inline Magic key. Numeric text, dualvars, strings and large unsigned integers keep a shared scalar snapshot. Propagation searches for an existing value and a reusable mutation watcher in one pass.
- Copying a value carries its identity into arguments, returns, arrays and hash values. The constructor and extractor are XSUBs with their own CODE Magic. Extraction removes the identity only from a copy.
- An ordinary scalar with equal contents or a different nominal type fails the contract. Generic bindings include the nominal identity. Primitive contracts require explicit extraction.
- Propagation skips Perl's temporary operator annotations. Arithmetic and concatenation produce ordinary values in the tested cases. An associated ScalarVar post-write hook invalidates the identity after an in-place change. Typed variable assignments still use `tie` to reject a bad write before replacing the previous value.
- A scalar is visible to ordinary Perl operators. The contract cannot prevent arbitrary untyped Perl or third-party XS from changing it. Do not rely on an identity surviving serialization, hash keys, or foreign conversions. Reconstruct a validated value on entry.

## Measurements

Linux x86-64, threaded Perl 5.45.6 built with Value Magic and `-O2`. Each cell shows the range of two runs pinned to one CPU, in process CPU ns/op. Each run used the same `tools/bench-magic.pl` with 100,000 iterations per sample, one warm-up and seven timed samples, taking the median. Both builds used the same interpreter. The baseline is commit `dfee896` with the initial Magic v2 implementation. Run the current script from each checkout with its own `-Mblib` and the same absolute script path.

| Operation | dfee896 | 0.202 |
| --- | ---: | ---: |
| Unannotated increment | 102.3–139.7 | 107.5–123.3 |
| Checked Int increment | 134.8–136.2 | 135.5–144.3 |
| Generic identity | 2,370.8–2,416.5 | 95.3–100.0 |
| Generic choice | 3,358.9–3,494.4 | 469.5–491.0 |
| Early return | 2,585.4–2,601.6 | 157.4–160.2 |
| Record containing three integers in an array | 5,152.3–5,506.5 | 212.6–214.1 |
| Generic array head | 4,389.8–4,441.1 | 513.3–532.0 |
| UserId assignment | 101.7–106.7 | 95.6–99.9 |
| Checked UserId identity | 435.3–491.0 | 409.9–417.7 |
| UserId construction and extraction | 299.8–301.4 | 277.6–279.6 |

The large gains occur where the earlier build needed a Perl wrapper. The checked Int increment already used XS and had similar timings. The integer representation removes a snapshot allocation at construction and a reference count update on copy. A copy still allocates value magic and may need a watcher. A separate copy-only loop with two million assignments per sample gave overlapping ranges across six samples per build (105.7–175.2 and 103.0–140.9 ns/op). These measurements do not establish a consistent speedup for copying alone. The measurements exclude compilation, memory use and static analysis.

See the [5.45.6 Magic API](https://perldoc.perl.org/5.45.6/perlapi#Magic-v2), [subroutine construction](https://github.com/Perl/perl5/blob/v5.45.6/op.c#L12457) and [value propagation experiments](https://github.com/Perl/perl5/blob/v5.45.6/ext/XS-APItest/t/magicv2-value.t).
