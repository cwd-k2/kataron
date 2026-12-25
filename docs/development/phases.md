# Compilation and inference phases

| Phase | Input and result | Project code executes |
| --- | --- | --- |
| Parse | Locate contract ranges and parse the remaining Perl with Tree-sitter | No |
| Index | Resolve packages, exports, aliases, families, functions and rules | No |
| Infer | Lower expressions and propagate types, writes and effect rows | No |
| Discharge | Check calls, refinements and proof obligations against the current theory | No |
| Emit | Turn resolved contracts into Perl checks and embed local modules | No |
| Run | Let Perl compile and execute the emitted program | Yes |

When running `perl script.pl`, `use Kataron;` installs a lexical keyword hook. The Perl lexer identifies live keywords. XS uses the same annotation ranges as the static frontend, leaving original phase blocks in place. The default path performs no static analysis. With [explicit flags](../reference/tools.md#direct-execution), compilation of the remaining source happens at the import site. Earlier `BEGIN` blocks have already run and are never replayed. A runtime `require` after CHECK keeps checks without installing new proofs.

The CLI and language server operate on the same source snapshot. A literal `def`, `data` or `impl` needs no Perl phase block. A shared `where` block introduces binders and premises for the enclosed declarations.

## Generation

A trusted source file can compute declarations in `BEGIN`. Use a separate output file.

```sh
kataron materialize generator.pl > expanded.pl
kataron check --strict expanded.pl
kataron run expanded.pl
```

Materialization executes Perl compilation, which can run imports, BEGIN and CHECK blocks. It records scalar splice values and emits literal declarations. It preserves the remaining program, including phase code. Avoid non-idempotent generator side effects. The [generator example](../reference/syntax.md#computed-declarations-and-implementation-scope) shows a computed type and a loop.

## Provider data

A trusted build can also generate [portable rules](../rules/providers.md) with `perl -Iperl/lib tools/generate-example-rules.pl`. The editor reads the resulting manifest as data. A manifest change invalidates the theory. Normal static analysis never executes the generator.

## Native integration

The optional [native backend](../reference/magic.md) can supply finalized Perl operations and lexical PAD identities at CHECK. The checker accepts a matching body as a unit. A mismatch selects the source interpretation and prevents an unverified optimization.
