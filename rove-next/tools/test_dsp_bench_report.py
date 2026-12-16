import json
import pathlib
import tempfile
import unittest

import dsp_bench_report as report


def measurement(point, lower, upper):
    return {"median_ns": point, "lower_ns": lower, "upper_ns": upper}


class BenchmarkReportTests(unittest.TestCase):
    def test_comparison_flags_regressions_and_missing(self):
        old = {"a": measurement(100, 95, 105), "b": measurement(100, 95, 105),
               "gone": measurement(10, 9, 11)}
        new = {"a": measurement(120, 115, 125), "b": measurement(112, 90, 130),
               "added": measurement(10, 9, 11)}
        result = report.compare(old, new, 10)
        self.assertEqual([x["status"] for x in result["comparisons"]],
                         ["regression", "possible-regression"])
        self.assertEqual(result["missing"], ["gone"])
        self.assertEqual(result["added"], ["added"])
        self.assertEqual(result["status"], "review-required")

    def test_improvement_and_threshold(self):
        old = {"a": measurement(100, 98, 102), "b": measurement(100, 98, 102)}
        new = {"a": measurement(80, 78, 82), "b": measurement(105, 99, 111)}
        result = report.compare(old, new, 10)
        self.assertEqual([x["status"] for x in result["comparisons"]],
                         ["improvement", "within-threshold"])
        self.assertEqual(result["status"], "no-regression-flagged")
        self.assertEqual(result["qualification"], "unqualified")
        with self.assertRaises(ValueError):
            report.compare(old, new, float("nan"))

    def fixture(self, root, rate, point=1000):
        name = f"native_effects_{rate}/width"
        path = root / name / "new"
        path.mkdir(parents=True)
        (path / "benchmark.json").write_text(json.dumps({"full_id": name}))
        (path / "estimates.json").write_text(json.dumps({"median": {
            "point_estimate": point, "confidence_interval": {
                "lower_bound": 900, "upper_bound": 1100}}}))
        return path

    def test_collect_and_deadline(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            self.fixture(root, 48000)
            self.fixture(root, 96000)
            result = report.collect(root)
            self.assertEqual(len(result), 2)
            self.assertAlmostEqual(result["native_effects_96000/width"]["deadline_percent"], 0.075)

    def test_partial_or_malformed_run_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            self.fixture(root, 48000)
            with self.assertRaises(ValueError):
                report.collect(root)
            self.fixture(root, 96000, -1)
            with self.assertRaises(ValueError):
                report.collect(root)


if __name__ == "__main__":
    unittest.main()
