# B2 · Small Perl applications

## Protocol

The comparison starts at [a937eac](https://github.com/cwd-k2/kataron/commit/a937eacd19ceb82d80a304722bb409420b863add). Use the revision introducing this page for the second build. Run from the checkout with the default LSP feature.

```sh
cargo build --locked --release
perl tools/bin/kataron-dev projects --baseline /path/to/a937eac/kataron
kataron check --no-project-rules --strict --types tests/fixtures/daily example/daily
```

Omit `--baseline` for the regression test. Supply `--archives DIR` for offline use. The [manifest](https://github.com/cwd-k2/kataron/blob/main/tools/bench/corpus/projects.json) pins the MetaCPAN archive paths and SHA-256 digests, the entry points, the boundary replacements and the expected findings. Each project is checked in isolation with all its `lib/**/*.pm` files and the named executable. No upstream code runs. No optional interfaces, project rules or generated stubs participate.

The five distributions were outside the previous script and library sets. We fixed the release list before examining diagnostics and reserved HTTPThis and Pod-Markdown until the first corrections had passed the daily tests. The first build tested on those two still reported the optional configuration read in HTTPThis. That finding informed a subsequent change. Boundaries and mutations were designed after reading each project. All five are now regression cases. Assessing accuracy on new projects requires fresh inputs.

## Paired results

Each typed copy changes one routine header and its argument unpacking. The rest of the application stays in ordinary Perl. Both versions have the same hard diagnostics. The columns for hints count `Unchecked` diagnostics, including calls to unmodeled libraries.

| Release | Files | Boundary | Errors before | Errors now | Plain hints | Typed hints |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| App-FatPacker 0.010008 | 3 | `stripspace` | 5 | 4 | 26 | 26 |
| App-Nopaste 1.013 | 15 | `canonicalize_chan` | 2 | 0 | 58 | 59 |
| App-pmuninstall 0.33 | 2 | `install_base_perl_path` | 3 | 1 | 32 | 32 |
| App-HTTPThis 1.0.1 | 2 | `_server_ready` | 1 | 0 | 20 | 20 |
| Pod-Markdown 3.400 | 3 | `_indent_verbatim` | 0 | 0 | 42 | 42 |

The original checker reported 178 plain hints and 184 typed hints. The extra typed hint that remains in Nopaste concerns the unvalidated channel read from an argument hash. The guard narrows the local copy to `Str`. A partially typed signature keeps method requirements for the other parameters, including the form lookup chain. The receiving client still needs evidence for those methods.

## Reviewed changes

* FatPacker passes a possibly undefined current directory as a base to `rel2abs`. The optional base accepts that value. The destination path still requires a path component. The parameter forwarded to that base now also admits `Undef`. Both heredoc-producing routines infer `Str` in ordinary Perl. A command heredoc instead has an IO effect and different scalar and list results.
* Nopaste populates a cache in a nonempty literal word loop or returns an empty hash. Command output is nullable in scalar context. The successful branch stores strings. The resulting cache can be empty and individual keys can be absent. Returning an array on one path still fails at both host and token reads.
* In pmuninstall, `canonpath` preserves an undefined input. The same correction clears a finding in Mojo::File in the separate library audit. The imported call `decode_json +EXPR` passes its operand to the decoder. The [bundled prototype](../reference/extensions.md#standard-library-calls) assumes JSON::PP 4.19. The 4.16 decoder can instead evaluate the producer in list context. The old numeric and indexing errors disappeared. The new input diagnostic describes a potential read failure. Dynamic JSON yields `Unchecked` with an explicit shape hint. A literal JSON object exposes its actual fields.
* HTTPThis probes an optional attribute on a freshly blessed hash with a fallback. The local configuration path now has type `Str | Undef`. A direct miss, a plain record typo or an incompatible declared field still fails. The callback annotation describes its input record. Declaring a single scalar result would conflict with its empty returns in list context. The port copied from the record infers `Int`.
* Pod-Markdown retains `Int` for the smallest indentation. The boundary specifies text input and output while leaving the receiver open.

The remaining five findings describe risks or contract violations. We did not run the applications to reproduce crashes. Two uses of `catdir` assume that obtaining the working directory succeeded. Two calls to `catpath` omit the filename, which produces uninitialized-value warnings in File::Spec::Unix under global `-w`. Lexical warnings in the caller alone did not trigger those warnings. A file read can fail before JSON decoding even if opening the file succeeded. The repair controls check the directory and read results and supply empty filenames. All five findings clear in the corrected copies. A dynamic path slice and the contents of an external JSON file still require evidence.

## Defects and editor checks

The runner mutates actual calls and bodies one edit at a time. It checks the file, line, column, code and message prefix against the difference from the unmodified report. A pre-existing error, an unrelated failure or a hint cannot satisfy a seed. The JSON mutation replaces the nullable read with a known object lacking the requested field, so the input warning must disappear and the field error must appear at its use.

| Defect | Ordinary Perl | One boundary per project |
| --- | --- | --- |
| Invalid path base, wrong cache shape, missing JSON key, absent required attribute, arithmetic on a reference | All five | All five |
| Invalid caller argument | pmuninstall | All five |
| Wrong return value or misspelled callback field | pmuninstall at the consuming call | All five at the boundary or field |

Eight defects have no decisive signal in the ordinary versions. For example, a routine that accepts and returns an unconstrained scalar can pass an array reference through without contradicting an inferred contract. The benchmark records those misses. The typed cases require rejection of every seed.

For each application the runner replays the same changes as unsaved buffers over the original files in one live language server. It compares all open documents with the CLI after every change, including repairs and removing the annotation. It checks document versions, messages, codes, severities and ranges. The frozen inputs also carry individual declaration checks, so reducing a diagnostic count by losing a type is observable.

## Cross-checks outside this set

The earlier library and script suites remain independent of these five projects. Rechecking them exposed several interactions.

* An immediately tested successful child status narrows scalar command output in git-cvsimport. A later command can replace `$?`, so an intervening statement prevents this inference.
* A nested store through a computed key in DBIx::Class can introduce a field in one member of a hash. The checker retains the existing shape and the new one. It does not require that field on every member. Previously, passing a field from a populated hash to a method could incorrectly stop analysis of subsequent statements. The SQL translator now reports two previously unreachable calls for which it lacks evidence. A reduced test requires a type error after such a read.
* Nested writes through aliases preserve the class of a blessed reference. Optional field reads retain guard and interface evidence, including the hub class in Test::Builder.
* DBI conditionally imports platform functions or installs them through typeglobs. The analyzer cannot establish the return type of this adapter. Canonicalization preserves that uncertainty. It must neither guarantee a string nor invent evidence that the adapter returned an undefined value. A known nullable input still gives a nullable result, and passing that result to a required path parameter still fails.

The remaining uncertainty in the DBI case is visible to callers. The checker does not execute platform selection or infer a portable contract from the non-VMS branch alone.

## Second application review

The second comparison starts at [ec6a4e8](https://github.com/cwd-k2/kataron/commit/ec6a4e8773fe61ff9343e56104285b6c28ecd845). Build the revision introducing this section and run `perl tools/bin/kataron-dev projects --binary target/release/kataron --baseline /path/to/ec6a4e8/kataron`. The original five cases remain in the same manifest. The table below covers only the new inputs.

We chose the three releases before reading diagnostics. App-CSV and App-pmdeps were examined first. App-rainbarf was examined after the initial iteration fix and motivated additional changes. We designed the contracts and defects after reading the sources. All three are now regression cases. Neither the annotations nor the defect locations were chosen blind.

| Release | Checked boundary | Plain errors before | Typed errors before | Errors now in each mode | Defects caught, plain | Defects caught, typed |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| App-CSV 0.08 | `__normalize_column` | 2 | 2 | 2 | 2/3 | 3/3 |
| App-pmdeps 0.02 | `_make_index` | 0 | 0 | 0 | 1/3 | 3/3 |
| App-rainbarf 1.6 | `my_color` | 10 | 12 | 8 | 1/3 | 3/3 |

Each case includes the executable and its module. App-rainbarf keeps most logic in the executable. These six files test a smaller range of module interactions than the first round. No application code, OS probes or remote API calls were run.

The first two rounds cover eight applications and 31 files. The CLI detected 11 of the 24 injected defects in plain Perl and 24 with a single annotated boundary per application. A live language server matched the CLI over 136 buffer states, including restored sources and removal of annotations. These counts describe this regression suite only.

### Changes to inference

* In App-CSV, a successful `each` over the options table supplies an array reference. The first three positions now contain `Int | Str | Undef` and the remaining options have type `Array<Int | Str>`. Previously the first slot held the reference type, the next two were always undefined and the rest was empty. Missing positions and actual undefined elements require separate treatment.
* In App-pmdeps, both calls to the index formatter still produce `Str`. The extra argument can be omitted. Changing the prefix to an array reference or returning an array reference fails with the contract. A bad path component already fails in plain Perl.
* In App-rainbarf, two arithmetic diagnostics came from losing numeric evidence for the initial counter strings in a word list. Replacing one word with text restores the error at its use. The CPU field read still lacks evidence of presence and numeric content.
* Two further typed diagnostics came from assigning the results of color conversion back to the foreground parameter. Both helpers have an early empty return for an undefined color. A defined input excludes that exit. Unknown and nullable inputs keep the unrefined result. The workspace test changes only the guard and checks the caller against a fresh analysis on each edit.

### Remaining limits

The ten remaining diagnostics are unresolved obligations. App-CSV needs evidence relating the earlier filtered list and header validation to each subsequent lookup. App-rainbarf needs more precise positional information for the color tables and evidence about text obtained from the operating system. The repair controls use explicit numeric coercion and checks for missing values. Coercion alone cannot validate input or demonstrate a runtime failure. The five missed plain defects are three changed return values and two invalid arguments. The unconstrained uses do not establish the intended interface.

### Library cross-check

The [CGI survey](survey.md#review-of-list-length-in-cgi) found two former errors that now require evidence. The checker no longer assumes that a list with unknown length is missing all but its first slot. The audit checks both remaining hints at their exact locations.

## Third application review

Compare the revision introducing this section with [75c8d69](https://github.com/cwd-k2/kataron/commit/75c8d69df643399c0a2491fa9450c15bd96d2e99). Run `perl tools/bin/kataron-dev projects --binary target/release/kataron --baseline /path/to/75c8d69/kataron`. The runner checks published releases in temporary directories. It never executes the applications. All upstream changes described below are temporary edits for measurement.

We selected two multi-module distributions and wrote the contracts and three edits per project after reading the source but before inspecting the diagnostics. We froze the analyzer changes before evaluating these inputs. Both releases are now regression cases. The runner gained support for existing errors and repairs in separate files. It checks intermediate states, undo in reverse order and the complete diagnostics in open buffers against a fresh CLI run.

| Release | Files | Boundary | Errors, both modes | Hints, plain / typed | Detected, plain / typed | Buffer states |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| App-CLI 0.52 | 6 | `Command::loc_text` | 0 | 41 / 43 | 1 / 3 | 15 |
| App-ModuleBuildTiny 0.051 | 3 | `Dist::distfilename` | 2 | 190 / 192 | 1 / 3 | 23 |

The same six edits produced the same detection results on the baseline. Each plain program rejected indexing a string as a record. The annotated programs also rejected a reference passed in place of text and a reference returned instead of text. App-CLI's bad argument is in the inherited call in `Command/Help.pm`, separate from the declaration. Neither application demonstrates an increase in detection from the new guard rules.

### Original findings in App-ModuleBuildTiny

* In `lib/App/ModuleBuildTiny.pm` line 474 the configuration setter assigns scalar `grep` to `$item`. On a match this is a count. Line 476 indexes it as an array reference. A minimal Perl reproduction under strict references failed on both tested interpreters. Binding the first match with a one-slot list repairs this use. The other scalar count near line 535 is only used as a presence test and remains valid.
* In `Dist.pm` line 48, the numeric comparison uses two file ages. A prior existence test cannot guarantee a subsequent file operation will succeed. The control checks both results for definedness. This finding identifies an unresolved possibility. We observed no filesystem failure in the application.

The first repair leaves the other file's outstanding error intact. Together they remove both errors in either mode. The original files and diagnostics return on undo.

### Coverage and interpretation

The combined suite contains 40 files, 30 injected defects and 174 buffer states. The plain checker detects 10 of 10 misuses, 2 of 10 bad arguments, 1 of 9 changed results and 0 of 1 changed field. With one boundary per distribution it detects all 30. The sample is deliberately constructed around a boundary. These ratios do not estimate real-world recall.

Separate tests isolate the analyzer change. In `tests/project/workspace/forwarding.rs`, the definition, wrapper and consumer are in three files. Changing only the definedness guard to a truth test changes the consumer's judgment while preserving an independent error. Reverting the edit restores the result. A fourth file stays outside the rechecked set. [Guarded scalar returns](guarded-returns.md) describes the interpreter comparisons and exclusions.

## Review of the 17 plain misses

Use [cb574cc](https://github.com/cwd-k2/kataron/commit/cb574cc90fc0658623b6c6e2efc364b1a1e518d6) as the baseline with the same `projects` command. The first ten projects retain their original 30 mutations. Each of the 17 misses now also has a valid alternative at the same site in plain Perl. The runner checks the complete hard error set and rejects new conversion hints in these controls. Replaying each control and undo adds 34 buffer states for a total of 208.

| Mutation | Count | Plain errors triggered | Additional cases with a conversion hint | Neither | With boundary, errors triggered |
| --- | ---: | ---: | ---: | ---: | ---: |
| Misuse | 10 | 10 | 0 | 0 | 10 |
| Argument | 10 | 2 | 4 | 4 | 10 |
| Result | 9 | 1 | 3 | 5 | 9 |
| Field | 1 | 0 | 0 | 1 | 1 |
| Total | 30 | 13 | 7 | 10 | 30 |

The seven cases account for 13 `Unchecked` hints. The [print and say checks](../reviews/record-reads.md#existing-cpan-cases) contribute seven hints across two result mutations. A reference can stringify legally. For example, splitting an array reference on commas can produce a single element containing `ARRAY(0x...)`. A class may define its own string conversion. The checker reports a possible unintended conversion only for a known plain array or hash reference. It leaves the input contract open. The manifest fixes each new message, file, line, column and multiplicity. A pre-existing hint, an unrelated list expansion or a hint in place of a required error fails the corresponding check.

The first implementation also flagged three unchanged operands. FatPacker's `trace` returns a file read. Rainbarf splits a readline result and command output. Each can produce a list in list context, but `split` takes its text in scalar context. Selecting that arm before inspecting the operand removes these false positives. The regression covers direct reads, a wrapper, a nullable branch and a file test.

### First missing premise

The last column gives the relevant part of the boundary used by the test. Where a program leaves a choice open, these are application assumptions. The valid controls check type compatibility, without asserting identical output.

| Project | Plain edit and first observable restriction or gap | Boundary evidence |
| --- | --- | --- |
| App-FatPacker | Argument reaches a pattern in `stripspace` (hint at 271:21). The changed result reaches `join`, which accepts conversion. | `$text: Str` and result `Str` |
| App-HTTPThis | The callback receives externally supplied arguments. Interpolating the port establishes neither its numeric type nor the precise field name. Both the changed argument and misspelled read need callback evidence. | Required `port: Int` in the callback record |
| App-Nopaste | Early exits and channel lookup precede substitution. The argument use is conditional. The result passes to an external form API. | Channel and result `Str \| Undef` |
| Pod-Markdown | The argument reaches `split` (669:35). The result goes through conditional indentation and text assembly. | Paragraph and result `Str` |
| App-CSV | The result flows through `map` into `columns`. The source declares `ArrayRef[Int]` via a generated `hasrw` helper. The [provider comparison](objects.md#app-csv-008) checks that path with explicit helper semantics. Plain Perl still lacks those assumptions. | Result `Num` rejects the reference. The setter's integer constraint is stronger. |
| App-pmdeps | The optional prefix is concatenated. The result is formatted for output. Both accept conversion. | Optional prefix and result `Str` |
| App-rainbarf | The foreground argument has backend-dependent conversions. The result reaches five print sites. | Foreground and result `Str` |
| App-CLI | The inherited call in `Command/Help.pm` passes the argument to `split` (71:35). The result reaches print in both the producer module and the help module. | Buffer and result `Str` |
| App-ModuleBuildTiny | The argument reaches `split` (60:30). The result reaches a file test (61:61) and a pattern (238:16). These are two observations of one edit. | Distribution name and result `Str` |

### Forwarded boundary in App-Rad

App-Rad 1.05 is a separate regression case. We inspected its wrapper before implementing the change. Five upstream modules and one synthetic client exercise the same invalid second argument directly and through the real alias at line 310.

```perl
sub unregister_command { return unregister(@_) }
```

Only `unregister` gains a declaration on `$command_name: Str`. On the baseline, the direct call failed and the alias missed the same defect. Both now report `TypeMismatch` on the client's array reference. With the declaration removed neither call has evidence to reject the argument. Valid calls with a string remain clean in both modes. The typed alias now infers `[State](Unchecked, Str) -> Unchecked` and loses the list expansion hint. Clean plain and typed hint counts are 25 and 24.

The runner checks 15 buffer states separately from the original suite. For each broken call it removes and restores the contract with the client still open, then repairs the call. Every state compares all open LSP diagnostics with a fresh CLI run. The workspace tests also change the expected type behind a separate forwarding module and check that an unrelated file stays outside the rechecked set.
