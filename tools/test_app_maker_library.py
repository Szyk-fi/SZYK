"""Run with: python3 tools/test_app_maker_library.py"""
import json
import tempfile
import unittest
from pathlib import Path
import app_maker_library as lib

class LibraryTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.sandbox = self.root / "Sandbox" / "apps"
        self.library = self.root / "App Library"
        self.build = self.root / "existing-build"
        (self.build / "apps").mkdir(parents=True)
        (self.build / "Cargo.toml").write_text('[package]\nname="rove"\n')
        (self.build / "src/apps/maker_cartridge").mkdir(parents=True)
        (self.build / "src/apps/maker_cartridge.rs").write_text('Template::EffectChain')
        (self.build / "src/apps/maker_cartridge/effects.rs").write_text('"drive" "delay"')
        self.live = self.build / "saves/apps/made_existing"
        self.live.mkdir(parents=True)
        (self.live / "marker").write_text("leave me alone")
        self.cart = self.sandbox / "made_night"
        self.cart.mkdir(parents=True)
        (self.cart / "manifest.toml").write_text('id="made_night"\nname="Night"\nmodule="maker_cartridge"\ncategory="effect"\ndata="template.json"\n')
        self.config = {"category": "effect_chain", "name": "Night", "gain": .8, "stages": [{"kind": "drive", "amount": .4, "mix": 1., "enabled": True}]}
        self.write_config()
    def write_config(self):
        (self.cart / "template.json").write_text(json.dumps(self.config))
    def save(self):
        return lib.save(self.cart, self.sandbox, self.library)
    def test_revision_and_import_are_independent_copies(self):
        v1 = self.save()
        self.config["gain"] = .4
        self.write_config()
        v2 = self.save()
        self.assertEqual((v1.name, v2.name), ("v0001", "v0002"))
        self.assertEqual(json.loads((v1 / "template.json").read_text())["gain"], .8)
        self.assertEqual((self.live / "marker").read_text(), "leave me alone")
        self.assertFalse((self.build / "saves/apps/made_night").exists())
        dest = lib.import_app(v2, self.build)
        self.assertEqual(json.loads((dest / "template.json").read_text())["gain"], .4)
        self.assertFalse((dest / "package.json").exists())
        with self.assertRaises(ValueError):
            lib.import_app(v1, self.build)
        self.assertEqual(json.loads((dest / "template.json").read_text())["gain"], .4)
        self.assertEqual((self.live / "marker").read_text(), "leave me alone")
    def test_tampered_package_rejected(self):
        v = self.save()
        (v / "template.json").write_text('{}')
        with self.assertRaises(ValueError):
            lib.import_app(v, self.build)
        self.assertFalse((self.build / "saves/apps/made_night").exists())
    def test_checksum_rejects_valid_json_change(self):
        v = self.save()
        self.config["gain"] = .1
        (v / "template.json").write_text(json.dumps(self.config))
        with self.assertRaisesRegex(ValueError, "checksum"):
            lib.import_app(v, self.build)
    def test_incompatible_build_rejected(self):
        v = self.save()
        (self.build / "src/apps/maker_cartridge.rs").write_text('Template::Effect')
        with self.assertRaisesRegex(ValueError, "effect_chain runtime"):
            lib.import_app(v, self.build)
    def test_unknown_effect_rejected(self):
        self.config["stages"][0]["kind"] = "unknown"
        self.write_config()
        with self.assertRaisesRegex(ValueError, "algorithm"):
            lib.import_app(self.save(), self.build)
    def test_unexpected_and_symlink_files_rejected(self):
        (self.cart / "script.sh").write_text('echo hi')
        with self.assertRaises(ValueError):
            self.save()
        (self.cart / "script.sh").unlink()
        (self.cart / "ui.json").symlink_to(self.live / "marker")
        with self.assertRaises(ValueError):
            self.save()
    def test_builtin_collision_rejected(self):
        (self.build / "apps/made_night").mkdir()
        with self.assertRaisesRegex(ValueError, "already exists"):
            lib.import_app(self.save(), self.build)
    def test_run_commands_are_not_exported(self):
        (self.cart / "RUN.txt").write_text('do not export commands')
        v = self.save()
        self.assertFalse((v / "RUN.txt").exists())

if __name__ == "__main__":
    unittest.main(verbosity=2)
