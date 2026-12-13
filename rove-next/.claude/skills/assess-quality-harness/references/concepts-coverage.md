<!-- Generated from site/src/content/docs/concepts/coverage.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/coverage/ -->

# Test coverage

Use coverage as a floor, not a goal, and check that tests actually test something.

Coverage shows which code the tests run. It does not show whether the tests check anything. A test that calls a function and asserts nothing raises coverage just as much as a good one. That makes coverage easy for an agent to game, often without meaning to. See [gaming the checks](concepts-gaming.md).

So treat coverage as a floor that catches untested code, and use other checks to judge test strength.

## How coverage gets gamed

- Tests that run code but assert nothing, or assert only that nothing crashed.
- Excluding code from measurement with comments such as `# pragma: no cover`, `/* istanbul ignore next */` or `/* v8 ignore next */`, or with exclude patterns in the coverage config.
- Lowering the threshold in the config.
- Many tests of trivial code, such as getters, while the hard paths stay untested.

## Checks that help

| Check | What it catches | Tools |
| --- | --- | --- |
| Coverage does not drop | Untested code added to the project | Your coverage tool, with a ratchet against a baseline |
| Changed lines are covered | New code without tests, even when the total stays high | diff-cover, Codecov patch coverage |
| Branch coverage, not only lines | An `if` whose other side never runs | coverage.py `--branch`, Istanbul and V8 branch reports, cargo-llvm-cov `--branch` (needs a nightly Rust toolchain) |
| Exclusions are explained and counted | Code quietly removed from measurement | Treat each exclusion as a [suppression](concepts-suppressions.md) |
| Every test asserts something | Tests that only run code | `expect-expect` in the Jest and Vitest ESLint plugins |
| Tests catch real bugs | Tests that pass whatever the code does | Mutation testing: cargo-mutants, Stryker, mutmut |
| Thresholds stay put | Lowering the bar to pass | Coverage config as a protected file |

## Where to set the bar

- **On changed lines, not the whole project.** A high bar on new code is fair to everyone. A high bar on the whole project blocks work on old code until someone writes tests for unrelated files.
- **As a ratchet, not a fixed number.** The project total may not drop. That works whatever the starting point.
- **Higher where mistakes cost more.** Money, security and data handling deserve more than formatting helpers.

## Meaningful coverage

Mutation testing is the closest thing to a measure of meaningful coverage. The tool makes small changes to the code, such as flipping a comparison, and checks whether any test fails. A surviving change shows a line that runs in tests but is not really checked.

It is slow, so run it on changed code in pull requests, and on the whole project nightly or weekly. Start with the modules where a bug would hurt most.

Linking tests to the spec helps too. When every test names the acceptance criterion it covers, a reviewer can see what each test is for. See [spec traceability](concepts-spec-traceability.md).
