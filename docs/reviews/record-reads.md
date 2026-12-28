# Record reads in ordinary Perl

Consider a function with no annotations.

```perl
sub total {
    my ($order) = @_;
    my $cents = $order->{cents};
    return $cents * ($order->{units} // 1);
}
my $r = +{ cents => 250 };
my $copy = $r;
my $a = total($copy);                         # Int
my $b = total(+{ cents => 250, units => 1.5 }); # Num
my $c = total(+{ cents => 250, units => 0 });   # Int, zero stays zero
my $d = total(+{ price => 250 });               # MissingField: cents
my $e = total(+{ cents => 250, units => 'x' }); # TypeMismatch: units
```

## What travels across the call

The body summary records the source argument, field keys, numeric defaults
and whether the arithmetic preserves integers. A key can also be another
positional argument when the caller supplies a literal string or a lexical whose text is known. Each call uses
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

## Guarded returns

```perl
sub price {
    my ($r) = @_;
    return undef unless defined $r->{cents};
    return $r->{cents} * 2;
}
my $order = +{cents => 0};
my $copy = $order;
my $first = price($order);  # Int, including zero
delete $copy->{cents};
my $later = price($order);  # Undef
```

A lookup has two independent pieces of evidence. The key may be absent,
and its present values have a type. A read of an absent key yields
`undef`. The two predicates distinguish different subsets of these states.

| State | exists | defined | Arithmetic after returning unless defined |
| --- | --- | --- | --- |
| Missing | false | false | Unreachable |
| Present, undef | true | false | Unreachable |
| Present, 0 | true | true | Integer result |
| Present, 'bad' | true | true | Numeric mismatch |

For each guard, split the remaining states of that key. Include the type
of the early return only if its side is possible. Continue with the other
side. If it is empty, stop before checking the final arithmetic. Repeated
guards intersect their conditions on the same key. A guard on another key
can prevent reaching the read but cannot narrow the value being read.
A missing key has no possible present value, represented by an optional
`Never` field. Assigning `undef` instead leaves a required `Undef` field.

The reader summary accepts numeric or undef exits in statement modifiers,
single-return blocks, and a final conditional with a constant arm.
The surviving expression can return a field directly or perform arithmetic.
A write, recursion, an opaque helper, multiple record sources, argument
expansion or an unresolved key can prevent specialization. The regular
checker still runs. A named open row supplies facts for its named fields
only. A key hidden by a view cannot be assumed absent.

### Design references and verification

