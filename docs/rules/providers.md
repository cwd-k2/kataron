# Writing analysis rules in Kataron

A static module can define facts, rules, proof goals and pure operations.
Include the module in the workspace or pass it explicitly with `--rules`.
Static declarations can also live alongside Perl in a `.pm` or `.pl`.
Kataron never loads the target Perl package during analysis.

## A complete theory

```kataron
package Travel;
use Kataron::Meta::Rule qw(binary_fact);
use Kataron::Meta::Theory qw(binary_goal);

def Parse: Rule = binary_fact('edge', 'source', 'tree');
def Resolve: Rule = binary_fact('edge', 'tree', 'index');
def Direct: Rule = rule(['path', '?x', '?y'], ['edge', '?x', '?y']);
def Extend: Rule = rule(['path', '?x', '?z'],
    ['path', '?x', '?y'], ['edge', '?y', '?z']);
def Reach: Goal = binary_goal('path', 'source', 'index');
```

Each bracketed list represents a relation and its arguments. The first
list of a rule is its conclusion. Subsequent lists are premises in order.
A rule with no premises is a fact. Atoms are single-quoted strings without
escapes. A leading `?` introduces a logic variable. Each variable in the
conclusion must be bound by a premise. A goal must be ground.

## Rule identity

See [closed judgments](../reference/constraints.md#literal-decisions-and-closed-judgments) for reserved names in rule heads and goals.

The first module-level `def` that binds a fresh rule gives it a proof
identifier such as `Demo::Theory::train` or `main::train`. Imports, aliases,
re-exports and functions returning that bound value preserve its identifier.
A function constructing a fresh rule leaves the choice to its caller's
binding. The relation in the head stays unchanged. For example, both
[train rules](https://github.com/cwd-k2/kataron/blob/main/example/README.md#proofs) contribute to `train`.

An explicit first argument such as `rule('api/v1', ['ready', 'yes'])`
sets a shared identifier independent of the binding name. The prefix
`identifier::` is reserved for package bindings and generated clauses.
Loading the same identifier and clause twice is harmless. Different
clauses with the same identifier conflict in a proof environment.

## Parameterized rules

A static function may return a `Rule` or a `Goal`. For example, the
standard `result_for` function describes a call with a fixed result type.

```kataron
def result_for($target: Str, $ty: Str): Rule =
    rule(['result', $ty], ['call', $target]);
def Answer: Rule = result_for('Local::answer', 'Int');
```

Each unquoted parameter supplies one string atom, even inside a nested
list. Its contents are never parsed as source. The same checks for logic
variables, reserved observations and ground goals apply after reduction.
Only an unconditional module-level binding registers the resulting clause
or goal. A bound rule or goal can be passed to another static function.
A product of clauses does not register its members.

## Recursive type inference

The [example theory](https://github.com/cwd-k2/kataron/blob/main/example/extension/kataron.rules.pt)
restricts recursive construction to shapes demanded by a client. For example,
`def descend: Rule = rule(['need', '?x'], ['need', ['array', '?x']]);`
projects the next shape. Demands and conclusions are ordinary relations.

For computations on types, define a pure function and reference its
qualified name from the result. The following provider requires a fixed
argument count and a literal integer index.

```kataron
package Local::Types;
use Kataron::Meta::Seq qw(at);
use Kataron::Meta::Type qw(nullable);
def item($xs: Seq<Type>, $i: Int): Type = nullable(at($xs, $i));
def item_result: Rule = rule(
    ['result', ['apply', 'Local::Types::item', '?xs', '?i']],
    ['call', 'Local::at'], ['arity', '2'],
    ['type', '0', '?xs'], ['integer', '1', '?i']);
```

See [type operators](../reference/type-operators.md) for finite sequences,
unknown lengths and records.

## Source interface

Each local analysis starts from the closed theory and observations for just one site. Observation names are reserved and cannot appear in rule heads. All positions are zero-based. The table uses schematic names for terms.

| Observation | Meaning |
| --- | --- |
| `[declaration, package, function]`, `[use, module]` | Top-level call and preceding use statements in the current package |
| `[imported, module, name]` | A unique explicit literal import preceding this site. A local sub or a conflicting explicit import removes this observation. Dynamic requests do not grant it. |
| `[arg, index, value]` | Declaration argument represented by `[str, text]`, `[number, text]`, `[bareword, name]`, `[array_literal, ...]`, `[apply, function, ...]` or `[opaque, kind]` |
| `[pairs, offset, pairs]` | Exact suffix of unique literal keys, sorted into a list of key/value pairs. Offset must be constant in the premise. |
| `[call, qualified_name]`, `[arity, count]`, `[literal, index, text]` | Named function call, fixed argument count and literal strings |
| `[class_call, package, method, count]` | Literal class dispatch to an existing unannotated source method with an unresolved result. Count excludes the receiver and must be statically known. |
| `[callback_effect, index, label]`, `[callback_row, index, term]` | Known callback labels and the complete symbolic row. Omitted for unknown effects. |
| `[type, index, term]` | Synthesized argument type. Unknown, Void and Never are omitted. List expansion suppresses positional observations. |

| Conclusion | Meaning |
| --- | --- |
| `[alias, module, name, expression]` | Closed type alias for signatures and explicit qw imports |
| `[unary_import, module, name]` | Ground provider fact for a scalar unary prototype. When matching `pairs`, only the first operand of an unparenthesized call to that import belongs to it. Explicit parentheses always win. |
| `[define, name, types, return, minimum, origin]` | Bind a function in the current package. Types is a list including the receiver for methods. Origin identifies the source argument for navigation. |
| `[parameter, function, key, type, mode, return, origin]` | Add a required or optional named argument to a function or class call |
| `[signature, module, expression]`, `[fallback, module, expression]` | Select a signature in the module's type environment. A matching signature takes priority over the fallback. |
| `[result, term]` | Supply the result type. If a signature applies, check compatibility. |
| `[effect, label]`, `[emits, label]` | Declare an effect by fact and add a [call effect](../reference/effects.md#model-a-call-in-perl) by derivation. |
| `[recognize]`, `[reject, message]` | Mark an unmatched case Unchecked or explicitly reject the site |

Type outputs allow type-expression strings and structured terms `[array,T]`, `[hash,T]`, `[named,package]`, `[instance,package]`, `[union,T,...]` and `[maybe,T]`. Observations can also include `[data,package,arg,...]` (a vacant variant slot is `_`), `[refined,name,base]`, `[record,[key,T,mode],...]` and opaque function or variable types. Distinct competing results or selected signatures are errors. Use a source premise to scope each site-specific output. New effect labels and their inference rules use the existing interface. New kinds of source observation require changes in Rust. Project relations can be defined freely.

Explicit source annotations take priority. Use `['instance', 'Cart']` to
describe an object returned by a factory. A named type and an instance
remain distinct.

## Framework adapters

Select the required modules in the static provider.

```kataron
package Application::Model;
use Kataron::Provider::Moo ();
use Kataron::Provider::TypeTiny ();
def standard_int: Rule = rule(['tiny_export', 'Types::Standard', 'Int', 'Int']);
```

Moo and Mouse share the Attributes module. Each enables its own framework.
Import both providers when both are needed. TypeTiny links literal imports
to validator mappings supplied by the project. These mappings are trusted
assumptions. Review accepted values before enabling them. Runtime adapters
remain Perl modules and are independent of these static imports.

### Bundled declaration models

`Provider/Declarations.pt` selects attribute options, access modes and the spellings for false, true, disabled input and the current package. The index derives both method names and the construction contract from this vocabulary. An opaque validator can preserve the name of a reader. It supplies no result type, purity or initialization evidence. Duplicate keys invalidate the declaration.

### Bundled API observations

`Provider/Bindings.pt` links each model to a declaration in `Provider/Signatures.pt`. A call starts with its declared result or a single observed source. An `instance` observation supplies the receiver class. A `method` observation passes the candidate code type, whether lookup succeeded and whether a matching package load is known to a static function. The bundled `method_result` requires both facts to omit `Undef`. Looking up a declaration cannot by itself establish that a package was loaded.

`result` can project the observed type. A `write` projects a new slot type from the declared result and evaluated arguments. Both take typed inputs such as `type:1` and `arity`. Only a successful call resolution records prototype facts. For unary prototypes, `on_true` gives the refinement on the true edge and `paired` lists operators that can compare two calls to the same model. The normal operator rules check the resulting operands with either Perl spelling.

An edited bindings module is linked against bundled signatures and functions for diagnostics only. Rebuild to change the installed models. An invalid observation or write position cannot change how another document is checked.

The `json_shape` operation in `Provider/Bindings.pt` specifies five scalar types, field presence and a checked `Seq<Type> -> Type` array projection. The decoder accepts only bounded literal input. A dynamic string cannot establish a record contract. These operations are available to the bundled models only.

`Perl/Dispatch.pt` also supplies the exporter package and the version constructor table used during dependency discovery. Method-only constructors cannot become imported functions. Changing a project's rules cannot replace these bootstrap declarations.

## Selecting proof rules

An ordinary source library with an explicit export list scopes its
uppercase predicate rules to the declaring package and the packages that
select them. For example, save the following as `Facts.pt`.

```kataron
package Facts;
our @EXPORT_OK = qw(print_int read_int);
def print_int: Rule = rule(['Printable', 'Int']);
def read_int: Rule = rule(['Readable', 'Int']);
```

A client can select a single fact.

```kataron
package Client;
use Facts qw(print_int);
def ok: Printable<Int> = auto_prove();
```

`Readable<Int>` remains unproved. A neighboring package receives neither
fact. Default exports follow the ordinary import rules. Qualified name
availability alone grants no premises. Importing the same short name from
two packages is ambiguous and selects neither binding. Use empty import
lists and bind the qualified values explicitly, for example
`def north = North::allow;` and `def south = South::allow;`.
Select prerequisite rules as well
as the rule that consumes them. The checker uses the same package at the
obligation site during proof generation and replay.

The boundary applies to source proof predicates. Project-wide `impl`
axioms, provider conclusions about calls, explicit `--rules` bundles and
rules in source files without an export list retain their shared scope.

## Proofs and trust

```sh
target/debug/kataron prove --rules example/extension/kataron.rules.pt > target/proof.json
target/debug/kataron verify --rules example/extension/kataron.rules.pt target/proof.json
target/debug/kataron check --strict --rules example/extension/kataron.rules.pt example
```

The theory contains two goals. Each certificate records an ordered list
of judgments, rule identifiers and indices of earlier premises.
Replay looks up the exact identifier in the current proof environment.
It never tries a short name or substitutes another rule proving the same
judgment. To exchange proofs with a version 2 JSON theory, use the same
identifiers in its `name` fields. Regenerate certificates and caches that
used implicit short names.

Replay loads the supplied theory and reconstructs each substitution from cited premises without searching for a proof. It rejects forward references, fabricated inputs, incorrect conclusions and missing or duplicated goals. A finite witness can verify even if unrelated recursive clauses exhaust the search budget. Source-dependent conclusions are replayed internally with the current observations. Passing source paths selects [source proofs](../reference/constraints.md#checking-certificates). Uppercase project queries also receive a local `[want, goal]` input during generation and replay.

A certificate establishes derivability under the supplied axioms and clauses. A project can assert a false axiom. Review the theory and provider as trusted inputs. Replay shares term matching and substitution code with search. Neither the kernel nor the Perl implementation has been mechanically verified. This interface cannot prove arbitrary Perl behavior or add edges to [structural subtyping](../reference/constraints.md). See also [Soufflé provenance](https://www.souffle-lang.com/provenance).

## Distribution and limits

The CLI and editor include static modules in the source roots they scan.
Pass all project dependencies to `--rules` when loading a separate theory.
The reader resolves bundled Meta and Provider imports without running Perl.
A version 2 JSON theory is accepted as a distribution cache. The CLI and Perl filter first look for `kataron.rules.pt` at the project
root. The editor checks it as a source module, including unsaved changes.
A root `kataron.rules.json` is a fallback when that module is absent.
Pass `--no-project-rules` to disable automatic discovery in the CLI.
Explicitly selected source directories still include their static modules.

Replacement invalidates the workspace including open buffers. Removal clears the model. Invalid manifests produce InvalidRules in the editor and exit status 2 in the CLI. The combined manifest limit is 1 MiB. Each solve allows 4,096 rows and 100,000 rule and join checks. Each clause has at most 16 premises. Judgments allow 32 entries including the relation, nesting depth 24 and 8,192 total nodes plus string bytes. Exceeding a limit is an error. Proof files for replay are limited to 16 MiB.

## Project-specific attribute helpers

Specify a declaration, the framework import and the exact option shape.
A helper can then reuse a reviewed attribute profile. This example requires
an explicit literal label and an `isa` argument.

```kataron
package Project;
use Kataron::Provider::Attributes ();
def rw: Rule = rule(
    ['object_options', 'Cart', '?name', 'My::DSL', '?constraint', 'object/rw/optional', 'identity'],
    ['declaration', 'Cart', 'option'], ['use', 'My::DSL'], ['arg', '0', ['str', '?name']],
    ['pairs', '1', [['isa', '?constraint'], ['label', ['str', '?label']]]]);
```

Duplicate keys, added keys and computed labels cannot establish this
binding. Supply a separate rule for each supported validator.
