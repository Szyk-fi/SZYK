import hashlib
import pathlib
import tempfile
import unittest
from unittest.mock import patch

import dsp_audit
import scancode_backend


class AuditTests(unittest.TestCase):
    def entry(self, path="filter/biquad.c"):
        return {"path": path, "sha256": hashlib.sha256(b"test").hexdigest(),
                "review": "pending"}

    def test_detected_evidence_never_approves(self):
        manifest = {"entries": [self.entry()], "revision": "fixture"}
        scan = {"files": [{"path": "filter/biquad.c", "type": "file",
                           "detected_license_expression_spdx": "MIT",
                           "scan_errors": []}]}
        report = dsp_audit.combine(manifest, scan)
        item = report["entries"][0]
        self.assertEqual(item["families"], ["filter"])
        self.assertEqual(item["evidence_status"], "license-evidence-found")
        self.assertEqual(item["review"], "pending")
        self.assertEqual(report["status"], "unreviewed")

    def test_missing_and_failed_scans(self):
        entry = self.entry()
        self.assertEqual(dsp_audit.classify(entry, {})["evidence_status"],
                         "scan-incomplete")
        self.assertEqual(dsp_audit.classify(entry, {"scan_errors": ["failed"]})[
            "evidence_status"], "scan-incomplete")
        self.assertEqual(dsp_audit.classify(entry, {"scan_errors": []})[
            "evidence_status"], "license-not-detected")

    def test_unexpected_and_duplicate_scan_records(self):
        manifest = {"entries": [self.entry()]}
        item = {"type": "file", "path": "other.c"}
        with self.assertRaises(ValueError):
            dsp_audit.combine(manifest, {"files": [item]})
        with self.assertRaises(ValueError):
            dsp_audit.combine(manifest, {"files": [item, item]})
        self.assertEqual(dsp_audit.combine(manifest, {"files": []})[
            "missing_scan_records"], ["filter/biquad.c"])

    def test_container_mounts(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory).resolve()
            source = root / "snapshot"
            source.mkdir()
            with patch.object(scancode_backend, "prefix", return_value=(["docker", "run"], "sha256:fixture")):
                command = scancode_backend.scan_command(source, root / "scan.json", True)
            self.assertIn(f"type=bind,source={source},target=/input,readonly", command)
            self.assertIn(f"type=bind,source={root},target=/reports", command)
            self.assertIn("/reports/scan.json", command)
            self.assertIn("--strip-root", command)
            self.assertEqual(command[-1], "/input")

    def test_native_scan_command(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory).resolve()
            with patch.object(scancode_backend, "prefix", return_value=(["scancode"], None)):
                command = scancode_backend.scan_command(root, root / "scan.json")
            self.assertEqual(command, ["scancode", "--license", "--copyright",
                                      "--json-pp", str(root / "scan.json"), str(root)])

    def test_snapshot_hash_and_traversal(self):
        with tempfile.TemporaryDirectory() as directory:
            target = pathlib.Path(directory)
            manifest = {"revision": "fixture", "entries": [self.entry()]}
            with patch.object(dsp_audit.dsp_intake, "git", return_value=b"test"):
                dsp_audit.snapshot(target, manifest, target)
                self.assertEqual((target / "filter/biquad.c").read_bytes(), b"test")
                with self.assertRaises(ValueError):
                    dsp_audit.snapshot(target, {"revision": "fixture",
                        "entries": [self.entry("../escape.c")]}, target)
            with patch.object(dsp_audit.dsp_intake, "git", return_value=b"changed"):
                with self.assertRaises(ValueError):
                    dsp_audit.snapshot(target, manifest, target)


if __name__ == "__main__":
    unittest.main()
