#!/usr/bin/env python3
"""Wrap a voice patch in a cartridge (engine voice_patch, mode program).

usage: patch_cartridge.py PATCH ID "Title" [theme] [slot=value ...]

The UI shows the macros the patch names, in slot order, on one page.
Unset macro values default to 0.5. The result is printed; validate it by
installing it (the device seeds bundled cartridges and reports rejects).
"""
import sys


def main(argv):
    if len(argv) < 4:
        sys.exit(__doc__)
    patch_path, ident, title = argv[1:4]
    rest = argv[4:]
    theme = rest.pop(0) if rest and "=" not in rest[0] else "magenta"
    values = {f"m{i}": 0.5 for i in range(8)}
    for item in rest:
        slot, value = item.split("=", 1)
        values[f"m{int(slot)}"] = float(value)
    patch = open(patch_path, encoding="utf-8").read()
    macros = sorted(
        (int(words[1]), words[2])
        for words in (line.split() for line in patch.splitlines())
        if len(words) >= 4 and words[0] == "macro"
    )
    out = [
        "ROVE-CARTRIDGE 3", f"id {ident}", "release 1", "host 1", f"title {title}",
        "icon synth", "layout both", "mode program", "ROVE-PRESET 2", "voice_patch 1",
    ]
    out += [f"m{i}={values[f'm{i}']:g}" for i in range(8)]
    out.append("dsp")
    out += patch.rstrip("\n").splitlines()
    out += ["ui", "ROVE-UI 2", f"theme {theme}", "page main Main"]
    out += [f"control m{slot}" for slot, _ in macros]
    out += ["end", "end-ui"]
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main(sys.argv)
