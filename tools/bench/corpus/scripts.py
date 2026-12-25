"""Check released Perl programs independently. Never execute upstream code."""
import argparse
import csv
from collections import Counter
import io
import json
import re
from pathlib import Path
import tarfile
import tempfile

from tools.archives import archive_bytes

from .perl_bench import check, compare_types, errors, require

ARCHIVES = (
    ("https://www.cpan.org/src/5.0/perl-5.40.1.tar.gz",
     "02f8c45bb379ed0c3de7514fad48c714fd46be8f0b536bfd5320050165a1ee26",
     ("cpan/Archive-Tar/bin/ptar", "cpan/Archive-Tar/bin/ptardiff",
      "cpan/Archive-Tar/bin/ptargrep", "cpan/Encode/bin/enc2xs",
      "cpan/Encode/bin/encguess", "cpan/Encode/bin/piconv",
      "cpan/ExtUtils-MakeMaker/bin/instmodsh", "cpan/IO-Compress/bin/streamzip",
      "cpan/IO-Compress/bin/zipdetails", "cpan/JSON-PP/bin/json_pp",
      "cpan/Test-Harness/bin/prove")),
    ("https://www.kernel.org/pub/software/scm/git/git-2.49.0.tar.xz",
     "618190cf590b7e9f6c11f91f23b1d267cd98c3ab33b850416d8758f8b5a85628",
     ("git-archimport.perl", "git-cvsexportcommit.perl", "git-cvsimport.perl",
      "git-cvsserver.perl", "git-send-email.perl", "git-svn.perl")),
    ("https://cpan.metacpan.org/authors/id/O/OA/OALDERS/libwww-perl-6.83.tar.gz",
     "e75f0fa9d3c6f0daf5a5a72fa9f8b1c9c0d23e3a84a8522ccb4f835232b95505",
     ("bin/lwp-dump", "bin/lwp-mirror", "bin/lwp-request", "bin/lwp-download")),
)

# Replace parameter binding, keeping line numbers stable for diagnostic comparison.
ANNOTATIONS = {
    "git-send-email.perl": (
        "sub format_2822_time {\n\tmy ($time) = @_;",
        "sub format_2822_time($time: Num): Str {\n",
    ),
    "git-archimport.perl": (
        "sub archive_reachable {\n    my $archive = shift;",
        "sub archive_reachable($archive: Str | Undef): Int {\n",
    ),
    "lwp-download": (
        "sub fbytes {\n    my $n = int(shift);",
        "sub fbytes($bytes: Num): Str {\n    my $n = int($bytes);",
    ),
    "zipdetails": (
        "sub expectedMessage\n{\n    my $expected = shift;\n    my $got = shift;",
        "sub expectedMessage($expected: Num, $got: Num): Str\n{\n\n",
    ),
}


def controls(binary, path, raw):
    source = path.read_text()
    old, typed = ANNOTATIONS[path.name]
    require(source.count(old) == 1, f"unexpected source for {path.name}")
    function = typed.split("(")[0].split()[-1]

    def analyze(header):
        path.write_text(source.replace(old, header))
        return check(binary, [path])[0]

    updated = analyze(typed)
    require(errors(raw) == errors(updated), f"annotation changed findings for {function}")
    signature, = [t["type"] for t in updated["types"] if t["name"] == function]
    require("Unchecked" not in signature, f"incomplete contract for {function}")
    # Put the call in the original package and preserve all subsequent lines.
    args = ", ".join(["[]"] * typed.split(")")[0].count("$"))
    bad = analyze(f"{function}({args}); " + typed)
    extra = errors(bad) - errors(updated)
    require(not errors(updated) - errors(bad) and any(
        item[3] == "TypeMismatch" and function in item[4]
        for item in extra), f"missed wrong caller for {function}: {extra}")
    wrong = analyze(typed.replace("): Str", "): ArrayRef<Int>").replace("): Int", "): ArrayRef<Int>"))
    require(any(k[3] == "TypeMismatch" and k[4].startswith("return:")
                for k in errors(wrong) - errors(updated)), f"missed wrong result for {function}")
    return dict(function=function, signature=signature, unchecked=updated["unchecked"])


