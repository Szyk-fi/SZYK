#!/usr/bin/env python3
"""Extract the reviewed sndkit C/H named-block subset without executing code."""
import argparse
import re
from collections import defaultdict
from pathlib import Path

NAME = re.compile(r"#\+NAME:\s+(\S+)\s*$", re.I)
BEGIN = re.compile(r"#\+BEGIN_SRC\s+c(?:\s+:tangle\s+([\w-]+\.[ch]))?\s*$", re.I)
END = re.compile(r"#\+END_SRC\s*$", re.I)
REF = re.compile(r"(\s*)<<([^<>]+)>>\s*$")


def tangle(source):
    blocks = defaultdict(list)
    targets = {}
    lines = iter(source.splitlines())
    for line in lines:
        name = NAME.fullmatch(line)
        if not name:
            continue
        start = BEGIN.fullmatch(next(lines, ""))
        if not start:
            raise ValueError(f"unsupported block: {line}")
        body = []
        for part in lines:
            if END.fullmatch(part):
                break
            body.append(part)
        else:
            raise ValueError(f"unterminated block: {line}")
        key = name[1]
        blocks[key].extend(body)
        if start[1]:
            if start[1] in targets:
                raise ValueError(f"duplicate target: {start[1]}")
            targets[start[1]] = key

    def expand(key, stack=()):
        if key in stack or key not in blocks:
            raise ValueError(f"recursive or unknown block: {key}")
        for line in blocks[key]:
            ref = REF.fullmatch(line)
            if ref:
                yield from (ref[1] + x if x else x for x in expand(ref[2], (*stack, key)))
            elif re.search(r"<<[\w.-]+>>", line):
                raise ValueError(f"unsupported inline expansion: {line}")
            else:
                yield line

    if not targets:
        raise ValueError("no named C/H targets")
    return {path: "\n".join(expand(key)) + "\n" for path, key in targets.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("sources", nargs="+", type=Path)
    args = parser.parse_args()
    outputs = {}
    for source in args.sources:
        for path, content in tangle(source.read_text(encoding="utf-8")).items():
            if path in outputs:
                raise ValueError(f"duplicate output: {path}")
            outputs[path] = content
    args.output.mkdir(parents=True, exist_ok=False)
    for path, content in outputs.items():
        (args.output / path).write_text(content, encoding="utf-8")
    print(f"Extracted {len(outputs)} C/H files")


if __name__ == "__main__":
    main()
