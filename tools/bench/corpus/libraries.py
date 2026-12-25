"""Static corpus checks on pinned Perl distributions. Requires Linux and Python 3.10+."""
import argparse
import csv
from collections import Counter
from dataclasses import dataclass
import io
import json
import re
from pathlib import Path
from statistics import median
import subprocess
import tarfile
import tempfile
from perl_bench import archive_bytes, audit_requirements, check, compare_types, errors, require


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
    negative: str = "TypeMismatch"
    upstream_result: str | None = None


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
    Case(
        "R/RJ/RJBS/Email-MIME-1.954.tar.gz",
        "6dd69b01435b645aecc5354d9854a70cb87641eb446a525e7ab241cefa3cc4d3",
        "Email::MIME",
        "default_header_class",
        "sub default_header_class { 'Email::MIME::Header' }",
        "sub default_header_class($class: Any): Str { 'Email::MIME::Header' }",
        "Str",
        "'Email::MIME'",
        "'Email::MIME', 2",
        negative="ArityMismatch",
    ),
    Case(
        "O/OA/OALDERS/HTTP-Message-7.04.tar.gz",
        "699f3350dbb7bd8fdc9f3b013b0c91b7c059783708443e39bc395fa33352f006",
        "HTTP::Status",
        "is_success",
        "sub is_success              ($) { $_[0] && $_[0] >= 200 && $_[0] < 300; }",
        "sub is_success($code: Int): Bool { $code >= 200 && $code < 300 }",
        "Bool",
        "204",
        "'error'",
        # The original short circuit can return its integer argument (zero).
        upstream_result="Bool | Int",
    ),
    Case(
        "E/ET/ETHER/JSON-MaybeXS-1.004008.tar.gz",
        "cd3937afa78831f80a2ad5abab6c51b9e82fca4c31e5856ea208d598db5dc867",
        "JSON::MaybeXS",
        "_choose_json_module",
        "sub _choose_json_module {",
        "sub _choose_json_module(): Str {",
        "Str",
        "",
        "42",
        negative="ArityMismatch",
    ),
    Case(
        "H/HA/HAARG/Module-Runtime-0.018.tar.gz",
        "0bf77ef68e53721914ff554eada20973596310b4e2cf1401fc958601807de577",
        "Module::Runtime",
        "module_notional_filename",
        "sub module_notional_filename($) {\n    &check_module_name;\n    my($name) = @_;",
        "sub module_notional_filename($name: Str): Str {\n    check_module_name($name);\n",
        "Str",
        "'My::Module'",
        "1",
    ),
    Case(
        "M/MI/MITHALDU/PPI-1.236.tar.gz",
        "c6674b349c0b7d9a6d668e789a5e5215477d88ed4c8203aa69a2a50085308aec",
        "PPI::Token",
        "length",
        "sub length { CORE::length($_[0]->{content}) }",
        "sub length($self: +{content: Str}): Int { CORE::length($self->{content}) }",
        "Int",
        "+{content => 'abc'}",
        "+{content => 1}",
    ),
    Case(
        "D/DA/DAGOLDEN/Path-Tiny-0.150.tar.gz",
        "ff20713d1a14d257af9c78209001f40dc177e4b9d1496115cbd8726d577946c7",
        "Path::Tiny",
        "_is_root",
        "sub _is_root {\n    return IS_WIN32() ? ( $_[0] =~ /^$WIN32_ROOT\\z/ ) : ( $_[0] eq '/' );",
        "sub _is_root($path: Str): Bool {\n    return IS_WIN32() ? ( $path =~ /^$WIN32_ROOT\\z/ ) : ( $path eq '/' );",
        "Bool",
        "'/'",
        "7",
    ),
    Case(
        "E/ET/ETHER/Try-Tiny-0.32.tar.gz",
        "ef2d6cab0bad18e3ab1c4e6125cc5f695c7e459899f512451c8fa3ef83fa7fc0",
        "Try::Tiny",
        "checked_value",
        "use strict;",
        "use strict; sub checked_value($value: Int): Int { my $answer = 0; try { $answer = $value }; return $answer; }",
        "Int",
        "4",
        "'bad'",
    ),
    Case(
        "E/ET/ETHER/YAML-Tiny-1.78.tar.gz",
        "b6675c2a8a07bc0e82e3b2626ceb17b55e1329f29802de7a5149dd26ab189eee",
        "YAML::Tiny",
        "_unquote_single",
        "sub _unquote_single {\n    my ($self, $string) = @_;",
        "sub _unquote_single($self: Any, $string: Str): Str {\n",
        "Str",
        "'YAML::Tiny', 'abc'",
        "'YAML::Tiny', 1",
    ),
    Case(
        "O/OA/OALDERS/libwww-perl-6.83.tar.gz",
        "e75f0fa9d3c6f0daf5a5a72fa9f8b1c9c0d23e3a84a8522ccb4f835232b95505",
        "LWP::UserAgent",
        "_agent",
        "sub _agent { \"libwww-perl/$VERSION\" }",
        "sub _agent($class: Any): Str { \"libwww-perl/$VERSION\" }",
        "Str",
        "'LWP::UserAgent'",
        "'LWP::UserAgent', 1",
        negative="ArityMismatch",
    ),
]


