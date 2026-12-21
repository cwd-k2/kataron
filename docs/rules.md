# Writing analysis rules in Perl

Perl can compute signatures and describe generated APIs during compilation. Typist checks the resulting data against the current source, including unsaved editor buffers. The rule author supplies the semantics of each framework. The same analyzer handles every rule set.

## A complete example

Create `lib/Local/Rules.pm` in a consuming project.

```perl
package Local::Rules;
use v5.40;
use Typist::Rules qw(type_rule call_rule);

BEGIN {
    type_rule 'Local::Settings', Count => 'Int';
    my %schema = (port => 'Count', host => 'Str');
    for my $key (sort keys %schema) {
        call_rule 'Local::Settings', 'setting', "Str -> $schema{$key} ![]",
            when => [0, $key];
    }
    call_rule 'Local::Settings', 'first', '<T> ArrayRef[T] -> T? ![]';
}
1;
```

The following consumer assumes a module exporting setting and first. It gets two different result types from one function and infers an element type from a call argument.

```perl
use v5.40;
use Typist -check;
use Local::Rules ();
use Local::Settings qw(setting first);

my $port :Sig(Int) = setting('port');
my $host :Sig(Str) = setting('host');
my $backup :Sig(Int?) = first([8080, 8081]);
```

Changing the first annotation to Str reports TypeMismatch. A dynamic key produces Unchecked unless a fallback signature was registered. The editor also uses the selected signature for hover and signature help.

## Registration and distribution

1. During compilation, load the rule modules with `use`. The project's Perl code can use loops, functions or a schema reader to construct rules. Register them during BEGIN or import. For a saved application using `-check`, Typist passes a temporary snapshot of the registrations to the CLI at CHECK. This also works with `perl -c`.
2. For standalone CLI and editor use, create a small build script called `typist.rules.pl` at the project root. Include all rule providers there.

```perl
use v5.40;
use Typist::Rules qw(write_rules);
use Local::Rules ();
write_rules();
```

3. Run `perl -Ilib typist.rules.pl` after changing rules. The script atomically replaces `typist.rules.json`. Commit the generated file or regenerate it during the project build. The checker and editor never run this script. As with any Perl build step, only run code you trust.

| Consumer | Rule source |
| --- | --- |
| typist-check | Current directory's typist.rules.json plus any repeatable `--rules FILE`. Use `--no-project-rules` to disable automatic loading. |
| use Typist -check | Same CLI behavior plus the current compilation's registered rules. No implicit writes to the project. |
| typist-lsp | The initialized workspace root's typist.rules.json. VS Code watches this file. Other clients can send workspace/didChangeWatchedFiles or restart the server. |

A source edit triggers ordinary incremental checking. A manifest replacement invalidates the entire analysis snapshot, including open buffers. Removal clears the rules. The server publishes InvalidRules for invalid input and clears the previous model. The CLI returns status 2 on an invalid manifest. Registration in one process cannot silently change the rules in an unrelated editor session.

## Framework adapters

The following complete provider models two frameworks using one declaration shape. Its module name, declaration name, constructor, keys, modes and recognized constraint wrappers are all user choices.

```perl
package Local::Objects;
use v5.40;
use Typist::Rules -adapter, qw(field_rule);

BEGIN {
    my %common = (
        constructor  => 'new',
        type_key     => 'isa',
        access_key   => 'is',
        read         => 'ro',
        write        => 'rw',
        required_key => 'required',
    );
    field_rule 'Moo', 'has', %common, wrapper => 'moo_isa';
    field_rule 'Mouse', 'has', %common, wrapper => 'mouse_isa',
        literals => { map { $_ => $_ } qw(Int Num Str) };
}
1;
```

Add `use Local::Objects ();` to the build script. Classes can load `use Local::Objects;` to participate in a consumer's compile-time check. The optional -adapter installs an import method that adds the importing file to the check set. If the provider needs its own import method, omit -adapter and call `include_source((caller)[1])` inside that method. Import include_source from Typist::Rules first. The framework itself still implements runtime behavior. See [runtime adapters](extensions.md#object-systems).

A project using different vocabulary can express its own declaration.

```perl
field_rule 'Schema', 'column',
    constructor  => 'build',
    type_key     => 'kind',
    literals     => { whole => 'Int', text => 'Str' },
    access_key   => 'mode',
    read         => 'fixed',
    write        => 'open',
    required_key => 'needed';
```

After `use Schema;`, a literal declaration such as `column count => (mode => 'open', kind => 'whole', needed => 1);` gives a class a checked `build(count => ...)` constructor and an Int reader/writer. A different class using an unrelated module keeps its own interpretation of column.

## Version 1 semantics

- `type_rule Module, Name => 'Type'` declares a static alias for that module's signatures and explicit qw imports. The right side is a closed type expression using core types. Use Typist::Library for runtime aliases or predicates.
- `call_rule Module, Function => 'Signature'` matches qualified calls and qw imports. A `when => [index, string]` condition selects a signature by a zero-based literal string argument. All cases of a target share one index. An unconditional declaration provides the fallback. Explicit source signatures have priority. Generic binding, result substitution, arity and effect checking use the ordinary checker.
- `field_rule` matches a top-level call following a matching use in the current package. The first argument names a field. Remaining pairs supply a literal access mode, a type constraint and an optional 0 or 1 required flag. A wrapper takes one literal type expression. The literals map translates known framework names. At least one of the two is required. Opaque declarations remain Unchecked.
- A manifest is a JSON object with version 1 and an array named rules. Each entry carries kind, module and name, together with the corresponding options. Identical declarations can occur in multiple sources. Conflicting declarations for the same target and case are errors. The input budget across files is 1 MiB.
- Rules describe trusted external APIs. A false declaration can produce incorrect results. Registration does not prove a predicate, authorize a new subtype axiom, validate a method implementation or install runtime checks. Version 1 accepts data for these three rule families. A genuinely new inference operation still requires a checker change.

## Reproduce this checkout

```sh
cargo build --locked
perl -Ilib typist.rules.pl
target/debug/typist-check --strict example
TYPIST_CHECK_BIN=target/debug/typist-check perl -Ilib -Iexample/extension example/extension/settings.pl
cargo test --locked --test rules --test tools
```

The example providers live under example/extension/Local. Only the object runtime example requires Moo and Mouse. See [Perl compilation phases](https://perldoc.perl.org/perlmod#BEGIN,-UNITCHECK,-CHECK,-INIT-and-END) and [watched files in LSP](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#workspace_didChangeWatchedFiles).
