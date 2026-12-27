# Runtime checks and Magic v2

## Build and run

Direct execution with `use Kataron;` is unchecked on both stock Perl and Magic v2 Perl. To request contracts use `use Kataron ':runtime';` or `use Kataron qw(:check :runtime);` with `kataron` available. See [direct execution](tools.md#direct-execution). The build enables the native backend when Perl is at least 5.45.6 with value magic and taint support. Other builds use the portable runtime. The guarantees below describe execution with contracts enabled.

The standalone compiler emits ordinary Perl 5.40+ and embeds its contract evaluator.

```sh
kataron run --strict example/magic.pl
mkdir -p target
kataron emit example/magic.pl > target/checked.pl
perl target/checked.pl
```

Both executions print 42. To inspect the implementation of the native backend, build the experimental Perl interpreter and XS extension as described in the [build guide](../development/verification.md). Build and load the extension with the same interpreter.

After building the native backend, run the same source through the compiler.

```sh
export PATH="$PWD/local/perl/bin:$PWD/target/debug:$PATH"
export PERL5LIB="$PWD/perl/blib/lib:$PWD/perl/blib/arch"
kataron run --native --strict example/magic.pl
kataron emit --native example/magic.pl > target/native.pl
perl target/native.pl
```

Rust resolves the source contracts for both targets. Native output loads the built XS module. It attaches argument and return checks to eligible functions. Default arguments, callback boundaries and tuple results use the shared Perl checks. Both targets accept the same source syntax.

## Private class fields

With runtime contracts enabled, a final class-local `ADJUST` validates typed scalar fields after the user adjustments. Both backends also check direct assignments with `=` to resolved field slots before storing the value. A local variable shadowing a field has its own bound. Explicit field annotations and package layout declarations supply the same descriptors. The normal Perl extension with checks off adds no adjustment.

An object received from outside an instrumented class can establish class identity. A native or opaque object has no public hash layout. Its identity alone cannot certify previous writes, a private type parameter or arbitrary indirect mutations. Checking the final adjusted state cannot reverse side effects of an earlier initialization hook.

## Function boundaries

```kataron
package UserId {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub forward($id: UserId): UserId { $id }
my $user = forward(bless +{value => 42}, 'UserId');
say $user->unwrap;
```

The argument must be a UserId with an integer payload. A consumed result must satisfy its return contract. A single-value contract, including `Any`, requires exactly one item in list context. Tuple returns require list context. A tuple reference is a single value. Void calls do not validate discarded results. A callback passed through a typed parameter is wrapped to check its arguments and consumed result. Generic variables share a binding environment for each call.

Portable execution checks explicit returns and fallthrough values inside the original function. The caller's scalar, list or void context selects the evaluation path. The function keeps its own `__SUB__` and `caller` frame. Emitted units use the original source path and line numbers.

The native backend uses the same inline Perl checks for functions containing substitutions, `goto`, `try` or `defer`. A substitution such as `$value =~s/a/b/` keeps its argument and return checks regardless of spacing. Comments, literal text and operations inside a separate nested subroutine do not select this fallback for the enclosing function.

### Recursive data and generic scalars

Recursive payloads reuse the enclosing specialized descriptor. A `Tree<Int>` check reaches each leaf. `Box<Box<Int>>` keeps separate descriptors for the two instantiations. A recursion that expands its type parameters indefinitely fails at the type expansion limit during contract generation. Sharing one child between two branches is valid, while a cycle through the current path fails the check. The `example/fold.pl` example uses the same effect-polymorphic fold to multiply, sum and format leaves.

A string such as `"2"` can be consumed by a numeric contract but still participate in a generic string operation. A scalar carrying both numeric and string values can satisfy a numeric binding. The runtime classifies values from the representations available at the boundary.

## Skipping redundant checks

For an exact projection the result can reuse the entry check. The emitter recognizes a single parameter read, including an explicit return. A forwarding call can reuse a matching local callee's result contract. The emitted code compares the live code reference with the checked definition. Replacing the sub restores the outer check. Unrecognized bodies take the checked path.

## Rust return proofs

The native implementation exports a postorder OP stream and local PAD offsets. Rust selects a body only after matching its source, signature, operands and declaration sites. The final report can produce a witness for a straight-line primitive computation. XS must match that witness against the live code before bypassing a validator. Neither a claim in a provider nor a source certificate alone authorizes that optimization. See [the two frontends](../development/architecture.md#two-inputs-to-one-checker).

## Lexical scalars and PAD slots

The standalone emitter checks resolved assignments and typed element writes. Static facts are invalidated by writes through known aliases. Arbitrary writes through native extensions, ties or external calls are outside the standalone instrumentation boundary.

The native backend associates declarations with lexical ordinals. XS resolves each ordinal to a PAD index after compilation and checks the entire operation sequence. Shadowing, unrecognized writes or a mismatch leave the runtime check in place. CODE Magic retains the plan for a function. Value Magic can retain nominal scalar metadata across eligible copies.

## Nominal scalars

A package owns its constructor. A declared hash layout is checked on blessed hash references, including specialized and recursive members. Opaque and native class instances are checked by class identity. Native `field` annotations inform static checking and add no lexical Magic to private fields. The experimental native backend also exercises scalar metadata and mutation invalidation. The historical measurements below apply to that native backend.

### Repeated integer stores

For a direct lexical assignment in void context inside an eligible subroutine, CODE Magic can specialize the local `padsv_store` instruction. Two valid signed integers of the same nominal type can reuse the destination's existing value and watcher nodes. The payload and inline snapshot change together. Other aliases to the destination observe the store.

Initial binding, different brands, taint mode, tied variables, read-only values, extra magic, strings, unsigned integers and dualvars take Perl's regular route. Ordinary untagged assignments at a specialized site pay a dispatch check. The interpreter and its global op table remain unchanged.

## Measurements

```sh
kataron run --native tools/bench/runtime/runtime.pl
mise run bench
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
| Typed local with runtime validation (tie) | 26,221 ns | 26,139–29,814 ns |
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

The ID copy ranges separated (107.1–115.3 vs 30.5–45.2 ns/op with runtime alone). The plain copy median rose by 1.8 ns. Function timings varied across runs, including the two runtime-only builds. Compare the two 0.204 columns to isolate the effect of return checks. The benchmark exercises only a small subset of Perl assignments. Use `tools/bench/runtime/magic.pl` for the broader call and constructor suite.

See the [5.45.6 Magic API](https://perldoc.perl.org/5.45.6/perlapi#Magic-v2), [subroutine construction](https://github.com/Perl/perl5/blob/v5.45.6/op.c#L12457) and [value propagation experiments](https://github.com/Perl/perl5/blob/v5.45.6/ext/XS-APItest/t/magicv2-value.t).