# Independent challenge set. Keep the original acceptance population fixed.
SURVEY = [
    Case(
        "I/IS/ISHIGAKI/JSON-PP-4.16.tar.gz",
        "8bc2f162bafc42645c489905ad72540f0d3c284b360c96299095183c30cc9789",
        "JSON::PP", "get_max_depth",
        "sub get_max_depth { $_[0]->{max_depth}; }",
        "sub get_max_depth($self: +{max_depth: Int}): Int { $self->{max_depth}; }",
        "Int", "+{max_depth => 512}", "+{max_depth => 'deep'}",
    ),
    Case(
        "K/KE/KENTNL/HTML-Tree-5.07.tar.gz",
        "f0374db84731c204b86c1d5b90975fef0d30a86bd9def919343e554e31a9dbbf",
        "HTML::Element", "_int2int",
        "sub _int2int { $_[0] }",
        "sub _int2int($value: Int): Int { $value }",
        "Int", "42", "'text'",
    ),
    Case(
        "L/LE/LEEJO/CGI-4.66.tar.gz",
        "4697437688a193e3f02556e1d223015590c1f2800b40becf83dc12d5cc5ed8e1",
        "CGI::Util", "ascii2ebcdic",
        "sub ascii2ebcdic {\n  my $data = shift;",
        "sub ascii2ebcdic($data: Str): Str {\n",
        "Str", "'text'", "42",
    ),
    Case(
        "T/TO/TODDR/Template-Toolkit-3.102.tar.gz",
        "d161c89dee9b213a7c55709ea782e2dd5923dbd1215b9576612889e6e74a2e06",
        "Template::Iterator", "count",
        "sub count {\n    return $_[0]->{COUNT};",
        "sub count($self: +{COUNT: Int}): Int {\n    return $self->{COUNT};",
        "Int", "+{COUNT => 3}", "+{COUNT => 'many'}",
    ),
]


def extract(case, root, archives):
    data = archive_bytes("https://cpan.metacpan.org/authors/id/" + case.archive, case.sha256, archives)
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
    issues = baseline["diagnostics"]
    require(all(d["message"] != "inference did not converge" for d in issues),
            "inference budget exhausted")
    methods = sum(d["code"] == "Unchecked" and d["message"].startswith("unresolved method ")
                  for d in issues)
    conditional = sum(bool(t.get("requiresCalls")) for t in baseline["types"])
    paths = sum(bool(t.get("resultPath")) for t in baseline["types"])
    unverified_calls = sum(d["code"] == "Unchecked"
                           and d["message"].startswith("cannot verify argument ")
                           and " supports " in d["message"] for d in issues)
    partial = sum("Unchecked" in t["type"] for t in baseline["types"])
    return baseline, dict(unresolved_methods=methods, conditional=conditional,
                          result_paths=paths, unverified_calls=unverified_calls,
                          declarations=len(baseline["types"]), partial=partial,
                          errors=baseline["errors"], unchecked=baseline["unchecked"],
                          median_ms=median(times), peak_kib=peak)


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
    rows = []
    for ledger in ("perl-audit.csv", "perl-audit-extended.csv", "perl-audit-io.csv",
                   "perl-audit-flow.csv", "perl-audit-survey.csv", "perl-audit-backend.csv",
                   "perl-audit-dispatch.csv"):
        with (Path(__file__).parent / "audit" / ledger).open(encoding="utf-8") as src:
            rows.extend(r for r in csv.DictReader(src)
                        if archive in (r["distribution"] + ".tar.gz", r["distribution"] + ".tgz"))
    wanted = Counter()
    hints = Counter((d["file"], d["line"], d["column"]) for d in report["diagnostics"]
                    if d["code"] == "Unchecked")
    for row in rows:
        path = root / row["file"]
        require(path.is_file(), f"missing audit source {path}")
        key = (str(path), int(row["line"]), int(row["column"]))
        require(hints[key] <= int(row["prior_unchecked"]), f"new Unchecked at {key}")
        if row["outcome"] in ("retain", "review"):
            # The second ledger rechecks the same four competing DBI declarations.
            wanted[key + (row["code"], row["diagnostic"])] = 1
    require(errors(report) == wanted, f"unexpected errors in {archive}: {errors(report) - wanted}, missing {wanted - errors(report)}")
    return len(rows)


