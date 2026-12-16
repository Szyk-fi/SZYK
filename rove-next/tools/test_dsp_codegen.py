"""Standard-library tests for the integration generator."""
import copy
import json
import pathlib
import tempfile
import unittest

import dsp_codegen as codegen


class GeneratorTests(unittest.TestCase):
    def setUp(self):
        self.data = json.loads((codegen.ROOT / codegen.MANIFEST).read_text(encoding="utf-8"))

    def test_existing_catalog(self):
        rows = codegen.validate(self.data)
        self.assertGreaterEqual(len(rows), 10)
        self.assertEqual(len({row["id"] for row in rows}), len(rows))

    def test_rejects_duplicate_and_invalid_range(self):
        for mutate in (
            lambda data: data["effects"].append(copy.deepcopy(data["effects"][0])),
            lambda data: data["effects"][0]["controls"][0].update(default="99.0"),
            lambda data: data["effects"][0].update(variant="x;bad"),
        ):
            data = copy.deepcopy(self.data)
            mutate(data)
            with self.assertRaises(ValueError):
                codegen.validate(data)

    def test_deterministic_write_and_stale_check(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            for path in (codegen.MANIFEST, codegen.SWIFT):
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text((codegen.ROOT / path).read_text(encoding="utf-8"), encoding="utf-8")
            identity = lambda source: source
            count, changes = codegen.generate(root, False, identity)
            self.assertEqual(count, len(self.data["effects"]))
            self.assertEqual(set(changes), {codegen.AUDIO, codegen.RUNTIME})
            self.assertFalse((root / codegen.AUDIO).exists())
            codegen.generate(root, True, identity)
            self.assertEqual(codegen.generate(root, False, identity), (count, []))
            (root / codegen.AUDIO).write_text("stale", encoding="utf-8")
            self.assertEqual(codegen.generate(root, False, identity)[1], [codegen.AUDIO])


if __name__ == "__main__":
    unittest.main()
