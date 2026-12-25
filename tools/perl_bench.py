"""Common checks for the pinned Perl script and distribution suites."""
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
from urllib.request import urlopen


def archive_bytes(url, digest, archives):
    name = Path(url).name
    if archives:
        data = (archives / name).read_bytes()
    else:
        with urlopen(url, timeout=60) as src:
            data = src.read()
    require(hashlib.sha256(data).hexdigest() == digest, f"SHA-256 mismatch for {name}")
    return data


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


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


def errors(report):
    return Counter((d["file"], d["line"], d["column"], d["code"], d["message"])
                   for d in report["diagnostics"] if d["severity"] == "error")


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
