<!-- Generated from site/src/content/docs/examples/loomdsp.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/examples/loomdsp/ -->

# LoomDSP

An assessment of an open-source Rust audio engine that already had most of a harness.

[LoomDSP](https://github.com/brylie/LoomDSP) is an open-source modular audio environment in Rust. It was the first project assessed with this harness. It shows a result we expect to be common: the project already had most of the checks, and the useful work was finding the few gaps.

This is a snapshot from December 2026. The project has moved on since.

## Already in place

| Harness idea | What LoomDSP had |
| --- | --- |
| One task list for hooks, CI and agents | mise tasks; prek runs them as git hooks; CI runs the same tasks |
| Rules carry reasons | Each ban in `clippy.toml` gives a reason; `AGENTS.md` explains each rule |
| Short instruction file | About 180 lines, with a reason for each section |
| No allocation in the audio path | `assert_no_alloc` tests in five crates |
| Feedback delay | One sample. The compiler inserts a delay where the user placed none, deterministically |
| Block-size invariance and determinism | Hard rules, with tests and reference renders |
| Thread boundary | `rtrb` queues and an atomic schedule swap |
| Portable engine | A WebAssembly build, plus a scan for file, thread and clock calls |
| Checks test themselves | Each check script has a test script that runs before it |

## Gaps found, in priority order

1. **No agent-loop hooks or protected files.** Nothing ran after an edit or when the agent stopped, and agents could edit the lint and policy files.
2. **Safety bans covered one crate.** The DSP crate banned `unwrap`, `panic`, locks and I/O; the engine crates did not.
3. **A rule was half tested.** The real-time rule banned locks and I/O, but tests checked only allocation.
4. **Metrics were measured but not enforced.** Complexity was computed for reports, with no ratchet.
5. **No check on suppressions.** Nothing required a reason for an `#[allow]`, or counted them.

## Decisions, as recorded

| Decision | LoomDSP's answer |
| --- | --- |
| Feedback delay | One sample. Acyclic parts run in blocks; each cycle runs per sample |
| Keeping the core real-time safe | Not `no_std`. A WebAssembly build and a scan for file and thread calls, `clippy.toml` bans, and `assert_no_alloc` tests for allocation, which the WebAssembly build cannot catch |
| Channels across the thread boundary | `rtrb` queues for commands, garbage and MIDI; an atomic pointer swap for schedules; triple buffering for telemetry |

## What the example teaches

- **Inventory first.** A template applied blindly would have duplicated many existing checks.
- **Gaps cluster in the agent loop.** In this assessment, and we expect in many others, projects that grew their checks for people often have none that run while an agent works.
- **Rules drift between modules.** A good rule in one crate often never reaches the others.
