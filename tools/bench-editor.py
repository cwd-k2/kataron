"""Warm end-to-end LSP measurements in the pinned Perl workspaces."""
import argparse
import json
import math
from pathlib import Path
import runpy
import signal
import subprocess
import tempfile
import time

corpus = runpy.run_path(str(Path(__file__).with_name("bench-perl-libs.py")))
require = corpus["require"]


def send(proc, method, params=None, **extra):
    data = json.dumps(dict(jsonrpc="2.0", method=method, params=params, **extra)).encode()
    proc.stdin.write(f"Content-Length: {len(data)}\r\n\r\n".encode() + data)
    proc.stdin.flush()


def receive(proc):
    header = proc.stdout.readline()
    require(header.startswith(b"Content-Length:"), f"invalid LSP framing: {header}")
    length = int(header.split(b":", 1)[1])
    require(proc.stdout.readline() == b"\r\n", "missing LSP separator")
    return json.loads(proc.stdout.read(length))


def published(proc, uri, version, expected):
    while True:
        msg = receive(proc)
        if msg.get("method") != "textDocument/publishDiagnostics":
            continue
        p = msg["params"]
        if p["uri"] != uri:
            continue
        require(p["version"] == version, f"stale diagnostics: {p}")
        actual = [(d["code"], d["range"]["start"]["line"]) for d in p["diagnostics"]]
        require(actual == expected, f"expected {expected}, got {actual}")
        return


def session(proc, root, edits):
    client = root / "client.pl"
    provider = root / "lib/Price.pm"
    provider.parent.mkdir(exist_ok=True)
    source = "package Price; sub price { 40 }"
    invalid = source.replace("40", "'old'")
    good = "use Kataron;\nmy $price: Int = Price::price();\n"
    bad = good.replace("Int", "Str")
    provider.write_text(source)
    client.write_text(good)
    send(proc, "initialize", dict(rootUri=root.as_uri(), capabilities={}), id=1)
    require(receive(proc).get("id") == 1, "initialize failed")
    send(proc, "initialized", {})
    for path, text in [(provider, source), (client, good)]:
        send(proc, "textDocument/didOpen", dict(textDocument=dict(
            uri=path.as_uri(), version=1, text=text, languageId="perl")))
        published(proc, path.as_uri(), 1, [])
    samples = {"client": [], "provider": []}
    for path, kind, pair in [(client, "client", (bad, good)),
                             (provider, "provider", (invalid, source))]:
        for i in range(edits):
            version = i + 2
            start = time.perf_counter()
            send(proc, "textDocument/didChange", dict(
                textDocument=dict(uri=path.as_uri(), version=version),
                contentChanges=[dict(text=pair[i % 2])]))
            published(proc, client.as_uri(), version if path == client else edits + 1,
                      [("TypeMismatch", 1)] if i % 2 == 0 else [])
            samples[kind].append(round((time.perf_counter() - start) * 1000, 2))
            if path == provider:
                published(proc, provider.as_uri(), version, [])
    send(proc, "shutdown", id=2)
    require(receive(proc).get("id") == 2, "shutdown failed")
    send(proc, "exit")
    proc.stdin.close()
    require(proc.wait(timeout=10) == 0, "server exited unsuccessfully")
    return samples


def timeout(*_):
    raise TimeoutError("no editor response within the workspace deadline")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--archives", type=Path)
    parser.add_argument("--lsp", type=Path, default=Path("target/release/kataron-lsp"))
    parser.add_argument("--edits", type=int, default=6)
    parser.add_argument("--budget-ms", type=float)
    args = parser.parse_args()
    require(args.edits >= 2 and args.edits % 2 == 0, "edits must be positive break/repair pairs")
    signal.signal(signal.SIGALRM, timeout)
    totals = {"client": [], "provider": []}
    for case in corpus["CASES"]:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            corpus["extract"](case, root, args.archives)
            with subprocess.Popen([args.lsp], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
                signal.alarm(120)
                try:
                    samples = session(proc, root, args.edits)
                finally:
                    signal.alarm(0)
                    if proc.poll() is None:
                        proc.kill()
            for kind in totals:
                totals[kind].extend(samples[kind])
            print(json.dumps(dict(archive=Path(case.archive).name, **samples)), flush=True)
    result = {k: sorted(ts)[math.ceil(.95 * len(ts)) - 1] for k, ts in totals.items()}
    print(json.dumps(dict(p95_ms=result)))
    if args.budget_ms is not None:
        require(max(result.values()) <= args.budget_ms, "editor latency budget exceeded")


if __name__ == "__main__":
    main()
