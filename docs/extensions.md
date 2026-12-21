# Extending Typist

A library can add checked scalar types without changing the Rust checker. Perl owns the predicate. Source analysis sees its base, its name and the fact that successful construction preserves the value.

## Declare once

Save this as `lib/NetworkTypes.pm`.

```perl
package NetworkTypes;
use v5.40;
use Typist::Library;

BEGIN {
    refine Port => 'Int', sub ($n) { 1 <= $n && $n <= 65535 };
    refine SystemPort => 'Port', sub ($n) { $n < 1024 };
    typedef MaybePort => 'Port?';
}
1;
```

A library uses one package per file. Keep it self-contained. Use literal type names, literal base expressions and a sub or a named code reference. Import only the names the consumer needs. The same declarations can be local to a package using `use Typist`.

```perl
use v5.40;
use Typist -check, -runtime;
use NetworkTypes qw(Port SystemPort MaybePort);

BEGIN {
    assert_subtype 'SystemPort' => 'Num';
    assert_subtype 'Port' => 'MaybePort';
}

sub listen_port :Sig(MaybePort -> Port) ($port) {
    $port // Port(8080)
}

say listen_port(SystemPort(443));
say listen_port(undef);
```

A refinement accepts Int, Num, Str, Bool or an earlier refinement. A constructor runs every predicate from the primitive base outward, returns the unboxed scalar, and throws on failure. It runs even without `-runtime`. Keep predicates deterministic, side-effect free and stable for the lifetime of the value. The checker cannot enforce this convention. Passing a bare Int to a Port parameter fails static checking. A valid constructor call supplies evidence on normal return. An arithmetic operation generally loses that evidence.

| Expression | Static interpretation | Evaluation |
| --- | --- | --- |
| `Port('bad')` | Wrong base type | Rejected |
| `Port(0)` | Port on normal return | Throws |
| `SystemPort(443)` | SystemPort, usable as Port, Int and Num | Returns 443 |
| `Port(80) + 1` | Int | Returns 81 |
| `typedef MaybePort => 'Port?'` | Transparent alias | No constructor |

The checked constructor differs from a newtype, which has a separate representation and needs explicit extraction. A refinement models a subset of existing values. Mutable references are excluded because an alias could invalidate the predicate after construction.

## Check a claim

Use `assert_subtype` as a direct statement of a top-level BEGIN with two literal types. When compiling under Perl, use `use Typist -check` and a saved source file. Perl registers the types during compilation and invokes the CLI at CHECK. The CLI and editor read declarations and never execute the library. Include both the library and consumer in the analysis set. The editor indexes the workspace lib directory and open buffers.

`assert_subtype 'Port' => 'Int'` succeeds. Reversing it produces UnprovenSubtype. No new subtype edges are added by a claim. The rules are reflexivity, Never as bottom, Any as top, Int below Num, elimination of a refinement to its declared base, and introduction and elimination of finite unions. A claim about an unknown name, a dynamic expression or a type outside this fragment is an error. The check does not use the gradual checker's Unchecked outcome as evidence.

This is a decision procedure for a small set of typing judgments. It does not establish that a Perl predicate matches its specification, that construction succeeds, or that two different predicates imply each other. It does not verify a whole Perl program. A possible future proof interface would let external tools produce a derivation over named rules with explicit premises, checked independently against a versioned statement. A plugin's boolean result cannot discharge a static obligation.

## Object systems

The [Perl rule provider](rules.md#framework-adapters) defines the static interpretation of these examples. Include it in the project build to generate the manifest. The runtime helper alone supplies validation.

```perl
package Endpoint;
use v5.40;
use Moo;
use Local::Objects;
use Typist::Adapter qw(moo_isa);
use NetworkTypes qw(Port);

has port => (is => 'rw', isa => moo_isa('Port'), required => 1);
1;
```

For Mouse, use `use Mouse`, import `mouse_isa` and pass `isa => mouse_isa('Port')`. Moo gets a callback that throws on failure. Mouse gets a Mouse::Meta::TypeConstraint object with a boolean check. Neither framework is required for ordinary Typist users.

```perl
my $endpoint = Endpoint->new(port => Port(443));
$endpoint->port(Port(8443));
my $service = Service->new(port => $endpoint->port);
say $service->port;
```

The static adapter recognizes literal top-level has declarations with ro or rw, the matching adapter call and an optional required flag of 0 or 1. Native Mouse Int, Num and Str names are also recognized as approximations. A missing optional attribute makes its reader nullable. The setter still takes the declared type. The checker handles direct class constructors with named pairs and resolves the resulting object's accessors. It checks missing required fields and rejects writes to ro accessors. Unknown keys and opaque options are reported as Unchecked. Builders, defaults, inheritance, role composition, coercions and custom constructors require separate modeling.

For another framework, import `predicate` from Typist::Adapter. Calling `predicate('Port')` returns a boolean validator scoped to the calling package. A reusable wrapper can forward its caller with `predicate($expr, scalar caller)`. This adds runtime validation. Use [field_rule or call_rule](rules.md) to describe a corresponding static API.

## Run the examples

From the checkout, after `cargo build --locked`, run these commands.

```sh
target/debug/typist-check --strict example/extension
TYPIST_CHECK_BIN=target/debug/typist-check perl -Ilib -Iexample/extension example/extension/server.pl
prove -lv t/extensions.t t/objects.t
```

With Moo and Mouse installed, run `perl -Ilib -Iexample/extension example/extension/objects.pl`. The object tests skip an absent framework independently.

See [Perl compilation phases](https://perldoc.perl.org/perlmod#BEGIN,-UNITCHECK,-CHECK,-INIT-and-END), [Moo attributes](https://metacpan.org/pod/Moo#has), [Mouse type constraints](https://metacpan.org/pod/Mouse::Util::TypeConstraints) and [Mouse::Meta::TypeConstraint](https://metacpan.org/pod/Mouse::Meta::TypeConstraint).
