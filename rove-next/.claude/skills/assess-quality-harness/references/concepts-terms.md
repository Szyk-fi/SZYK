<!-- Generated from site/src/content/docs/concepts/terms.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/terms/ -->

# Terms

The words this site uses, and how they relate to common industry terms.

Naming is hard, and several of these words have other meanings elsewhere. This page says how this site uses them. The aim is to fit common industry usage, not to define a standard.

| Term | Meaning here |
| --- | --- |
| **Coding agent** | A model working through a tool that lets it read, edit and run code, such as Claude Code, OpenAI Codex, GitHub Copilot or Google Antigravity. On this site, "agent" alone means a coding agent. |
| **Contributor** | Anyone who changes the project: a coding agent, an engineer, or a product owner who edits specs and docs. The checks treat every contributor the same way. See [principles](concepts-principles.md). |
| **Harness** | Everything around a model that turns it into an agent: tools, instructions, permissions and feedback. Coding agents ship with a base harness. |
| **Quality harness** | The part of the harness that keeps code healthy: the checks, the gates they run at, and the policies, ratchets and waivers behind them. This site and its skills describe it. |
| **Life cycle** | The loops that software moves through: the project, each change, and the agent's own turns. See [the life cycle](https://brylie.github.io/agent-quality-harness/concepts/life-cycle/). |
| **Gate** | A checkpoint in the life cycle where checks run and must pass before work moves on. |
| **Check** | One deterministic rule with a pass or fail result, such as a lint rule, a policy or a test. |
| **Advisory review** | A model's or person's judgment on a change, such as an AI reviewer or a reflection prompt. Useful, but never a gate: it can vary from run to run, and a model reviewing another model's work may share its blind spots. |

On this site, "the harness" alone means the quality harness.

## The gates

*Diagram: Five gates along the path of a change. Three run inside the agent's session through agent hooks: tool, edit and stop. Then the commit gate runs as a git hook and the CI gate on every pull request. Fast checks run at the edit and commit gates, the full check at the stop and CI gates, and every gate calls the same shared tasks.*

| Gate | When | Typical checks |
| --- | --- | --- |
| Tool gate | Before the agent runs a tool | Block edits to protected files and destructive commands |
| Edit gate | After the agent edits a file | Formatting, fast lint, suppression rules |
| Stop gate | When the agent says it is done | The full check: types, tests, boundaries, ratchets |
| Commit gate | On commit and push | The quick checks, for people and agents alike |
| CI gate | On every pull request | Everything, including slow checks |

Two gates borrow ideas from lean manufacturing. The tool gate is *mistake-proofing*: it makes the wrong action impossible. The stop gate is *stopping the line*: work does not move on while something is wrong.

Not everything in the quality harness is a gate. Principles, profiles, waivers and spec traceability shape which checks exist and why. The gates are where those checks run.

## Why "harness"

The phrase "agent = model + harness" describes how a model becomes a useful agent, and "harness engineering" is the work of building that harness. A quality harness is one part of it, focused on keeping agent-written code simple, on spec and maintainable.

## Words this site avoids

- **Guardrails.** In AI, this usually means filters on a model's inputs and outputs, a different job from checking code.
- **Quality gate** as a product name. Some code analysis tools use it for their own feature. Here, a gate is any checkpoint, whatever tool runs it.