- PSC's [branch analysis](https://github.com/perigrin/pvm/blob/v1.0.0-rc78/internal/infer/node_flow.go)
  and [coercion rules](https://github.com/perigrin/pvm/blob/v1.0.0-rc78/internal/types/coercion.go)
  informed the separation of reachability from observations of Perl conversions.
- [TypeScript control flow](https://www.typescriptlang.org/docs/handbook/2/narrowing.html#control-flow-analysis)
  and [Typed Racket occurrence typing](https://docs.racket-lang.org/ts-guide/occurrence-typing.html)
  illustrate early exits and predicate-specific facts about a particular value.
- [Lean's dependent conditional](https://lean-lang.org/doc/api/Init/Prelude.html#dite)
  illustrates how a condition or its negation is available to its own branch.
  Here the facts are scoped to one call. They cannot authorize runtime check removal.

The [finite model test](https://github.com/cwd-k2/kataron/blob/main/src/analysis/src/check/flow/records.rs)
enumerates the 16 subsets of missing, undef, integer and text, for both
predicates. It compares the abstract split and branch reachability with
filtering concrete states first. This covers that finite domain only.
The checker has no Lean dependency. The separate proof below concerns a
field update under explicit hypotheses.

## References after a branch

```perl
sub twice { my $r=shift; return 0 unless defined $r->{n}; $r->{n} * 2 }
my $r = +{n => 'bad'};
my $s = $r;
if (@ARGV) { $s = +{n => 5} }
my $copy = $s;
$copy->{n} = 4;
my $a = twice($s);  # Int
my $b = twice($r);  # TypeMismatch on Int | Str
```

With no arguments both calls return 8. With an argument the second call
multiplies 'bad' by 2. The old checker replaced both values with Int.
It had used overlapping origins as evidence that a write was certain.

The flow analysis now keeps two facts. At a join it takes the union of
possible origins and retains a reference identity only when all live
edges agree. A direct copy of a joined reference shares its target even
when that target varies between runs. For a choice between two scalar
references the result can point to either input. The decision for a
literal key is local to each observed binding.

| Relationship to the writer | Assignment | `delete` |
| --- | --- | --- |
| Writer or proven same target | Present with new value | Missing |
| Possible overlap | Old possibilities plus new value | Old possibilities plus missing |
| Disjoint known origins | Unchanged | Unchanged |

For a tracked nested write, update each root from its own fields.
Unrelated sibling fields keep their types. A simple assignment to a
local inferred field can replace its initial type. For a declared
record, every possible declared field contract must accept a direct
write. Deletion fails if any of those contracts requires the key.
A present `undef` is different from a [deleted key](https://perldoc.perl.org/functions/delete).

PSC's [ifChain](https://github.com/perigrin/pvm/blob/v1.0.0-rc78/internal/infer/node_flow.go)
illustrates the importance of joining the implicit unchanged edge.
The distinction between possible and certain overlap follows the
[LLVM alias analysis vocabulary](https://llvm.org/docs/AliasAnalysis.html).
[Typed Racket](https://docs.racket-lang.org/ts-guide/occurrence-typing.html)
restricts refinements around mutation. Here only facts that hold after
both the changed and unchanged outcomes can survive a possible write.

### Scope of verification

[RecordWrite.lean](https://github.com/cwd-k2/kataron/blob/main/tests/proofs/RecordWrite.lean) checks the single-key transfer and the alias conditions it needs. A field join denotes exactly the union of possibilities. A definite write replaces the value, while a possible write keeps the old alternative. Absence is separate from a present `undef`.

In the path model, a path names a reference and a concrete location determines its contents. The abstract state has a graph of possible copies and a label for each path whose identity is known. `Covers` requires equal locations to be reachable through graph edges and equal nonempty labels to denote equal locations. Initially the tracked paths have distinct locations and labels.

- `copy_sound` redirects a destination prefix to a source. Each path either stays unchanged or takes one edge with its suffix intact. A new alias therefore has a route through the old graph. The labels follow the same redirection.
- `merge_sound` takes the union of edges and keeps a witness only on agreement. `caught_prefix_sound` includes the state after any executed prefix, including a throw before a later repair.
- `loop_sound` requires entry coverage and a head that includes the result of every allowed back edge. The inclusion test compares links and witnesses without consulting concrete locations. Induction on the number of completed trips covers every finite exit. `loop_then_catch` combines this with an exceptional prefix.
- `path_write_sound` uses these invariants to supply both alias premises of `write_sound` for arbitrary old and written values, including deletion.

Run with Lean 4.12.0 from the repository root.

```sh
lean tests/proofs/RecordWrite.lean
cargo test --locked --test flow_precision
```

The [Rust transfer test](https://github.com/cwd-k2/kataron/blob/main/src/analysis/src/check/flow/records.rs) checks 120 finite cases. The [generated Perl comparison](../audit/guarded-returns.md#shared-paths-and-loop-entries) checks observable contents. The proof works on selected paths of reference copies, with leaf writes handled separately. It assumes unique containing slots for a prefix replacement, known keys, and a complete set of back edges. It does not prove that lowering arbitrary Perl computes this set, that a loop terminates, or that the Rust implementation refines the model. Tied storage and untracked reference producers are excluded.

The checker follows possible links conservatively. An old link can survive a subsequent replacement and cause a wider result. Loop previews do not recursively start more previews. A record head still changing after 16 passes or a traversal requiring more than 256 destinations produces `Unchecked`. Neither a partial result nor this model authorizes eliding a runtime check.

## Comparison with PSC

The first [38 programs](https://github.com/cwd-k2/kataron/blob/main/tools/bench/record_reads.pl) run under
Perl 5.40.1 with strict and warnings. The harness verifies expected output
and empty stderr for 21 controls, and a numeric or uninitialized-value
warning for 17 others. It counts a program once even when both the write
and the later use have a diagnostic. One warning case is a scalar control.
These examples target the changed rules and cannot estimate general accuracy.

| Analyzer | Original warning cases (11) | Additional warning cases (6) | Clean cases flagged (21) |
| --- | ---: | ---: | ---: |
| [PSC 1.0.0-rc78](https://github.com/perigrin/pvm/releases/tag/v1.0.0-rc78), default | 0 | 0 | 0 |
| PSC with strict checking and three warning flags | 1 | 0 | 0 |
| Kataron 57fe21c, strict | 9 | 1 | 0 |
| Kataron with guarded reads, strict | 10 | 6 | 0 |

Both checkers missed the computed key `lc "CENTS"`. PSC's additional
scalar finding was `lossy-coercion`. Kataron now catches the text
operand behind the early return while accepting an absent key.
The original 24 programs are the first 24 entries in the harness.

### Conditional writes

The last 12 programs run twice under Perl 5.40.1, with and without an
argument. A program counts as a warning case if either path warns. We
then check the same source once per analyzer configuration. The six
clean programs include `defined` after assigning `undef`. The previous
build rejected that assignment even though the guarded read was safe.

| Analyzer | Flagged among 6 warning cases | Flagged among 6 clean cases |
| --- | ---: | ---: |
| PSC 1.0.0-rc78, defaults | 0 | 0 |
| PSC with strict checking and three warning flags | 0 | 0 |
| Kataron 69f0646, strict | 3 | 1 |
| Kataron with conditional writes, strict | 6 | 0 |

In the three previously flagged cases, the diagnostic moved from the
local store to the unsafe arithmetic use. Across all 50 examples the
updated checker flags 22 of 23 warning cases and none of the 27 clean
ones. The unresolved computed key remains the sole miss.

### Existing CPAN cases

The [project corpus](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/projects.json) supplies
32 individual edits across 11 pinned distributions. On ordinary Perl,
Kataron identified 13 edits with errors and seven more with conversion
hints. Twelve edits had neither. The previous version reported 13 errors
and five additional edits with hints. With a typed boundary the existing
tests identify all 32. The corpus was built to test those specific contracts.

[PSC replay](https://github.com/cwd-k2/kataron/blob/main/tools/bench/psc_projects.pl) reported new warnings or
errors for six of the same 32 edits with the extra flags. Changing
`return $out` to `return [$out]` in rainbarf produced four PSC warnings.
Kataron now reports the same four conversions at lines 510, 529, 531
and 533 plus the call using `map` at line 116. The App-CLI mutation
produces hints at Command.pm line 191 and Command/Help.pm line 71.
The runner checks each consumer file, location, message and multiplicity.

The CPAN counts have different criteria. Kataron checks the included project
and verifies expected positions and messages. PSC starts from each changed
file, includes the extracted lib and system Perl directories, and counts
new warning or error lines in project files after subtracting the baseline.
It excludes informational messages. Differences in module resolution and
baseline errors affect the results. These are observations on seeded edits,
not runtime warning counts or a general ranking.

## Reproduction

Use 69f0646 for the conditional write comparison or 57fe21c for the original comparison. From the repository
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
