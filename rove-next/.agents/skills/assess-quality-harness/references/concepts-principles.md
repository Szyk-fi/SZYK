<!-- Generated from site/src/content/docs/concepts/principles.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/principles/ -->

# Principles

Ten rules that shape every other choice on this site, with the reason for each.

Ten principles shape every other choice on this site. Each comes with its reason. A rule without a reason gets followed badly, or dropped the first time it is inconvenient.

1. **Tools enforce, prose explains.** Agents often skip or misread instruction files. Anything a machine can check goes into a tool. The instruction file stays short and covers intent and the practices an agent cannot learn from the code.
2. **Every rule carries its reason.** A failure message says what is wrong, why it matters and how to fix it. An agent that knows why a rule exists can fix the cause instead of working around the message. People six months later understand the rule too.
3. **Ratchet, don't reset.** Record today's numbers as a baseline. New or changed code may not make them worse. This lets the harness work in an old project without a big cleanup first. See [ratchets and waivers](concepts-ratchets-and-waivers.md).
4. **Fast checks early, slow checks late.** Checks that take under a second run after every edit. Slower checks run when the agent finishes a task, and in CI. A slow check after every edit wastes the agent's time and tempts people to switch it off.
5. **The harness protects itself.** Agents cannot edit policies, rules, baselines or lint configs. Otherwise a failing check becomes an invitation to weaken it. See [the agent loop](concepts-agent-loop.md).
6. **Exceptions are official.** A waiver has a reason, an owner and an expiry date, and a check enforces all three. Otherwise people and agents switch rules off quietly.
7. **Add rules after real failures, and delete rules that stop earning their place.** Each rule costs runtime, noise and attention. Start small and grow from evidence. Rules are policies, and a policy can become the [constraint](https://brylie.github.io/agent-quality-harness/concepts/constraints/#rules-can-be-the-constraint) that holds the whole system back. Fixing the same agent mistake by hand every week is working *in* the system; turning it into a check is working *on* it.
8. **People stay in the loop where judgment matters.** Machines check what can be defined. People decide the intent, agree the spec, review the outcome and learn from what went wrong. The harness exists to free attention for those steps, not to replace them. See [the life cycle](https://brylie.github.io/agent-quality-harness/concepts/life-cycle/).
9. **The same checks for every contributor.** A contributor is anyone who changes the project: a coding agent, an engineer, or a product owner who now edits specs and docs in the repository. All of them meet the same checks, with the same explanations. Agent hooks call the same tasks as the git hooks and CI, so a commit is judged the same way whoever made it. This keeps one standard instead of two, and people get the feedback agents get: what failed, why, and how to fix it.
10. **Any contributor can contest a rule.** Nobody edits a policy to get past it in the moment; that is what principle 5 prevents. But anyone can propose a change to a rule, reviewed like any other change. That is how the rules improve instead of hardening.
