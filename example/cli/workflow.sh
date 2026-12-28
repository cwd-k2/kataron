#!/bin/sh
# Run from the checkout root. All generated files live in a temporary directory.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Inspect a project and make just one function strict.
kataron check --types --explain --strict-sub Ticket::label --root example/first
kataron check --strict -I example/ext/lib example/ext/angles.pl
kataron check --no-project-rules --strict --types example/inference/context.pl

# Keep an existing caller error outside the selected file. A new one must fail.
cp -R example/first "$tmp/project"
sed "s/42/'oops'/" example/first/show.pl > "$tmp/project/show.pl"
baseline() {
    kataron check --root "$tmp/project" --strict-path "$tmp/project/lib" --baseline-moves "$@"
}
baseline --json > "$tmp/before.json" || test "$?" = 1
grep -q TypeMismatch "$tmp/before.json"
baseline --baseline "$tmp/before.json" --json > "$tmp/same.json"
echo "Ticket::label('job', 'bad');" >> "$tmp/project/show.pl"
if baseline --baseline "$tmp/before.json" --json > "$tmp/new.json"; then
    echo 'expected a new caller error' >&2
    exit 1
else
    test "$?" = 1
fi
grep -q TypeMismatch "$tmp/new.json"
echo 'baseline rejected the new caller error'

# Only materialize a trusted generator. Formatting and checking do not run BEGIN.
kataron materialize example/cli/generate.pl.in > "$tmp/frozen.pl"
kataron fmt "$tmp/frozen.pl" > "$tmp/formatted.pl"
kataron emit --strict "$tmp/formatted.pl" > "$tmp/checked.pl"
test "$(perl "$tmp/checked.pl")" = 42
test "$(kataron run --strict "$tmp/formatted.pl")" = 42

# Source evidence needs the original declarations. Project goals use a rule file.
kataron prove --strict example/proofs/logic.pl > "$tmp/source.json"
kataron verify --strict "$tmp/source.json" example/proofs/logic.pl
kataron prove --strict example/proofs/integers.pl > "$tmp/integers.json"
kataron verify --strict "$tmp/integers.json" example/proofs/integers.pl
test "$(kataron run --strict example/proofs/integers.pl)" = ok
# Both packages define train. Resolve each step again in reverse module order.
first=example/modules/lib/Demo/Theory.pt
second=example/modules/lib/Demo/Connection.pt
kataron prove --no-project-rules --rules "$first" --rules "$second" > "$tmp/trains.json"
kataron verify --no-project-rules --rules "$second" --rules "$first" "$tmp/trains.json"
grep -q 'Demo::Theory::train' "$tmp/trains.json"
grep -q 'Demo::Connection::train' "$tmp/trains.json"
for rules in example/extension/kataron.rules.pt \
             example/proofs/adder.json example/proofs/river.json
do
    kataron prove --no-project-rules --rules "$rules" > "$tmp/goals.json"
    kataron verify --no-project-rules --rules "$rules" "$tmp/goals.json"
done
kataron runtime-proofs example/magic.pl > "$tmp/runtime.json"
grep -q 'Example::Magic::positive' "$tmp/runtime.json"
echo 'verified source and project proofs and exported runtime evidence'
