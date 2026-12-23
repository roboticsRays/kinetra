"""Offline release sync integration tests. No systemd, GitHub or production files needed."""
import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import sync


class SyncTest(unittest.TestCase):
    def release(self, n, rpm=1, arch=1):
        tag = f"v0.8.0-preview.{n}"
        assets = []
        for name in (f"Kinetra-Setup-{tag[1:]}-win64.exe",
                     f"kinetra-0.8.0-0.preview.{n}.{rpm}.redos7_3.x86_64.rpm",
                     f"kinetra-0.8.0preview{n}-{arch}-x86_64.pkg.tar.zst"):
            data = name.encode()
            sha = hashlib.sha256(data).hexdigest()
            for f, b in [(name, data), (name + ".sha256", (sha + "  " + name + "\n").encode())]:
                self.files[f] = b
                assets.append(dict(name=f, state="uploaded", size=len(b),
                                   digest="sha256:" + hashlib.sha256(b).hexdigest(),
                                   browser_download_url=sync.DOWNLOAD + tag + "/" + f))
        return dict(tag_name=tag, prerelease=True, draft=False, assets=assets)

    def download(self, url, size, stream):
        stream.write(self.files[url.split("/")[-1]])

    def run_sync(self, *entries, now=1):
        sync.sync(self.site, self.work, self.template, entries, download=self.download, now=now)

    def metadata(self):
        return [(self.site / f).read_bytes() for f in sync.META]

    def setUp(self):
        sandbox = tempfile.TemporaryDirectory()
        self.addCleanup(sandbox.cleanup)
        root = Path(sandbox.name).resolve()
        self.site = root / "site"
        self.work = root / "work"
        self.site.mkdir()
        self.work.mkdir()
        self.template = Path(__file__).with_name("index.html").read_text("utf-8")
        self.files = {}
        self.first = self.release(9)
        fields, sums = sync.fields(sync.candidate(self.first)[2])
        (self.site / "index.html").write_bytes(sync.render(self.template, fields))
        (self.site / "SHA256SUMS.txt").write_bytes(sums)
        for name, data in self.files.items():
            (self.site / name).write_bytes(data)
        self.run_sync(self.first)
        self.initial = self.metadata()

    def test_complete_releases_timer_and_revision(self):
        incomplete = self.release(12)
        incomplete["assets"].pop()
        draft = dict(self.release(13), draft=True)
        self.run_sync(incomplete, draft, self.release(10), self.release(11), self.first)
        sums, page, manifest = self.metadata()
        self.assertIn(b"0.8.0-preview.11", page)
        self.assertEqual(len(sums.splitlines()), 3)
        feed = json.loads(manifest)
        self.assertEqual(feed["release"]["tag_name"], "v0.8.0-preview.11")
        self.assertEqual(len(feed["release"]["assets"]), 3)
        self.run_sync(self.release(11, 12, 4), now=2)
        sums, page, manifest = self.metadata()
        self.assertIn(b"preview.11.12.redos", sums)
        self.assertIn(b"preview11-4-x86", page)
        self.download = lambda *args: self.fail("Identical release downloaded again")
        self.run_sync(self.release(11, 12, 4), now=50)
        self.assertEqual(json.loads(self.metadata()[2])["checked_at"], 50)
        self.assertEqual(self.metadata()[:2], [sums, page])
        with self.assertRaises(ValueError):
            self.run_sync(self.release(11, 11, 4))
        with self.assertRaises(ValueError):
            self.run_sync(self.release(10))

    def test_bad_release_preserves_previous(self):
        bad = self.release(10)
        bad["assets"][-1]["browser_download_url"] = "https://example.com/other"
        with self.assertRaises(ValueError):
            self.run_sync(bad)
        bad = self.release(11)
        bad["assets"][0]["digest"] = "sha256:" + "0"*64
        with self.assertRaises(ValueError):
            self.run_sync(bad)
        bad = self.release(12)
        bad["assets"][-1]["name"] = "../overwrite"
        with self.assertRaises(ValueError):
            self.run_sync(bad)
        self.download = lambda url, size, stream: stream.write(b"truncated")
        with self.assertRaises(ValueError):
            self.run_sync(self.release(13))
        self.assertEqual(self.metadata(), self.initial)

    def test_interruption_restores_metadata_and_preserves_manual_files(self):
        original = os.replace

        def interrupt(a, b):
            if Path(a).name == "updates.json":
                raise OSError("test failure")
            original(a, b)

        with patch.object(os, "replace", interrupt), self.assertRaises(OSError):
            self.run_sync(self.release(10))
        self.assertEqual(self.metadata(), self.initial)
        for n in (10, 11, 12):
            self.run_sync(self.release(n))
        for n in (9, 11, 12):
            self.assertTrue((self.site / self.release(n)["assets"][0]["name"]).exists())
        self.assertFalse((self.site / self.release(10)["assets"][0]["name"]).exists())
        (self.site / "index.html").write_bytes(b"manual")
        with self.assertRaises(ValueError):
            self.run_sync(self.release(13))
        self.assertEqual((self.site / "index.html").read_bytes(), b"manual")

    def test_stable_and_preview_order(self):
        self.assertGreater(sync.version_key("v0.8.0"), sync.version_key("v0.8.0-preview.123"))
        self.assertIsNone(sync.version_key("v0.8.0-preview.012"))
        self.assertIsNone(sync.version_key("v0.8.0/../x"))


if __name__ == "__main__":
    unittest.main()
