# Getting started

Kataron adds contracts to ordinary Perl signatures and scalar variables. Start with a boundary whose type matters. Leave local expressions unannotated when their inferred type is enough.

## Standalone CLI and language server

Install Rust 1.85+, Cargo and a C compiler. Run these commands in the checkout.

```sh
cargo install --locked --path .
kataron-check --types --strict --root fixtures/standalone
```

This checks two ordinary Perl modules and their test. In a copy of `fixtures/standalone/t/shop.t`, change `->{stock}` to `->{missing}` and rerun the project check to see an unknown field. Restore the field before continuing. The checker never loads the modules.

Run `kataron-check --verbose` from your project root or configure your editor to run `kataron-lsp` over stdio. See [CLI and editor](tools.md), [inline annotations](provisional-syntax.md) and [type imports](extensions.md). The static notation can be checked in a buffer or file without the Perl runtime. Perl itself needs valid Perl source to execute a program.

## Check and run a file with the optional XS runtime

Save this as `demo.pl`.

```perl
use v5.40;
use Kataron;

sub port_or_default :T(Int? -> Int) ($port = undef) {
    $port // 8080
}

say port_or_default(0);
say port_or_default();
```

From a checkout, use Rust 1.85+, Cargo, a C compiler and Make. Build the [experimental Perl 5.45.6 runtime](magic.md) locally with Value Magic enabled.

```sh
sh tools/build-perl.sh
export PATH="$PWD/local/perl/bin:$PATH"
perl Makefile.PL && make
cargo build --locked
target/debug/kataron-check --strict demo.pl
perl -Mblib demo.pl
```

The program prints `0` and `8080`. Try replacing `0` with `'http'`. The checker reports a `TypeMismatch` at the argument. The question mark permits undef. The Perl default permits omitting the argument.

## Choose when to check

| Entry point | Runs Perl project code? | Behavior |
| --- | --- | --- |
| `kataron-check demo.pl` or editor | No | Read source and an optional rule manifest |
| `use Kataron;` | Yes | Enable declaration keywords, attributes and checked constructors |
| `use Kataron -check;` | Yes | Run the checker once at CHECK on saved files that opted in |
| `use Kataron -runtime;` | Yes | Check supplied arguments, consumed results and scalar stores |
| `use Kataron -check, -runtime;` | Yes | Check once and [omit verified return checks](magic.md#rust-return-proofs) on matching functions |

Perl can execute BEGIN blocks even under `perl -c`. Use the standalone CLI to inspect source without executing the project. To try `-check` before installation, set `KATARON_CHECK_BIN` to the full path of the built checker.

## Install from source

```sh
cargo install --locked --path .
perl Makefile.PL
make test
make install
```

Put Cargo's bin directory on PATH. Run MakeMaker with the Perl interpreter that will load Kataron. The XS extension must be built for the Perl interpreter that loads it. The CLI and LSP can analyze source without building or loading XS. From an installed distribution omit `-Mblib`.

## Find a reference

- [Keywords and API](keywords.md) lists every import, attribute and declaration helper.
- [Types](types.md) compares value types, optional fields, callbacks and effects.
- [Generics](generics.md) explains which names introduce a type variable.
- [Effects](effects.md) covers callbacks, user-defined labels and evidence.
- [Tools](tools.md) covers diagnostics, CLI flags and editor support.
- [Constraints and proofs](constraints.md) shows a working proof provider.
- [Provisional syntax](provisional-syntax.md) describes the design adopted for future implementation.
- [Perl ecosystem](ecosystem.md) sets milestones for standalone use and external library definitions.
