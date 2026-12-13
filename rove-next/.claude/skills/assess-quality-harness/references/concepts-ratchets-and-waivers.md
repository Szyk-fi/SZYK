<!-- Generated from site/src/content/docs/concepts/ratchets-and-waivers.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/ratchets-and-waivers/ -->

# Ratchets and waivers

Adopting rules in an existing codebase without a big cleanup first.

Most codebases already break any rule you could add. Failing every build until the code is clean means the rule never gets added. A ratchet solves this.

## Why a ratchet

A ratchet wrench turns a bolt in one direction and will not slip back. You make progress in small turns, and every turn holds.

A big cleanup works the other way. It asks for weeks of work before anything improves, it competes with real work for time, and it often stops halfway. Each delay makes it harder to start again.

A ratchet asks for much less. Nobody has to fix everything first. Each change only has to leave the code no worse than before, and every small improvement locks in. Quality grows through steady attention to the work in front of you, not through one large effort.

*Diagram: A ratchet only moves one way. Each measurement must be at or below the baseline; one that is worse fails. Each improvement lowers the baseline, which never goes back up.*

The baseline is the line. A measurement on or below it passes. A measurement above it fails, and the check says which number got worse. When the code improves, the baseline drops to match, and it does not go back up without a [waiver](#waivers).

## Ratchets

1. Measure today's numbers: complexity per function, lines per file, suppressions per file, and so on.
2. Commit them as a baseline file.
3. Fail when new or changed code makes a number worse than its baseline.
4. When code gets better, lower the baseline. It never goes back up without a waiver.

**Who lowers the baseline?** Agents may not edit baseline files (see [the agent loop](concepts-agent-loop.md)), so the lowering needs its own path. Give the project one command that measures the code and rewrites the baseline, but refuses any number that goes up. Because it can only tighten, it is safe to run automatically: in CI after a merge to the main branch, opening a small pull request, or by a person on a schedule. Raising a number stays a waiver, reviewed by a person.

Ratchets need numbers that are stable from run to run. Line counts and complexity scores are. Timing benchmarks usually are not; use instruction counts or skip it.

## Absolute limits

A ratchet alone lets a 3,000-line file stay at 3,000 lines forever. Add generous absolute limits as a safety net, for new code only.

Keep the limits generous. Strict limits, like 20 lines per function or 3 parameters, fire constantly. Agents then split code into tiny helpers that exist only to pass the check, which makes the code harder to read.

## Waivers

Sometimes a rule is wrong for one place. A dense math function can be long without being complex. Give teams an official way to say so:

```toml
[[waiver]]
rule = "function-length"
path = "src/filters/biquad.rs"
reason = "Coefficient formulas are long but flat; splitting them hides the math."
owner = "audio-team"
expires = "2027-06-30"
```

A check enforces that every waiver has a reason, an owner and a date in the future. An expired waiver fails the build, which forces someone to look again.

## Further reading

Broken windows (*The Pragmatic Programmer*) and attending to what is in your control (*Meditations*). See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/).
