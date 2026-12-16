import pathlib
import tempfile
import unittest
from unittest.mock import patch

import faust_candidate as candidate


def slider():
    return {"type": "hslider", "label": "Gain", "address": "/Effect/Gain",
            "min": "0", "max": "2", "init": "1", "step": "0.01",
            "meta": [{"unit": "linear"}]}


def document(items):
    return {"inputs": "2", "outputs": 2, "ui": [
        {"type": "vgroup", "label": "Effect", "items": items}]}


class FaustCandidateTests(unittest.TestCase):
    def test_grouped_controls_and_read_only_meters(self):
        meter = {"type": "hbargraph", "label": "Level", "address": "/Effect/Level",
                 "min": "-60", "max": "0"}
        button = {"type": "button", "label": "Reset", "address": "/Effect/Reset"}
        result = candidate.normalize_ui(document([slider(), meter, button]))
        self.assertEqual((result["inputs"], result["outputs"]), (2, 2))
        self.assertEqual(result["controls"][0]["groups"], ["Effect"])
        self.assertEqual(result["controls"][0]["default"], 1.0)
        self.assertEqual(result["controls"][1]["step"], 1.0)
        self.assertEqual(len(result["meters"]), 1)
        self.assertNotIn("default", result["meters"][0])
        self.assertEqual(result["qualification"], "unqualified")

    def test_invalid_ranges_and_duplicate_addresses(self):
        for edits in ({"init": 3}, {"step": -1}, {"min": "nan"}, {"max": -1}):
            with self.subTest(edits=edits), self.assertRaises(ValueError):
                candidate.normalize_ui(document([{**slider(), **edits}]))
        with self.assertRaises(ValueError):
            candidate.normalize_ui(document([slider(), slider()]))

    def test_unknown_widgets_are_visible(self):
        result = candidate.normalize_ui(document([{"type": "soundfile", "label": "Sample"}]))
        self.assertEqual(result["unsupported"][0]["type"], "soundfile")
        self.assertEqual(result["review"], "pending")

    def test_unreviewed_input_does_not_invoke_compiler(self):
        with patch.object(candidate.subprocess, "run") as run:
            with self.assertRaises(ValueError):
                candidate.generate("not-reviewed.dsp", "/tmp/unused", False)
            run.assert_not_called()

    def test_generation_contract_with_fake_compiler(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            source = root / "input" / "gain.dsp"
            source.parent.mkdir()
            source.write_text("process = _;")
            output = root / "output"

            def compile_fixture(command, **kwargs):
                self.assertEqual(command[command.index("-o") + 1], "candidate.rs")
                import json
                import subprocess
                (output / "candidate.rs").write_text("// fixture")
                (output / "source.dsp.json").write_text(json.dumps(document([slider()])))
                return subprocess.CompletedProcess(command, 0, "", "")

            with patch.object(candidate.subprocess, "check_output", return_value="Faust fixture"):
                with patch.object(candidate.subprocess, "run", side_effect=compile_fixture):
                    self.assertEqual(candidate.generate(source, output, True), 0)
            import json
            report = json.loads((output / "adapter-plan.json").read_text())
            self.assertEqual(report["compile_status"], "not-checked")
            self.assertEqual(len(report["rust_sha256"]), 64)


if __name__ == "__main__":
    unittest.main()
