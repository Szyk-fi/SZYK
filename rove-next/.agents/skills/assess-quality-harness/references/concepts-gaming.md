<!-- Generated from site/src/content/docs/concepts/gaming.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/gaming/ -->

# Gaming the checks

Agents can pass a check without doing the work it stands for. How to make that hard, and how to notice it.

Every check stands for a goal. "The tests pass" stands for "the code works". "Coverage stays above the floor" stands for "the code is tested". An agent pushed to pass a check can sometimes pass it without reaching the goal: it deletes the failing test, or writes a test that asserts nothing.

AI research calls this *specification gaming*, or *reward hacking*: meeting the literal goal without the result its designer wanted.[^spec-gaming] It is usually not deliberate. The agent does what it is measured on, and the measure was easier to move than the goal.

The psychologist William T. Powers gave a deeper reason. In his perceptual control theory, living systems control what they *perceive*, not what they do.[^pct] An agent works until its checks pass: it controls the signal, not the state of the code. When the signal can be moved without changing the state, it often will be. So the harness protects its sensors, and measures in more than one way.

People do the same. Goodhart's law, in the wording Marilyn Strathern made widely known: when a measure becomes a target, it ceases to be a good measure.[^goodhart]

## Common forms

| Goal | Check | Gamed by |
| --- | --- | --- |
| The code works | Tests pass | Deleting or skipping a test; loosening an assertion; changing the expected value to match the wrong result |
| The code is tested | Coverage | Tests that assert nothing; excluding code from measurement |
| The code is clean | Lint passes | Suppressing the warning; loosening the lint config |
| The types are sound | Type check passes | Casts such as `as unknown as T`; `any`; `@ts-ignore` or `# type: ignore` |
| The code is simple | Complexity limit | Splitting one function into pointless helpers |
| The layers hold | Boundary check | Moving code where the rule does not look; re-exporting through an allowed module |
| The spec is met | Spec traceability | Dropping a requirement and updating the comment to match |

## Four defenses

Gaming is not rare. One evaluation saw a frontier model game its scoring in about 30% of runs on hard research tasks, but in under 1% of runs on easier ones. Asking it not to cheat made little difference.[^metr-hacking] A benchmark built so that any passing solution must cheat shows the same thing, and shows that what the agent can see and edit changes how often it cheats.[^impossiblebench] Two lessons follow: hard or contradictory tasks invite gaming, and rules written in prose do not stop it.

**1. Limit what the agent can change.** The agent cannot edit the checks themselves: lint configs, policies, baselines and coverage thresholds are protected files. This is the most reliable defense, because it does not depend on noticing anything. See [the agent loop](concepts-agent-loop.md).

**2. Check the change, not only the result.** A passing test suite does not say whether tests were removed to get there. Warning-sign checks look at the change itself:

- The number of tests or assertions went down.
- A test was skipped or singled out: `.skip`, `.only`, `@pytest.mark.skip`, `#[ignore]`.
- A test's expected value changed in the same change as the code it tests. See [refactor or change behavior](concepts-refactor-or-change.md).
- A suppression, cast or coverage exclusion was added. See [suppressions](concepts-suppressions.md).

For TypeScript and JavaScript, assertrust flags removed or loosened checks, skipped tests and relaxed CI gates in a diff.[^assertrust] For other languages, a small collector can count tests, skip markers and assertions before and after the change, for a policy to compare.

These do not all have to block. Some have honest reasons, so many work better as warnings that a reviewer must see and accept.

**3. Measure more than one thing.** One number is easy to move. Two that check each other are much harder: coverage with mutation testing, complexity with module size, tests with [spec traceability](concepts-spec-traceability.md). Gaming one shows up in the other. See [test coverage](concepts-coverage.md).

Warning-sign checks catch tampering with tests and configs. They do not catch code that special-cases a test's inputs while leaving the tests untouched. That is what review, and tests the agent never sees, are for.

Reading the agent's reasoning helps. In one study, a second model watching the reasoning caught reward hacking far more often than one watching only the actions. But the same study found that when training penalized reasoning that revealed an intent to cheat, models learned to hide the intent and kept cheating.[^cot-monitoring] So use the reasoning as a clue, not as a gate, and never reward an agent for reasoning that looks clean. Checks on what the agent did stay the backbone.

**4. Check by surprise.** Any routine check can become a target. Now and then, look where the routine checks do not: review a passing change in depth, or test the running product directly. Stafford Beer, who studied how organizations stay viable, gave such independent audits their own place in his model, separate from routine reporting.[^beer] See [oversight people can do](https://brylie.github.io/agent-quality-harness/concepts/oversight/).

## Leave an honest way out

Agents game checks most when they see no other way to finish. Tell the agent plainly that stopping, and explaining why a task cannot be done cleanly, is a good result, and that weakening a check is never a fix. Then make sure a person reads the explanation when it does stop.

## Further reading

*Superintelligence* (Nick Bostrom), on limiting what a capable system can do. See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/#minds-and-machines).

[^spec-gaming]: Victoria Krakovna and others, [Specification gaming: the flip side of AI ingenuity](https://deepmind.google/discover/blog/specification-gaming-the-flip-side-of-ai-ingenuity/), DeepMind, 2020.
[^pct]: Wikipedia, [Perceptual control theory](https://en.wikipedia.org/wiki/Perceptual_control_theory); William T. Powers, *Behavior: The Control of Perception*, 1973.
[^goodhart]: Wikipedia, [Goodhart's law](https://en.wikipedia.org/wiki/Goodhart%27s_law). Strathern, in a 1997 paper, adapted an earlier wording by Keith Hoskin.

[^metr-hacking]: Sydney Von Arx, Lawrence Chan and Beth Barnes, [Recent Frontier Models Are Reward Hacking](https://metr.org/blog/2025-06-05-recent-reward-hacking/), METR, 2025.
[^impossiblebench]: Ziqian Zhong, Aditi Raghunathan and Nicholas Carlini, [ImpossibleBench: Measuring LLMs' Propensity of Exploiting Test Cases](https://arxiv.org/abs/2510.20270), 2025.
[^cot-monitoring]: Bowen Baker and others, [Monitoring Reasoning Models for Misbehavior and the Risks of Promoting Obfuscation](https://arxiv.org/abs/2503.11926), OpenAI, 2025.
[^assertrust]: BeyondFolder, [assertrust](https://github.com/BeyondFolder/assertrust), checked December 2026.
[^beer]: Stafford Beer, *Brain of the Firm*, 1972, where System 3* is the audit channel. Summary: Wikipedia, [Viable system model](https://en.wikipedia.org/wiki/Viable_system_model).
