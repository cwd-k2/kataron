import hashlib
import os
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from unittest.mock import patch

from tools.archives import archive_bytes, cache_home

URL = "https://example.invalid/input.tar.gz"
DATA = b"fixture"
DIGEST = hashlib.sha256(DATA).hexdigest()


class ArchiveCacheTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        env = patch.dict(os.environ, HOME=temp.name, XDG_CACHE_HOME=str(self.root / "cache"))
        env.start()
        self.addCleanup(env.stop)
        self.file = self.root / "cache" / "kataron" / "archives" / DIGEST / "input.tar.gz"

    def test_relative_and_empty_paths_fall_back_to_home(self):
        for value in ("", "relative"):
            os.environ["XDG_CACHE_HOME"] = value
            self.assertEqual(cache_home(), self.root / ".cache")

    @patch("tools.archives.urlopen")
    def test_reuse_and_repair(self, fetch):
        fetch.side_effect = [BytesIO(DATA), BytesIO(DATA)]
        self.assertEqual(archive_bytes(URL, DIGEST), DATA)
        self.assertEqual(self.file.read_bytes(), DATA)
        self.assertEqual(archive_bytes(URL, DIGEST), DATA)
        self.assertEqual(fetch.call_count, 1)
        self.file.write_bytes(b"damaged")
        self.assertEqual(archive_bytes(URL, DIGEST), DATA)
        self.assertEqual(self.file.read_bytes(), DATA)
        self.assertEqual(fetch.call_count, 2)

    @patch("tools.archives.urlopen")
    def test_offline_is_authoritative(self, fetch):
        with self.assertRaises(FileNotFoundError):
            archive_bytes(URL, DIGEST, self.root)
        (self.root / "input.tar.gz").write_bytes(b"damaged")
        with self.assertRaises(RuntimeError):
            archive_bytes(URL, DIGEST, self.root)
        fetch.assert_not_called()
        self.assertFalse(self.file.exists())

    @patch("tools.archives.urlopen")
    def test_corrupt_download_is_never_saved(self, fetch):
        fetch.return_value = BytesIO(b"damaged")
        with self.assertRaises(RuntimeError):
            archive_bytes(URL, DIGEST)
        self.assertFalse(self.file.exists())

    @patch("tools.archives.urlopen")
    def test_cache_is_optional(self, fetch):
        (self.root / "cache").touch()
        fetch.return_value = BytesIO(DATA)
        self.assertEqual(archive_bytes(URL, DIGEST), DATA)
