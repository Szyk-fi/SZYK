<!-- Generated from site/src/content/docs/concepts/architecture.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/architecture/ -->

# Architecture

Collectors gather facts, policies decide, and every runner calls the same tasks.

The harness has two halves. **Collectors** gather facts and write them as JSON. **Policies** read the facts and decide pass or fail. Separating the two keeps each part simple and lets teams mix languages.

*Diagram: How the harness is built. Agent hooks, git hooks and CI all call the same shared tasks. Each task runs collectors, which turn the repository into JSON facts, and policies, which read the facts and return pass, or fail with a message that says what is wrong, why and how to fix it.*

## Collectors

A collector turns something about the repository into structured data. Examples:

- Diff statistics: lines, files and modules a change touches.
- Linter and ast-grep findings. Most tools already write JSON, so they need no extra collector.
- Links between tests and the acceptance criteria they claim to cover.
- The dependency tree of a module or crate.

Collectors can be written in any language. A Python team and a TypeScript team can each write their own, as long as both write the same JSON shape. That shape is the contract.

## Policies

A policy reads facts and returns pass or fail, with a message. Policies can be:

- **Built into a tool**, such as a linter rule or a Clippy ban. Prefer these when they exist.
- **ast-grep rules** for structural patterns in code.
- **Rego policies** run by conftest, for anything that reads JSON, YAML, TOML or HCL. Footprint limits, ratchets and waivers fit well here. `opa test` lets you unit-test the policies themselves.

Rego is optional. A short script is fine for a small project. Rego pays off when several projects share the same policies.

## Many small checks

Each check does one thing, decides it the same way every time, and explains its failure. None of them is clever. Together they catch what no single reviewer, human or agent, could hold in mind at once. Small checks are also easy to test, replace and delete when they stop earning their place.

## Runners and gates

Three runners carry the checks to the [gates](concepts-terms.md):

| Runner | Gates | What runs |
| --- | --- | --- |
| Agent hooks | Tool, edit and stop gates | Protected-file guard; fast checks on the edited file; the full check |
| Git hooks | Commit gate | The quick checks |
| CI | CI gate | Everything, including slow checks |

Every runner calls the same named tasks, for example `mise run check`. So a check that passes locally passes the same way in CI, and the agent sees the same message a person would.

## Two task levels

- **Fast**: under a second, on changed files only. Formatting, single-file lint, suppression rules.
- **Full**: everything. Types, tests, boundaries, ratchets, policies.

Keeping these separate is what makes it practical to run checks inside the agent's loop.
