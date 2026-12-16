#!/usr/bin/env python3
"""Read Criterion 0.5 native-effect estimates and compare two explicit runs."""
import argparse
import json
import math
import pathlib
import re
import sys

import dsp_accelerator as accelerator

BENCHMARK = re.compile(r"native_effects_(48000|96000)/([a-z0-9_]+)")
FRAMES = 128


def positive(value):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError("expected numeric timing")
    if not math.isfinite(value) or value <= 0:
        raise ValueError("expected positive finite timing")
    return float(value)


def collect(directory):
    root = pathlib.Path(directory).resolve(strict=True)
    records = {}
    for path in sorted(root.glob("**/new/estimates.json")):
        metadata = json.loads(path.with_name("benchmark.json").read_text())
        name = metadata["full_id"]
        match = BENCHMARK.fullmatch(name)
        if not match:
            continue
        if name in records:
            raise ValueError(f"duplicate benchmark: {name}")
        estimate = json.loads(path.read_text())["median"]
        point = positive(estimate["point_estimate"])
        interval = estimate["confidence_interval"]
        lower = positive(interval["lower_bound"])
        upper = positive(interval["upper_bound"])
        if not lower <= point <= upper:
            raise ValueError(f"invalid confidence interval: {name}")
        rate = int(match[1])
        records[name] = {"median_ns": point, "lower_ns": lower, "upper_ns": upper,
                         "deadline_percent": point * rate / (FRAMES * 1e7)}
    if not records:
        raise ValueError("no native effect measurements found")
    for name in records:
        rate, effect = BENCHMARK.fullmatch(name).groups()
        other = "96000" if rate == "48000" else "48000"
        if f"native_effects_{other}/{effect}" not in records:
            raise ValueError(f"missing complementary sample rate: {name}")
    return records


def compare(baseline, candidate, threshold):
    if not math.isfinite(threshold) or not 0 <= threshold <= 1000:
        raise ValueError("threshold must be 0..1000 percent")
    missing = sorted(baseline.keys() - candidate.keys())
    added = sorted(candidate.keys() - baseline.keys())
    rows = []
    for name in sorted(baseline.keys() & candidate.keys()):
        old, new = baseline[name], candidate[name]
        change = 100 * (new["median_ns"] / old["median_ns"] - 1)
        if change > threshold:
            state = ("regression" if new["lower_ns"] > old["upper_ns"]
                     else "possible-regression")
        elif change < -threshold:
            state = "improvement" if new["upper_ns"] < old["lower_ns"] else "possible-improvement"
        else:
            state = "within-threshold"
        rows.append({"id": name, "baseline": old, "candidate": new,
                     "change_percent": change, "status": state})
    flagged = any(row["status"] in ("regression", "possible-regression") for row in rows)
    return {"schema": 1, "threshold_percent": threshold, "missing": missing,
            "added": added, "comparisons": rows,
            "status": "review-required" if missing or flagged else "no-regression-flagged",
            "qualification": "unqualified"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline")
    parser.add_argument("candidate")
    parser.add_argument("output")
    parser.add_argument("--threshold", type=float, default=10.0)
    args = parser.parse_args()
    try:
        output = accelerator.external(args.output)
        old = collect(args.baseline)
        new = collect(args.candidate)
        report = compare(old, new, args.threshold)
        report["baseline_directory"] = str(pathlib.Path(args.baseline).resolve())
        report["candidate_directory"] = str(pathlib.Path(args.candidate).resolve())
        with output.open("x", encoding="utf-8") as handle:
            json.dump(report, handle, indent=2, allow_nan=False)
            handle.write("\n")
        for row in report["comparisons"]:
            print(f"{row['id']}: {row['change_percent']:+.1f}% {row['status']}")
        print(f"Added: {len(report['added'])}; missing: {len(report['missing'])}")
        print(f"{report['status']}: {output}")
        return int(report["status"] == "review-required")
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(f"Benchmark report: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
