#!/bin/sh
# Run from the checkout root. The three groups can use different Perl builds.
set -eu
case "${1:-}" in
    core)
        cargo build --locked --bin kataron
        export PATH="$PWD/target/debug:$PATH"
        kataron check --strict --json --rules example/extension/kataron.rules.pt example
        cargo test --locked --test executable
        test "$(perl -Iexample/first/lib example/first/show.pl)" = job-42
        sh example/cli/workflow.sh
        sh example/cli/diagnostics.sh
        sh example/cli/vendor.sh
        perl example/editor/session
        perl example/editor/session companion
        ;;
    native)
        # Use the locked test libraries for the same interpreter that built XS.
        deps=$(perl -Itools/lib -MKataron::Dev::TestDeps -e 'print Kataron::Dev::TestDeps::prepare($ARGV[0], undef)' "$PWD")
        export PATH="$PWD/local/perl/bin:$PWD/target/debug:$PATH"
        export KATARON_BIN="$PWD/target/debug/kataron"
        cargo test --locked --test ir
        perl tools/bin/kataron-dev checkout
        export PERL5LIB="$PWD/perl/blib/lib:$PWD/perl/blib/arch:$deps"
        sh example/runtime/native.sh
        test "$(perl example/packages.pl)" = "$(printf 'id=42\nmissing')"
        test "$(perl -Iexample/ext/lib example/ext/angles.pl)" = 90
        test "$(perl -Iexample/extension example/extension/objects.pl)" = 8443
        test "$(perl -Iexample/extension example/extension/roles.pl)" = item:MUG
        test "$(perl -Iexample/extension example/extension/inventory.pl)" = 'MUG 3 0 stock 5'
        (cd perl && KATARON_REQUIRE_FRAMEWORKS=1 perl -Mblib -MTest::Harness -e 'runtests(@ARGV)' t/integration/applications/*.t t/integration/adoption/migration.t)
        ;;
    parcel)
        perl -Iexample/parcel/lib tools/bench/plack/requests.pl
        perl -Iexample/parcel/lib tools/bench/plack/service.pl
        ;;
    *)
        echo 'usage: sh example/verify.sh core | native | parcel' >&2
        exit 2
        ;;
esac
