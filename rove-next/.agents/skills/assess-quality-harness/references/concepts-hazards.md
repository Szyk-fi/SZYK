<!-- Generated from site/src/content/docs/concepts/hazards.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/hazards/ -->

# Hazards

Safety engineering looks for risky states before anything breaks. The same view finds hotspots in code, queues and teams, and asks what keeps a system in them.

Most teams learn from failures: an outage, a bad release, a bug in production. Safety engineering also learns from the moments before failure, when the system was in a risky state and nothing happened yet. This page covers two ideas from that field. The first is the difference between a hazard and an accident. The second is a method for finding hazards before they cause harm.

Both build on [control](https://brylie.github.io/agent-quality-harness/concepts/control/): a hazard is often a control loop that is late, blind or missing.

## Hazardous states, not only accidents

Safety engineering separates an *accident* from a *hazardous state*. A hazardous state is a condition of the system that turns into an accident when the environment turns bad.[^leveson] We control the system, not the environment. So safety means keeping the system out of hazardous states, and shortening the time it spends in them.[^kqr]

Aviation shows the difference. In October 2025 a Ryanair flight from Pisa to Prestwick met a storm. After two go-arounds in windshear, the crew asked to divert to Manchester. They were told Manchester could not accept them. They went to Edinburgh, went around again, declared a fuel emergency and finally landed at Manchester with 363 kg of fuel, well below the required final reserve. Nobody was hurt. The UK's Air Accidents Investigation Branch still investigated it as a serious incident. It found that Manchester's first refusal went against the airport's own policy, most likely because of a communication breakdown inside the airport.[^fr3418]

The storm was outside anyone's control. The hazardous state was not: it came from a refused diversion, a delayed fuel emergency call and thin margins, each a control action that went wrong somewhere in the system. That is exactly the kind of failure the method below looks for.

Software teams often wait for the accident. A near miss with no harm gets no review. Agentic work has its own hazardous states, at every level of the system:

- **Code:** a file that many changes touch at once, a complex file that keeps changing, a critical path with a history of severe bugs. See [hotspots](concepts-hotspots.md).
- **Harness:** a check that has been failing and skipped for weeks, a baseline nobody has tightened, a gate that runs too slowly to be used.
- **Flow:** a review queue near full capacity, agents idle on questions nobody has seen, a build that is often red. See [queues](https://brylie.github.io/agent-quality-harness/concepts/queues/).
- **Organization:** one person who alone can approve a kind of change, a known scaling limit with no owner. See [the organization](https://brylie.github.io/agent-quality-harness/concepts/organization/).

Treat these signals as real, even when nothing has broken yet. When an engineer says a part needs replacing, that is a hazard report, not a complaint. The question to ask is not "did anything fail?" but "how long were we in a hazardous state, and what kept us there?"

## Finding hazards before they happen

Nancy Leveson, a safety engineer at MIT, developed *System-Theoretic Process Analysis* (STPA), a method for finding hazards in systems built from controllers, before anything breaks.[^leveson] "System-theoretic" means it treats safety as a property of the whole system and how its parts control each other, not as a chain of broken parts. It treats accidents as control problems: a controller acts on a wrong picture of the system, or gets feedback too late. That fits agents well. An agent rarely fails mechanically; it acts sensibly on a wrong picture, such as a stale doc or a test log cut short.

For each action a controller can take, STPA asks four questions. Applied to agentic work:

| Question | Example | A check that helps |
| --- | --- | --- |
| Not done when needed? | The agent adds an endpoint without an access check | A rule that every endpoint declares its access policy |
| Done when unsafe? | A person merges a change whose tests passed but missed a case | Review depth matched to risk; tests linked to the spec |
| Wrong time or order? | The agent builds on a branch that was already broken | Run the checks before work starts, not only after |
| Stopped too soon, or went on too long? | The agent declares the task done early, or retries until its context runs out | A clear list of what done means; limits on retries |

The [assess skill](https://brylie.github.io/agent-quality-harness/start/install/) can use the same questions to look for gaps in a project's harness.

## Related

- [Hotspots](concepts-hotspots.md): risky files in code, and how to find them with git.
- [The organization is a loop too](https://brylie.github.io/agent-quality-harness/concepts/organization/#when-the-root-cause-is-somewhere-else): root causes that point elsewhere, and reviewing near misses.
- [Queues](https://brylie.github.io/agent-quality-harness/concepts/queues/): why a review queue near full capacity is a hazardous state.

[^kqr]: kqr, [Hazardous States and Accidents](https://entropicthoughts.com/hazardous-states-and-accidents), Entropic Thoughts, 2025. A short introduction to the idea, written for software engineers.
[^fr3418]: Air Accidents Investigation Branch, [AAIB Bulletin: Boeing 737-800, 9H-QBD](https://assets.publishing.service.gov.uk/media/6adb71382263175ac2aca3c9/Boeing_737-800_9H-QBD_10-26.pdf), serious incident report, 2026.
[^leveson]: Nancy G. Leveson, [Engineering a Safer World: Systems Thinking Applied to Safety](https://library.oapen.org/handle/20.500.12657/26043), MIT Press, 2011, open access.
