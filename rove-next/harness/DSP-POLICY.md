# DSP quality profile

Source: https://brylie.github.io/agent-quality-harness/profiles/realtime-audio/

Accepted initial architecture decisions: one-sample explicit feedback; pure DSP is no_std without alloc; graph construction stays on the control thread. The stereo executor runs feed-forward graphs in preallocated blocks and graphs with explicit delayed edges sample by sample. SCC-local feedback scheduling, multi-port routing and live graph swaps remain pending.

The pure DSP crate has no dependencies, forbids unsafe, and denies panic/index/unwrap/expect lints. The harness must enforce its dependency boundary. This is not a runtime proof of safety for the existing std audio executor or future FFI.

Next gates: allocator instrumentation, RealtimeSanitizer, owned graph handoff with off-thread reclamation, reference audio renders, sample-rate tests, instruction-count ratchet on Linux and measured RK3588S2 deadline compliance. These are pending, not passed.

A bounded atomic SPSC parameter channel is implemented. Its unique handles are created and destroyed off the real-time thread; the consumer drains a bounded number of scalar updates at block boundaries. Full queue and invalid value errors are explicit. This is not a sample-accurate event scheduler or ownership transfer channel for graph objects.
