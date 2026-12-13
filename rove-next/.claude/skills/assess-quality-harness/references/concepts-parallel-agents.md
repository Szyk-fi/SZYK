<!-- Generated from site/src/content/docs/concepts/parallel-agents.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/parallel-agents/ -->

# Parallel agents

Each parallel session passes its checks alone. The trouble starts when their work meets, and much of it merges without a conflict. The kinds of clash, and the checks and habits that catch them.

Running several agent sessions at once is one of the main reasons teams want a harness. Each session works on its own branch or worktree, and each passes its checks alone. The trouble starts when their work meets.

Merge conflicts are the visible part. Git stops and asks for a decision, and [hotspots](concepts-hotspots.md) show where that keeps happening. The harder part merges cleanly. Two branches that never touched the same lines can still disagree, and nothing in the merge says so.

## Kinds of clash

- **The same job done twice.** Two sessions each need to parse a date or call an HTTP service. Each writes its own helper, in its own module, and each is correct. After both merge, the code has two ways to do one thing, and the next agent copies whichever it finds first.
- **Two new dependencies for one job.** One session adds one HTTP client library, another adds a different one. Both builds pass.
- **Diverging conventions.** Errors are returned in one module and logged in another. One session names things one way, the next another way. Each change looks fine in review on its own.
- **A refactor and a new caller.** One session renames or moves a function. Another, started earlier, adds new calls to the old one. Each branch builds alone. Together they may not, or worse, the old function stays because someone restores it to make the build pass.
- **Different readings of the same spec.** Two sessions implement two parts of a feature and assume different things about the parts in between.

Teams of people have always had these problems. Parallel agents meet them more often, because there are more branches open at once and each session starts with no memory of the others.

## Why the usual checks miss it

Every check described on this site runs on one change. A boundary check, a complexity ratchet and the test suite all pass on each branch. The clash only exists in the combination, and the combination is first built after the merge, when it is already on the main branch.

## What helps

These are options, not a set to adopt at once. The first two catch problems; the rest make them less likely.

- **Test the combination before it lands.** A merge queue tests each pull request together with the latest main branch and the pull requests ahead of it in the queue, and merges only if the required checks pass on that combination.[^merge-queue] Without a queue, require branches to be up to date with main before merging, and run the full check on main after every merge.
- **Give each concept one home.** A [boundary](concepts-boundaries.md) rule can say where a kind of code lives: only the `http` module may use the HTTP client crate, only the `time` module parses dates. A second implementation somewhere else then fails a check, instead of waiting for someone to notice.
- **Watch new dependencies.** A dependency allowlist, or a review of every new dependency, catches the second library for a job one already does. See the [policy catalog](catalog-overview.md#dependencies).
- **Look for copies.** A copy-paste detector catches duplicated code. It does not catch two different implementations of the same idea, so a periodic search for near-duplicate functions, by a person or an agent, is a useful [advisory review](concepts-terms.md) on top.
- **Share the map before starting.** Give every session the same short description of which module owns what, and the project's decision records. Each agent then extends the existing home instead of making a new one. See [tactical and strategic work](concepts-tactical-and-strategic.md).
- **Split work by area.** Give parallel sessions parts of the code that do not overlap. Tasks that touch the same module run one after another, not side by side.
- **Keep branches short.** The longer a branch lives, the further it drifts from the others. Small changes that merge within hours leave little room for two sessions to diverge. See [queues](https://brylie.github.io/agent-quality-harness/concepts/queues/#small-batches).

## A question for the assessment

When assessing a project that runs agents in parallel, ask: is the combination of changes ever checked before it reaches main? If the answer is no, a merge queue or an up-to-date-branch rule is usually the first step, because it turns every clash above into a failing check instead of a surprise.

[^merge-queue]: GitHub, [Managing a merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue), GitHub documentation, checked December 2026.
