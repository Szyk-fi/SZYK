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
    def test_checkout_forks_without_overwriting_work_or_saved_revision(self):
        saved = self.save()
        original = (saved / "template.json").read_bytes()
        self.config["gain"] = .2
        self.write_config()
        copy = lib.checkout(saved, self.sandbox, self.library)
        self.assertEqual(copy.name, "made_night_work_2")
        self.assertEqual((copy / "template.json").read_bytes(), original)
        self.assertEqual(lib.load_cart(copy)[0], copy.name)
        self.assertEqual(json.loads((self.cart / "template.json").read_text())["gain"], .2)
        (copy / "template.json").write_text(json.dumps(self.config))
        self.assertEqual((saved / "template.json").read_bytes(), original)
        self.assertEqual((self.live / "marker").read_text(), "leave me alone")
    def test_checkout_preserves_id_if_no_working_copy_exists(self):
        saved = self.save()
        self.cart.rename(self.root / "removed-original")
        self.assertEqual(lib.checkout(saved, self.sandbox, self.library), self.cart)
        self.assertFalse((self.cart / "package.json").exists())
    def test_checkout_rejects_tampered_revision(self):
        saved = self.save()
        self.config["gain"] = .1
        (saved / "template.json").write_text(json.dumps(self.config))
        with self.assertRaisesRegex(ValueError, "checksum"):
            lib.checkout(saved, self.sandbox, self.library)
        self.assertEqual(list(self.sandbox.iterdir()), [self.cart])
    def test_checkout_rejects_external_package(self):
        saved = self.save()
        external = self.root / "outside" / "made_night"
        external.mkdir(parents=True)
        saved = saved.rename(external / saved.name)
        with self.assertRaisesRegex(ValueError, "inside the App Library"):
            lib.checkout(saved, self.sandbox, self.library)
    def test_checkout_preserves_sample_assets(self):
        import wave
        self.config = {"category": "sampler", "name": "Night", "root": 60, "gain": .8, "reverse": False}
        self.write_config()
        manifest = self.cart / "manifest.toml"
        manifest.write_text(manifest.read_text().replace('category="effect"', 'category="instrument"'))
        wav = self.cart / "sample.wav"
        with wave.open(str(wav), "wb") as w:
            w.setparams((1, 2, 48000, 0, "NONE", "not compressed"))
            w.writeframes(b"\x10\x00" * 64)
        original = wav.read_bytes()
        saved = self.save()
        copy = lib.checkout(saved, self.sandbox, self.library)
        self.assertEqual((copy / "sample.wav").read_bytes(), original)
        wav.unlink()
        self.assertEqual((saved / "sample.wav").read_bytes(), original)
    def test_import_rejects_shared_output_names(self):
        manifest = self.cart / "manifest.toml"
        manifest.write_text(manifest.read_text() + 'audio_outputs=["Shared"]\n')
        (self.live / "manifest.toml").write_text('audio_outputs=["Shared"]\n')
        with self.assertRaisesRegex(ValueError, "Existing app uses audio_outputs"):
            lib.import_app(self.save(), self.build)
        self.assertEqual((self.live / "marker").read_text(), "leave me alone")
        self.assertFalse((self.build / "saves/apps/made_night").exists())
    def test_invalid_workspace_import_does_not_create_directory(self):
        from unittest.mock import patch
        dest = self.root / "never-created"
        saved = self.save()
        with patch.object(lib, "root", return_value=self.root):
            with self.assertRaisesRegex(ValueError, "outside the App Maker workspace"):
                lib.import_app(saved, self.build, dest)
        self.assertFalse(dest.exists())
    def test_checkout_archives_as_same_family_with_parent(self):
        v1 = self.save()
        copy = lib.checkout(v1, self.sandbox, self.library)
        self.config["gain"] = .3
        (copy / "template.json").write_text(json.dumps(self.config))
        v2 = lib.save(copy, self.sandbox, self.library)
        self.assertEqual(v2, v1.parent / "v0002")
        self.assertEqual(lib.read_revision(v2)[0], "made_night")
        self.assertEqual(json.loads((v2 / "package.json").read_text())["parent"]["revision"], 1)
        self.assertFalse((v2 / "lineage.json").exists())
        self.assertEqual(json.loads((v1 / "template.json").read_text())["gain"], .8)
    def test_explicit_parent_for_new_working_folder(self):
        v1 = self.save()
        copy = lib.checkout(v1, self.sandbox, self.library)
        (copy / "lineage.json").unlink()
        v2 = lib.save(copy, self.sandbox, self.library, parent=v1)
        self.assertEqual(v2.parent, v1.parent)
        self.assertEqual(lib.read_revision(v2)[0], "made_night")
    def test_parent_runtime_mismatch_is_rejected(self):
        v1 = self.save()
        self.config = {"category": "effect", "name": "Night", "kind": "drive", "amount": .5, "mix": .5}
        self.write_config()
        with self.assertRaisesRegex(ValueError, "runtime differs"):
            lib.save(self.cart, self.sandbox, self.library, parent=v1)
    def test_catalog_search_and_corruption(self):
        v1 = self.save()
        v2 = self.save()
        rows = lib.catalog(self.library, "effect_chain")
        self.assertEqual([r["revision"] for r in rows], ["v0002", "v0001"])
        self.assertTrue(all(r["integrity"] == "verified" for r in rows))
        (v2 / "template.json").write_text("{}")
        rows = lib.catalog(self.library, "night")
        self.assertEqual(rows[0]["integrity"], "invalid")
        self.assertEqual(rows[1]["integrity"], "verified")
        self.assertEqual(lib.catalog(self.library, "nonexistent"), [])
    def test_preflight_has_no_destination_side_effects(self):
        v = self.save()
        dest = self.root / "uncreated-apps"
        report, _, _ = lib.import_preflight(v, self.build, dest)
        self.assertEqual(report["status"], "legacy_source_only")
        self.assertFalse(report["binary_verified"])
        self.assertEqual(report["requirements"]["features"], ["effect:drive", "runtime:effect_chain"])
        self.assertFalse(dest.exists())

    def test_default_destination_cannot_alias_another_build(self):
        v = self.save()
        # The fixture already contains saves/apps; move its saves aside.
        saves = self.build / "saves"
        saves.rename(self.root / "other-saves")
        saves.symlink_to(self.root / "other-saves", target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "escapes the selected build"):
            lib.import_preflight(v, self.build)
        self.assertFalse((self.root / "other-saves/apps/made_night").exists())

    def test_contract_blocks_import_before_creating_destination(self):
        v = self.save()
        dest = self.root / "uncreated-apps"
        cap = self.build / "tools/app_maker_capabilities.json"
        cap.parent.mkdir()
        cap.write_text(json.dumps({"format": 1, "features": ["runtime:effect_chain"], "max_chain_stages": 4, "max_layout_controls": 6}))
        with self.assertRaisesRegex(ValueError, "Target capability missing"):
            lib.import_app(v, self.build, dest)
        self.assertFalse(dest.exists())
        self.assertEqual((self.live / "marker").read_text(), "leave me alone")

    def test_run_commands_are_not_exported(self):
        (self.cart / "RUN.txt").write_text('do not export commands')
        v = self.save()
        self.assertFalse((v / "RUN.txt").exists())

if __name__ == "__main__":
    unittest.main(verbosity=2)
