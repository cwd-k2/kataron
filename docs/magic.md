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
sub forward :T(UserId -> UserId) ($id) { $id }
my $increment = sub :T(Int -> Int) ($n) { $n + 1 };
my $id = forward(UserId(41));
say $increment->(UserId::unwrap($id));  # 42
```

Inspect a compiled subroutine with `Kataron::Magic::native(\&forward)`. A true result means XS checks that CV's argument and result instructions. Named functions with other contracts use the Perl validator. Anonymous functions with an explicit runtime contract must qualify for native checking. An unsupported anonymous contract fails at compilation. Unannotated callbacks work as before.

1. The block hook checks the lexical runtime hint and attaches CODE Magic to the compiling CV. The ordinary Perl attribute handler runs too late to install a pre-compilation callback.
2. `pre_newcv` inspects the body for paths that can bypass the ordinary exit. Explicit `return`, `goto` and substitutions with potentially separate replacement trees are excluded conservatively.
3. The attribute handler resolves aliases using the same signature parser as the Perl validator. It prepares an immutable plan on the CV for a fixed positional signature with required, named scalar parameters. Supported types are Int, Num, Str, Bool, Any, Undef and scalar newtypes. Optional and slurpy parameters, generic bindings, unions, references, refinements and Void results use the general path.
4. `post_newcv` checks the final instructions and replaces only the local dispatch pointers on `multiparam` and `leavesub`. Perl binds the parameters before XS checks their pad slots. XS checks the consumed result and its list count before Perl unwinds the frame. A tied result is materialized once. The global opcode table is unchanged.
5. `clone_cv` shares the plan with a cloned closure. Captures stay in Perl's pad. The analyzer checks explicit closure signatures, argument types, results and effect bounds in the editor and CLI.

These checks execute even on code accepted by the static checker. No proof-based elision is enabled. Effect bounds and proof obligations remain static. The experimental implementation assumes a standard Perl op tree. Recheck the hook order and the optimized ops before changing interpreter versions or combining op rewriters.

## Nominal scalars

An Int or Str newtype, including a transparent alias resolving to one, is an ordinary non-reference scalar. The constructor validates the base, then attaches ScalarValue Magic with the package-qualified name and a snapshot of the payload. Other bases still use a checked reference wrapper. Tagged data remains a separate representation.

- Copying a value carries its identity into arguments, returns, arrays and hash values. The constructor and extractor are XSUBs with their own CODE Magic. Extraction removes the identity only from a copy.
- An ordinary scalar with equal contents or a different nominal type fails the contract. Generic bindings include the nominal identity. Primitive contracts require explicit extraction.
- Propagation skips Perl's temporary operator annotations. Arithmetic and concatenation produce ordinary values in the tested cases. An associated ScalarVar post-write hook invalidates the identity after an in-place change. Typed variable assignments still use `tie` to reject a bad write before replacing the previous value.
- A scalar is visible to ordinary Perl operators. The contract cannot prevent arbitrary untyped Perl or third-party XS from changing it. Do not rely on an identity surviving serialization, hash keys, or foreign conversions. Reconstruct a validated value on entry.

## Measurements

Linux x86-64, threaded Perl 5.45.6 built with Value Magic and `-O2`. Each cell shows the range of two runs pinned to one CPU, in process CPU ns/op. Each run used the same `tools/bench-magic.pl` with 100,000 iterations per sample, one warm-up and seven timed samples, taking the median. Both builds used the same interpreter. The baseline is commit `49db658` with reference wrappers. Run the script from each checkout with its own `-Mblib` and the same absolute script path.

| Operation | 49db658 | Magic v2 |
| --- | ---: | ---: |
| Unannotated increment | 100.9–107.1 | 98.0–98.5 |
| Checked Int increment | 2,773.7–3,006.0 | 128.3–136.6 |
| Generic identity | 2,489.9–2,551.9 | 2,378.7–2,462.6 |
| UserId assignment | 17.8–18.5 | 99.6–99.8 |
| Checked UserId identity | 2,092.4–2,096.2 | 448.2–456.6 |
| UserId construction and extraction | 2,013.0–2,064.3 | 295.4–342.5 |

A bare scalar copy allocates magic records and retains the shared payload and name. Copying the old reference was cheaper. The call measurements include validation and Perl dispatch. They exclude compilation, memory use and static analysis.

See the [5.45.6 Magic API](https://perldoc.perl.org/5.45.6/perlapi#Magic-v2), [subroutine construction](https://github.com/Perl/perl5/blob/v5.45.6/op.c#L12457) and [value propagation experiments](https://github.com/Perl/perl5/blob/v5.45.6/ext/XS-APItest/t/magicv2-value.t).
