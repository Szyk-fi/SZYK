"""Supplemental static catalog/registry/UI consistency for bulk DSP batches."""
import json
import pathlib
import re
import unittest

import dsp_codegen

ROOT = pathlib.Path(__file__).resolve().parents[1]


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


class CatalogCoverageTests(unittest.TestCase):
    def setUp(self):
        apps = read("crates/rove-runtime/tests/apps.rs")
        self.expected = re.findall(r'"([a-z0-9_]+)"', apps.split("let expected = [", 1)[1].split("];", 1)[0])
        self.swift = read(dsp_codegen.SWIFT)
        engine_switch = self.swift.split("switch key {", 1)[1].split("default:", 1)[0]
        self.categorized = set(re.findall(r'"([a-z0-9_]+)"', engine_switch))

    def test_expected_registry_is_sorted_and_unique(self):
        self.assertEqual(self.expected, sorted(set(self.expected)))

    def test_all_generated_effect_ids_are_wired_and_categorized(self):
        rows = dsp_codegen.validate(json.loads(read(dsp_codegen.MANIFEST)))
        adapter = read("crates/rove-audio/src/effect_adapter.rs")
        kernel_new = adapter.split("fn new(effect: Effect", 1)[1].split("fn ready", 1)[0]
        descriptors = read(dsp_codegen.RUNTIME)
        for row in rows:
            with self.subTest(id=row["id"]):
                self.assertIn(row["id"], self.expected)
                self.assertIn(row["id"], self.categorized)
                self.assertRegex(kernel_new, r"\bEffect::" + row["variant"] + r"\b")
                self.assertRegex(descriptors, r"descriptor_for!\(" + row["variant"] + r",")

    def test_control_catalog_has_one_registry_descriptor_per_kind(self):
        catalog = read("crates/rove-audio/src/control_adapter/catalog.rs")
        entries = read("crates/rove-runtime/src/control_adapter_app.rs")
        kinds = re.findall(r'^\s+(\w+), "([a-z0-9_]+)",', catalog, re.M)
        registered = re.findall(r"entry!\((\w+),", entries)
        self.assertEqual(sorted(kind for kind, _ in kinds), sorted(registered))
        self.assertEqual(len(kinds), len({key for _, key in kinds}))
        for kind, key in kinds:
            with self.subTest(kind=kind):
                self.assertIn(key, self.expected)
                self.assertIn(key, self.categorized)


if __name__ == "__main__":
    unittest.main()
