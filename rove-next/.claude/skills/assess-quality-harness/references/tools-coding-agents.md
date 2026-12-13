<!-- Generated from site/src/content/docs/tools/coding-agents.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/tools/coding-agents/ -->

# Coding agents

Running the same checks from Claude Code, OpenAI Codex, GitHub Copilot and Google Antigravity.

The checks on this site work with any coding agent. Keep them in your task runner, such as `mise run check`, and give each agent a small hook file that calls the same tasks. Then a team can use several agents, and switch between them, without changing its rules.

## Words used here

A coding agent comes with a base harness: its tools, permissions and hooks. The quality harness on this site adds checks to it, through those hooks, and also runs outside it, in git hooks and CI. See [terms](concepts-terms.md) for how this site uses "harness", "gate" and "check".

## What each agent offers

These four agents all support project instructions, hooks that run commands at fixed points, and a way to block a tool call. Checked against each agent's documentation in December 2026; features change often, so confirm in the linked docs.

| Agent | Project instructions | Hook configuration |
| --- | --- | --- |
| [Claude Code](https://code.claude.com/docs/en/hooks) | `CLAUDE.md`, which can import `AGENTS.md` | `.claude/settings.json` |
| [OpenAI Codex](https://developers.openai.com/codex/hooks) | `AGENTS.md` | `.codex/hooks.json`, or `[hooks]` in `config.toml` |
| [GitHub Copilot](https://docs.github.com/en/copilot/concepts/agents/coding-agent/about-hooks) | `.github/copilot-instructions.md`, `.github/instructions/*.instructions.md`, `AGENTS.md` | `.github/hooks/*.json` |
| [Google Antigravity](https://www.antigravity.google/docs/ide/hooks) | `AGENTS.md`, `GEMINI.md`, `.agents/rules/*.md` | `.agents/hooks.json` |

Each agent name links to its hooks documentation. For the full list of instruction and skill files, see Copilot's [customization cheat sheet](https://docs.github.com/en/copilot/reference/customization-cheat-sheet) and Antigravity's [rules page](https://antigravity.google/docs/rules.md).

`AGENTS.md` is the common ground. Write the instructions once there. For Claude Code, add a `CLAUDE.md` containing the single line `@AGENTS.md`.

## The gates, by agent

The [agent loop](concepts-agent-loop.md) has three gates inside the agent. Each agent names its events differently:

| Gate | Claude Code | Codex | Copilot | Antigravity |
| --- | --- | --- | --- | --- |
| Tool gate: block edits to protected files | `PreToolUse` | `PreToolUse` | `preToolUse` | `PreToolUse` |
| Edit gate: fast checks on the file | `PostToolUse` | `PostToolUse` | `postToolUse` | `PostToolUse` |
| Stop gate: full check, keep working on failure | `Stop` | `Stop` | `agentStop` | `Stop` |

Differences that matter:

- **Keeping the agent working.** Claude Code, Codex and Antigravity document a way for the stop gate to send the agent back to work with the failures. Copilot's documentation describes `agentStop` but not a way to continue, so rely on the CI gate to catch what the full check finds.
- **Where hooks run.** Copilot's cloud agent supports only some of the events its CLI supports. Check the hooks reference for the surface you use.
- **Shared formats.** Copilot also accepts hooks in Claude Code's format, with PascalCase event names such as `PreToolUse`, and reads the repository's `.claude/settings.json`.[^copilot-hooks] One hook file can then serve both agents. Test it with each.
- **What happens when a hook fails.** In Copilot, a `preToolUse` command hook that crashes or exits with an error denies the call, but one that times out lets the call through.[^copilot-hooks] Other agents differ. Keep guards fast, and do not rely on a hook alone for anything that must not happen.
- **Hooks are not a security boundary.** Codex's documentation calls tool hooks "a useful guardrail, not a complete enforcement boundary."[^codex-hooks] The same is true for every agent. The backstop is CI on protected files, plus required code-owner approval; see [protected files](concepts-agent-loop.md#reward-hacking) for how to set that up.

## One guard for every agent

Protected files are where agents differ most. Claude Code also has permission rules in its settings, but every agent above can block a tool call from a `PreToolUse` hook. So the portable approach is one script that every agent's hook calls:

1. A shared script, such as `scripts/guard`, holds the list of protected files: lint configs, policies, baselines and waivers. Given a path, it says whether the path is protected, and why.
2. A small adapter per agent reads that agent's tool call from standard input, finds the target path, and asks the shared script. Agents describe tool calls differently: Claude Code sends the arguments as `tool_input`, Copilot as `toolArgs`. Copilot's reference does not fix the type of `toolArgs`, so accept either a JSON object or a JSON string.[^copilot-hooks] A shell call has no path field, only the command text. Check each agent's hooks reference for where it puts that text. The adapter denies a command that names a protected path, and lets other commands through, because it cannot tell what a script will touch. Resolve paths before comparing them, so a symbolic link or a `../` cannot reach a protected file under another name. And expect workarounds: an agent blocked from one command may try the same thing through `python -c` or `node -e`.
3. The adapter denies the call in that agent's own response format, with a message that says why and what to do instead.

The list and the policy live in one place. Adding an agent means adding one small adapter and one hook file. Test each adapter with a real protected path, both as a direct edit and as a shell command that names it, because a format mismatch fails open: the edit goes through. A shell command can still change a protected file without naming it, for example by running a script. CI and required code-owner approval on protected files catch those edits.

## Skills

Skills follow the open `SKILL.md` format, and several agents read the same folders. Copilot, for example, reads skills from `.github/skills`, `.claude/skills` and `.agents/skills`. Check each agent's documentation for the folders it reads before choosing where to put a project's skills.

[^codex-hooks]: OpenAI, [Hooks](https://developers.openai.com/codex/hooks), Codex documentation.
[^copilot-hooks]: GitHub, [Hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference), GitHub Copilot documentation, checked December 2026.
