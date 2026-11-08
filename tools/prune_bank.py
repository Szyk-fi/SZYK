#!/usr/bin/env python3
"""Drops the presets a cargo test run rejected: python3 tools/prune_bank.py bank.json test_output.txt [out.json]

Reads the "N violations:" lines of the acceptance tests. A single-preset violation drops that preset; a pair violation
("A and B ...") drops the second of the pair, so the first one written stays. Prints what it dropped and what is left."""
import json, re, sys

bank_path, log_path = sys.argv[1], sys.argv[2]
out_path = sys.argv[3] if len(sys.argv) > 3 else bank_path
bank = json.load(open(bank_path))
names = {p["name"] for p in bank["presets"]}
drop = {}
for line in open(log_path, errors="replace"):
    line = line.rstrip()
    m = re.match(r"^(.+?) and (.+?) \(.*?\): mean audio distance", line) or re.match(r"^(.+?) and (.+?): parameter distance", line)
    if m and m.group(1) in names and m.group(2) in names:
        drop.setdefault(m.group(2), line)
        continue
    m = re.match(r"^(.+?)(?: \[[^\]]*\])?: ", line)
    if m and m.group(1) in names:
        drop.setdefault(m.group(1), line)
for n, why in drop.items():
    print("drop", n, "<-", why[:150])
bank["presets"] = [p for p in bank["presets"] if p["name"] not in drop]
json.dump(bank, open(out_path, "w"), indent=1)
by = {}
for p in bank["presets"]:
    by[p["category"]] = by.get(p["category"], 0) + 1
print(len(bank["presets"]), "left;", ", ".join(f"{c} {n}" for c, n in by.items()))
