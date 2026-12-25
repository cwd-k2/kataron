"""Verify dependency direction using Cargo's resolved workspace declarations."""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
# Maximum permitted local dependencies, including optional and build dependencies.
ALLOWED = {
    "kataron-tools": {"kataron", "kataron-project", "kataron-emit", "kataron-lsp"},
    "kataron-lsp": {"kataron", "kataron-project", "kataron-editor"},
    "kataron-editor": {"kataron"},
    "kataron-emit": {"kataron"},
    "kataron-project": {"kataron"},
    "kataron": {"kataron-logic", "kataron-models", "kataron-syntax", "kataron-types"},
    "kataron-models": {"kataron-types"},
    "kataron-types": {"kataron-logic"},
    "kataron-logic": set(),
    "kataron-syntax": set(),
}


def violations(package):
    owner = package["name"]
    if owner not in ALLOWED:
        yield f"{owner} needs an explicit workspace responsibility"
        return
    for dep in package["dependencies"]:
        name = dep["name"]
        if dep.get("path") and name not in ALLOWED[owner]:
            yield f"{owner} cannot depend on {name}"
        if name == "lsp-server" and owner != "kataron-lsp" and dep.get("kind") != "dev":
            yield f"{owner} must route the language server through kataron-lsp"
        if name == "kataron-lsp":
            alias = dep.get("rename") or name
            enabled = package["features"].get("lsp", [])
            if owner != "kataron-tools" or not dep["optional"] or f"dep:{alias}" not in enabled:
                yield f"{owner} must keep {name} behind the lsp feature"


def main():
    result = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"],
        cwd=ROOT,
    )
    packages = json.loads(result)["packages"]
    errors = [msg for pkg in packages for msg in violations(pkg)]
    for name in sorted(ALLOWED.keys() - {p["name"] for p in packages}):
        errors.append(f"{name} is missing from the workspace")
    if errors:
        raise SystemExit("\n".join(errors))


if __name__ == "__main__":
    main()
