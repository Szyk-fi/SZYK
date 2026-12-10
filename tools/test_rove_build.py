"""Run: python3 -m unittest discover -s tools -p test_rove_build.py"""
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import rove_build as rb


class CleanupTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.examples = self.root / "target/release/examples"
        self.examples.mkdir(parents=True)
        self.stable = self.executable(rb.NAME, b"new")
        self.current = self.examples / (rb.NAME + "-" + "a" * 16)
        os.link(self.stable, self.current)
        self.old = self.executable(rb.NAME + "-" + "b" * 16, b"old")
        self.other = self.executable("rove_mi_rk3588-" + "c" * 16, b"other")
        self.dep = self.examples / (rb.NAME + "-" + "b" * 16 + ".d")
        self.dep.write_text("dep")
        self.saved = self.root / "saves"
        self.saved.mkdir()
        (self.saved / "project.json").write_text("{}")
        self.link = self.examples / (rb.NAME + "-" + "d" * 16)
        self.link.symlink_to(self.old)

    def executable(self, name, data):
        p = self.examples / name
        p.write_bytes(data)
        p.chmod(0o755)
        return p

    def test_only_old_executable_deleted(self):
        self.assertEqual(rb.prune(self.stable, self.examples), [(str(self.old), 3)])
        self.assertFalse(self.old.exists())
        for p in (self.stable, self.current, self.other, self.dep, self.saved / "project.json"):
            self.assertTrue(p.exists(), p)
        self.assertTrue(self.link.is_symlink())

    def test_no_current_hash_skips(self):
        self.current.unlink()
        self.assertEqual(rb.prune(self.stable, self.examples), [])
        self.assertTrue(self.old.exists())

    def test_copy_layout(self):
        self.current.unlink()
        self.executable(self.current.name, b"new")
        self.assertEqual(rb.prune(self.stable, self.examples), [(str(self.old), 3)])
        self.assertTrue(self.current.exists())

    def test_failed_build_preserves_old(self):
        class FakeProcess:
            stdout = [json.dumps({"reason": "build-finished", "success": False})]
            def __enter__(self): return self
            def __exit__(self, *args): pass
            def wait(self): return 1
        with patch.object(rb.subprocess, "Popen", return_value=FakeProcess()):
            with self.assertRaises(RuntimeError):
                rb.build(self.root)
        self.assertTrue(self.old.exists())

    def test_successful_build_prunes(self):
        events = [
            {"reason":"compiler-artifact","target":{"name":rb.NAME,"kind":["example"]},
             "executable":str(self.stable)},
            {"reason":"build-finished","success":True},
        ]
        class FakeProcess:
            stdout = [json.dumps(e) for e in events]
            def __enter__(self): return self
            def __exit__(self, *args): pass
            def wait(self): return 0
        with patch.object(rb.subprocess, "Popen", return_value=FakeProcess()):
            self.assertEqual(rb.build(self.root), self.stable)
        self.assertFalse(self.old.exists())
        self.assertTrue(self.current.exists())


if __name__ == "__main__":
    unittest.main()
