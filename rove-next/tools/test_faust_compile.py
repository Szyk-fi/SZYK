import json
import pathlib
import tempfile
import unittest
from unittest.mock import patch

import faust_compile as compiler
import faust_candidate as candidate


class FaustCompileTests(unittest.TestCase):
    def fixture(self, root):
        folder = root / "candidate"
        folder.mkdir()
        (folder / "source.dsp").write_text("process = _;")
        (folder / "candidate.rs").write_text("// fixture")
        plan = {"schema": 1, "qualification": "unqualified", "compiler": "Faust fixture",
                "source_sha256": candidate.digest(folder / "source.dsp"),
                "rust_sha256": candidate.digest(folder / "candidate.rs"), "unsupported": []}
        (folder / "adapter-plan.json").write_text(json.dumps(plan))
        return folder

    def test_hash_verification(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = self.fixture(pathlib.Path(directory))
            compiler.verified_source(folder)
            (folder / "candidate.rs").write_text("changed")
            with self.assertRaises(ValueError):
                compiler.verified_source(folder)

    def test_review_required(self):
        with patch.object(compiler.subprocess, "check_output") as run:
            with self.assertRaises(ValueError):
                compiler.compile_candidate("unused", "unused", False)
            run.assert_not_called()

    def test_compile_commands_and_report(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            folder = self.fixture(root)
            output = root / "check"
            arch = root / "rust/minimal.rs"
            arch.parent.mkdir()
            arch.write_text("// fixture")

            def command_fixture(command, target, label, **kwargs):
                if label == "faust":
                    (target / "src/main.rs").write_text("fn main() {}")
                if label == "lock":
                    (target / "Cargo.lock").write_text("fixture")
                self.assertEqual(kwargs["cwd"], target)
                return 0

            with patch.object(compiler.subprocess, "check_output",
                              side_effect=["Faust fixture", str(root)]):
                with patch.object(compiler.accelerator, "report_run",
                                  side_effect=command_fixture) as run:
                    self.assertEqual(compiler.compile_candidate(folder, output, True, True), 0)
                    self.assertEqual(run.call_args.args[0],
                                     ["cargo", "check", "--locked", "--offline"])
            report = json.loads((output / "compile-review.json").read_text())
            self.assertEqual(report["compile_status"], "passed")
            self.assertEqual(report["qualification"], "unqualified")


if __name__ == "__main__":
    unittest.main()
