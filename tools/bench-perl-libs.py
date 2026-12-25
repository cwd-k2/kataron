"""Static corpus checks on pinned Perl distributions. Requires Linux and Python 3.10+."""
import argparse
import csv
from collections import Counter
from dataclasses import dataclass
import hashlib
import io
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tarfile
import tempfile
import time
from urllib.request import urlopen


@dataclass(frozen=True)
class Case:
    archive: str
    sha256: str
    package: str
    method: str
    original: str
    annotated: str
    result: str
    valid: str
    invalid: str
    extra: tuple[str, ...] = ()


CASES = [
    Case(
        "S/SR/SRI/Mojolicious-9.55.tar.gz",
        "44e03b811aae4f3de13917e5459619df1f58a6d0a76bac34593da5e80b91259c",
        "Mojo::Collection", "size",
        "sub size { scalar @{$_[0]} }",
        "sub size<a: Type>($self: ArrayRef<a>): Int { scalar @$self }",
        "Int", "[1, 2]", "'bad'",
    ),
    Case(
        "T/TO/TOBYINK/Type-Tiny-2.010001.tar.gz",
        "cd583e4983039f35052d490f0c4439124ba667d4f09c4e3aec47de5200f9921a",
        "Eval::TypeTiny::CodeAccumulator", "code",
        r'sub code        { join( "\n", @{ $_[0]{code} } ) }',
        r'sub code($self: +{code: ArrayRef<Str>}): Str { join( "\n", @{ $self->{code} } ) }',
        "Str", "+{code => ['a', 'b']}", "+{code => [10]}",
    ),
    Case(
        "H/HM/HMBRAND/DBI-1.656.tgz",
        "ab5f2b9aef00951ed4598723d6131a00b03e68193478dd5e5f211015520a6ef0",
        "DBI::Util::CacheMemory", "size",
        "sub size {\n    my $c = $cache{ shift->{namespace} };",
        "sub size($self: +{namespace: Str}): Int {\n    my $c = $cache{ $self->{namespace} };",
        "Int", "+{namespace => 'test'}", "+{namespace => 1}", ("DBI.pm",),
    ),
    Case(
        "H/HA/HAARG/Moo-2.005005.tar.gz",
        "fb5a2952649faed07373f220b78004a9c6aba387739133740c1770e9b1f4b108",
        "Moo::HandleMoose::_TypeMap",
        "EXISTS",
        "sub EXISTS   { exists $_[0]->{$_[1]} }",
        "sub EXISTS($self: HashRef<Str>, $key: Str): Bool { exists $self->{$key} }",
        "Bool",
        "+{k => 'v'}, 'k'",
        "+{k => 'v'}, 3",
    ),
    Case(
        "O/OA/OALDERS/URI-5.40.tar.gz",
        "ef5d2ef099a1a24a6e83ffe543de73337805d3d39c00b84fa205d725ad1a1b63",
        "URI::_idna",
        "decode",
        "sub decode {\n    my $domain = shift;",
        "sub decode($domain: Str): Str {\n",
        "Str",
        "'example.com'",
        "1",
    ),
    Case(
        "D/DR/DROLSKY/DateTime-1.68.tar.gz",
        "dddaf4a0def18dce6b301079881a17b4a8c91184ae3fa3dc58723a3005eab9d3",
        "DateTime::Duration",
        "delta_days",
        "sub delta_days        { $_[0]->{days} }",
        "sub delta_days($self: +{days: Int}): Int { $self->{days} }",
        "Int",
        "+{days => 7}",
        "+{days => 'bad'}",
    ),
    Case(
        "M/MI/MIYAGAWA/Plack-1.0057.tar.gz",
        "01cfe036276703f62cf6c1cec7c7e630420677498dfa7bc333ad88eca9d7a765",
        "Plack::Util",
        "class_to_file",
        "sub class_to_file {\n    my $class = shift;",
        "sub class_to_file($class: Str): Str {\n",
        "Str",
        "'Plack::Request'",
        "1",
    ),
    Case(
        "R/RI/RIBASUSHI/DBIx-Class-0.082844.tar.gz",
        "e0784e3861a197ad5aa17396f18901f0aaa8bab04a4330cb50038337ec30ca7f",
        "DBIx::Class::Storage::DBI::ACCESS",
        "sqlt_type",
        "sub sqlt_type { 'ACCESS' }",
        "sub sqlt_type($class: Str): Str { 'ACCESS' }",
        "Str",
        "'DBIx::Class::Storage::DBI::ACCESS'",
        "1",
    ),
    Case(
        "E/EX/EXODIST/Test-Simple-1.302226.tar.gz",
        "caddb962eeb0fb3ee474e2b25beed30254638d74407106bbc12bf25e3118ec80",
        "Test2::Event::Encoding",
        "summary",
        "sub summary { 'Encoding set to ' . $_[0]->{+ENCODING} }",
        "sub summary($self: +{encoding: Str}): Str { 'Encoding set to ' . $self->{encoding} }",
        "Str",
        "+{encoding => 'utf8'}",
        "+{encoding => 0}",
    ),
]


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def extract(case, root, archives):
    name = Path(case.archive).name
    if archives:
        data = (archives / name).read_bytes()
    else:
        with urlopen("https://cpan.metacpan.org/authors/id/" + case.archive, timeout=60) as src:
            data = src.read()
    require(hashlib.sha256(data).hexdigest() == case.sha256, f"SHA-256 mismatch for {name}")
    paths = []
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        for entry in tar:
            if not entry.isfile():
                continue
            path = Path(entry.name)
            require(not path.is_absolute() and ".." not in path.parts, entry.name)
            rel = Path(*path.parts[1:])
            if not (rel.is_relative_to("lib") and rel.suffix == ".pm" or str(rel) in case.extra):
                continue
            dest = root / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(tar.extractfile(entry).read())
            paths.append(dest)
    return sorted(paths)


