"""Check repository ownership using tracked paths, independent of build state."""
import re
import subprocess
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
ROOT_FILES = {".gitignore", "Cargo.lock", "Cargo.toml", "LICENSE", "README.md", "mise.toml"}
TREES = {".github", "src", "perl", "editors", "ext", "example", "tests", "docs", "tools"}
OUTPUTS = {"target", "blib", "node_modules", "__pycache__", ".ruff_cache", ".venv"}
DEVELOPMENT = ("tools/", "tests/", "docs/", "example/", ".github/")


def problem(name):
    path = PurePosixPath(name)
    if len(path.parts) == 1:
        return None if name in ROOT_FILES else "unowned root file"
    if path.parts[0] not in TREES:
        return "unowned top-level directory"
    if OUTPUTS.intersection(path.parts) or path.suffix in {".vsix", ".pyc", ".o", ".so", ".tar", ".gz", ".xz"}:
        return "generated output or downloaded archive"
    if path.name.endswith(".rules.json") and not name.startswith(("example/", "tests/fixtures/")):
        return "project rules must stay with an example or fixture"
    if name.startswith("ext/") and name != "ext/README.md":
        if name.startswith("ext/lib/") and path.suffix == ".pt":
            return None
        if name.startswith("ext/models/") and path.suffix == ".json":
            return None
        return "ext/lib owns optional .pt declarations and ext/models owns bundled JSON"
    if name.startswith("src/") and path.suffix in {".pt", ".json"}:
        return "keep data with ext or a test fixture"
    if name.startswith(("src/", "perl/lib/", "perl/xs/")) and path.suffix in {".py", ".sh", ".csv"}:
        return "development tooling belongs in tools"
    if path.suffix == ".rs" and not name.startswith(("src/", "tests/", "tools/")):
        return "Rust belongs to a workspace package, test or tool"
    return None


# Resolve literal includes relative to the source file, including multiline invocations.
INCLUDE = re.compile(r'\binclude(?:_str|_bytes)?!\s*\(\s*"([^"]+)"')


def embedded_inputs(source, text):
    for filename in INCLUDE.findall(text):
        path = (ROOT / source).parent.joinpath(filename).resolve()
        yield path.relative_to(ROOT).as_posix() if path.is_relative_to(ROOT) else str(path)


def main():
    listed = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode()
    failures = []
    tracked = set(filter(None, listed.split("\0")))
    models = {name for name in tracked if name.startswith("ext/models/")}
    embedded = set()
    for name in sorted(tracked):
        reason = problem(name)
        if reason:
            failures.append(f"{name}: {reason}")
    # Development fixtures are allowed in tests, but production Rust must
    # never depend on the presence of a developer's sample rule manifest.
    for name in sorted(tracked):
        if not name.startswith("src/") or not name.endswith(".rs"):
            continue
        path = PurePosixPath(name)
        if path.name == "tests.rs" or "tests" in path.parts:
            continue
        for target in embedded_inputs(name, (ROOT / name).read_text()):
            if target not in tracked or target.startswith((*DEVELOPMENT, "ext/lib/")):
                failures.append(f"{name}: invalid production input {target}")
            if target.startswith("ext/models/"):
                if not name.startswith("src/models/src/"):
                    failures.append(f"{name}: only kataron-models may embed API models")
                embedded.add(target)
            if target.startswith("perl/") and not name.startswith("src/emit/src/"):
                failures.append(f"{name}: only kataron-emit may embed Perl runtime code")
    for name in sorted(models ^ embedded):
        failures.append(f"{name}: model must be tracked and bundled")
    if failures:
        raise SystemExit("\n".join(failures))


if __name__ == "__main__":
    main()
