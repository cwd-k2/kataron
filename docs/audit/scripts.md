# Released Perl scripts

These measurements describe the earlier baseline. See the [backend and inference audit](backend.md) for the current counts and changed diagnostics.

The sample contains 21 command-line programs from [Perl 5.40.1](https://www.cpan.org/src/5.0/perl-5.40.1.tar.gz), [Git 2.49.0](https://www.kernel.org/pub/software/scm/git/git-2.49.0.tar.xz) and [libwww-perl 6.83](https://cpan.metacpan.org/authors/id/O/OA/OALDERS/libwww-perl-6.83.tar.gz). It exercises archive handling, builds, encoding, version control, mail and HTTP. Each entry is analyzed independently. No upstream code is installed or executed.

## Reproduce

```sh
cargo build --locked --release
perl tools/bin/kataron-dev scripts --baseline /path/to/prior/kataron
```

The optional baseline here is [b15c481](https://github.com/cwd-k2/typist/commit/b15c48124a5144d9ef17f109966440eab1916495). The [runner](https://github.com/cwd-k2/typist/blob/develop/tools/lib/Kataron/Dev/Corpus/Scripts.pm) verifies SHA-256 before reading named regular files. Use `--archives /path/to/downloads` to reuse local archives. Both runs use `--no-project-rules --json --types`. Lines include POD and comments.

## Unmodified source

| Script | Lines | Prior errors | Errors | Prior Unchecked | Unchecked |
| --- | ---: | ---: | ---: | ---: | ---: |
| `ptar` | 140 | 0 | 0 | 20 | 18 |
| `ptardiff` | 118 | 0 | 0 | 17 | 15 |
| `ptargrep` | 193 | 0 | 0 | 16 | 16 |
| `enc2xs` | 1,481 | 7 | 7 | 82 | 59 |
| `encguess` | 146 | 0 | 0 | 6 | 6 |
| `piconv` | 319 | 0 | 0 | 22 | 22 |
| `instmodsh` | 193 | 0 | 0 | 18 | 14 |
| `streamzip` | 298 | 0 | 0 | 9 | 9 |
| `zipdetails` | 8,103 | 19 | 95 | 890 | 625 |
| `json_pp` | 237 | 0 | 0 | 25 | 23 |
| `prove` | 407 | 0 | 0 | 3 | 3 |
| `git-archimport.perl` | 1,134 | 1 | 1 | 75 | 51 |
| `git-cvsexportcommit.perl` | 467 | 1 | 1 | 37 | 28 |
| `git-cvsimport.perl` | 1,183 | 9 | 2 | 101 | 70 |
| `git-cvsserver.perl` | 5,128 | 8 | 4 | 284 | 266 |
| `git-send-email.perl` | 2,281 | 5 | 4 | 264 | 197 |
| `git-svn.perl` | 2,250 | 6 | 3 | 320 | 295 |
| `lwp-dump` | 113 | 0 | 0 | 12 | 12 |
| `lwp-mirror` | 103 | 0 | 0 | 10 | 8 |
| `lwp-request` | 565 | 0 | 0 | 67 | 55 |
| `lwp-download` | 335 | 5 | 5 | 46 | 44 |
| Total | 25,194 | 61 | 122 | 2,324 | 1,836 |

Thirteen programs have zero errors. All have hints, so none passes strict mode. Of 4,006 declarations matched by name and position, 109 lost their last `Unchecked` component and none gained one. The current report contains 4,007 declarations. Tracking package-qualified constants and integer masks accounts for 36 fewer hints in `zipdetails` compared with [a3d628f](https://github.com/cwd-k2/typist/commit/a3d628f42159173d7e0e7a119545a2354f52484b). The same 122 errors remain. These counts only measure the sites the checker recognizes.

Seventeen prior errors disappeared, including eight parser diagnostics. The checker retries a failed parse for apparent interpolation inside extended regex comments and imported catch clauses. It also tracks counted array initialization and recognizes validated numeric strings at inferred arithmetic boundaries. Explicit numeric contracts still require the declared type.

There are 78 additional findings in two programs.

- `zipdetails` accounts for 76. A numeric field from `unpack` may be absent on short input. Values from a small number of readers feed many operations. On a separate copy, checking the scalar result with `// die` at four field readers and seven lookaheads reduces 95 errors to 67 while retaining 625 hints. This experiment changes failure behavior. It cannot establish how many paths are reachable in the original program.
- `git-cvsimport.perl` has two uses of `$date` at lines 1015 and 1021. The analyzer cannot tie initialization in a previous loop iteration to the current parser state. These remain potential false positives.

Across the other 20 programs excluding `zipdetails`, errors fell from 42 to 27. Remaining limitations include callback ordering in `lwp-download`, optional fields, and library dispatch outside each script's workspace.

## Annotation controls

The runner replaces one parameter binding and header per temporary copy and retains the body and line numbering. It checks that the original error multiset survives, that the signature has no unknown component, and that separate copies with a wrong argument type at the correct arity or a false return type each produce the expected diagnostic.

| Script | Function | Reported signature | Raw Unchecked | Annotated Unchecked |
| --- | --- | --- | ---: | ---: |
| `zipdetails` | `expectedMessage` | `[Pure](Num, Num) -> Str` | 625 | 631 |
| `git-archimport.perl` | `archive_reachable` | <code>&#91;IO&#93;(Str &#124; Undef) -&gt; Int</code> | 51 | 51 |
| `git-send-email.perl` | `format_2822_time` | `(Num) -> Str` | 197 | 197 |
| `lwp-download` | `fbytes` | `[Pure](Num) -> Str` | 44 | 45 |

All four controls pass. The explicit contracts add seven hints across two scripts. Some existing callers lack evidence for the new parameter types. These checks cover the edited boundaries only. For paired programs that also run under Perl, see [daily scripts](../current/status.md#daily-scripts).
