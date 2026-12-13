<!-- Generated from site/src/content/docs/concepts/tactical-and-strategic.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/tactical-and-strategic/ -->

# Tactical and strategic work

Agents finish the task in front of them. Hooks, plans, reviews and notes can bring design thinking into the work without letting it grow the scope.

John Ousterhout describes two ways of working.[^ousterhout] *Tactical* work makes each change work as quickly as possible. *Strategic* work also invests a little in the design each time, so the next change is easier. Tactical work is not wrong. It is right for a quick fix or code that will soon be thrown away. The trouble starts when every change is tactical, because each one leaves the code a little harder to change.

Agents are tactical by default. They are asked to finish a task, and they finish it: another branch, another parameter, another helper. Each step is small, and complexity grows with every one. People under deadline pressure work the same way.

## What checks can and cannot do

Checks can stop tactical work from compounding. A [ratchet](concepts-ratchets-and-waivers.md) refuses the extra branch, and a size limit asks for a better structure. But a check can only refuse. It cannot see a better design. Strategic thinking has to be invited into the work, at the moments where it is cheap.

## Ways to invite strategic thinking

Each of these is an option, not a requirement. They work at different points in the [life cycle](https://brylie.github.io/agent-quality-harness/concepts/life-cycle/).

- **Before the work: plan first.** For any change bigger than a small fix, ask for a short plan or spec before code. Review the design there, where changing it costs nothing. An architecture skill or the project's decision records give the agent the design it should fit into.
- **At the end of a task: a reflection prompt.** A stop hook can ask one question before the agent finishes: "Did this change make the next change in this area easier or harder? If you saw a design improvement, note it." Unlike a check, this is a prompt, not a gate. Ask it once per task: in Claude Code, a stop hook can see that it already continued the agent once (`stop_hook_active`) and let it stop.[^claude-hooks] See [the agent loop](concepts-agent-loop.md).
- **At commit: a design note.** A git hook can add a line to the commit message template, such as "Design note:", for anything the author noticed but did not change. It runs for people and agents alike, as [principle 9](concepts-principles.md) asks.
- **In review: a second pass for design.** A separate reviewer, a person or an agent with fresh context, reads the change for structure only: duplication, a missing abstraction, a module that is doing two jobs. The author's context is full of the task; a fresh reader sees the shape.
- **Over time: a design review.** On a schedule, an agent reads the [hotspot report](concepts-hotspots.md) and proposes a few improvements where change is frequent. It proposes; people choose.

## Guidelines for balance

- **Notice, then decide.** An agent that sees an improvement should note it, not do it in the middle of a task. Acting on every idea grows the scope, which is its own failure. Small improvements inside the code being changed are fine; anything larger is a proposal.
- **Keep design changes separate.** A strategic improvement is usually a refactor. Make it its own change, with the tests as proof. See [refactor or change behavior](concepts-refactor-or-change.md).
- **Invest where change happens.** Code that changes often repays design work; code that never changes does not. Hotspots show where to invest.
- **Simpler, not more flexible.** Strategic work makes today's design clearer. Adding options for problems that may never happen is over-engineering. It looks strategic, but it is the same habit of building more than the task needs. Ask whether the change removes complexity or adds it.
- **Keep the list small and alive.** Noted improvements go in one place, reviewed when planning. Delete ideas nobody picks up. An endless backlog of good intentions is another queue nobody can see. See [queues](https://brylie.github.io/agent-quality-harness/concepts/queues/).
- **Give it a steady share.** Strategic work done in a rare big cleanup tends not to happen. A small, regular share of each week's work keeps the design improving without stopping delivery.

[^ousterhout]: John Ousterhout, *A Philosophy of Software Design*, Yaknyam Press, 2018. About the author: Wikipedia, [John Ousterhout](https://en.wikipedia.org/wiki/John_Ousterhout).
[^claude-hooks]: Anthropic, [Hooks reference](https://code.claude.com/docs/en/hooks), Claude Code documentation, checked December 2026.
