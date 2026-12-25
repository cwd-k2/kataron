"""Check repository ownership using tracked paths, independent of build state."""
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
    if name.startswith("ext/") and not (name.startswith("ext/lib/") and path.suffix == ".pt") and name != "ext/README.md":
        return "external declarations belong in ext/lib as .pt files"
    if name.startswith(("src/", "perl/lib/", "perl/xs/")) and path.suffix in {".py", ".sh", ".csv"}:
        return "development tooling belongs in tools"
    if path.suffix == ".rs" and not name.startswith(("src/", "tests/", "tools/")):
        return "Rust belongs to a workspace package, test or tool"
    return None


def main():
    listed = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode()
    failures = []
    for name in filter(None, listed.split("\0")):
        reason = problem(name)
        if reason:
            failures.append(f"{name}: {reason}")
    # Development fixtures are allowed in tests, but production Rust must
    # never depend on the presence of a developer's sample rule manifest.
    for path in (ROOT / "src").rglob("*.rs"):
        if path.name == "tests.rs" or "tests" in path.parts:
            continue
        for line in path.read_text().splitlines():
            if ("include_str!(" in line or "include_bytes!(" in line) and any(
                f"/{tree}" in line for tree in DEVELOPMENT
            ):
                failures.append(f"{path.relative_to(ROOT)}: embedded development input")
    if failures:
        raise SystemExit("\n".join(failures))


if __name__ == "__main__":
    main()
