<!-- Generated from site/src/content/docs/profiles/overview.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/profiles/overview/ -->

# Profiles

Extra rules for one kind of system, added on top of the core checks.

The core checks apply to every project. A profile adds rules for one kind of system, so a web app never carries audio rules.

A project's rule set is the core plus the profiles it turns on. A profile may add or tighten rules. It never loosens a core rule, so the core stays a reliable floor.

| Profile | Typical project | Main concerns | Status |
| --- | --- | --- | --- |
| [Real-time audio](profiles-realtime-audio.md) | Synthesizers, audio engines, plugins | No allocation, locks or panics in the audio thread; lock-free thread boundary; feedback delay; float tolerances; CPU budget per block | Written |
| Real-time 3D game | Games and simulations | Frame budget, such as 16.7 ms at 60 fps; no allocation in the game loop, to avoid garbage collection pauses; fixed simulation timestep; asset and bundle size budgets | Wanted |
| Desktop app with financial data | Accounting and audit tools | Money as integers or decimals, never floats; explicit rounding rules; an audit trail on changes; a narrow channel between UI and backend; tested data migrations | Wanted |

Profiles share ideas. Audio and games both have a hot loop with a time budget. When two profiles need the same rule, it can move into a shared section. Until then, each profile stays separate.

To propose a profile, see [contributing](https://brylie.github.io/agent-quality-harness/contributing/writing-docs/).
