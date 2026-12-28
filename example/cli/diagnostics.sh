#!/bin/sh
# Each rejected program is independent. No broken source is left in the project.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
reject() {
    if printf '%s\n' "$2" | kataron check --strict --no-project-rules - > "$tmp/log" 2>&1; then
        echo "expected $1" >&2
        exit 1
    else
        test "$?" = 1
    fi
    grep -F "[$1]" "$tmp/log"
}

reject InvalidType 'sub local_name { def Hidden = Int; } my $x: Hidden = 1;'
reject InvalidType 'def Key = Int; def Key = Str;'
reject InvalidType 'def ratio = 1 / 0;'
reject InvalidType 'def add($a: Int)($b: Int) = $a + $b; def N = add(1, 2);'
reject TypeMismatch 'my $n: Int = "text";'
reject EffectMismatch 'sub noisy[Pure](): Void { say 1; return }'
reject Unproven 'def impossible: IsSubtype<Str, Int> = auto_prove();'

# A trusted, fixed eval illustrates the boundary between strict and gradual modes.
program='use v5.40; sub count($x: Int): Int { $x } say count(eval q{"oops"});'
reject Unchecked "$program"
if printf '%s\n' "$program" | kataron run - > "$tmp/log" 2>&1; then
    echo 'expected a runtime contract failure' >&2
    exit 1
fi
grep -F 'expected Int' "$tmp/log"

# Analysis only. Neither terminating nor locking operations should run here.
echo 'sub stop { CORE::dump } my $n = 42; my $guard = CORE::lock($n);' |
    kataron check --strict --types - > "$tmp/builtins"
grep -F 'Never' "$tmp/builtins"
grep -F '$guard: Int' "$tmp/builtins"
