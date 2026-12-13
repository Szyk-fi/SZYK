---
name: assess-quality-harness
description: Assess a repository's quality harness for agent-written code. Inventories the checks it already enforces (linters, hooks, CI, boundaries, ratchets, agent settings), compares them with the policy catalog, and proposes the few gaps worth closing, in order. Use when asked to assess, audit or set up quality checks, guardrails or a harness for coding agents, or when asking "what checks should this project have?"
---

# Assess a quality harness

Find out what this repository already enforces, and propose the smallest set of changes that closes the most important gaps. Change nothing until the user agrees to a plan.

Why this order: most projects already have many checks. Adding a second tool for a job an existing tool does makes the harness slower and its messages can disagree. The useful work is finding the gaps.

## References

Read these as needed. They are copies of the project site, bundled with this skill.

- `references/concepts-principles.md`: the reasons behind every rule, and where people stay in the loop. Read first.
- `references/concepts-terms.md`: the words the docs use, and the five gates.
- `references/concepts-architecture.md`: collectors, policies and the shared tasks every gate calls.
- `references/start-first-steps.md`: the order to set things up in.
- `references/concepts-drift.md`: how small changes add up, and what holds the line.
- `references/concepts-hotspots.md`: finding risky files with git history, and what to do about them.
- `references/concepts-parallel-agents.md`: clashes between parallel sessions that merge without a conflict, and how to check the combination.
- `references/concepts-hazards.md`: risky states before anything breaks, and four questions for finding gaps in each control action.
- `references/catalog-overview.md`: the checks to compare against.
- `references/concepts-agent-loop.md`: hooks and protected files.
- `references/concepts-ratchets-and-waivers.md`: adopting rules in existing code.
- `references/concepts-complexity.md` and `references/concepts-boundaries.md`: complexity metrics, and the boundaries worth enforcing.
- `references/concepts-tactical-and-strategic.md`: ways to bring design thinking into agentic work without growing the scope.
- `references/concepts-spec-traceability.md`: linking tests to specs.
- `references/concepts-suppressions.md` and `references/concepts-coverage.md`: keeping suppressions visible, and coverage meaningful.
- `references/concepts-gaming.md`: how agents pass checks without doing the work, and the checks that notice.
- `references/concepts-refactor-or-change.md`: keeping refactors apart from behavior changes, and how to check it.
- `references/profiles-overview.md` and `references/profiles-realtime-audio.md`: extra rules by kind of system.
- `references/tools-by-language.md` and `references/tools-runners-and-policies.md`: tool options.
- `references/tools-coding-agents.md`: hook events and files for Claude Code, Codex, Copilot and Antigravity.
- `references/examples-rust-starter.md`: a complete minimal harness for a Rust crate, every file shown. Use it when proposing concrete changes.
- `references/examples-loomdsp.md`: a worked assessment. Use its tone; follow the report sections in step 5.

## Steps

### 1. Learn the project

Identify the languages, the build tools and the kind of system. Read the README and any instruction file (`AGENTS.md`, `CLAUDE.md`, `.cursor/rules`). Note the project's own rules and the reasons it gives for them.

### 2. Inventory what is enforced

Look in these places. Record each check with the file that defines it.

- **Task runners**: `mise.toml`, `justfile`, `Makefile`, `package.json` scripts, `pyproject.toml`, cargo aliases.
- **Git hooks**: `prek.toml`, `.pre-commit-config.yaml`, `hk.pkl`, `lefthook.yml`, `.husky/`.
- **CI**: `.github/workflows/`, `.gitlab-ci.yml` and similar.
- **Linter and type settings**: `Cargo.toml` lints, `clippy.toml`, `ruff.toml` or `[tool.ruff]`, `oxlintrc.json`, `biome.json`, `eslint.config.*`, `tsconfig.json`.
- **Boundaries**: workspace or package layout, `.dependency-cruiser.*`, import-linter contracts.
- **Dependencies and secrets**: `deny.toml`, osv-scanner or audit steps, gitleaks.
- **Agent settings**: `.claude/settings.json`, `.codex/hooks.json`, `.github/hooks/*.json`, `.agents/hooks.json`, and the instruction files `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.github/copilot-instructions.md`. Note which agents the team uses; a gap may exist for one agent and not another.
- **Decisions and specs**: ADRs, design docs, acceptance criteria.
- **Tests that enforce rules**: for example no-allocation tests, reference renders, property tests.

Separate **enforced** (fails a build, a hook or CI) from **informational** (reports only) and **written only** (a rule in prose with no check). The last group is where gaps hide.

### 3. Choose profiles

Match the project to a profile, if one fits. Read that profile's page. If none fits, say so and use the core catalog only.

### 4. Compare and rank gaps

For each catalog row and profile row, mark it present, partial or missing, with evidence. Then rank the gaps:

1. Gaps an agent is most likely to exploit or cause: no checks in the agent loop, editable harness files, suppressions without reasons, coverage that can be gamed.
2. Rules the project already states but does not enforce, or enforces in one module only.
3. Measurements that exist but are not enforced, which a ratchet can turn into checks.
4. Everything else, marked "later".

Propose at most five first steps. Put protected-file rules last, because earlier steps edit those files.

### 5. Report

Write the report with these sections. The worked example shows the tone of the first three; add the file paths, a fix per gap and the checklist even where the example does not:

- One paragraph summary.
- **Already in place**: a table of harness idea and what the project has, with file paths.
- **Gaps, in priority order**: each with evidence, why it matters and a suggested fix using tools the project already has.
- **Decisions to record**: for each profile decision, the project's answer if it has one, or the question if not.
- **First steps**: a short checklist.

Mark anything you inferred rather than verified. Counts from a text search are rough; say so.

### 6. Ask before changing anything

End by asking which steps to do. Then make one change per step, each small enough to review on its own.

## Rules

- Prefer tools the project already uses. Propose a new tool only when no existing one can do the job, and say why.
- Never weaken an existing check, even to make a new one pass.
- Never run slow or costly commands (full test suites, coverage, mutation testing) without asking.
- Do not copy rules from the catalog that the project has no use for. Fewer, well-explained rules beat a long list.
- If the project's own rules conflict with these references, the project's rules win. Say where they differ.
- If something cannot be done cleanly, stop and explain why. That is an acceptable result.
