# Compilation, inference and evaluation

A provider can compute a theory once per build. A source snapshot adds its own declarative clauses. Inference applies that theory to many source snapshots. The Perl application can subsequently compute values. These operations have different inputs, lifetimes and trust requirements.

## Where Perl runs

| Event | Available information | Kataron operation |
| --- | --- | --- |
| Literal declaration | Earlier type declarations | Register a definition immediately. Record a proof request for analysis after inference. |
| BEGIN during initial compilation | Already compiled code, schemas, constants | Compute and register facts and clauses. Copy terms on registration. |
| UNITCHECK during initial compilation | The completed compilation unit | Finish local rule generation and declare closed goals. Other units may still register premises. |
| import from use | The importing package and file | Register caller-specific clauses or include the consumer in a check. |
| CHECK | All initial units have compiled | With `-check`, freeze registrations and run one check on saved inputs. With `-runtime`, apply [return proofs](magic.md#rust-return-proofs) and [lexical store proofs](magic.md#lexical-scalars-and-pad-slots) after the checker succeeds. Registration during CHECK is an error regardless of block order. |
| INIT | Successful initial compilation, before the ordinary program body | No new static assumptions. |
| RUN | Values, effects, dynamic loads | Execute the application and any runtime contracts. A build script may write the collected theory to disk here. |
| END | Program termination | No static work. |

For `use Unit`, Unit's UNITCHECK precedes its import into the caller. Code in Unit cannot rely on that import when generating rules in UNITCHECK. Defer cross-unit dependencies to a clause. CHECK blocks run in reverse registration order. There is no requirement to register the Kataron check last. The first `use Kataron -check` installs a single hook. Other CHECK blocks can run before or after that hook.

`perl -c` runs the initial compilation through CHECK. It can execute arbitrary provider and application code during compilation. Use the standalone checker or LSP for source inspection without executing Perl. A late require or string eval can execute new BEGIN and UNITCHECK blocks with `${^GLOBAL_PHASE}` equal to RUN. In that case registration returns false, the original snapshot stays frozen and requesting a new `-check` fails. The initial check makes no claim about code produced only at runtime.

Run the [Perl phase](https://perldoc.perl.org/perlmod#BEGIN,-UNITCHECK,-CHECK,-INIT-and-END) experiment from the repository root.

```sh
perl -It/phases -c t/phases/order.pl
perl -It/phases t/phases/order.pl
prove -bv t/phases.t t/rules.t
```

The test checks the entire trace, including reverse CHECK order, forward INIT order and nested compilation during RUN. A top-level assignment in a build script runs after the script's UNITCHECK. Initialize data needed by that block inside BEGIN or compute it in the block.

## When inference runs

The CLI, the CHECK subprocess and each LSP workspace share this sequence. The current policy is to recompute when inputs change, independent of Perl's execution phases.

1. **Compile the theory.** Merge manifest and source clauses by rule name, validate patterns, then derive the closure of project facts. Resolve aliases and discharge every closed goal. A goal cannot borrow an observation from a convenient call site.
2. **Build the index.** Read source libraries and declarations. Add observations for one top-level declaration to a fresh copy of the closure. Replay the derivations, then publish its generated bindings together. Temporary relations stay local.
3. **Lower executable bodies.** Build a [common program](architecture.md#two-inputs-to-one-checker) for each document. When CHECK supplies OP/PAD data, link eligible bodies to their source sites. Reuse the program across inference passes.
4. **Determine argument context.** At an eligible call, use the target, known arity and literals to select a signature. This gives a callback its parameter types before its body is checked. An explicit source contract takes priority.
5. **Synthesize the result.** Check the arguments once. Recompute the local closure with the available argument types when a provider uses them. Replay conclusions, check the signature and any derived return type, and publish the final type to editor queries. A late signature cannot retroactively change how a callback was typed.
6. **Propagate and report.** The workspace's bounded iteration for return types and effects can revisit bodies. Each visit starts with fresh local observations. Report errors, uncertainty and symbols for this snapshot.

A closure within one context is monotone. Switching documents, refining the input types or replacing a provider can invalidate earlier conclusions. Local facts are discarded between queries. A manifest change rebuilds the full analysis, including unsaved buffers.

### Discharging obligations

Collect callback rows and per-call emissions after synthesizing arguments. Specialize the callee’s row before adding it to the calling body. Preserve only the final inference traces for [effect verification](effects.md). Record direct prove statements in the declaration pass and require instantiated where conditions at resolved calls. Discharge the complete set only after return and effect propagation. Each query receives only the enclosing signature assumptions. An incremental edit replaces the affected proof results together with the diagnostics. See [constraints and proofs](constraints.md).

## Example

For `Local::Nested::first_leaf([[42]])`, the provider creates the recursive clauses at compilation. The checker observes an array of arrays of Int, derives a leaf of Int, and infers `Int?` because an array could be empty. It never calls first_leaf. When Perl executes the saved program the function traverses the actual value and returns 42. Editing the buffer to use strings changes the inferred type without recompiling the provider.

The two independent inputs are the [frozen theory](rules.md) and the source snapshot. Editing a provider's Perl implementation changes the theory only after an explicit rebuild. A schema reader should make its build inputs reproducible. A proof relative to the previous schema says nothing about a changed schema.
