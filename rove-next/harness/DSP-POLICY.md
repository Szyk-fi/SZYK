# DSP quality profile

Source: https://brylie.github.io/agent-quality-harness/profiles/realtime-audio/

Accepted initial architecture decisions: one-sample explicit feedback; pure DSP is no_std without alloc; graph construction stays on the control thread. The initial stereo executor runs prepared graphs sample by sample, including explicit delayed edges. Block scheduling for feed-forward graphs, multi-port routing and live graph swaps remain pending.

The pure DSP crate has no dependencies, forbids unsafe, and denies panic/index/unwrap/expect lints. The harness must enforce its dependency boundary. This is not a runtime proof of safety for the existing std audio executor or future FFI.

Next gates: allocator instrumentation, RealtimeSanitizer, bounded SPSC bridge with off-thread reclamation, reference audio renders, sample-rate tests, instruction-count ratchet on Linux and measured RK3588S2 deadline compliance. These are pending, not passed.