def check(binary, files):
    # Per-process peak RSS, including CLI JSON serialization. Decode outside the timer.
    with tempfile.TemporaryFile() as output:
        start = time.perf_counter()
        with subprocess.Popen([binary, "--no-project-rules", "--json", "--types", *files],
                              stdout=output) as proc:
            _, status, usage = os.wait4(proc.pid, 0)
            proc.returncode = os.waitstatus_to_exitcode(status)
        elapsed = round((time.perf_counter() - start) * 1000, 1)
        require(proc.returncode in (0, 1), f"checker exited {proc.returncode}")
        output.seek(0)
        report = json.load(output)
    require(report["files"] == len(files), "incomplete corpus")
    require(proc.returncode == int(report["errors"] > 0), "inconsistent exit status")
    require(not any(d["message"] == "inference did not converge" for d in report["diagnostics"]),
            "non-converging inference")
    return report, elapsed, usage.ru_maxrss


def measure(args, files):
    times = []
    peak = 0
    baseline = None
    for _ in range(args.runs):
        report, ms, kib = check(args.binary, files)
        if baseline is None:
            baseline = report
        else:
            require(report == baseline, "inconsistent analysis")
        times.append(ms)
        peak = max(peak, kib)
        del report
    return baseline, dict(errors=baseline["errors"], unchecked=baseline["unchecked"],
                          median_ms=median(times), peak_kib=peak)


def errors(report):
    return Counter((d["file"], d["line"], d["column"], d["code"], d["message"])
                   for d in report["diagnostics"] if d["severity"] == "error")


