"""Offline tests for the development accelerator command planning."""
import pathlib
import tempfile
import unittest
from unittest.mock import patch

import dsp_accelerator as accelerator


class AcceleratorTests(unittest.TestCase):
    def test_install_is_opt_in(self):
        with patch.object(accelerator, "run") as run:
            self.assertEqual(accelerator.main(["install"]), 0)
            run.assert_not_called()

    def test_setup_reuses_native_scancode(self):
        with patch.object(accelerator.sys, "platform", "darwin"), \
                patch.object(accelerator.shutil, "which", return_value="/bin/tool"), \
                patch.object(accelerator.scancode_backend, "native_executable", return_value="/isolated/scancode"), \
                patch.object(accelerator, "run", return_value=(0, "")) as run:
            self.assertEqual(accelerator.install(True), 0)
            self.assertFalse(any(call.args[0][0] == "pipx" for call in run.call_args_list))

    def test_cache_refuses_existing_wrapper(self):
        with patch.dict(accelerator.os.environ, {"RUSTC_WRAPPER": "other"}):
            with patch.object(accelerator.shutil, "which", return_value="/bin/sccache"):
                with self.assertRaises(ValueError):
                    accelerator.cache_env(True)

    def test_protected_repository_output_rejected(self):
        with self.assertRaises(ValueError):
            accelerator.external(accelerator.ROOT / "lab")

    def test_lab_creates_only_external_files(self):
        with tempfile.TemporaryDirectory() as directory:
            lab = pathlib.Path(directory) / "lab"
            self.assertEqual(accelerator.prepare_lab(lab), 0)
            expected = {"benchmark/Cargo.toml", "benchmark/benches/effects.rs",
                        "benchmark/src/lib.rs", "fuzz/Cargo.toml", "fuzz/fuzz_targets/effects.rs"}
            self.assertEqual({str(p.relative_to(lab)) for p in lab.rglob("*") if p.is_file()},
                             expected)
            self.assertIn(str(accelerator.ROOT / "crates/rove-audio"),
                          (lab / "benchmark/Cargo.toml").read_text())
            with self.assertRaises(ValueError):
                accelerator.prepare_lab(lab)

    def test_validation_retains_pipeline(self):
        with patch.object(accelerator, "run", return_value=(7, "")) as run:
            self.assertEqual(accelerator.main(["validate"]), 7)
            self.assertEqual(run.call_args.args[0][1:], ["tools/dsp_pipeline.py"])

    def test_fuzz_uses_explicit_external_manifest(self):
        with tempfile.TemporaryDirectory() as directory:
            lab = pathlib.Path(directory) / "lab"
            accelerator.prepare_lab(lab)
            target = lab / "fuzz"
            (target / "Cargo.lock").touch()
            with patch.object(accelerator, "new_report_dir", return_value=lab):
                with patch.object(accelerator, "report_run", return_value=0) as report:
                    self.assertEqual(accelerator.main(["fuzz", str(lab), "--seconds", "60"]), 0)
                    self.assertEqual(report.call_args.args[0],
                                     ["cargo", "+nightly", "fuzz", "run", "--fuzz-dir",
                                      target.resolve(), "effects", "--", "-max_total_time=60"])
                    self.assertEqual(report.call_args.kwargs["cwd"], accelerator.ROOT)

    def test_fast_is_supplementary(self):
        with patch.object(accelerator, "run", return_value=(0, "")) as run:
            self.assertEqual(accelerator.main(["fast"]), 0)
            self.assertEqual(run.call_args.args[0],
                             ["cargo", "nextest", "run", "--workspace", "--all-targets", "--locked"])


if __name__ == "__main__":
    unittest.main()
