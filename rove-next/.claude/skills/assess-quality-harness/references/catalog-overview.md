<!-- Generated from site/src/content/docs/catalog/overview.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/catalog/overview/ -->

# Policy catalog

Every check the harness describes, by layer, with what it catches and when it runs.

The catalog lists checks a project can adopt. No project needs all of them. The **Start** column marks the ones that are cheap and catch the most common agent failures; the rest wait until a real failure calls for them.

## Code

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| Formatting and line length | Style drift | rustfmt, Prettier, Biome, oxfmt, Ruff | After each edit | Yes |
| Language lint rules | Common bugs and smells | Clippy, Oxlint, ESLint, Biome, Ruff | After each edit | Yes |
| Suppressions are explained and needed | Checks silenced without a reason, and stale suppressions | Built-in lint rules (`#[expect]` with reasons, `ban-ts-comment`, Ruff `PGH004` and `RUF100`), ast-grep | After each edit | Yes |
| Suppressions do not grow | Checks switched off bit by bit | A suppression report against a baseline | Task end, CI | Later |
| Lint config is not loosened | Rules switched off in the config | Conftest on the config, or on `eslint --print-config` output | CI | Later |
| Types check | Wrong types, missing fields, calls that do not match | The compiler, tsc or tsgo, ty, Pyrefly, mypy or basedpyright | Task end, CI | Yes |
| Security patterns | Injection, unsafe APIs, risky configuration | Semgrep or Opengrep rules, language security lints | CI | Later |
| Project-specific bans | Banned APIs, such as `unwrap` in library code | ast-grep, Clippy `disallowed_methods`, Ruff banned imports | After each edit | Yes |

## Size

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| Complexity does not rise | Functions growing branch by branch | Clippy, Oxlint, Ruff, rust-code-analysis, Lizard | Task end, CI | Yes |
| File and function length do not rise | Files that keep growing | Line counts against a baseline | Task end, CI | Yes |
| Change footprint | Pull requests too big to review | `git diff --numstat` and a policy | CI | Later |

## Architecture

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| Layer boundaries | Core code importing UI code | Separate packages or crates, dependency-cruiser, import-linter | Task end, CI | Yes |
| No import cycles | Tangled modules | dependency-cruiser, import-linter | Task end, CI | Later |
| Hotspot report | Complex files that change often, files that change together, files that keep causing merge conflicts | `git log` counts with a complexity tool, code-maat | Weekly or on demand, as a report | Later |

## Harness

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| Protected files | Agents editing rules, baselines or configs | Agent deny rules, code owners | Before each edit, CI | Yes |
| Changes are checked together | Parallel branches that pass alone but clash once merged | A merge queue, or a rule that branches are up to date before merging | CI | Later |
| Valid waivers | Silent, permanent exceptions | Waiver file and a policy | CI | Later |

## Spec

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| Tests name real criteria | Invented or missing links to the spec | ast-grep plus a collector | Task end, CI | Later |
| Every criterion has a test | Requirements nobody tested | Same collector, reverse direction | CI | Later |

## Dependencies

Code models sometimes name packages that do not exist. In one study, at least 5% of the packages recommended by commercial models were made up, and over 20% of those from open-source models. A made-up name can later be registered by an attacker.[^package-hallucination]

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| New dependencies are real and allowed | Packages a model made up, which an attacker can register under that name | An allowlist or review of new dependencies, a lockfile check, registry age checks | Commit, CI | Yes |
| Licenses and advisories | Risky or vulnerable packages | cargo-deny, osv-scanner | CI | Later |
| No secrets | Keys and tokens in commits | gitleaks | Commit, CI | Later |

## Waste

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| No dead code | Orphaned helpers | Knip, Vulture, cargo-machete | CI | Later |
| No new copy-paste | Duplicated logic | jscpd | CI | Later |

## Tests

| Check | Catches | Typical tools | Runs | Start |
| --- | --- | --- | --- | --- |
| Changed lines are covered | New code without tests | diff-cover, Codecov patch coverage | CI | Yes |
| Coverage does not drop | Untested code added over time | Coverage tool with a ratchet | CI | Later |
| Every test asserts something | Tests that only run code | Jest and Vitest `expect-expect` | After each edit | Later |
| Coverage exclusions are explained and counted | Code quietly removed from measurement | Treated as suppressions | CI | Later |
| Tests are not weakened | Removed assertions, skipped or singled-out tests, loosened checks | assertrust, or a collector that counts tests, skips and assertions before and after | Task end, CI | Later |
| Refactors leave tests alone | Behavior changes hidden in a refactor | A check that a `refactor:` change does not edit tests | Commit, CI | Later |
| Tests catch mutations | Tests that run code without checking it | cargo-mutants, Stryker, mutmut | CI, nightly | Later |

See [suppressions](concepts-suppressions.md) and [test coverage](concepts-coverage.md) for why these checks look the way they do.

## Notes on size limits

Fixed strict limits push agents to split code into pointless helpers. The ratchet does most of the work; absolute limits only catch extreme cases. See [ratchets and waivers](concepts-ratchets-and-waivers.md).

## Notes on footprint limits

Limits on lines, files and modules per pull request are coarse, but they are predictable and easy to explain. Two cautions:

- A big change can be split into many small pull requests. Watch the total size of related changes too, for example everything under one story.
- Leave lockfiles and generated files out of the counts.

A practical way to set the threshold is from history: take the size of past merged pull requests, start failing above a high percentile, and lower it over time.

[^package-hallucination]: Joseph Spracklen and others, [We Have a Package for You! A Comprehensive Analysis of Package Hallucinations by Code Generating LLMs](https://arxiv.org/abs/2406.10279), USENIX Security 2025.