# Independent controls on disposable copies only. Never modify the raw,
# annotated or consumer workspaces when testing these preconditions.
GUARDS = {
    "Mojo/File.pm": [("canonpath getcwd;", "canonpath(getcwd() // die 'no cwd');")],
    "Mojo/Server/CGI.pm": [("my $len = $req->headers->content_length;",
        r"my $raw = $req->headers->content_length // '0'; die unless $raw =~ /^[0-9]+$/; my $len = int($raw);")],
    "DBIx/Class/Storage/DBI/Sybase.pm": [(r"return $inf =~ /v([0-9\.]+)/ ? $1 : 0;",
        r"return $inf =~ /v([0-9]+(?:\.[0-9]+)?)(?![.0-9])/ ? 0 + $1 : 0;")],
    "HTTP/Response.pm": [("my $age_v = $self->header('Age');",
        r"my $raw = $self->header('Age') // '0'; die unless $raw =~ /^[0-9]+$/; my $age_v = int($raw);")],
    "LWP/UserAgent.pm": [("my ($content_length) = $response->header('Content-length');",
        r"my $raw = $response->header('Content-length'); die if defined($raw) && $raw !~ /^[0-9]+$/; my $content_length = defined($raw) ? int($raw) : undef;")],
    "DBD/Proxy.pm": [
        ("$max_proto_ver = $server_ver_num >=",
         r"die 'invalid version' unless defined $server_ver_num && $server_ver_num =~ /^\d+(?:\.\d+)?$/;"
         " $server_ver_num = 0 + $server_ver_num; $max_proto_ver = $server_ver_num >=")
    ],
    "DBD/ExampleP.pm": [
        ("($f) = ($f =~ m/^(.*)$/);", "($f) = ($f =~ m/^(.*)$/); die 'invalid filename' unless defined $f;")
    ],
    "DBIx/Class/Storage/DBI.pm": [
        (r"my @verparts = split (/\./, $numeric_version);",
         r"my @verparts = map { die 'invalid part' unless /^\d+$/; int($_) } split (/\./, $numeric_version);")
    ],
    "Test2/IPC/Driver/Files.pm": [
        ("my ($pid, $tid) = <$fh>;", "my ($pid, $tid) = <$fh>;"
         r" die 'invalid ids' unless defined $pid && defined $tid && $pid =~ /^\d+$/ && $tid =~ /^\d+$/;"
         " ($pid,$tid)=(int($pid),int($tid));"),
        ("my ($pid, $tid, $eid) = splice(@parts, 0, 3);",
         "my ($pid, $tid, $eid) = splice(@parts, 0, 3);"
         r" die 'invalid event id' unless defined $eid && $eid =~ /^[0-9]+$/; $eid = int($eid);")
    ],
    "Mojo/UserAgent/Transactor.pm": [("$current_size = -s $file;", "$current_size = -s $file // die $!;")],
    "Plack/Util.pm": [("(-s $body) - tell($body)", "(-s $body // die $!) - tell($body)")],
    "DBI/ProfileDumper.pm": [("if (-s $fh == 0)", "if ((-s $fh // die $!) == 0)")],
    "Mojo/DOM.pm": [("_nodes($first, 1)->[0]", "(_nodes($first, 1) // [])->[0]")],
    "PPI/Element.pm": [("return $self->location()->[3];",
                        "my $loc = $self->location() or return undef; return $loc->[3];")],
    "PPI/Normal/Standard.pm": [("my $remove_pragma = map", "my $remove_pragma = { map"),
                               ("};\nsub remove_useless_pragma", "} };\nsub remove_useless_pragma")],
    "DateTime/PP.pm": [(": $EndOfLastMonthDayOfYear[$m]\n    );",
                        ": $EndOfLastMonthDayOfYear[$m]\n    ) // die 'invalid month';")],
    "DateTime.pm": [(": $QuarterLengths[ $_[0]->quarter - 1 ]\n    );",
                     ": $QuarterLengths[ $_[0]->quarter - 1 ]\n    ) // die 'invalid quarter';"),
                    ("return $self->compare($lower) > 0 && $self->compare($upper) < 0;",
                     "return ($self->compare($lower) // die 'missing lower') > 0 && ($self->compare($upper) // die 'missing upper') < 0;"),
                    (": $MonthLengths[ $_[2] - 1 ]\n    );",
                     ": $MonthLengths[ $_[2] - 1 ]\n    ) // die 'invalid month';")],
    "URI/_server.pm": [("$port == $self->default_port)", "$port == ($self->default_port // -1))")],
    "LWP/Protocol/file.pm": [("my $bytes = sysread($fh, $content, $size);",
                              "my $bytes = sysread($fh, $content, $size) // die 'read failed';")],
    "LWP/Protocol/http.pm": [("my $time_before;", "my $time_before = time;")],
}


