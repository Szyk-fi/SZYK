import hashlib
import pathlib
import subprocess
import tempfile
import unittest

import dsp_intake


class IntakeTests(unittest.TestCase):
    def test_pinned_inventory_and_dirty_rejection(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            def git(*args):
                subprocess.run(["git", "-C", directory, *args], check=True,
                               capture_output=True)
            git("init")
            (root / "filter.c").write_bytes(b"/* candidate */")
            (root / "LICENSE").write_bytes(b"review required")
            git("add", ".")
            git("-c", "user.name=Test", "-c", "user.email=test@example.org",
                "commit", "-m", "fixture")
            report = dsp_intake.inventory(root)
            self.assertEqual(report["status"], "unreviewed")
            self.assertIn(len(report["revision"]), (40, 64))
            self.assertEqual([x["kind"] for x in report["entries"]],
                             ["license-evidence", "source"])
            self.assertEqual(report["entries"][1]["sha256"],
                             hashlib.sha256(b"/* candidate */").hexdigest())
            (root / "filter.c").write_text("changed")
            with self.assertRaises(ValueError):
                dsp_intake.inventory(root)

    def test_reject_rove_checkout(self):
        with self.assertRaises(ValueError):
            dsp_intake.inventory(dsp_intake.ROOT)


if __name__ == "__main__":
    unittest.main()
