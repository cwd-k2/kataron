# Record reads in ordinary Perl

Consider a function with no annotations.

```perl
sub total {
    my ($order) = @_;
    my $cents = $order->{cents};
    return $cents * ($order->{units} // 1);
}
my $r = { cents => 250 };
my $copy = $r;
my $a = total($copy);                         # Int
my $b = total({ cents => 250, units => 1.5 }); # Num
my $c = total({ cents => 250, units => 0 });   # Int, zero stays zero
my $d = total({ price => 250 });               # MissingField: cents
my $e = total({ cents => 250, units => 'x' }); # TypeMismatch: units
```

## What travels across the call

The body summary records the source argument, field keys, numeric defaults
and whether the arithmetic preserves integers. A key can also be another
positional argument when the caller supplies a literal string. Each call uses
its own argument types. A fractional quantity in one order leaves other
calls unchanged. A key edit invalidates consumers even if the displayed
function signature stays the same.

The checker recognizes positional parameters, `shift`, unpacking `@_`,
direct `$_[0]`, lexical copies, scalar field loads, numeric `//` defaults
and a final expression or return. It retains numeric text evidence for
`'003'` without inferring an integer from a string. Division and exponentiation
retain a numeric result. It counts absent keys only when it knows the
literal's complete key set. An open view can hide a key.

For an annotated reader, a stored record with required `units` can supply
an optional `units` field. A reader can also accept a known omission.
This check applies to a verified direct read only. A function that writes
through an alias, passes the reference onward or returns it keeps the
usual mutable storage rules. A purity annotation alone is insufficient.
Copying a reference shares the known keys. Rebinding the copy severs that
link. Writes can invalidate the facts for every remaining alias.

The analysis is bounded to straight-line, single-record calculations.
Computed keys, control flow in the reader, recursive calls, argument spreads,
and opaque helpers can prevent specialization. Normal checking still runs.

## Comparison with PSC

[24 small programs](../../tools/bench/record_reads.pl) run first under
Perl 5.40.1 with strict and warnings. The harness verifies expected output
and empty stderr for 13 controls, and a numeric or uninitialized-value
warning for 11 others. It counts a program once even when both the write
and the later use have a diagnostic. One warning case is a scalar control.
These examples target the changed rules and cannot estimate general accuracy.

| Analyzer | Record warning cases flagged (10) | Scalar control flagged (1) | Clean cases flagged (13) |
| --- | ---: | ---: | ---: |
| [PSC 1.0.0-rc78](https://github.com/perigrin/pvm/releases/tag/v1.0.0-rc78), default | 0 | 0 | 0 |
| PSC with strict checking and three warning flags | 0 | 1 | 0 |
| Kataron 61084e8, strict | 1 | 1 | 0 |
| Kataron with record reads, strict | 8 | 1 | 0 |

Both checkers missed the computed key `lc "CENTS"` and the reader with an
early return on an undefined field. PSC's additional scalar finding was
`lossy-coercion`. Kataron already flagged a bad alias write. It now also
flags the numeric use through the original reference.

### Existing CPAN cases

The [project corpus](../../tools/bench/corpus/projects.json) provides a
separate check on 32 single edits across 11 pinned distributions. The
ordinary Perl results still match the repository's pre-existing expectations.
Kataron identified 13 edits with errors and another five with conversion
hints. Fourteen edits had neither. With a typed boundary the existing tests
identify all 32. The corpus was built to test those specific contracts.

[PSC replay](../../tools/bench/psc_projects.pl) reported new warnings or
errors for six of the same 32 edits with the extra flags. For example,
changing `return $out` to `return [$out]` in rainbarf produced four PSC
warnings where the result was converted to text. Kataron missed that
edit without a declared return type. This is a useful case for improving
cross-call text conversion checks.

The CPAN counts have different criteria. Kataron checks the included project
and verifies expected positions and messages. PSC starts from each changed
file, includes the extracted lib and system Perl directories, and counts
new warning or error lines in project files after subtracting the baseline.
It excludes informational messages. Differences in module resolution and
baseline errors affect the results. These are observations on seeded edits,
not runtime warning counts or a general ranking.

## Reproduction

Build a separate Kataron executable from 61084e8 first. From the repository
root, provide its absolute path in BEFORE and the PSC executable in PSC.
The CPAN commands fetch checksum-pinned sources on a cold cache. They never
run the upstream code.

```sh
cargo build --locked --bin kataron
perl tools/bench/record_reads.pl "$PSC" "$BEFORE" target/debug/kataron
perl tools/bin/kataron-dev projects --binary target/debug/kataron
perl tools/bench/psc_projects.pl "$PSC"
```

PSC uses `check` with defaults and again with `--strict --warn-lossy-coercion
--warn-possible-mismatch --warn-possible-undef` for the small programs.
Both Kataron binaries use `check --strict` there. The Rust dispatch tests
check inferred result types separately.
