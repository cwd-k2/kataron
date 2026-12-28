#!/bin/sh
# A publisher supplies one release. The consumer receives only a lock and a caller.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/catalog/Tracker/1" "$tmp/app"
cp example/first/lib/Ticket.pt "$tmp/catalog/Tracker/1/"
cp example/first/show.pl "$tmp/app/"
cp example/cli/kataron.interfaces.lock.in "$tmp/app/kataron.interfaces.lock"

# Installation and analysis work offline. The real Ticket.pm is needed to run Perl.
cd "$tmp/app"
kataron vendor-interfaces ../catalog
kataron check --strict --types show.pl
