<!-- Generated from site/src/content/docs/tools/runners-and-policies.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/tools/runners-and-policies/ -->

# Runners and policy tools

Tools that pin versions, run tasks, run git hooks and evaluate policies, with trade-offs.

These tools are shared across languages. Each row has several good choices.

## Tool versions and tasks

| Tool | Strengths | Trade-offs |
| --- | --- | --- |
| mise | Pins tool versions for every language; tasks in the same file; `mise run check` everywhere | One more tool to install |
| just, make | Simple and well known | No tool pinning |
| package.json scripts, cargo aliases | No extra tool | Tied to one language |

The point is one named entry for each check, so agent hooks, git hooks and CI all call the same command.

## Git hooks

| Tool | Notes |
| --- | --- |
| prek | Fast, compatible with pre-commit configs |
| hk | From the mise author; runs checks in parallel on changed files |
| lefthook | Simple YAML, widely used |
| pre-commit | The original; large ecosystem of hooks |

Any of these works if the hooks call your named tasks rather than duplicating the commands.

## Structural rules

| Tool | Strengths | Trade-offs |
| --- | --- | --- |
| ast-grep | Fast, many languages, rules in YAML with `message` and `note` fields, JSON output | Pattern syntax takes some learning |
| Semgrep, Opengrep | Readable rules, large rule library, good for security patterns | Slower; some features are commercial |

## Policies

| Tool | Strengths | Trade-offs |
| --- | --- | --- |
| conftest with Rego | Reads JSON, YAML, TOML and HCL directly; policies are testable with `opa test`; shared across languages | Rego is unfamiliar to most developers |
| A short script | No new language | Each project writes its own; harder to share |

Conftest is a good fit for footprint limits, ratchets, waivers and configuration rules. It can also check the output of commands that print JSON, such as a diff summary or an infrastructure plan.

## Scripting collectors

Collectors can be Python or TypeScript. Both can be single files with pinned dependencies:

- **Python with uv**: a script declares its Python version and dependencies in an inline header. `uv` downloads what it needs.
- **TypeScript with Bun or Deno**: similar single-file scripts. Bun can also compile a standalone binary, though it is large because it includes the runtime.

Pick the language the team reads most easily. A harness people can maintain beats a slightly better runtime.
