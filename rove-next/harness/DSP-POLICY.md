# DSP quality profile

Source: https://brylie.github.io/agent-quality-harness/profiles/realtime-audio/

Accepted initial architecture decisions: one-sample explicit feedback; pure DSP is no_std without alloc; graph construction stays on the control thread. The stereo executor runs feed-forward graphs in preallocated blocks and graphs with explicit delayed edges sample by sample. SCC-local feedback scheduling and multi-port routing remain pending. A prepared topology can now be exchanged at a block boundary while preserving fixed node identities, DSP state and last output samples; the caller retains ownership of the old plan. Cross-thread plan transfer has been verified for fixed node identities. Processor creation/removal, de-clicking and hardware dropout tests remain pending.

The pure DSP crate has no dependencies, forbids unsafe, and denies panic/index/unwrap/expect lints. The harness must enforce its dependency boundary. This is not a runtime proof of safety for the existing std audio executor or future FFI.

Allocator instrumentation, fixed-node routing handoff, initial offline reference rendering and multi-rate tests have passed CI. Remaining gates include RealtimeSanitizer, independent legacy reference renders, instruction-count ratchets on Linux and measured RK3588S2 deadline compliance.

A bounded atomic SPSC parameter channel is implemented. Its unique handles are created and destroyed off the real-time thread; the consumer drains a bounded number of scalar updates at block boundaries. Full queue and invalid value errors are explicit. This is not a sample-accurate event scheduler or ownership transfer channel for graph objects.

Test instrumentation: allocation-counter 0.8.1 (MIT OR Apache-2.0, no dependencies), pinned as a rove-audio dev dependency only. Positive controls detect both allocation and freeing pre-existing memory. The callback test measures event processing and topology swaps in both execution modes. This measures Rust allocator activity on the test thread, not native malloc, locks, syscalls or all processor implementations. Source: https://github.com/fornwall/allocation-counter; crate checksum from the crates.io index.

Routing ownership decision: use pinned rtrb 0.3.2 (MIT OR Apache-2.0; no runtime dependencies) for a pair of one-entry SPSC queues. Only rove-audio may import it. Source: https://github.com/mgeier/rtrb/tree/0.3.2. The control side has one outstanding proposal; the callback returns the replaced or rejected plan, retaining it in a deferred slot if necessary. Neither handle may be destroyed on the callback. Fixed node identities are required; de-clicking and node creation/removal are not yet supported. The library uses internal low-level code; its inclusion is a specific dependency-policy change for owner review, not a relaxation of first-party Rust safety rules.

Sample-accurate automation: callers prepare a sorted slice of up to 256 finite parameter events per block. The executor splits at sample offsets, preserves order at equal offsets, rejects malformed schedules before state changes, and counts rejected parameter IDs/values. Event transport remains block-boundary scalar updates unless a host explicitly supplies timed events. Mixed note/parameter scheduling and fixed-capacity voice allocation have been verified; absolute-time device MIDI delivery is future work.

Analysis telemetry reuses the already pinned rtrb dependency within rove-audio. Bounded fixed-size waveform/meter windows are dropped on backpressure; FFT processing remains on the consumer side. No additional dependency or policy exception is introduced.
