# Getting started

Kataron infers types from ordinary Perl and accepts explicit contracts. Install the checker and language server from the checkout with Rust 1.85+, Cargo and a C compiler.

```sh
cargo install --locked --path .
kataron-check --strict --types --root fixtures/standalone
```

The fixture contains two ordinary Perl modules and a test. The checker reads their source without importing them. Changing a field access in the test from `->{stock}` to `->{missing}` produces an unknown-field diagnostic.

## A first contract

Save this as `demo.pl`.

```kataron
use v5.40;
use Kataron;

sub port_or_default[Pure]($port: Int | Undef = undef): Int {
    $port // 8080
}

say port_or_default(0);
say port_or_default();
```

`Int | Undef` permits a missing value. The default permits omission of the argument. Perl's defined-or operator preserves zero. Passing `'http'` produces a type error at the call.

```sh
kataron-check --strict --explain demo.pl
kataron-check --run demo.pl
```

The second command uses Perl 5.40+ and prints 0 and 8080. You can also inspect the generated program with `kataron-check --emit-perl demo.pl`.

## Choose the entry point

| Command | Executes project code | Purpose |
| --- | --- | --- |
| `kataron-check --types` | No | List declarations and their inferred types |
| `kataron-lsp` | No | Edit source over stdio |
| `kataron-check --format` | No | Print normalized annotation spacing |
| `kataron-check --prove` or `--verify` | No | Generate or replay evidence |
| `kataron-check --emit-perl` | No | Emit Perl including boundary checks |
| `kataron-check --run` | Yes | Execute a trusted program |
| `kataron-check --materialize` | Yes | Evaluate trusted declaration generators |

See the [syntax reference](syntax.md), [CLI and editor](tools.md), [module imports](extensions.md) and [runtime checks](magic.md).
