<!-- Generated from site/src/content/docs/tools/by-language.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/tools/by-language/ -->

# Tools by language

Common tools for each check in Rust, TypeScript and Python, with alternatives.

Keep the tools a project already uses. Switch only when a tool cannot do a job you need. Two tools doing the same job make the harness slower and their messages can disagree.

## Rust

| Concern | Tools |
| --- | --- |
| Format | rustfmt |
| Lint | Clippy, shared through `[workspace.lints]` |
| Types | Compiler |
| API bans with reasons | `clippy.toml` keys `disallowed-methods`, `disallowed-types`, `disallowed-macros`; set the matching lints to `deny`, because they only warn by default |
| Complexity | Clippy `cognitive_complexity`, rust-code-analysis |
| Layer boundaries | Separate workspace crates, plus a check on which crates may depend on which (cargo-deny or a dependency-graph policy) |
| Dependencies | cargo-deny |
| Dead code | Compiler warnings, cargo-machete |
| Suppression reasons | `#[expect(..., reason = "...")]`; Clippy `allow_attributes_without_reason` |
| Unused suppressions | `#[expect]` (an unfulfilled expectation warns; deny warnings in CI); Clippy `allow_attributes` flags `#[allow]` |
| Coverage | cargo-llvm-cov |
| Changed-line coverage | diff-cover with lcov output |
| Property tests | proptest |
| Mutation tests | cargo-mutants |
| Contracts | Prusti, Creusot, Kani |

## TypeScript

| Concern | Tools |
| --- | --- |
| Format | Prettier, Biome, oxfmt |
| Lint | Oxlint, Biome, ESLint |
| Types | tsc, tsgo |
| API bans with reasons | ast-grep, lint restricted imports |
| Complexity | Oxlint and ESLint complexity rules |
| Layer boundaries | dependency-cruiser, Nx module boundaries |
| Dependencies | osv-scanner, npm audit |
| Dead code | Knip |
| Suppression reasons | `ban-ts-comment`, ESLint comments `require-description` |
| Unused suppressions | `reportUnusedDisableDirectives`, `@ts-expect-error` |
| Coverage | V8 or Istanbul through Vitest or Jest, c8 |
| Changed-line coverage | diff-cover, Codecov patch coverage |
| Property tests | fast-check |
| Mutation tests | Stryker |
| Contracts | Zod at boundaries |

## Python

| Concern | Tools |
| --- | --- |
| Format | Ruff format |
| Lint | Ruff |
| Types | ty, Pyrefly, mypy, basedpyright |
| API bans with reasons | Ruff banned imports, ast-grep |
| Complexity | Ruff McCabe (C901) for cyclomatic complexity; complexipy for cognitive complexity, with a diff mode that blocks regressions against a git reference[^complexipy] |
| Layer boundaries | import-linter |
| Dependencies | osv-scanner, pip-audit |
| Dead code | Vulture |
| Suppression reasons | Ruff `PGH003` and `PGH004` require a specific rule code; a reason needs a small extra check, such as ast-grep |
| Unused suppressions | Ruff `RUF100` |
| Coverage | coverage.py, pytest-cov |
| Changed-line coverage | diff-cover |
| Property tests | Hypothesis |
| Mutation tests | mutmut |
| Contracts | deal, CrossHair |

## Notes on choosing

- **Rust boundaries are strong, but not complete.** Put each layer in its own crate, and code cannot import a crate it does not depend on. But anyone can add that dependency to `Cargo.toml`. So also check which crates may depend on which, or make the manifests protected files.
- **Complexity tools disagree.** The same numeric limit flags different functions in different tools. Pick one tool and use it with a ratchet, rather than tuning one number.
- **Fast tools matter for agents.** A check that runs after every edit must be fast. Linters written in Rust or Go (Oxlint, Biome, Ruff) are fast enough for this; slower ones belong at task end.

[^complexipy]: rohaquinlop, [complexipy](https://github.com/rohaquinlop/complexipy), checked December 2026.
