<!-- Generated from site/src/content/docs/concepts/suppressions.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/suppressions/ -->

# Suppressions

Allow suppressions, but keep each one explained, needed, counted and visible.

A suppression turns a check off for one line, one file or one part of the code. Suppressions have real uses: test code, generated code, or a rule that is wrong for one specific place. They are also the easiest way for an agent to make a failing check pass without fixing anything.

Banning them outright does not work. People and agents then reach for worse workarounds, such as code bent out of shape to dodge a rule. The goal is not zero suppressions. It is **no silent, unexplained or growing ones**.

## Five rules

1. **Each suppression names a rule and gives a reason.** A blanket suppression, which turns off every rule, fails.
2. **Each suppression must still be needed.** When the code is fixed, the suppression must go. Otherwise stale suppressions pile up and hide new problems.
3. **The count is ratcheted.** The number of suppressions per file or folder cannot grow without a waiver, and the baseline drops as code improves. See [ratchets and waivers](concepts-ratchets-and-waivers.md).
4. **Broad exceptions live in config, scoped by path.** "Tests may use `unwrap`" is one reviewed line in the lint config, not a comment in every test file.
5. **Loosening the config is reviewed.** Lint configs are protected files. Agents cannot edit them, and a policy compares them with a baseline.

Most of this is built into the tools you already use.

**Rust**

- Reason: `#[expect(lint, reason = "...")]`, enforced by Clippy's `allow_attributes_without_reason`.
- Still needed: `#[expect]` warns when the lint stops firing; deny warnings in CI so it fails the build. Clippy's `allow_attributes` flags each `#[allow]` and suggests `#[expect]`.
- Scope: `[lints]` per crate, and `#[cfg(test)]` modules.

**TypeScript**

- Reason: typescript-eslint's `ban-ts-comment` with descriptions required, and the ESLint comments plugin's `require-description`.
- Still needed: ESLint's `reportUnusedDisableDirectives`. Prefer `@ts-expect-error` to `@ts-ignore`, because it fails when there is no error.
- Scope: per-glob blocks in the lint config, such as one for test files.

**Python**

- Rule code: Ruff's `PGH004` rejects a bare `noqa`, and `PGH003` a bare `type: ignore`. Both require a specific rule code, but not a reason. To require a reason as well, add a small check, such as an ast-grep rule that needs a comment after the code.
- Still needed: Ruff's `RUF100` reports unused `noqa` comments.
- Scope: `per-file-ignores` in the Ruff config.

## Checking the config itself

The most powerful suppression is a rule switched off in the config. It is easy to miss in a diff, so check it with a policy:

- Ruff settings in `pyproject.toml`, Clippy lints in `Cargo.toml`, and Biome or Oxlint configs are TOML or JSON. Conftest reads them directly.
- ESLint's flat config is JavaScript, which conftest cannot read. A small collector runs `eslint --print-config <file>`, which prints the resolved config as JSON, and the policy reads that.

The policy compares each rule's level with a baseline. A rule that goes from `error` to `warn` or `off` fails, unless a waiver allows it.

## Seeing them all

Suppressions should be easy to audit, not hidden. A suppression report lists every one, with:

- the file and line,
- the rule it turns off,
- the reason it gives,
- how old it is, from `git blame`.

ast-grep or a short script can collect these as JSON. From there:

- **In CI**, report new suppressions as warnings on the pull request. In GitHub Actions, a line like `::warning file=src/a.ts,line=12::Suppresses no-explicit-any: "third-party type"` shows up in the review. SARIF output works with other review tools.
- **As housekeeping**, run the report now and then, oldest first. Old suppressions are often for code that has since changed.

This makes suppressions a normal, visible part of the code. An agent can still add one, but only openly, with a reason a reviewer will see.

## Further reading

Broken windows, from *The Pragmatic Programmer*. See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/#small-steps-and-habits).
