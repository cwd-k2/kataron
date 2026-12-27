# Sqitch whole-application trial

The medium application milestone remains open. [Sqitch at b08e5c8](https://github.com/sqitchers/sqitch/tree/b08e5c8a773ee4ab5ea4ab7cf6f7a16c55d6994e) was a fresh upstream checkout. The 53 modules in lib contain 25,650 physical lines, approximately 13,261 excluding blank lines, standalone comments, POD and everything from a data or end marker. No fixtures, generated scale clients or test files enter the count. The executable bin/sqitch is a single entry point with several command modules. That does not meet the multiple-entry requirement.

## Method

Keep the upstream checkout outside Kataron. Run the upstream tests in a separate environment with the application dependencies, SQLite and its driver available. The analyzer itself only reads source files. The measurement used Linux, system Perl 5.40.1 for Sqitch and a release build for analysis.

```sh
git clone https://github.com/sqitchers/sqitch ../sqitch
git -C ../sqitch checkout --detach b08e5c8a773ee4ab5ea4ab7cf6f7a16c55d6994e
(cd ../sqitch && LIVE_SQLITE_REQUIRED=true prove -lrv t)
cargo build --locked --release --bin kataron --example bench_project
target/release/examples/bench_project ../sqitch/lib/App/Sqitch/Command.pm \
    'has sqitch =>' 'has owner =>' ../sqitch/lib ../sqitch/bin/sqitch
target/release/kataron check --strict --types --json --no-project-rules \
    ../sqitch/lib ../sqitch/bin/sqitch > /tmp/sqitch-strict.json
```

## Results

| Strict diagnostics | Before this trial | After |
| --- | ---: | ---: |
| MissingMethod | 48 | 0 |
| TypeMismatch | 36 | 27 |
| UnknownField | 17 | 17 |
| Syntax | 1 | 0 |
| Unchecked | 2,215 | 2,216 |
| Total, exit status 1 | 2,317 | 2,260 |

All 54 files reached a fixed point. Of 3,326 reported types, 2,693 contain Any or Unchecked in the rendered type. This count includes internal symbols. There is no clean public surface. Parsing the postfix unless after an imported try and catch pair in Engine.pm exposed two further unverified uses, a receiver requirement and a call to comment. The intermediate result at 712577c had 2,214 unchecked sites and one syntax error. External calls, dynamic dispatch and hash construction still need work.

The before measurement used efcce06. Required method lookup now distinguishes a literal generated name from an inferred result contract. A custom validator can hide a type while leaving the reader name known. An opaque method blocks fallback to an inherited signature. Removal from an undefined writable array reference can vivify its storage and return undef. A fixed Undef contract still rejects the write. The regression cases in `tests/language/packages/roles.rs` and `tests/inference/perl_inference/mutation.rs` use independent examples.

Renaming the shared sqitch accessor in memory produced five new MissingMethod diagnostics, with all other counts stable. Restoring it removed those five. The benchmark compares every report with a fresh solve for the first broken and repaired revisions. It times 20 alternating edits, excluding the oracle from edit time. An early run before the parser change took 855.8 ms cold, p95 857.2 ms, 40 files rechecked per edit and peak RSS 64,592 KiB including the oracle. The final parser run measured 1,918 ms cold, p95 884 ms for the same 40 files and 64,572 KiB peak under concurrent test load. The shared edit remains expensive.

The application suite passed 7,896 tests in 52 files in 23 s on a verbose rerun. The first run had an SQLite unique constraint failure on the event change and commit time. No source was changed between attempts. External database services were not provisioned. Twenty fresh invocations of `perl -CAS -Ilib bin/sqitch help` with captured output measured a median of 258 ms, p95 524 ms and maximum child RSS 33,008 KiB. This measures command startup, not database throughput. Timings here and in the [structural review](../reviews/construction.md) are single-host observations with concurrent test activity.

Depot remains the independently checked multi-entry application. Its 1,795 handwritten lines fall below the size threshold. Its strict result cannot be combined with the line count of Sqitch.

## SQLite and shared edits

With `LIVE_SQLITE_REQUIRED=true`, the same 52 files passed all 7,896 tests locally. In a separate scratch project, a migration created a products table. Its verify script selected a missing column in the negative case. The command exited 2 and succeeded after repairing the query. Each of 20 measured cycles deployed the change to a local SQLite database, verified it and reverted it. The driver checked table presence after deploy and absence after revert.

| Operation | Median, ms | p95, ms |
| --- | ---: | ---: |
| Deploy | 339 | 402 |
| Verify | 328 | 460 |
| Revert | 339 | 375 |
| Cycle | 1,030 | 1,240 |

Maximum child RSS was 52,824 KiB. These are end-to-end command measurements with process startup. They cover only the local database.

A separate repeat of the shared edit experiment measured 734 ms cold and 959 ms edit p95. It rechecked 40 files and peaked at 64,512 KiB. Five extra diagnostics appeared on the broken revision and disappeared on repair. This measures agreement with full analysis while the original 2,260 findings remain.

## Reproducing the local gate

With an existing Git checkout containing the pinned commit, run `perl tools/bin/kataron-dev sqitch --source ../sqitch`. The local command requires the dependencies listed by upstream for runtime and tests, SQLite, DBD::SQLite, XML::Tiny and YAML::Tiny. Run it only with a trusted checkout. It exports a temporary tree and runs upstream Perl independently of the analyzer. The strict report stays under the Cargo target directory. The temporary source paths in that report expire at process exit.

## Historical CI evidence

The [acceptance run](https://github.com/cwd-k2/kataron/actions/runs/52014408993) executed both jobs on the dedicated branch. The application job passed 7,896 tests in 52 files in 20 seconds. The static job reproduced 27 mismatches, 17 unknown fields and 2,216 unchecked sites. The shared edit added five missing methods and repair restored the initial result. The fresh comparisons passed with 40 files rechecked per edit, 897 ms cold and 699 ms edit p95. Strict checking exited 1, leaving the workflow red and the report available as an artifact.

## Local inference and interface comparison

The same pinned sources were checked with project rules disabled. For the last row, append `ext/lib/Locale/TextDomain.pt` to the strict command above. This adds one declaration file. No Sqitch source, acceptance threshold or diagnostic filter changed.

| Inputs | TypeMismatch | UnknownField | Unchecked | Types with Any or Unchecked / all |
| --- | ---: | ---: | ---: | ---: |
| Previous plain source | 27 | 17 | 2,216 | 2,693 / 3,326 |
| Plain source at b127ae5 | 16 | 0 | 2,216 | 2,693 / 3,326 |
| Localization at b127ae5 | 19 | 0 | 2,116 | 2,629 / 3,336 |

All three strict runs exited 1. Restoring the comma tail after imported unary calls recovered missing hash fields. Conditional array removal, undefined counters and numeric return evidence account for the other eleven changes. The remaining sixteen arithmetic sites include nullable file ages, database versions, split fields and a hash lookup. The optional profile exposes two reference arguments to interpolation and a Num passed to an Int count. Its coverage remains limited to the supported value types.

In the local gate the shared edit introduced five missing methods, repair restored the baseline and both snapshots agreed with fresh analysis. Cold analysis took 855 ms, edit p95 was 868 ms, each edit checked 40 files and peak RSS was 64,492 KiB. A [separate timing run](../reviews/local.md#local-release-measurements) illustrates host variation.

The previous application suite failed in t/sqlite.t. The repeat deploy at t/lib/DBIEngineTest.pm line 1780 hit the SQLite unique key on events.change_id and events.committed_at. The same failure occurred in the pristine checkout running prove without Kataron. The timestamp has millisecond resolution and repeated inserts for one change can collide. The harness counted 7,896 tests in 52 files but the SQLite process exited 255 without a final plan. Earlier successful runs do not clear this failure. The runner retains the strict JSON and reports failure. External database servers were unavailable.

## Boundary comparison after loop analysis

On 2026-12-27 the pinned application passed 7,896 tests in 52 files in 24 seconds, including the required SQLite tests. This observation leaves the previous timestamp collision unexplained by any change to Sqitch. The local acceptance command still exited 1 at the strict gate.

The baseline at b127ae5 was rerun on the same checkout. Five formerly unverified loop transfers resolved in Target.pm and Plan.pm. The set of diagnostics on plain source otherwise stayed identical. Each row below adds only the named declarations to the unmodified 54 inputs, with project rules disabled.

| Additional declarations | TypeMismatch | Unchecked | Types containing Any or Unchecked / all |
| --- | ---: | ---: | ---: |
| None | 16 | 2,211 | 2,693 / 3,326 |
| Locale | 19 | 2,111 | 2,629 / 3,336 |
| Paths | 19 | 2,173 | 2,672 / 3,341 |
| Both | 30 | 2,066 | 2,607 / 3,351 |

Use `ext/lib/Locale/TextDomain.pt` for Locale. For Paths append `ext/lib/Path/Class.pt ext/lib/Path/Class/Dir.pt ext/lib/Path/Class/File.pt`. Counts include internal symbols and declarations. Path arguments inferred as possibly undefined in Config.pm and oracle.pm need investigation. Five additional __x calls pass path objects when both libraries have declarations. The localization profile only describes scalar interpolation. These findings include limits of the declarations and cannot all be classified as application defects. Implicit string conversion and the effects it may invoke remain open.

The shared edit added five MissingMethod diagnostics. Repair restored the original report, with cold comparisons on both revisions. The release run measured 957.8 ms cold, 917.9 ms p95 for 20 edits, 40 files rechecked and 65,784 KiB process peak including the oracle. All files converged. The strict and multiple-entry criteria remain open.

## Conversion and list context

The next run used the same pinned checkout and four profiles as 3c6d71e. No application file or diagnostic policy changed. The [structural review](../reviews/interpolation.md) includes independent examples and the implemented data flow.

| Additional declarations | TypeMismatch | Unchecked | Types containing Any or Unchecked / all |
| --- | ---: | ---: | ---: |
| None | 15 | 2,224 | 2,710 / 3,326 |
| Locale | 16 | 2,101 | 2,702 / 3,336 |
| Paths | 16 | 2,186 | 2,689 / 3,341 |
| Both | 17 | 2,055 | 2,680 / 3,351 |

The plain run lost one incorrect arithmetic mismatch at mysql.pm line 117. A list-valued conditional now preserves the version slot. Eight diagnostics about dereferencing a definitely undefined result disappeared. Nineteen array removals and two method calls now lack evidence. In particular, a variable prefix before two trailing values in Command.pm line 312 can change the position of an array reference. A caller cannot assume a missing element and then rely on autovivification. A complete solution needs to relate named inputs to list cardinality and preserve the fixed suffix.

With both profiles the mismatches fell from 30 to 17. The unknown-containing type count grew by 73. An interpolation requirement forwarded through an open input no longer gives that parameter a scalar storage type. The measured type count includes internal declarations. The remaining mismatches include version components from split without numeric or length evidence, a nullable hash read, a file age, a count and an environment read after a stateful call. No rule assumes version-shaped text or process state stability.

The first full application run failed in t/sqlite.t. Running the single test directly with LIVE_SQLITE_REQUIRED=true and prove on the clean upstream checkout also failed at the events.change_id and events.committed_at unique constraint. Both failures are retained here. No sleeps or changes to Sqitch or its tests were introduced.

After the role composition refactor the full suite hit the same constraint at DBIEngineTest.pm line 1780. The runner counted 7,896 tests in 52 files in 21 seconds and exited 25. The SQLite process exited 255 without a final plan. This is a failed application run. The separate strict checks also failed in all four profiles.

The final release measurement took 766.0 ms cold. All 54 inputs converged. Changing the shared attribute introduced five MissingMethod diagnostics and repair restored the baseline. Both reports agreed with cold analysis. Across 20 edits, p95 was 1,196.8 ms with 40 files rechecked per edit. Peak RSS including the fresh comparisons was 65,884 KiB. The edit latency exceeds the cold measurement and remains a performance issue.

## Input-dependent list positions

The pinned checkout and flags above were reused after the [cardinality review](../reviews/cardinality.md). All four strict runs failed. No diagnostics were filtered.

| Additional declarations | TypeMismatch | Unchecked | Types containing Any or Unchecked / all |
| --- | ---: | ---: | ---: |
| None | 15 | 2,216 | 2,711 / 3,326 |
| Locale | 16 | 2,093 | 2,703 / 3,336 |
| Paths | 16 | 2,178 | 2,690 / 3,341 |
| Both | 17 | 2,047 | 2,681 / 3,351 |

The plain run recovered an array reference for the targets variable in 14 callers, including check.pm and checkout.pm. Their calls omit the optional names array or supply a literal length. The return suffix begins after that many names. The element type of the targets remains unchecked. The number of unchecked diagnostics dropped by eight in each profile while one additional reported type contains an unknown component. The count includes internal symbols. Neither figure establishes that all public types are known.

The upstream application passed 7,896 tests in 52 files in 26 seconds and again in 23 seconds including the required SQLite cases. The acceptance command still failed at the strict gate. Renaming the shared attribute added five MissingMethod diagnostics and repair restored the original diagnostics. To exercise the full oracle at every step, set `KATARON_BENCH_PAIRED=1` when invoking bench_project above.

The [paired results](../reviews/cardinality.md#local-verification) compare 60 updates against independent snapshots on this project. All 54 inputs converged in the baseline state. Every edit and repair reached 23 files and matched the fresh report. The broad shared type case in Depot remains a separate performance limitation.

## Ordered list and alias retest

The [adoption review](../reviews/adoption.md#editing-measurements) repeats the paired trial after adding per-arm list slots, iterator writes and direct forwarding. All four strict profiles reproduced the counts in the table above. All 15 plain mismatches were numeric operands with a possible undef. Thirteen also included strings. The additional declarations still expose two more mismatches. The new examples improve positional precision but do not move this application's acceptance counts.

With the SQLite command on PATH the application suite passed 7,896 tests in 52 files before the final per-arm refinement. Both subsequent runs on pristine archives terminated in t/sqlite.t at DBIEngineTest.pm line 1780. Running `LIVE_SQLITE_REQUIRED=true prove -lv t/sqlite.t` directly in the pinned checkout without Kataron reproduced the unique key failure on events.change_id and events.committed_at. The schema defaults committed_at to CURRENT_TIMESTAMP and the test reverts and redeploys the same changes. No delay or change to the upstream code was introduced. These failures and the strict failure are independent. Neither gate is counted as passing.

## Typing one application module

With the same pinned checkout and dependencies as above, run the following from Kataron. The command exports a private copy, builds the release checker locally and runs the application tests explicitly. Run it only with trusted application code. The checker reads the sources without executing them.

```sh
perl tools/bin/kataron-dev sqitch-adoption --source ../sqitch
```

The [design review](../reviews/gradual.md) explains the general checker changes. The application contract is in `tools/bench/sqitch/LineList.pt`. Every stage includes all 53 library modules and the executable, with a 55th input when the interface is present. The initial run had 15 type mismatches and 2,224 unchecked findings. This is eight more unchecked findings on balance than the previous plain run. Last-index reads through unresolved references now create an explicit obligation.

| Edit | Blocking findings under the selected policy | Unchecked across the project |
|---|---:|---:|
| Only count, original Perl | 0 | 2,224 |
| Full interface, original Perl | 1 | 2,221 |
| Guard alone, exact positions | 110 | 2,224 |
| Guard alone, moved statements | 3 | 2,224 |
| Reviewed guard, new and count | 0 | 2,224 |
| Add items, item_at and index_of | 0 | 2,223 |
| Add append and insert_at, check both files strictly | 0 | 2,220 |

The original untyped Plan.pm reader passed a dynamic list to the constructor. The trial checks that this fails, then validates every element with the native isa operator before passing it on. The lazy reader also rejects a bad entry at runtime. Adding seven lines shifted later diagnostics. The new comparison recognized 107 unchanged occurrences. The three findings inside the edited declaration concerned has, the LineList bareword and the _plan method. The runner checks those against the original before capturing the reviewed reference. The three subsequent contract stages all use that same reference.

The selected module and interface have no diagnostics. The seven public method types contain no Any or unknown components. Full inference converged. Outside the selection, 15 type mismatches and 2,220 unchecked findings remain. A deliberate string in the caller added one mismatch and reopened the three diagnostics in the edited declaration. A broken count return produced one mismatch. Repair reproduced the entire JSON report.

The two original test files t/linelist.t and t/plan.t passed 837 tests at each of five checkpoints, including after repair. The full application run on the guarded export failed in t/sqlite.t after 7,896 tests across 52 files. Running the SQLite test alone in the untouched upstream checkout reproduced the same unique constraint failure at DBIEngineTest.pm line 1780. This remains a failed whole-application trial.

For the paired benchmark, the same guarded reader and complete interface were present on disk. Change the count body from `scalar @{ shift->{list} }` to a string and back. In a local release run the cold snapshot took 610.3 ms. All 20 alternating edits and repairs rechecked one of 55 files and matched each file's independent fresh report. Incremental median and p95 were 44.0 and 61.1 ms. Fresh median and p95 were 509.0 and 802.2 ms. Peak RSS was 67,512 KiB including the comparisons. The interface kept the public result stable. This measurement does not cover a public signature or shared dependency change.

Changing the public count result in the interface between Int and Str instead reached seven files on each of 20 edits. Every report matched the corresponding fresh snapshot. The mismatch count rose from 15 to 16 and returned to 15. Cold time was 566.3 ms, incremental median and p95 were 112.3 and 236.9 ms, fresh median and p95 were 497.3 and 739.8 ms, and peak RSS was 67,648 KiB. Both runs used `KATARON_BENCH_PAIRED=1`. Timed fresh comparisons reparse the changed document and reuse the other parsed inputs.
