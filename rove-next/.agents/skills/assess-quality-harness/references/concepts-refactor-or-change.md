<!-- Generated from site/src/content/docs/concepts/refactor-or-change.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/refactor-or-change/ -->

# Refactor or change behavior, not both

Keep changes that restructure code apart from changes that alter what it does, so the tests can prove each one.

A change can do one of two things. It can change what the code does: a new feature or a fix. Or it can change how the code is built, without changing what it does: a refactor. Martin Fowler's *Refactoring* treats these as two separate kinds of work. Kent Beck's image for it, which Fowler uses in the book, is two hats:[^refactoring] you wear one at a time, and you always know which one you have on.

Keeping them apart matters with agents, because an agent may mix the two: asked to fix a bug, it may also tidy the code around it, unless it is told not to.

## Why it matters

The tests prove different things in each case.

| Kind of change | Code | Tests | What shows it is right |
| --- | --- | --- | --- |
| Refactor | Changes | Stay the same | The unchanged tests still pass, so the behavior did not change |
| Behavior change | Changes | Change or grow | The new or changed tests describe the new behavior, and they pass |
| Both at once | Changes | Change | Nothing clearly. A changed test could be the new behavior, or a hidden break |

A mixed change is also harder to review. The reviewer cannot tell which lines are meant to change behavior, so every line needs a close look. Small changes with one purpose keep review fast, and review is often the slowest step. See [constraints and flow](https://brylie.github.io/agent-quality-harness/concepts/constraints/).

## How to check it

First, each change needs a label that says which kind it is. Use a commit type such as `refactor:` or `fix:` (as in Conventional Commits), or a pull request label. A commit-message check can require one. Then choose checks to match:

| Check | How it works | Trade-off |
| --- | --- | --- |
| Refactors leave tests alone | A change labeled as a refactor may not change test files or snapshots, except to move or rename them | Cheap and clear. Strict when a test itself needs tidying; do that as its own change |
| Old tests pass on new code | Run the test suite from the base commit against the refactored code | The strongest proof. It breaks when the refactor renames something the tests use |
| Outputs stay the same | Compare stored outputs, such as snapshots or rendered results, before and after | Good for systems with clear outputs, such as renderers or audio. Needs stored references |
| Behavior changes come with tests | A feature or fix must add or change at least one test | Catches untested changes. The test can still be weak; see [test coverage](concepts-coverage.md) |

These checks run at the commit gate and in CI, where the label is known. See [the gates](concepts-terms.md#the-gates).

## Telling the agent

Put the rule and its reason in the instruction file. For example: "Do not refactor while fixing a bug or adding a feature, because mixed changes cannot be proven by the tests. If the code needs a refactor first, do it as a separate commit with the tests unchanged. Then make the change."

When the agent finds something it wants to refactor in the middle of a task, it can note it and do it afterwards, or stop and do it first.

## When it is fine to combine

In a small, new piece of code with no users yet, the split adds ceremony and little safety. It earns its place where code is shared, tested and depended on. As with every rule here, start where mixed changes have actually caused trouble.

## Further reading

*Refactoring* (Martin Fowler). See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/#complexity-and-design).

[^refactoring]: Martin Fowler, *Refactoring: Improving the Design of Existing Code*, Addison-Wesley, 1999; second edition 2018. Summary: Wikipedia, [Code refactoring](https://en.wikipedia.org/wiki/Code_refactoring).
