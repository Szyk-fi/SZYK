"""Regression tests for the supplemental DSP source inventory."""
import pathlib
import tempfile
import unittest

import dsp_validation as validation


class InventoryTests(unittest.TestCase):
    def inspect(self, declarations, module_declaration="pub mod effect;", qualification="unqualified"):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            source = root / "crates/rove-dsp/src"
            source.mkdir(parents=True)
            (source / "lib.rs").write_text("pub mod audio;\n", encoding="utf-8")
            (source / "audio.rs").write_text(module_declaration, encoding="utf-8")
            (source / "audio").mkdir()
            (source / "audio/effect.rs").write_text(declarations, encoding="utf-8")
            migration = root / "migration"
            migration.mkdir()
            (migration / "recent-dsp-integration.tsv").write_text(
                "\t".join(validation.HEADER) + "\n" +
                "\t".join(("effects", "delay", "fixture", "audio/effect", "Kernel",
                           "sample", "borrowed", qualification)) + "\n", encoding="utf-8")
            return validation.inventory(root)

    def test_direct_public_declarations(self):
        for declaration in ("pub struct Kernel;", "pub enum Kernel { A }", "pub fn Kernel() {}"):
            with self.subTest(declaration=declaration):
                self.assertEqual(self.inspect(declaration), ([], 1))

    def test_public_storage_specializing_alias(self):
        source = ("pub struct KernelEngine<M, const N: usize> { memory: M }\n"
                  "pub type Kernel<'a, const N: usize> =\n"
                  "    KernelEngine<&'a mut [f32], N>;\n")
        self.assertEqual(self.inspect(source), ([], 1))

    def test_rejects_private_missing_and_unrelated_alias_targets(self):
        for source in (
            "struct KernelEngine;\npub type Kernel = KernelEngine;",
            "pub type Kernel = KernelEngine;",
            "pub type Kernel = f32;",
            "pub struct KernelEngine;\ntype Kernel = KernelEngine;",
            "pub struct KernelEngine;\npub type Kernel = other::KernelEngine;",
            "pub struct KernelOther;",
        ):
            with self.subTest(source=source):
                errors, count = self.inspect(source)
                self.assertEqual(count, 1)
                self.assertEqual(len(errors), 1)
                self.assertIn("missing public declaration Kernel", errors[0])

    def test_public_module_and_qualification_requirements_remain(self):
        errors, count = self.inspect("pub struct Kernel;", "mod effect;", "qualified")
        self.assertEqual(count, 1)
        self.assertEqual(len(errors), 2)
        self.assertTrue(any("missing public module effect" in error for error in errors))
        self.assertTrue(any("qualification change" in error for error in errors))


if __name__ == "__main__":
    unittest.main()
