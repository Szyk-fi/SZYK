"""Run with python3 tools/test_app_maker_deploy.py (macOS/Linux)."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import app_maker_library as lib
import app_maker_deploy as deploy


class DeployTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.build = self.root / "build"
        (self.build / "apps").mkdir(parents=True)
        (self.build / "Cargo.toml").write_text('[package]\nname="rove"\n')
        (self.build / "src/apps/maker_cartridge").mkdir(parents=True)
        (self.build / "src/apps/maker_cartridge.rs").write_text("Template::Effect")
        (self.build / "src/apps/maker_cartridge/effects.rs").write_text('"drive"')
        self.apps = self.build / "saves/apps"
        self.apps.mkdir(parents=True)
        self.family = self.root / "library/made_test"
        self.family.mkdir(parents=True)
        self.old = self.revision(1, .2)
        self.new = self.revision(2, .8)
        self.installed = lib.write_new(self.apps / "made_test", lib.read_revision(self.old)[2])
        self.other = self.apps / "unrelated"
        self.other.mkdir()
        (self.other / "marker").write_text("unchanged")

    def revision(self, n, amount, output="Test"):
        manifest = f'id="made_test"\nname="Test"\ncategory="effect"\nmodule="maker_cartridge"\ndata="template.json"\naudio_in=true\naudio_outputs=["{output}"]\n'
        cfg = {"category": "effect", "name": "Test", "kind": "drive", "amount": amount, "mix": 1}
        payload = {"manifest.toml": manifest.encode(), "template.json": json.dumps(cfg).encode()}
        return lib.write_new(self.family / f"v{n:04d}", payload, {"format": 1, "id": "made_test", "runtime": "effect", "revision": n, "sha256": lib.hashes(payload)})

    def assert_installed(self, rev):
        self.assertEqual(lib.hashes(lib.load_cart(self.installed)[2]), lib.hashes(lib.read_revision(rev)[2]))
        self.assertEqual((self.other / "marker").read_text(), "unchanged")

    def test_plan_is_read_only_and_offline_confirmation_required(self):
        self.assertEqual(deploy.plan(self.build, self.old, self.new)[0], self.installed)
        self.assertFalse((self.build / "saves/.app-maker-deploy").exists())
        with self.assertRaisesRegex(ValueError, "offline"):
            deploy.replace(self.build, self.old, self.new)
        self.assert_installed(self.old)

    def test_upgrade_rollback_and_backups(self):
        backup = deploy.replace(self.build, self.old, self.new, offline=True)
        self.assert_installed(self.new)
        self.assertEqual(lib.hashes(lib.load_cart(backup)[2]), lib.hashes(lib.read_revision(self.old)[2]))
        backup2 = deploy.replace(self.build, self.new, self.old, offline=True)
        self.assert_installed(self.old)
        self.assertEqual(lib.hashes(lib.load_cart(backup2)[2]), lib.hashes(lib.read_revision(self.new)[2]))
        self.assertTrue(backup.is_dir())

    def test_changed_install_and_tampered_package_rejected(self):
        with self.assertRaisesRegex(ValueError, "Installed files differ"):
            deploy.replace(self.build, self.new, self.old, offline=True)
        (self.new / "template.json").write_text('{}')
        with self.assertRaises(ValueError):
            deploy.replace(self.build, self.old, self.new, offline=True)
        self.assert_installed(self.old)

    def test_routing_change_and_builtin_collision_rejected(self):
        with self.assertRaisesRegex(ValueError, "Routing contract changed"):
            deploy.plan(self.build, self.old, self.revision(3, .7, "Other"))
        (self.build / "apps/made_test").mkdir()
        with self.assertRaisesRegex(ValueError, "built-in"):
            deploy.plan(self.build, self.old, self.new)
        self.assert_installed(self.old)

    def test_extra_local_file_rejected(self):
        (self.installed / "RUN.txt").write_text("local note")
        with self.assertRaisesRegex(ValueError, "extra local files"):
            deploy.plan(self.build, self.old, self.new)
        self.assertEqual((self.installed / "RUN.txt").read_text(), "local note")

    def test_failed_second_rename_restores_old_cartridge(self):
        real = Path.rename
        def fail_staged(path, target):
            if path.parent.name == "staged":
                raise OSError("simulated rename failure")
            return real(path, target)
        with patch.object(Path, "rename", fail_staged):
            with self.assertRaisesRegex(OSError, "simulated"):
                deploy.replace(self.build, self.old, self.new, offline=True)
        self.assert_installed(self.old)

    def interrupted(self):
        # Reproduce the on-disk state after the first rename, without
        # forcibly killing the test process or writing to a real installation.
        backup = deploy.replace(self.build, self.old, self.new, offline=True)
        txn = backup.parent.parent
        self.installed.rename(txn / "staged" / self.installed.name)
        return txn, backup

    def test_transaction_inventory_and_recovery(self):
        txn, backup = self.interrupted()
        row = deploy.transaction_info(self.build, txn)
        self.assertEqual(row["status"], "recoverable")
        self.assertTrue(row["backup_verified"])
        self.assertTrue(row["staged_verified"])
        self.assertEqual(deploy.transactions(self.build)[0]["status"], "recoverable")
        with self.assertRaisesRegex(ValueError, "offline"):
            deploy.recover(self.build, txn)
        self.assertFalse(self.installed.exists())
        self.assertEqual(deploy.recover(self.build, txn, offline=True), self.installed)
        self.assert_installed(self.old)
        self.assertEqual(deploy.transaction_info(self.build, txn)["status"], "previous_installed")
        self.assertFalse(backup.exists())
        self.assertTrue((txn / "staged" / self.installed.name).is_dir())

    def test_recovery_never_replaces_existing_install(self):
        backup = deploy.replace(self.build, self.old, self.new, offline=True)
        txn = backup.parent.parent
        self.assertEqual(deploy.transaction_info(self.build, txn)["status"], "deployed")
        with self.assertRaisesRegex(ValueError, "missing installed"):
            deploy.recover(self.build, txn, offline=True)
        self.assert_installed(self.new)

    def test_historical_backup_not_mistaken_for_interrupted_deployment(self):
        backup = deploy.replace(self.build, self.old, self.new, offline=True)
        txn = backup.parent.parent
        self.installed.rename(self.root / "removed-after-success")
        self.assertEqual(deploy.transaction_info(self.build, txn)["status"], "manual_review")
        with self.assertRaisesRegex(ValueError, "verified backup"):
            deploy.recover(self.build, txn, offline=True)
        self.assertFalse(self.installed.exists())
        self.assertTrue(backup.is_dir())

    def test_tampered_backup_cannot_be_recovered(self):
        txn, backup = self.interrupted()
        (backup / "template.json").write_text("{}")
        self.assertEqual(deploy.transaction_info(self.build, txn)["status"], "manual_review")
        with self.assertRaisesRegex(ValueError, "verified backup"):
            deploy.recover(self.build, txn, offline=True)
        self.assertFalse(self.installed.exists())

    def test_foreign_transaction_and_builtin_rejected(self):
        txn, backup = self.interrupted()
        foreign = self.root / "elsewhere"
        txn.rename(foreign)
        with self.assertRaisesRegex(ValueError, "directly inside"):
            deploy.recover(self.build, foreign, offline=True)
        foreign.rename(txn)
        (self.build / "apps/made_test").mkdir()
        with self.assertRaisesRegex(ValueError, "built-in"):
            deploy.recover(self.build, txn, offline=True)
        self.assertFalse(self.installed.exists())

    def test_empty_transaction_inventory_is_read_only(self):
        self.assertEqual(deploy.transactions(self.build), [])
        self.assertFalse((self.build / "saves/.app-maker-deploy").exists())

    def test_output_collision_and_unsupported_runtime_rejected(self):
        (self.other / "manifest.toml").write_text('audio_outputs=["Test"]\n')
        with self.assertRaisesRegex(ValueError, "Existing app uses"):
            deploy.plan(self.build, self.old, self.new)
        (self.other / "manifest.toml").unlink()
        (self.build / "src/apps/maker_cartridge.rs").write_text("unavailable")
        with self.assertRaisesRegex(ValueError, "lacks the effect runtime"):
            deploy.plan(self.build, self.old, self.new)
        self.assert_installed(self.old)


if __name__ == "__main__":
    unittest.main(verbosity=2)
