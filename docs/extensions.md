# Extending Kataron

A library can add checked scalar types without changing the Rust checker. Perl owns the predicate. Source analysis sees its base, its name and the fact that successful construction preserves the value.

## Declare once

Save this as `lib/NetworkTypes.pm`.

```perl
package NetworkTypes;
use v5.40;
use Kataron::Library;

BEGIN {
    refine Port => 'Int', sub ($n) { 1 <= $n && $n <= 65535 };
    refine SystemPort => 'Port', sub ($n) { $n < 1024 };
    type MaybePort => 'Port?';
}
1;
```

A library uses one package per file. Keep it self-contained. Use literal type names, literal base expressions and a sub or a named code reference. Import only the names the consumer needs. The same declarations can be local to a package using `use Kataron`.

```perl
use v5.40;
use Kataron -check, -runtime;
use NetworkTypes qw(Port SystemPort MaybePort);

BEGIN {
    prove 'SystemPort <: Num';
    prove 'Port <: MaybePort';
}

sub listen_port :T(MaybePort -> Port) ($port) {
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
| `type MaybePort => 'Port?'` | Transparent alias | No constructor |

The checked constructor differs from a newtype, which has a separate representation and needs explicit extraction. A refinement models a subset of existing values. Mutable references are excluded because an alias could invalidate the predicate after construction.

## Check a claim

Write `prove 'Port <: Int'` directly in a top-level BEGIN. Reversing the proposition produces Unproven. Include the declaring library when checking a consumer. A declaration records the refinement base. The checker does not execute predicates or infer implications between them. The [same proof interface](constraints.md) supports composite types, effects and user-defined predicates.

## Object systems

The [Perl rule provider](rules.md#framework-adapters) defines the static interpretation of these examples. Include it in the project build to generate the manifest. The runtime helper alone supplies validation.

```perl
package Endpoint;
use v5.40;
use Moo;
use Local::Objects;
use Kataron::Adapter qw(moo_isa);
use NetworkTypes qw(Port);

has port => (is => 'rw', isa => moo_isa('Port'), required => 1);
1;
```

For Mouse, use `use Mouse`, import `mouse_isa` and pass `isa => mouse_isa('Port')`. Moo gets a callback that throws on failure. Mouse gets a Mouse::Meta::TypeConstraint object with a boolean check. Neither framework is required for ordinary Kataron users.

```perl
my $endpoint = Endpoint->new(port => Port(443));
$endpoint->port(Port(8443));
my $service = Service->new(port => $endpoint->port);
say $service->port;
```

The static adapter recognizes literal top-level has declarations with ro or rw, the matching adapter call and an optional required flag of 0 or 1. Native Mouse Int, Num and Str names are also recognized as approximations. A missing optional attribute makes its reader nullable. The setter still takes the declared type. The checker handles direct class constructors with named pairs and resolves the resulting object's accessors. It checks missing required fields and rejects writes to ro accessors. Unknown keys and opaque options are reported as Unchecked. Builders, defaults, inheritance, role composition, coercions and custom constructors require separate modeling.

For another framework, import `predicate` from Kataron::Adapter. Calling `predicate('Port')` returns a boolean validator scoped to the calling package. A reusable wrapper can forward its caller with `predicate($expr, scalar caller)`. This adds runtime validation. Use [declaration or call clauses](rules.md#source-interface) to describe the static API.

## Run the examples

From the checkout, after `cargo build --locked`, run these commands.

```sh
target/debug/kataron-check --strict example/extension
KATARON_CHECK_BIN=target/debug/kataron-check perl -Ilib -Iexample/extension example/extension/server.pl
prove -lv t/extensions.t t/objects.t
```

With Moo and Mouse installed, run `perl -Ilib -Iexample/extension example/extension/objects.pl`. The object tests skip an absent framework independently.

See [Perl compilation phases](https://perldoc.perl.org/perlmod#BEGIN,-UNITCHECK,-CHECK,-INIT-and-END), [Moo attributes](https://metacpan.org/pod/Moo#has), [Mouse type constraints](https://metacpan.org/pod/Mouse::Util::TypeConstraints) and [Mouse::Meta::TypeConstraint](https://metacpan.org/pod/Mouse::Meta::TypeConstraint).
