#!/usr/bin/env python3
"""Exercise the reviewed batch workflow with disposable Git repositories."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import dsp_batch as batch


def write_json(path, data):
    path.write_text(json.dumps(data), encoding="utf-8")
    return batch.digest(path.read_bytes())


def put(root, path, text):
    file = root / path
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, encoding="utf-8")


class BatchTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.repo = self.directory / "repo"
        self.source = self.directory / "source"
        for root in (self.repo, self.source):
            root.mkdir()
            batch.git(root, "init", "-q")
            batch.git(root, "config", "user.email", "test@example.invalid")
            batch.git(root, "config", "user.name", "Batch Test")
        put(self.source, "algorithm.c", "int algorithm(void) { return 1; }\n")
        self.commit(self.source)
        source_rev = batch.git(self.source, "rev-parse", "HEAD").decode().strip()
        put(self.repo, batch.DSP + "src/lib.rs", "// old\n")
        put(self.repo, batch.INVENTORY, "category\tsubcategory\tid\tmodule\tsymbol\tprocessing\tstorage\tqualification\n"
            "effects\tdelay\told\tdelay\tOld\tsample\tinline\tunqualified\n")
        # These are fixture gates, not the real ROVE harness.
        put(self.repo, "rove-next/tools/dsp_validation.py", "print('fixture inventory')\n")
        put(self.repo, "rove-next/harness/check.py", "import sys\nprint('fixture ' + sys.argv[1])\n")
        self.commit(self.repo)
        self.base = batch.git(self.repo, "rev-parse", "HEAD").decode().strip()
        self.queue = self.directory / "queue.json"
        self.plan = self.directory / "plan.json"
        self.patch = self.directory / "kernel.patch"
        identity = {"library": "fixture", "module": "algorithm", "revision": source_rev}
        self.queue_data = {"schema": 1, "packages": [{
            **identity, "approved": False, "license_review": "permissive-evidence",
            "files": [{**identity, "path": "algorithm.c",
                       "sha256": batch.digest((self.source / "algorithm.c").read_bytes())}]}]}
        self.plan_data = {"schema": 1, "base": self.base, "queue_sha256": write_json(self.queue, self.queue_data),
                          "packages": [{**identity, "approved": True, "reviewer": "fixture owner",
                                        "source_checkout": str(self.source), "patch": self.patch.name,
                                        "license_evidence": "fixture only",
                                        "implementation_notes": "fixture tested"}]}
        self.make_patch()

    @staticmethod
    def commit(root):
        batch.git(root, "add", ".")
        batch.git(root, "commit", "-qm", "test")

    def make_patch(self, forbidden=None, qualification="unqualified", add_test=True):
        put(self.repo, batch.DSP + "src/lib.rs", "// old\n// new algorithm\n")
        if add_test:
            put(self.repo, batch.DSP + "tests/new_kernel.rs", "// example test file\n")
        inventory = self.repo / batch.INVENTORY
        with inventory.open("a", encoding="utf-8") as handle:
            handle.write("effects\tdelay\tnew\tdelay\tNew\tsample\tinline\t" + qualification + "\n")
        if forbidden:
            put(self.repo, forbidden, "unapproved edit\n")
        batch.git(self.repo, "add", ".")
        self.patch.write_bytes(batch.git(self.repo, "diff", "--cached", "--binary"))
        batch.git(self.repo, "reset", "--hard", self.base)
        self.plan_data["packages"][0]["patch_sha256"] = batch.digest(self.patch.read_bytes())
        write_json(self.plan, self.plan_data)

    def prepare(self):
        return batch.prepare(self.repo, self.queue, self.plan)

    def test_preflight_leaves_queue_unapproved(self):
        self.assertEqual(len(self.prepare()[3]), 1)
        self.assertFalse(json.loads(self.queue.read_text())["packages"][0]["approved"])

    def test_requires_explicit_review_even_for_permissive_evidence(self):
        self.plan_data["packages"][0]["approved"] = False
        write_json(self.plan, self.plan_data)
        with self.assertRaisesRegex(ValueError, "explicit approval"):
            self.prepare()

    def test_rejects_queue_mutation(self):
        self.queue.write_bytes(self.queue.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "different queue"):
            self.prepare()

    def test_rejects_source_digest_mismatch(self):
        self.queue_data["packages"][0]["files"][0]["sha256"] = "0" * 64
        self.plan_data["queue_sha256"] = write_json(self.queue, self.queue_data)
        write_json(self.plan, self.plan_data)
        with self.assertRaisesRegex(ValueError, "source digest mismatch"):
            self.prepare()

    def test_rejects_patch_digest_mismatch(self):
        self.patch.write_bytes(self.patch.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "patch digest mismatch"):
            self.prepare()

    def test_rejects_duplicate_review(self):
        self.plan_data["packages"] *= 2
        write_json(self.plan, self.plan_data)
        with self.assertRaisesRegex(ValueError, "unknown or duplicate"):
            self.prepare()

    def test_success_isolated_from_dirty_primary_checkout(self):
        put(self.repo, "rove-next/harness/check.py", "raise RuntimeError('primary checkout untouched')\n")
        dirty = batch.git(self.repo, "status", "--porcelain")
        output = self.directory / "run"
        result = batch.execute(self.repo, output, *self.prepare())
        self.assertEqual(result["status"], "validated-unqualified")
        self.assertEqual(result["gates"], {"inventory": 0, "fast": 0, "full": 0})
        self.assertEqual(batch.git(self.repo, "status", "--porcelain"), dirty)
        self.assertEqual(batch.git(self.repo, "rev-parse", "HEAD").decode().strip(), self.base)
        self.assertEqual(batch.git(output / "worktree", "rev-parse", "HEAD").decode().strip(), self.base)
        self.assertTrue((output / "full.log").is_file())
        self.assertEqual(json.loads((output / "report.json").read_text()), result)
        with self.assertRaises(FileExistsError):
            batch.execute(self.repo, output, *self.prepare())

    def test_two_patches_in_order_share_inventory(self):
        batch.git(self.repo, "apply", "--index", str(self.patch))
        self.commit(self.repo)
        put(self.repo, batch.DSP + "src/lib.rs", "// old\n// new algorithm\n// second algorithm\n")
        put(self.repo, batch.DSP + "tests/second.rs", "// second test\n")
        with (self.repo / batch.INVENTORY).open("a", encoding="utf-8") as handle:
            handle.write("effects\tdelay\tsecond\tdelay\tSecond\tsample\tinline\tunqualified\n")
        batch.git(self.repo, "add", ".")
        second = self.directory / "second.patch"
        second.write_bytes(batch.git(self.repo, "diff", "--cached", "--binary"))
        batch.git(self.repo, "reset", "--hard", self.base)
        candidate = {**self.queue_data["packages"][0], "module": "second"}
        self.queue_data["packages"].append(candidate)
        self.plan_data["queue_sha256"] = write_json(self.queue, self.queue_data)
        self.plan_data["packages"].append({**self.plan_data["packages"][0],
                                          "module": "second", "patch": second.name,
                                          "patch_sha256": batch.digest(second.read_bytes())})
        write_json(self.plan, self.plan_data)
        output = self.directory / "run"
        result = batch.execute(self.repo, output, *self.prepare())
        self.assertEqual(len(result["packages"]), 2)
        self.assertEqual(result["status"], "validated-unqualified")
        self.assertTrue((output / "worktree" / batch.DSP / "tests/second.rs").is_file())
        self.assertEqual(batch.git(self.repo, "status", "--porcelain"), b"")

    def assert_rejected_before_gates(self, message):
        output = self.directory / "run"
        with self.assertRaisesRegex(ValueError, message):
            batch.execute(self.repo, output, *self.prepare())
        report = json.loads((output / "report.json").read_text())
        self.assertEqual(report["status"], "failed")
        self.assertEqual(report["gates"], {})
        self.assertFalse((output / "fast.log").exists())
        self.assertEqual(batch.git(self.repo, "status", "--porcelain"), b"")

    def test_protected_file_patch_is_rejected(self):
        self.make_patch(forbidden="rove-next/harness/check.py")
        self.assert_rejected_before_gates("batch scope forbids")

    def test_qualification_change_rejected(self):
        self.make_patch(qualification="qualified")
        self.assert_rejected_before_gates("qualification")

    def test_missing_test_rejected(self):
        self.make_patch(add_test=False)
        self.assert_rejected_before_gates("each patch must add")

    def test_gate_failure_is_not_validation(self):
        put(self.repo, "rove-next/harness/check.py", "import sys\nsys.exit(9)\n")
        self.commit(self.repo)
        self.plan_data["base"] = batch.git(self.repo, "rev-parse", "HEAD").decode().strip()
        write_json(self.plan, self.plan_data)
        output = self.directory / "run"
        with self.assertRaisesRegex(ValueError, "fast gate failed"):
            batch.execute(self.repo, output, *self.prepare())
        result = json.loads((output / "report.json").read_text())
        self.assertEqual(result["status"], "failed")
        self.assertEqual(result["gates"], {"inventory": 0, "fast": 9})
        self.assertNotIn("validated_tree", result)
        self.assertFalse((output / "full.log").exists())


if __name__ == "__main__":
    unittest.main()