def guarded_check(root, files, args, coverage):
    originals = {}
    try:
        for name, edits in GUARDS.items():
            path = root / "lib" / name
            if path not in files:
                continue
            originals[path] = path.read_bytes()
            data = originals[path]
            for old, new in edits:
                require(data.count(old.encode()) == 1, f"guard drift in {path}")
                data = data.replace(old.encode(), new.encode())
            path.write_bytes(data)
        require(originals, "missing repair control")
        repaired, stats = measure(args, files)
        require(not errors(repaired), f"repair failed: {errors(repaired)}")
        require(not (coverage - functions(repaired)), "guard lost a declaration")
        return stats
    finally:
        for path, data in originals.items():
            path.write_bytes(data)


def functions(report):
    return Counter((s["file"], s["name"]) for s in report["types"]
                   if not s["name"].startswith(("$", "@", "%")))


def exercise(case, root, args):
    files = extract(case, root, args.archives)
    module = root / "lib" / (case.package.replace("::", "/") + ".pm")
    result = dict(archive=Path(case.archive).name, files=len(files),
                  lines=sum(len(f.read_bytes().splitlines()) for f in files))
    raw, result["raw"] = measure(args, files)
    if args.baseline:
        old, _, _ = check(args.baseline, files)
        result["baseline"] = compare_types(old, raw)
        rows = list(audit_requirements(old, raw, root))
        result["requirements"] = Counter(r["state"] for r in rows)
        require(sum(bool(r["before"]) for r in rows) == sum(
            d["message"].startswith("cannot verify argument ") and " supports " in d["message"]
            for d in old["diagnostics"]), "incomplete baseline requirement audit")
        require(sum(bool(r["after"]) for r in rows) == result["raw"]["unverified_calls"],
                "incomplete current requirement audit")
        if args.requirements_audit:
            args.rows.extend(dict(archive=result["archive"], **r) for r in rows)
        del old
    if case.extra == ("DBI.pm",):
        # This optional emulation layer installs an alternative package DBI.
        shim = root / "lib/DBI/W32ODBC.pm"
        for label, group in (("emulation", [shim]), ("core", [p for p in files if p != shim])):
            profile, result[label] = measure(args, group)
            expected = Counter({k: count for k, count in errors(raw).items()
                                if k[3] != "DuplicateDefinition" and Path(k[0]) in group})
            require(errors(profile) == expected, f"unexpected errors in DBI {label}")
            if expected:
                result["guarded"] = guarded_check(root, group, args, functions(profile))
    result["audited"] = audit(case, root, raw)
    initial_errors = errors(raw)
    coverage = functions(raw)
    result["functions"] = coverage.total()
    if initial_errors and "core" not in result and case not in SURVEY:
        result["guarded"] = guarded_check(root, files, args, coverage)
    del raw
    source = module.read_text(encoding="utf-8")
    decl = re.search(r"(?m)^package\s+" + re.escape(case.package) + r"(?:\s+[0-9._]+)?;", source)
    require(decl, f"missing package {case.package}")
    marker = decl.group()
    require(source.count(marker) >= 1 and source.count(case.original) == 1, "source drift")
    # Keep all line numbers stable for comparing diagnostics in the full corpus.
    typed = source.replace(marker, marker + " use Kataron;", 1).replace(case.original, case.annotated)
    module.write_text(typed, encoding="utf-8")
    updated, result["typed"] = measure(args, files)
    require(errors(updated) == initial_errors, f"changed workspace errors for {case.package}")
    missing = coverage - functions(updated)
    require(not missing, f"functions lost after annotation: {missing.most_common(3)}")
    signature, = [s for s in updated["types"]
                  if s["file"] == str(module) and s["name"] == case.method]
    result["signature"] = signature["type"]
    require("Unchecked" not in signature["type"] and signature["type"].endswith(" -> " + case.result),
            "missing contract")
    client = root / "client.pl"

    def caller(arg):
        return f"use Kataron; my $value: {case.result} = {case.package}::{case.method}({arg});\n"

    module_errors = Counter({k: n for k, n in initial_errors.items() if k[0] == str(module)})
    for arg, wrong in ((case.valid, False), (case.invalid, True)):
        client.write_text(caller(arg))
        report, _, _ = check(args.binary, [module, client])
        calls = [(d["code"], d["line"]) for d in report["diagnostics"] if d["file"] == str(client)]
        observed = Counter({k: n for k, n in errors(report).items() if k[0] != str(client)})
        require(observed == module_errors and calls == ([(case.negative, 1)] if wrong else []),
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
    remaining = errors(report)
    failures = remaining - module_errors
    require(not (module_errors - remaining) and failures and all(
        code == "TypeMismatch" and message.startswith("return:")
        for _, _, _, code, message in failures), "missed incorrect return contract")
    result["controls"] = "valid caller accepted, bad argument and bad return rejected"
    print(json.dumps(result), flush=True)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path, help="read the pinned archives here without network")
    parser.add_argument("--binary", type=Path, default=Path("target/release/kataron-check"))
    parser.add_argument("--baseline", type=Path, help="compare raw types with an older checker")
    parser.add_argument("--lsp", type=Path, help="also test unsaved edits with this kataron-lsp")
    parser.add_argument("--survey", action="store_true", help="run the separate four-release challenge set")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--requirements-audit", type=Path,
                        help="write a per-argument CSV with --baseline")
    args = parser.parse_args()
    args.rows = []
    if args.requirements_audit and not args.baseline:
        parser.error("--requirements-audit requires --baseline")
    if args.runs < 1:
        parser.error("runs must be positive")
    audited = 0
    totals = Counter()
    cases = SURVEY if args.survey else CASES
    for case in cases:
        with tempfile.TemporaryDirectory() as tmp:
            stats = exercise(case, Path(tmp).resolve(), args)
            audited += stats["audited"]
            totals.update(files=stats["files"], unchecked=stats["raw"]["unchecked"],
                          declarations=stats["raw"]["declarations"],
                          complete=stats["raw"]["declarations"] - stats["raw"]["partial"],
                          methods=stats["raw"]["unresolved_methods"],
                          typed_methods=stats["typed"]["unresolved_methods"],
                          unverified=stats["raw"]["unverified_calls"],
                          typed_unverified=stats["typed"]["unverified_calls"],
                          typed=stats["typed"]["unchecked"], functions=stats["functions"])
    if args.requirements_audit:
        with args.requirements_audit.open("w", newline="", encoding="utf-8") as output:
            writer = csv.DictWriter(output, lineterminator='\n', fieldnames=list(args.rows[0]) if args.rows else [])
            writer.writeheader()
            writer.writerows(args.rows)
    require(totals["declarations"] >= (4266 if args.survey else 29024)
            and totals["complete"] >= (1615 if args.survey else 7860),
            "declaration coverage regression")
    require(max(totals["methods"], totals["typed_methods"]) <= (355 if args.survey else 4300),
            "unresolved method budget exceeded")
    require(max(totals["unverified"], totals["typed_unverified"]) <= (10 if args.survey else 340),
            "unverified structural call budget exceeded")
    if args.survey:
        require(audited == 57 + 2 and totals["files"] == 62, "incomplete survey")
        require(max(totals["unchecked"], totals["typed"]) <= 1200, "survey hint regression")
        return
    require(audited == 131 + 73 + 3 + 6 + 2 + 6 + 6 + 12, "incomplete historical audit")
    require(len(CASES) == 18 and totals["files"] == 859, "incomplete corpus")
    require(totals["functions"] >= 6559, "function coverage regression")
    require(max(totals["unchecked"], totals["typed"]) <= 7550, "unchecked budget exceeded")


if __name__ == "__main__":
    main()
