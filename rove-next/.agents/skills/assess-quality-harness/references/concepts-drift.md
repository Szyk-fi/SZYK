<!-- Generated from site/src/content/docs/concepts/drift.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/drift/ -->

# Drift

How small, reasonable changes add up to a codebase nobody intended, and how the harness holds the line.

Drift is the slow movement of a system away from what anyone intended. No single change causes it. Each change looks fine on its own: it passes its tests, solves its task and reads well. Together, they move the code, the architecture and even the specs somewhere nobody chose.

*Diagram: Drift. Each change moves the code a little away from the intended design and looks fine on its own, but the small steps add up to a large gap.*

The gap at the end is drift. Nobody decided it, and no check that looks at one change at a time can see it.

## Why agents drift

- **Local optimization.** An agent solves the task in front of it. It rarely steps back to ask whether the solution fits the whole. The fastest local fix, such as a direct import across a layer, is often the one that erodes the design.
- **Imitation.** Agents copy the patterns they find nearby. One shortcut in the codebase becomes the template for the next ten.
- **Chance.** The same request can produce different code on different runs. Most variations are harmless, but they accumulate, and a lucky pass is easy to mistake for a sound design.
- **Agreeable output.** Agents tend to go along with the direction they are given, and their output always looks fluent. A team can end up in a comfortable loop where nothing challenges the direction, and the specs themselves drift around problems the agents invented.

## Normalization of deviance

The sociologist Diane Vaughan studied how the Challenger disaster happened.[^vaughan] She described the *normalization of deviance*: a small departure from the rules causes no harm, so it becomes acceptable, and the next departure starts from there. Each step is reasonable. The sum is not.

Codebases do the same. One suppression, one skipped test, one file that grew past its limit, each with a good reason. Soon they are simply how things are.

## How the harness holds the line

- **Baselines and ratchets** turn the intended design into numbers that cannot quietly get worse. See [ratchets and waivers](concepts-ratchets-and-waivers.md).
- **Boundaries** encode the architecture as rules, so the shortcut fails instead of becoming the template. See [boundaries](concepts-boundaries.md).
- **Visible suppressions and expiring waivers** keep exceptions from becoming normal. See [suppressions](concepts-suppressions.md).
- **Refactoring as its own change** keeps restructuring visible, with the tests as proof. See [refactor or change behavior](concepts-refactor-or-change.md).
- **Deterministic checks** give the same answer every time. The agent may vary from run to run; the standard does not.
- **Hotspots** show where drift gathers: files that change often and are hard to change. See [hotspots](concepts-hotspots.md).
- **Trends over time** show what single changes hide. Track complexity, suppressions and coverage per week, not only per pull request.
- **People in the outer loop** look at the whole, not the change. Spec review and periodic review with fresh eyes catch drift that every check passed. See [the life cycle](https://brylie.github.io/agent-quality-harness/concepts/life-cycle/).

## Drift is not all bad

Some drift is learning: the code moves because the team found a better design. The goal is not to freeze the system. It is to make change deliberate. When the design should move, move it on purpose, update the boundaries and baselines, and record why.

## Further reading

*Drift into Failure* (Sidney Dekker), *The Challenger Launch Decision* (Diane Vaughan) and *Fooled by Randomness* (Nassim Nicholas Taleb). See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/#systems-flow-and-drift).

[^vaughan]: Diane Vaughan, *The Challenger Launch Decision: Risky Technology, Culture, and Deviance at NASA*, University of Chicago Press, 1996. Summary: Wikipedia, [Normalization of deviance](https://en.wikipedia.org/wiki/Normalization_of_deviance).