def short_read_control(binary, path, raw):
    # Change just the four field readers and seven lookaheads in this release.
    pattern = (r'\bunpack\s*(?:\("(?:V|Q<)"\s*,\s*\$b\)|"[Cv]", \$b|'
               r'"(?:v|V|Q<)",\s+peekAtOffset\(.*?\)(?=;))')
    guarded, edits = re.subn(pattern, lambda m: f'(scalar({m[0]}) // die "short read")',
                             path.read_text())
    require(edits == 11, "field readers changed")
    path.write_text(guarded)
    result = check(binary, [path])[0]
    require(not errors(result) - errors(raw) and raw["errors"] - result["errors"] >= 40
            and result["unchecked"] <= raw["unchecked"], "short read control failed")
    # The newly indexed constructor supplies two numeric storage bounds.
    # A failed search returns an empty list, independently of short reads.
    site = "my ($offset, $size) = findCentralDirectoryOffset($fh);"
    require(guarded.count(site) == 1, "directory lookup changed")
    path.write_text(guarded.replace(
        site, site + " return () unless defined $offset && defined $size;"))
    checked = check(binary, [path])[0]
    removed = errors(result) - errors(checked)
    require(not errors(checked) - errors(result) and checked["errors"] <= 69
            and checked["unchecked"] <= result["unchecked"]
            and {k[1] for k in removed} == {5697, 5698}, "directory result control failed")
    # The ZIP64 locator reads a separate buffer outside the field readers.
    locator = 'unpack "Q<", substr($buffer,  8, 8)'
    source = path.read_text()
    require(source.count(locator) == 1, "locator read changed")
    path.write_text(source.replace(locator, f'scalar({locator}) // die "short locator"'))
    final = check(binary, [path])[0]
    require(not errors(final) - errors(checked) and final["errors"] <= 67
            and final["unchecked"] <= checked["unchecked"]
            and {k[1] for k in errors(checked) - errors(final)} == {5843, 5848, 5851},
            "locator control failed")
    return dict(edits=edits + 2, after_reads=result["errors"], after_directory=checked["errors"],
                errors=final["errors"], unchecked=final["unchecked"])


def scripts(archives):
    for url, digest, members in ARCHIVES:
        data = archive_bytes(url, digest, archives)
        release = Path(url).name.removesuffix(".tar.gz").removesuffix(".tar.xz")
        with tarfile.open(fileobj=io.BytesIO(data)) as tar:
            for name in members:
                entry = tar.getmember(f"{release}/{name}")
                require(entry.isfile(), f"unexpected member {name}")
                yield release, Path(name).name, tar.extractfile(entry).read()


def audit(path, report, rows):
    wanted = Counter()
    hints = Counter((d["line"], d["column"]) for d in report["diagnostics"]
                    if d["code"] == "Unchecked")
    for row in rows:
        if row["file"] != path.name:
            continue
        pos = (int(row["line"]), int(row["column"]))
        require(hints[pos] <= int(row["unchecked"]), f"new hint at {path.name} {pos}")
        wanted[(str(path), *pos, row["code"], row["diagnostic"])] += 1
    observed = errors(report)
    require(observed == wanted, f"{path.name} added {observed - wanted}, removed {wanted - observed}")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--archives", type=Path)
    cli.add_argument("--baseline", type=Path)
    cli.add_argument("--binary", type=Path, default=Path("target/release/kataron"))
    args = cli.parse_args()
    with (Path(__file__).parent / "audit" / "perl-audit-scripts.csv").open(encoding="utf-8") as src:
        rows = list(csv.DictReader(src))
    totals = Counter()
    for release, name, data in scripts(args.archives):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, name)
            path.write_bytes(data)
            raw = check(args.binary, [path])[0]
            audit(path, raw, rows)
            require(not any(k[3] == "Syntax" for k in errors(raw)), f"parser error: {name}")
            item = dict(release=release, name=name, lines=len(data.splitlines()),
                        errors=raw["errors"], unchecked=raw["unchecked"], symbols=len(raw["types"]))
            totals.update({k: item[k] for k in ("lines", "errors", "unchecked", "symbols")})
            if args.baseline:
                previous = check(args.baseline, [path])[0]
                item["baseline"] = compare_types(previous, raw)
                item["added"] = sum((errors(raw) - errors(previous)).values())
                item["removed"] = sum((errors(previous) - errors(raw)).values())
            if name == "zipdetails":
                item["guarded"] = short_read_control(args.binary, path, raw)
                totals["removed_by_guards"] = raw["errors"] - item["guarded"]["errors"]
                path.write_bytes(data)
            if name in ANNOTATIONS:
                item["typed"] = controls(args.binary, path, raw)
            print(json.dumps(item), flush=True)
    require(totals["errors"] == len(rows), "unmatched audit entries")
    require(totals["lines"] == 25194 and totals["symbols"] >= 4006, "incomplete script coverage")
    require(totals["unchecked"] <= 1450 and totals["errors"] - totals["removed_by_guards"] <= 92, "script regression")


if __name__ == "__main__":
    main()
