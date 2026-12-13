<!-- Generated from site/src/content/docs/examples/rust-starter.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/examples/rust-starter/ -->

# A minimal Rust harness

One working harness for a Rust crate, end to end. Lints with limits, explained suppressions, a ratchet, Claude Code hooks, a git hook and CI, all calling the same tasks.

This page puts the [first steps](start-first-steps.md) together for one small Rust crate. Every file is complete. Copy them, change the numbers to fit your code, and you have the five [gates](concepts-terms.md#the-gates) working. It is a starting point, not the only way: swap mise for `just` or `make`, or Python for a small Rust binary, and the shape stays the same.

The pieces, and the gate each one serves:

| File | What it does | Gate |
| --- | --- | --- |
| `Cargo.toml`, `clippy.toml` | Lint rules and limits | Edit, stop, commit, CI |
| `mise.toml` | The shared tasks every gate calls | All |
| `scripts/ratchet.py` | File size and suppressions may not get worse | Stop, CI |
| `.claude/settings.json` | Hooks, and files the agent may not edit | Tool, edit, stop |
| `scripts/hook-check` | Turns a failed task into feedback the agent reads | Edit, stop |
| `.githooks/pre-commit` | The fast check on every commit | Commit |
| `.github/workflows/check.yml` | The full check on every pull request | CI |

## Lints with limits

Lint levels go in the manifest, so every contributor and CI get the same ones.[^cargo-lints] Add this to the end of `Cargo.toml`:

```toml title="Cargo.toml"
# Lint levels live in the manifest, so every contributor and CI get the same ones.
[lints.clippy]
# Suppressions must use #[expect] and give a reason.
allow_attributes = "deny"
allow_attributes_without_reason = "deny"
# Size and complexity limits. Thresholds are in clippy.toml.
cognitive_complexity = "deny"
too_many_lines = "deny"
```

```toml title="clippy.toml"
cognitive-complexity-threshold = 15
too-many-lines-threshold = 80
```

Clippy's restriction and nursery groups are not meant to be turned on whole, so pick lints one by one.[^clippy-lints] `allow_attributes` turns every `#[allow]` into an error, so suppressions must use `#[expect]`, which itself fails once the lint it silences no longer fires. `allow_attributes_without_reason` makes each one say why. See [suppressions](concepts-suppressions.md). The two limits catch functions that grow too long or too branchy; the thresholds are a starting point, so set them just above your worst current code and lower them over time.

## One set of tasks

```toml title="mise.toml"
# One set of tasks. Agent hooks, git hooks and CI all call these.
[tasks."check:fast"]
description = "Formatting and lints. Runs after every edit and on commit."
run = [
  "cargo fmt --check",
  "cargo clippy --all-targets --quiet -- -D warnings",
]

[tasks."check:full"]
description = "Everything. Runs when the agent says it is done, and in CI."
depends = ["check:fast"]
run = [
  "cargo test --quiet",
  "python3 scripts/ratchet.py check",
]

[tasks."baseline:tighten"]
description = "Lower the baseline to today's numbers. Never raises one."
run = "python3 scripts/ratchet.py tighten"
```

Every gate below calls `check:fast` or `check:full`. That is what keeps them consistent: a check that passes for the agent passes the same way on commit and in CI. See [architecture](concepts-architecture.md).

## A ratchet

```python title="scripts/ratchet.py"
#!/usr/bin/env python3
"""Ratchet for file size and suppressions.

check:   fail if any file is worse than its baseline.
tighten: lower the baseline to today's numbers. It never raises a number,
         so it is safe to run automatically after a merge.
"""
import json
import pathlib
import sys

BASELINE = pathlib.Path(".ratchet/baseline.json")
MAX_LINES = 400  # files may grow up to this; larger files may only shrink


def measure():
    numbers = {}
    for path in sorted(pathlib.Path("src").rglob("*.rs")):
        text = path.read_text()
        numbers[str(path)] = {
            "lines": text.count("\n"),
            "expects": text.count("#[expect("),
        }
    return numbers


def load():
    return json.loads(BASELINE.read_text()) if BASELINE.exists() else {}


def check():
    baseline, failures = load(), []
    for path, now in measure().items():
        old = baseline.get(path, {"lines": 0, "expects": 0})
        allowed_lines = max(old["lines"], MAX_LINES)
        if now["lines"] > allowed_lines:
            failures.append(
                f"{path}: {now['lines']} lines, more than {allowed_lines}. "
                "Large files are hard to review and to change. Move code into a new module."
            )
        if now["expects"] > old["expects"]:
            failures.append(
                f"{path}: suppressions went from {old['expects']} to {now['expects']}. "
                "Each one hides a lint. Fix the code the lint points at instead."
            )
    for line in failures:
        print(line, file=sys.stderr)
    if failures:
        print("If the increase is right, ask a person for a waiver. Do not edit the baseline.", file=sys.stderr)
    return 1 if failures else 0


def tighten():
    baseline, now = load(), measure()
    tightened = {}
    for path, numbers in now.items():
        old = baseline.get(path, numbers)
        tightened[path] = {key: min(value, old[key]) for key, value in numbers.items()}
    BASELINE.parent.mkdir(exist_ok=True)
    BASELINE.write_text(json.dumps(tightened, indent=2, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit({"check": check, "tighten": tighten}[sys.argv[1]]())
```

Run `mise run baseline:tighten` once to record today's numbers, and commit `.ratchet/baseline.json`. From then on, a file at or under 400 lines may grow up to 400; a file already over may not grow at all. No file may gain a suppression without a person agreeing. Because `tighten` only ever lowers numbers, it is safe to run automatically after each merge. See [ratchets and waivers](concepts-ratchets-and-waivers.md).

## Hooks for the agent

```json title=".claude/settings.json"
{
  "permissions": {
    "deny": [
      "Edit(/clippy.toml)",
      "Edit(/mise.toml)",
      "Edit(/.ratchet/**)",
      "Edit(/scripts/**)",
      "Edit(/.githooks/**)",
      "Edit(/.github/**)"
    ]
  },
  "hooks": {
    "PostToolUse": [
      { "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "scripts/hook-check fast" }] }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "scripts/hook-check full" }] }
    ]
  }
}
```

The `deny` rules are the tool gate: the agent cannot edit the rules, the tasks, the baseline or the hooks.[^claude-permissions] A leading `/` anchors a path at the project root. The two hooks are the edit and stop gates.

```bash title="scripts/hook-check"
#!/usr/bin/env bash
# Adapter between Claude Code hooks and the project's tasks.
# Usage: scripts/hook-check fast|full
# Claude Code sends the event as JSON on stdin. Exit code 2 sends the
# errors on stderr back to the agent so it keeps working.
set -u
mode="$1"
event="$(cat)"

# A stop hook that always fails would trap the agent in a loop.
# If Claude Code is already continuing because of this hook, let it stop.
if [ "$mode" = full ] && [ "$(printf '%s' "$event" | jq -r '.stop_hook_active // false')" = true ]; then
  exit 0
fi

if ! output="$(mise run "check:$mode" 2>&1)"; then
  printf '%s\n' "$output" >&2
  exit 2
fi
```

The adapter is the only file that knows about Claude Code.[^claude-hooks] For another agent, write a new adapter and keep the tasks; see [coding agents](tools-coding-agents.md).

## Commit and CI

```bash title=".githooks/pre-commit"
#!/usr/bin/env bash
# The commit gate: the same fast check the agent runs after each edit.
exec mise run check:fast
```

Turn it on once per clone with `git config core.hooksPath .githooks`. It runs for people and agents alike.

```yaml title=".github/workflows/check.yml"
name: Check
on: [pull_request]
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: clippy, rustfmt
      - uses: jdx/mise-action@v2
      - run: mise run check:full
```

CI is the backstop. Hooks are not a security boundary, so the full check runs again on every pull request. Protect these files with required code-owner review too; see [the agent loop](concepts-agent-loop.md#reward-hacking).

## What each gate catches

We ran this setup on a small crate and tried the usual ways to slip past it:

| Change | Result |
| --- | --- |
| `#[allow(dead_code)]` | Clippy fails: `#[allow]` attribute found |
| `#[expect(dead_code)]` with no reason | Clippy fails: no reason given |
| `#[expect(dead_code, reason = "...")]` | Clippy passes; the ratchet fails: suppressions went from 0 to 1 |
| A function of 90 lines | Clippy fails: too many lines (90/80) |
| The stop hook fails while the agent is already continuing from it | The hook lets the agent stop, instead of looping |

## Next steps

Add rules after real failures, not before. The [policy catalog](catalog-overview.md) lists what to consider next, such as [boundaries](concepts-boundaries.md) between crates, test coverage on changed lines, or a [merge queue](concepts-parallel-agents.md) if agents work in parallel. For real-time or embedded code, see the [real-time audio profile](profiles-realtime-audio.md).

[^cargo-lints]: The Cargo Book, [The `[lints]` section](https://doc.rust-lang.org/cargo/reference/manifest.html#the-lints-section), checked December 2026.
[^clippy-lints]: The Clippy Book, [Clippy's lints](https://doc.rust-lang.org/clippy/lints.html), checked December 2026.
[^claude-permissions]: Anthropic, [Configure permissions](https://code.claude.com/docs/en/permissions), Claude Code documentation, checked December 2026.
[^claude-hooks]: Anthropic, [Hooks reference](https://code.claude.com/docs/en/hooks), Claude Code documentation, checked December 2026.