def editor_check(binary, client, good, bad, expected):
    """Open a client inside the full workspace, break the call and repair it."""
    uri = client.as_uri()
    messages = [
        dict(id=1, method="initialize", params=dict(rootUri=client.parent.as_uri(), capabilities={})),
        dict(method="initialized", params={}),
        dict(method="textDocument/didOpen", params=dict(
            textDocument=dict(uri=uri, version=1, text=good, languageId="perl"))),
    ]
    for version, text in [(2, bad), (3, good)]:
        messages.append(dict(method="textDocument/didChange", params=dict(
            textDocument=dict(uri=uri, version=version), contentChanges=[dict(text=text)])))
    messages.extend([dict(id=2, method="shutdown", params=None), dict(method="exit", params=None)])
    stream = bytearray()
    for msg in messages:
        body = json.dumps(dict(jsonrpc="2.0", **msg)).encode()
        stream.extend(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
    reply = subprocess.run([binary], input=stream, stdout=subprocess.PIPE, check=True, timeout=60)
    data = reply.stdout
    observed = []
    while data:
        header, data = data.split(b"\r\n\r\n", 1)
        length = int(header.split(b":", 1)[1])
        msg = json.loads(data[:length])
        data = data[length:]
        if msg.get("method") != "textDocument/publishDiagnostics":
            continue
        params = msg["params"]
        if params["uri"] == uri:
            observed.append((params["version"], [
                (d["code"], d["range"]["start"]["line"], d["range"]["start"]["character"])
                for d in params["diagnostics"]]))
    require(observed == [(1, []), (2, [expected]), (3, [])], f"LSP diagnostics: {observed}")


def audit(case, root, report):
    """Recheck every historical anchor, including multiple errors on one expression."""
    archive = Path(case.archive).name
    with Path(__file__).with_name("perl-audit.csv").open(encoding="utf-8") as src:
        rows = [r for r in csv.DictReader(src)
                if archive in (r["distribution"] + ".tar.gz", r["distribution"] + ".tgz")]
    if not rows:
        return 0
    wanted = Counter()
    hints = Counter((d["file"], d["line"], d["column"]) for d in report["diagnostics"]
                    if d["code"] == "Unchecked")
    for row in rows:
        path = root / row["file"]
        require(path.is_file(), f"missing audit source {path}")
        key = (str(path), int(row["line"]), int(row["column"]))
        require(hints[key] <= int(row["prior_unchecked"]), f"new Unchecked at {key}")
        if row["outcome"] == "retain":
            wanted[key + (row["code"], row["diagnostic"])] += 1
    require(errors(report) == wanted, f"unexpected errors in {archive}")
    return len(rows)


def compare_types(old, new):
    # Diagnostics do not account for every unknown inside an inferred type.
    # A less specific type can be correct, e.g. an open positional argument.
    def partial(report):
        return {(t["file"], t["line"], t["column"], t["name"]): "Unchecked" in t["type"]
                for t in report["types"]}

    before, after = partial(old), partial(new)
    common = before.keys() & after.keys()
    return dict(errors=old["errors"], unchecked=old["unchecked"], shared=len(common),
                became_complete=sum(before[k] and not after[k] for k in common),
                became_partial=sum(not before[k] and after[k] for k in common))


def exercise(case, root, args):
    files = extract(case, root, args.archives)
    module = root / "lib" / (case.package.replace("::", "/") + ".pm")
    result = dict(archive=Path(case.archive).name, files=len(files),
                  lines=sum(len(f.read_bytes().splitlines()) for f in files))
    raw, result["raw"] = measure(args, files)
    if args.baseline:
        old, _, _ = check(args.baseline, files)
        result["baseline"] = compare_types(old, raw)
        del old
    if case.extra == ("DBI.pm",):
        # This optional emulation layer installs an alternative package DBI.
        shim = root / "lib/DBI/W32ODBC.pm"
        for label, group in (("emulation", [shim]), ("core", [p for p in files if p != shim])):
            profile, result[label] = measure(args, group)
            require(profile["errors"] == 0, f"errors in DBI {label}")
    result["audited"] = audit(case, root, raw)
    initial_errors = errors(raw)
    del raw
    source = module.read_text(encoding="utf-8")
    marker = "package " + case.package + ";"
    require(source.count(marker) >= 1 and source.count(case.original) == 1, "source drift")
    # Keep all line numbers stable for comparing diagnostics in the full corpus.
    typed = source.replace(marker, marker + " use Kataron;", 1).replace(case.original, case.annotated)
    module.write_text(typed, encoding="utf-8")
    updated, result["typed"] = measure(args, files)
    require(errors(updated) == initial_errors, f"changed workspace errors for {case.package}")
    signature, = [s for s in updated["types"]
                  if s["file"] == str(module) and s["name"] == case.method]
    result["signature"] = signature["type"]
    require("Unchecked" not in signature["type"] and signature["type"].endswith(" -> " + case.result),
            "missing contract")
    client = root / "client.pl"

    def caller(arg):
        return f"use Kataron; my $value: {case.result} = {case.package}::{case.method}({arg});\n"

    for arg, wrong in ((case.valid, False), (case.invalid, True)):
        client.write_text(caller(arg))
        report, _, _ = check(args.binary, [module, client])
        calls = [(d["code"], d["line"]) for d in report["diagnostics"] if d["file"] == str(client)]
        require(report["errors"] == int(wrong) and calls == ([("TypeMismatch", 1)] if wrong else []),
                f"unexpected consumer diagnostics for {case.package}: {calls}")
        if not wrong:
            result["module_unchecked"] = report["unchecked"]
    if args.lsp:
        issue, = [d for d in report["diagnostics"] if d["file"] == str(client)]
        expected = (issue["code"], issue["line"] - 1, issue["column"] - 1)
        client.write_text(caller(case.valid))
        editor_check(args.lsp, client, caller(case.valid), caller(case.invalid), expected)
        result["lsp"] = "matched CLI and cleared after repair"
    other = "Str" if case.result == "Int" else "Int"
    broken = case.annotated.replace("): " + case.result, "): " + other)
    module.write_text(typed.replace(case.annotated, broken), encoding="utf-8")
    report, _, _ = check(args.binary, [module])
    require(report["errors"] == 1 and any(
        d["code"] == "TypeMismatch" and d["message"].startswith("return:")
        for d in report["diagnostics"]), "missed incorrect return contract")
    result["controls"] = "valid caller accepted, bad argument and bad return rejected"
    print(json.dumps(result), flush=True)
    return result["audited"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path, help="read the pinned archives here without network")
    parser.add_argument("--binary", type=Path, default=Path("target/release/kataron-check"))
    parser.add_argument("--baseline", type=Path, help="compare raw types with an older checker")
    parser.add_argument("--lsp", type=Path, help="also test unsaved edits with this kataron-lsp")
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("runs must be positive")
    audited = 0
    for case in CASES:
        with tempfile.TemporaryDirectory() as tmp:
            audited += exercise(case, Path(tmp).resolve(), args)
    require(audited == 131, "incomplete historical audit")


if __name__ == "__main__":
    main()
