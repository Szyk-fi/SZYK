<!-- Generated from site/src/content/docs/concepts/spec-traceability.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/spec-traceability/ -->

# Spec traceability

Linking tests to specs, so people can review intent and machines can check coverage.

Spec-driven development writes down what to build before building it. Behavior-driven development goes a step further and writes specs as scenarios a machine can run. Both give a person something to review that is smaller and clearer than the code.

Traceability links the two. If every test names the acceptance criterion it covers, two questions get easier to answer:

1. **Does every criterion have a passing test?** A machine can check this fully.
2. **Does the change add behavior that no criterion asked for?** A machine can only help here. Tags cannot see new behavior that has no test. Changed-line [coverage](concepts-coverage.md) flags new code with no test, and a test without a valid tag is flagged too. The rest falls to a reviewer comparing the change with the spec.

The second question is the main defense against over-engineering, which is why spec review stays a human step in [the life cycle](https://brylie.github.io/agent-quality-harness/concepts/life-cycle/).

## Options, from loose to strict

| Approach | What is checked | Effort |
| --- | --- | --- |
| Free-form specs with numbered criteria | Tests carry a tag such as `3.2-AC4` (acceptance criterion 4 of spec section 3.2); a script checks every tag exists in a spec | Low |
| BDD scenarios (Gherkin: Given, When, Then) | Each scenario runs as a test; a runner reports scenarios with no steps | Medium |
| Contracts on functions | Pre- and post-conditions checked at runtime or by a verifier | Medium to high |
| Formal verification | A prover shows the code meets its spec for all inputs | High |

Most teams start at the top and move down only for the code where mistakes are expensive.

## Tagging tests

- **Rust**: a doc comment above each `#[test]`, for example `/// spec: 3.2-AC4`.
- **TypeScript**: the tag in the test name, for example `it("3.2-AC4: rejects an empty batch", ...)`.
- **Python**: a marker, for example `@pytest.mark.spec("3.2-AC4")`.

## Checking tags

The check has two parts, because each catches what the other cannot:

1. **An ast-grep rule** confirms every test has a tag in the right format.
2. **A collector script** reads the spec files and confirms each tag points to a real criterion. An agent can invent `AC9` to pass the first check; only the second catches it. The same script lists criteria with no tests.

## Contracts and verification

Some tools let you state the spec next to the code, which keeps it in the same file and the same review:

- **Rust**: `#[requires]` and `#[ensures]` attributes (Prusti, Creusot), and Kani proof harnesses that sit beside normal tests.
- **Python**: the `deal` library adds contracts as decorators; CrossHair checks them by symbolic execution.
- **TypeScript**: runtime schema validation at module boundaries (Zod and similar) is the common practical step.

These are worth it on a few functions where a mistake is costly. They are not yet practical everywhere.

## Independent checks on tests

When the same model writes code and tests, the tests can encode the same mistake. Two techniques check from outside:

- **Property-based tests** (proptest, fast-check, Hypothesis): describe rules that must always hold, and let the tool search for counterexamples.
- **Mutation testing** (cargo-mutants, Stryker, mutmut): the tool changes the code slightly and checks whether any test notices.

Neither can catch a spec that is wrong. Only a person reviewing the spec can.

## Further reading

The design recipe in *How to Design Programs*: purpose, examples, then code. And *Specification by Example*, on agreeing concrete examples that become tests. See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/#specs-and-correctness).
