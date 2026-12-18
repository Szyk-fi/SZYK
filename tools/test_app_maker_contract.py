"""Run with: python3 tools/test_app_maker_contract.py."""
import json
from pathlib import Path
import tempfile
import unittest
import app_maker_contract as contract


class ContractTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.build = Path(tmp.name)
        self.cap_path = self.build / "tools/app_maker_capabilities.json"
        self.cap_path.parent.mkdir()
        self.cap = json.loads(Path(__file__).with_name("app_maker_capabilities.json").read_text())
        self.write_cap()

    def write_cap(self):
        self.cap_path.write_text(json.dumps(self.cap))

    def payload(self, runtime, **fields):
        return {"template.json": json.dumps({"category": runtime, **fields}).encode()}

    def test_chain_and_banked_layout_dependencies(self):
        payload = self.payload("effect_chain", stages=[{"kind": "drive"}, {"kind": "delay"}])
        payload["ui.json"] = json.dumps({"layout": "cards", "controls": ["source", "stage", "amount", "mix", "bypass", "level"], "page_size": 2}).encode()
        report = contract.check(self.build, "effect_chain", payload)
        self.assertEqual(report["status"], "declared_source_compatible")
        req = report["requirements"]
        self.assertEqual(req["chain_stages"], 2)
        self.assertEqual(req["layout_controls"], 6)
        self.assertIn("layout:banked", req["features"])
        self.assertIn("effect:delay", req["features"])
        self.assertIn("unverified", report["warning"])

    def test_missing_effect_and_visualizer_feature(self):
        for runtime, kind in [("effect", "delay"), ("visualizer", "rings")]:
            with self.subTest(runtime=runtime):
                payload = self.payload(runtime, kind=kind)
                feature = ("effect:" if runtime == "effect" else "visual:") + kind
                self.cap["features"].remove(feature)
                self.write_cap()
                with self.assertRaisesRegex(ValueError, "Target capability missing"):
                    contract.check(self.build, runtime, payload)

    def test_target_stage_and_layout_limits(self):
        self.cap["max_chain_stages"] = 1
        self.write_cap()
        payload = self.payload("effect_chain", stages=[{"kind": "drive"}, {"kind": "delay"}])
        with self.assertRaisesRegex(ValueError, "chain_stages 2 > 1"):
            contract.check(self.build, "effect_chain", payload)
        self.cap["max_layout_controls"] = 2
        self.write_cap()
        payload = self.payload("effect", kind="drive")
        payload["ui.json"] = b'{"layout":"cards","controls":["source","amount","mix"]}'
        with self.assertRaisesRegex(ValueError, "layout_controls 3 > 2"):
            contract.check(self.build, "effect", payload)

    def test_legacy_source_explicitly_unverified(self):
        self.cap_path.unlink()
        report = contract.check(self.build, "effect", self.payload("effect", kind="drive"))
        self.assertEqual(report["status"], "legacy_source_only")
        self.assertIn("unverified", report["warning"])
        self.assertFalse(self.cap_path.exists())

    def test_sampler_dependency_requires_asset(self):
        payload = self.payload("sampler")
        with self.assertRaisesRegex(ValueError, "bundled WAV"):
            contract.requirements("sampler", payload)
        payload["sample.wav"] = b"fixture"
        self.assertEqual(contract.check(self.build, "sampler", payload)["requirements"]["bundled_assets"], ["sample.wav"])

    def test_bad_chain_rejected_even_without_contract(self):
        self.cap_path.unlink()
        for stages in ([], [{"kind": "drive"}] * 5, [None]):
            with self.subTest(stages=stages), self.assertRaises(ValueError):
                contract.check(self.build, "effect_chain", self.payload("effect_chain", stages=stages))

    def test_bad_layout_bindings_and_page_size(self):
        payload = self.payload("effect", kind="drive")
        for controls, page_size in [(["mix", "mix"], 2), (["mix"], 0), (["mix"], True)]:
            with self.subTest(controls=controls, page_size=page_size), self.assertRaises(ValueError):
                payload["ui.json"] = json.dumps({"layout": "cards", "controls": controls, "page_size": page_size}).encode()
                contract.check(self.build, "effect", payload)

    def test_contract_version_and_symlink_rejected(self):
        self.cap["format"] = 2
        self.write_cap()
        with self.assertRaisesRegex(ValueError, "Unsupported capability contract format"):
            contract.check(self.build, "atlas", {})
        alternate = self.build / "alternate.json"
        self.cap_path.rename(alternate)
        self.cap_path.symlink_to(alternate)
        with self.assertRaisesRegex(ValueError, "regular file"):
            contract.check(self.build, "atlas", {})

    def test_atlas_does_not_claim_patch_schema_validation(self):
        report = contract.check(self.build, "atlas", {"patch.json": b"{}"})
        self.assertEqual(report["requirements"]["features"], ["runtime:atlas"])
        self.assertIn("unverified", report["warning"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
