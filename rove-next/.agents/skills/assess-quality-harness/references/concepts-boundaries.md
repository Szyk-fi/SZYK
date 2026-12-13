<!-- Generated from site/src/content/docs/concepts/boundaries.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/concepts/boundaries/ -->

# Boundaries

Lines that code, dependencies or agents may not cross, and how to make each one a check.

A boundary is a line that something may not cross, or may cross only in one direction. Boundaries keep a codebase understandable: you can change one side without reading the other. Agents cross them easily, because a direct import is often the shortest path to a passing test.

The classic boundary is between architectural layers. The same idea applies to threads, dependencies and the harness itself.

## Layers point one way

*Diagram: Dependencies point one way. UI depends on the application layer, which depends on core. An import from core up to UI crosses the boundary and fails.*

Each layer may depend on the layers below it, never above. Core knows nothing about the UI, so you can test it alone and change the UI without touching it. An import from core to UI is the most common way agents break this.

## Kinds of boundaries

| Boundary | What may not cross | Typical checks |
| --- | --- | --- |
| Layers | Imports pointing up, from inner layers to outer ones | Separate packages or crates, with a check on allowed dependencies; dependency-cruiser; import-linter layer contracts; Nx module boundaries |
| Cycles | Modules that import each other, directly or through others | dependency-cruiser `no-circular`; import-linter contracts; Rust crates cannot depend on each other in a cycle |
| Public surface | Imports of a module's internals instead of its public entry point | `index` exports and private folders; Go `internal/`; Rust `pub(crate)` |
| Threads and runtimes | Blocking or allocating code reaching a real-time thread; server code in a browser bundle | Crate splits and bans; see the [real-time audio profile](profiles-realtime-audio.md) |
| Dependencies | Unapproved packages, licenses or versions | cargo-deny; osv-scanner; a policy on lockfile changes |
| The harness | Agents editing the rules that judge their work: lint configs, policies, baselines, waivers | The tool gate in each agent's hooks; code owners; CI |

## The harness is a boundary too

Protected files are a boundary between the agent and the rules that judge it. Without it, every other boundary is only as strong as the agent's restraint: a failing check can be "fixed" by loosening the check. See [the agent loop](concepts-agent-loop.md) for how the tool gate enforces it, and [suppressions](concepts-suppressions.md) for the quieter ways rules get loosened.

## Making boundaries checkable

- **Let the compiler enforce it where it can.** A separate package or crate per layer means code cannot import what its package does not depend on. But a dependency is one line in a manifest, which anyone can add. So pair the split with a check on which packages may depend on which, or make the manifests protected files.
- **Otherwise, declare the rule.** Tools like dependency-cruiser and import-linter read a short list of allowed and forbidden directions.
- **Fail when a rule matches nothing.** A rule about `src/payment/` passes forever once an agent renames the folder to `src/payments/`. Check that every boundary rule still matches some files, or use a tool that fails on empty matches.
- **Explain every failure.** Say which import broke which rule, and where the code should go instead, for example "core must not import ui; move shared types to core/types."
- **Start with one boundary.** The most important layer rule in the project is enough. Add more after a real violation slips through.

## Further reading

Conceptual integrity (*The Mythical Man-Month*) and abstraction barriers (*Structure and Interpretation of Computer Programs*). See [ideas behind the harness](https://brylie.github.io/agent-quality-harness/background/ideas/#complexity-and-design).
