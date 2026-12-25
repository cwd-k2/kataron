# Editor latency review

## Warm edits over stdio

Build the release executable and run `python3 -B -m tools.bench.corpus.editor --archives /path/to/downloads --edits 6 --budget-ms 100`. Use `--binary /path/to/other/kataron` without the budget to collect a comparison.

The harness opens each of the [18 pinned workspaces](../audit/perl-corpus.md) separately. It adds a short `Price` module and a typed client. For each file it alternates three broken versions with three repairs, checking the client version, line and diagnostic code. The clock starts before `didChange` and stops at the matching client diagnostics. The provider case changes an inferred return type.

| Edit | Samples | Previous p95 (ms) | Current p95 (ms) |
| --- | ---: | ---: | ---: |
| Client annotation | 108 | 1,169.00 | 1.24 |
| Provider result | 108 | 1,317.84 | 1.02 |

The previous binary is [c6a917a](../history/milestones.md). The target is a pooled nearest-rank p95 of at most 100 ms for each edit kind on this host. Times exclude startup and editor rendering. These additions have one consumer. A large existing module, a widely shared definition or a full rebuild can take much longer.

## Exported types

Run `cargo run --locked --release --example bench_workspace -- 500`. This in-process test generates 500 independent module and consumer pairs. Changing one exported alias 40 times rechecked two files per edit, detected all 20 mismatches and left no diagnostics after repairs. The final reports matched a fresh analysis on issues and symbols. The measured cold build took 165 ms and edit p95 was 0.52 ms. This workload excludes LSP transport.
