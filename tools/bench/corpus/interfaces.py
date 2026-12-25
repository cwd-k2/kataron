"""Check external .pt signatures alone and alongside unchanged upstream modules."""
import argparse
from collections import Counter
from pathlib import Path
import tempfile

from libraries import CASES, SURVEY, extract
from perl_bench import check, errors, require


def exercise(case, root, args):
    extract(case, root, args.archives)
    module = root / "lib" / (case.package.replace("::", "/") + ".pm")
    require(case.original in module.read_text(), f"missing original in {module}")
    signature, sep, _ = case.annotated.partition("): " + case.result)
    require(sep, f"missing signature for {case.package}")
    result = case.upstream_result or case.result
    # Read the original before a neighboring .pt becomes discoverable.
    baseline = errors(check(args.binary, [module])[0])
    interface = module.with_suffix(".pt")
    interface.write_text(f"package {case.package};\n{signature}): {result};\n")
    client = root / "client.pl"
    call = f"{case.package}::{case.method}"
    client.write_text(f"use {case.package} (); my $ok = {call}({case.valid});\nmy $bad = {call}({case.invalid});\n")
    # A separate consumer has no adjacent lib/. Its only route to the
    # interface is the Perl include path, without the .pm as an input.
    remote = root / "consumer" / "client.pl"
    remote.parent.mkdir()
    remote.write_bytes(client.read_bytes())
    for client, source, include in ((client, [], []), (client, [module], []), (remote, [], [root / "lib"])):
        report = check(args.binary, [client, *source], interfaces=[interface], include=include)[0]
        issues = errors(report)
        observed = Counter({k: n for k, n in issues.items() if k[0] != str(client)})
        require(observed == (baseline if source else Counter()), f"{call}: {observed - baseline}")
        calls = [(d["line"], d["code"]) for d in report["diagnostics"] if d["file"] == str(client)]
        require(calls == [(2, case.negative)], f"{call}: {calls}")
        types = [t["type"] for t in report["types"] if t["file"] == str(client) and t["name"] == "$ok"]
        require(types == [result], f"{call}: expected {result}, got {types}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/kataron-check"))
    args = parser.parse_args()
    # Only existing functions have an implementation to compare.
    cases = [c for c in CASES + SURVEY if c.original.startswith("sub ")]
    for case in cases:
        with tempfile.TemporaryDirectory() as directory:
            exercise(case, Path(directory), args)
    print(f"{len(cases)} interfaces checked locally, alongside upstream sources and via -I")


if __name__ == "__main__":
    main()
