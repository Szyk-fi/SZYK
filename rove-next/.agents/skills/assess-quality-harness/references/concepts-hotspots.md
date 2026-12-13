<!-- Generated from site/src/content/docs/concepts/hotspots.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/hotspots/ -->

# Hotspots

A few files cause most of the trouble. Version control already records which ones. How to find hotspots with git, what agents add to them, and what to do about them.

Problems in a codebase do not spread evenly. They gather in a few files. Adam Tornhill calls these *hotspots*: code that is both complex and changed often.[^tornhill] Complex code that nobody touches costs little. Simple code that changes every day costs little too. The cost is where the two meet, because every change there is slow and risky.

*Diagram: Files plotted by how often they change and how complex they are. Most files sit low or to the left. The few in the top-right corner, complex and changed often, are the hotspots: every change there is slow and risky, so they repay attention first.*

A hotspot is a [hazard](concepts-hazards.md), not a failure. Nothing is broken yet. The system is in a state where the next bad day, a rushed fix or a busy week, is more likely to turn into a bug.

## Kinds of hotspot

- **Complex and changed often.** Tornhill's original hotspot. Each change is expensive, and there are many of them.
- **High churn.** A file rewritten again and again often has no clear owner or design. Agents keep reshaping it to fit each new task.
- **Merge-conflict zones.** A file that parallel agents in separate worktrees all edit, such as a central registry, a routes file or a shared config. Each conflict costs a resolution, and resolutions are where mistakes slip in.
- **Files that change together.** Tornhill also looks for *logical coupling*: files that keep changing in the same commits, even when neither imports the other. It points to a hidden dependency, or to one concept split across several places.
- **Critical paths with a bug history.** Code where past bugs were severe deserves more checks than code where a bug is cheap.

## Finding them with git

Version control already records most of this. A few commands give a first picture. Look at a recent window, such as the last six months, because old history may describe code that no longer exists. Leave out generated files and lock files.

How often each file changed:

```sh
git log --since=6.months --format= --name-only | sort | uniq -c | sort -rn | head -20
```

How many lines each file gained and lost, a measure of churn:

```sh
git log --since=6.months --format= --numstat \
  | awk '{ churn[$3] += $1 + $2 } END { for (f in churn) print churn[f], f }' \
  | sort -rn | head -20
```

Files that needed a hand-made fix in a merge, a sign of conflicts. With `--cc`, git lists only the files where the merge result differs from every parent:

```sh
git log --since=6.months --merges --format= --cc --name-only | sort | uniq -c | sort -rn
```

This only works where branches are merged with merge commits. With rebase or squash merges, conflicts leave no trace in history, so count them where they happen instead: in the agent's session log or the CI log.

Files touched by bug fixes, if commit messages say so:

```sh
git log --since=6.months -i --grep=fix --format= --name-only | sort | uniq -c | sort -rn | head -20
```

Then rank the most-changed files by complexity, using the tool the project already has (see [complexity](concepts-complexity.md)). A file near the top of both lists is a hotspot. Lines of code are a rough stand-in when no complexity tool is set up.

For logical coupling and more detailed analysis, Tornhill's open-source tool code-maat reads a git log and reports change coupling, churn and ownership. His company's product, CodeScene, builds on the same ideas.

## A report, not a gate

A hotspot is not a mistake in the current change, so it should not fail a commit. It fits a report: run weekly or on demand, read by people, used to choose where to act. An agent can produce it with the commands above and a short summary of the top files, with a reason for each.

## What to do about a hotspot

- **Refactor where change is frequent.** Design work pays back most in code that keeps changing. See [tactical and strategic work](concepts-tactical-and-strategic.md).
- **Split shared files.** A central registry that every change edits can often become one entry per file, so parallel work stops colliding.
- **Order the work.** When several agents need the same file, run those tasks one after another instead of in parallel. A short queue costs less than repeated conflicts.
- **Add checks where the risk is.** A critical hotspot can earn a stricter complexity limit, more tests, or mutation testing, while the rest of the code stays lighter.
- **Give it an owner.** A file with no owner drifts. Someone who cares about its design reviews changes to it.

Hotspots are also where [drift](concepts-drift.md) gathers first, so watch the trend: a file that climbs the list month after month needs attention before it reaches the top.

[^tornhill]: Adam Tornhill, [Code as a Crime Scene](https://accu.org/journals/overload/21/117/tornhill_1835), *Overload* 117, October 2013. Expanded in his book *Your Code as a Crime Scene*, Pragmatic Bookshelf.
