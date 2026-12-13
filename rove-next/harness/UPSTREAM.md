# Agent Quality Harness integration

Upstream: https://github.com/brylie/agent-quality-harness
Assessment source revision: 7aa0cf1346ac95a99f02fca0769d875b219a6d25
Real-time profile: https://brylie.github.io/agent-quality-harness/profiles/realtime-audio/
Starter: https://brylie.github.io/agent-quality-harness/examples/rust-starter/

The upstream project provides the assess-quality-harness skill and policy guidance, not a universal executable test suite. ROVE implements its five gates using the existing Python runner rather than duplicating task runners.

## Upstream skill installed in the repository

The complete unmodified upstream skill is committed in both `.agents/skills/assess-quality-harness/` (Codex) and `.claude/skills/assess-quality-harness/` (Claude Code), relative to the ROVE Next workspace. Both contain SKILL.md, all 26 bundled references and the Apache-2.0 licence from revision 7aa0cf1346ac95a99f02fca0769d875b219a6d25. All 56 destination blobs were verified against the upstream Git tree. No npm installation is required for these project-local copies. Open the ROVE Next workspace in the agent, review/trust the local configuration, and ask it to assess this repository's quality harness.

Updates to the upstream skill are a separate reviewed change. Do not edit the vendored copies. The original optional installation method is `npx skills add brylie/agent-quality-harness`; avoid installing a second copy unnecessarily.

To activate the Git commit gate without replacing existing hooks, run `python3 harness/install_commit_hook.py`. Launch coding agents from the ROVE Next workspace, review their project hook settings, and in Codex use `/hooks` to trust the definitions. Local execution of those hooks is not yet verified.

## Gates

- Tool: agent_gate.py guard protects build/quality paths from common explicit edits.
- Edit: fast check, via agent hook after direct file edits.
- Stop: full check; one automatic continuation, then report blockers.
- Commit: .githooks/pre-commit, opt-in. The hook runs the fast check when ROVE Next files are staged. It checks the working tree; CI checks the actual commit.
- CI: .github/workflows/rove-next.yml calls the full runner on Linux and macOS.

The adapters are guardrails, not security boundaries. Shell code can hide paths. Local Git hooks can be bypassed and a worktree can share hook configuration with the original project. Do not overwrite an existing hook setup. The owner must configure required checks and code-owner review for protected files in GitHub settings. Until that is done, policy protection is partial.

## Initial assessment

Already enforced by the runner: formatting, strict Clippy, tests, Cargo dependency boundaries, zero-suppression and size policy. Implemented tests cover graph validity, buffer partitioning, feedback, transport, scalar queues, routing swaps, allocator positive controls and measured callback activity. The engine baseline at a1f40ae1e219382deedb4cd3dd83f45c0ba30089 passed all 19 Rust tests, formatting, dependency checks and strict Clippy on Linux and macOS (Actions run 49166376215). Re-run the expanded gate on the exact new revision.

Decisions: explicit one-sample feedback, no_std pure DSP, safe Rust and bounded atomic scalar queues. Routing-plan ownership handoff is not yet a cross-thread channel. Remaining high-priority gaps: RealtimeSanitizer, DSP-specific API bans beyond the pure DSP crate, reference-render library, performance/coverage baselines and verified owner approval. Do not mark a policy complete without evidence.

The source-text ratchet starts with a 400-line cap and zero new suppressions/ignored tests/unsafe blocks. It is intentionally conservative and not a Rust parser. Ask the owner for separate policy review if a legitimate exception is required.
