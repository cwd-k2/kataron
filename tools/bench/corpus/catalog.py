"""Measure a single client separately from its pinned dependencies. No Perl execution."""
import argparse
import io
import json
import tarfile
import tempfile
from pathlib import Path

from tools.archives import archive_bytes

from .libraries import CASES, extract
from .perl_bench import check, errors, require
from .scripts import ARCHIVES

LIB = Path("ext/lib").resolve()
CLIENT = Path("tests/fixtures/ext/catalog.pl").resolve()


def sources(root, archives):
    # Use the exact same release pins as the independent raw suites.
    for case in CASES:
        if case.package in {"Mojo::Collection", "HTTP::Status", "Module::Runtime"}:
            extract(case, root, archives)
    url, digest, _ = next(a for a in ARCHIVES if Path(a[0]).name.startswith("perl-"))
    with tarfile.open(fileobj=io.BytesIO(archive_bytes(url, digest, archives))) as tar:
        member, = [m for m in tar if m.isfile() and m.name.endswith("/cpan/HTTP-Tiny/lib/HTTP/Tiny.pm")]
        (root / "lib/HTTP/Tiny.pm").write_bytes(tar.extractfile(member).read())


def client_types(report):
    return {t["name"]: t["type"] for t in report["types"] if t["file"] == str(CLIENT)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/kataron"))
    args = parser.parse_args()
    declarations = sorted(LIB.rglob("*.pt"))
    raw = check(args.binary, [CLIENT])[0]
    typed = check(args.binary, [CLIENT], interfaces=declarations, include=[LIB])[0]
    require(not errors(raw) and not typed["errors"] and not typed["unchecked"], "client diagnostics")
    before, after = client_types(raw), client_types(typed)
    expected = json.loads(CLIENT.with_suffix(".types.json").read_text(encoding="utf-8"))
    require(before.keys() == after.keys() == expected.keys(), "client declarations changed")
    for name, ty in expected.items():
        require(after[name] == ty, f"{name}: expected {ty}, got {after[name]}")
    known = sum("Unchecked" not in t for t in before.values())
    print(f"Client declarations complete {known}/{len(before)} -> {len(after)}/{len(after)}, "
          f"Unchecked {raw['unchecked']} -> {typed['unchecked']}")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        sources(root, args.archives)
        modules = []
        for pt in declarations:
            pm = root / "lib" / pt.relative_to(LIB).with_suffix(".pm")
            modules.append(pm)
            original = check(args.binary, [pm])[0]
            paired = check(args.binary, [pm, pt])[0]
            require(errors(original) == errors(paired), f"{pm.name}: {errors(paired) - errors(original)}")
            print(f"{pm.name} errors {paired['errors']}, Unchecked {original['unchecked']} -> {paired['unchecked']}")
        combined = check(args.binary, [CLIENT, *modules], interfaces=declarations, include=[LIB])[0]
        require(not errors(combined), f"combined sources: {errors(combined)}")
        require(client_types(combined) == after, "loading source changed the public types")
        require(not any(d["file"] == str(CLIENT) for d in combined["diagnostics"]), "client hints")


if __name__ == "__main__":
    main()
