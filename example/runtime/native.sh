#!/bin/sh
# Use the Magic v2 interpreter and the matching XS build. See example/README.md.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
test "$(kataron run --strict --native example/magic.pl)" = 42
kataron emit --strict --native example/magic.pl > "$tmp/native.pl"
test "$(perl "$tmp/native.pl")" = 42

# Compile trusted Perl only. -c still runs phase blocks, including CHECK.
cp example/runtime/writes.pl "$tmp/ops.pl"
cat >> "$tmp/ops.pl" <<'PERL'
CHECK { print Kataron::Runtime::Optree::export_json(+{ (__FILE__) => 1 }) }
PERL
perl -c "$tmp/ops.pl" > "$tmp/ops.json"
grep -q 'Example::Writes::next_id' "$tmp/ops.json"
kataron check --strict --verbose --perl-ops "$tmp/ops.json" "$tmp/ops.pl"

# Isolate the runtime check by deliberately bypassing the static call check.
echo 'use v5.40; sub count($x: Int): Int { $x } say count("oops");' > "$tmp/bad.pl"
if kataron run --native --runtime-only "$tmp/bad.pl" > "$tmp/log" 2>&1; then
    echo 'expected the native contract to reject the string' >&2
    exit 1
fi
grep -F 'expected Int' "$tmp/log"
