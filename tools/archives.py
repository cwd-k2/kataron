"""Fetch pinned development inputs. The runtime never consults this cache."""
import argparse
import hashlib
import os
import tempfile
from pathlib import Path
from urllib.request import urlopen


def cache_home():
    configured = Path(os.environ.get("XDG_CACHE_HOME", ""))
    if configured.is_absolute():
        return configured
    try:
        home = Path.home()
    except RuntimeError:
        return None
    return home / ".cache" if home.is_absolute() else None


def verified(data, digest, name):
    if hashlib.sha256(data).hexdigest() != digest:
        raise RuntimeError(f"SHA-256 mismatch for {name}")
    return data


def store(path, data):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        temp = Path(stream.name)
        try:
            stream.write(data)
            stream.close()
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)


def archive_bytes(url, digest, archives=None):
    name = Path(url).name
    if archives is not None:
        # Explicit offline inputs must never fall through to a download.
        return verified((archives / name).read_bytes(), digest, name)

    root = cache_home()
    path = root / "kataron" / "archives" / digest / name if root else None
    if path:
        try:
            return verified(path.read_bytes(), digest, name)
        except (OSError, RuntimeError):
            pass
    with urlopen(url, timeout=60) as response:
        data = verified(response.read(), digest, name)
    if path:
        try:
            store(path, data)
        except OSError:
            pass  # A read-only cache must not make verified input unusable.
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("digest")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.write_bytes(archive_bytes(args.url, args.digest))
