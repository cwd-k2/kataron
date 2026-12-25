#!/bin/sh
# Isolated interpreter for the experimental Magic v2 ABI. No global install.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
prefix="$root/local/perl"
version=5.45.6
if [ -x "$prefix/bin/perl" ]; then
    "$prefix/bin/perl" -MConfig -e 'die "Unsupported local interpreter\n" unless $^V == v5.45.6 && $Config{usevaluemagic} && $Config{taint_support}'
    exit 0
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
python3 "$root/tools/archives.py" "https://www.cpan.org/src/5.0/perl-$version.tar.gz" \
    b26065040d58bc4edd724b77b779bb85eb7cbaca2b2ac0ec8ebbad6c41dd3141 perl.tar.gz
tar xzf perl.tar.gz
cd "perl-$version"
sh Configure -des -Dusedevel -Dusevaluemagic -Duseithreads -Uversiononly \
    -Dprefix="$prefix" -Doptimize=-O2 -Dman1dir=none -Dman3dir=none
make -j"${JOBS:-4}"
make install
"$prefix/bin/perl" -MConfig -e 'die "Value Magic disabled\n" unless $Config{usevaluemagic} && $Config{taint_support}'
