<!-- Generated from site/src/content/docs/profiles/realtime-audio.md at v0.1.0 by scripts/bundle-skills.mjs.
     Edit the site page, not this file. Latest: https://brylie.github.io/agent-quality-harness/profiles/realtime-audio/ -->

# Real-time audio

Rules for code that runs in an audio callback, where a lock or an allocation is an audible bug.

The most serious audio bugs are timing bugs. A lock, an allocation or a panic in the audio thread causes clicks, dropouts or silence. Ordinary tests rarely catch these, because they depend on timing. DSP math also needs tolerance-based tests instead of exact equality.

The examples use Rust. The ideas apply to C++ and other languages with different tools.

## Policies

| Policy | Enforced by | Runs | Start |
| --- | --- | --- | --- |
| DSP core cannot allocate, lock or do I/O | `#![no_std]` without `alloc` where possible; otherwise bans plus runtime tests | Compile, tests | Yes |
| Audio code avoids allocating and blocking APIs | `clippy.toml` `disallowed-methods`, `disallowed-types` and `disallowed-macros`, each with a reason, and the three lints set to `deny` | After each edit | Yes |
| No panics in audio code | Clippy `unwrap_used`, `expect_used`, `panic`, `indexing_slicing` | After each edit | Yes |
| Floats are compared with a tolerance | Clippy `float_cmp`, the `approx` crate | After each edit | Yes |
| No allocation in the process function | `assert_no_alloc` in tests | Tests | Yes |
| Every feedback cycle contains a delay | Graph compiler validation, plus property tests on random graphs | Tests | Yes |
| Audio crates never depend on UI crates, async runtimes or locks | A dependency-tree collector and a policy | Task end, CI | Later |
| No locks or system calls at runtime | RealtimeSanitizer (`rtsan-standalone`) | Tests | Later |
| Rendered output matches stored references | Render tests with a tolerance | CI | Later |
| Output does not depend on block size | Property test: blocks of 1, 64 and 512 give the same output (with one-sample feedback; see decisions below) | CI | Later |
| Behavior is correct at every sample rate | Property test at 44.1, 48 and 96 kHz | CI | Later |
| No NaN or infinity leaves a module; denormals are flushed | Property test with extreme parameters | CI | Later |
| CPU cost per block does not rise | Instruction counts (`iai-callgrind`) against a baseline | CI on Linux | Later |
| Unsafe code is documented and checked | Clippy `undocumented_unsafe_blocks`, Miri | After each edit, CI | Later |

## Real-time safety

The audio callback must never allocate, lock, block, do I/O or wait on the UI. Three layers enforce this, from strongest to weakest:

1. **The compiler.** A crate marked `#![no_std]` without `alloc` cannot use `Vec`, `Box`, `String` or `Mutex` from the standard library. It is a strong restriction, not proof of real-time safety: check that its dependencies do not allocate or lock either. A WebAssembly build is not a check at all. On `wasm32-unknown-unknown`, calls such as `std::fs::read` and `std::thread::spawn` compile, then fail or panic at runtime. And WebAssembly supports allocation. Use the bans and tests below for these calls.
2. **Static bans.** `clippy.toml` bans calls (`disallowed-methods`), types (`disallowed-types`) and macros (`disallowed-macros`), such as `Mutex::lock`, `Vec::push`, `println!` and `format!`. Each ban carries a reason and a fix, for example "allocates; use the preallocated pool." These lints only warn by default, so a banned call still passes. Set `disallowed_methods`, `disallowed_types` and `disallowed_macros` to `deny` in `[lints.clippy]`, or run Clippy with `-D warnings`.
3. **Runtime checks in tests.** `assert_no_alloc` makes any allocation in a marked region panic. RealtimeSanitizer also catches locks and system calls.

Modules that need memory, such as delay lines, get it when the patch loads, outside the audio thread.

## No panics

A panic in the audio thread stops the sound. `buffer[i]` can panic; `.get(i)` and iterators cannot. That is why `indexing_slicing` belongs on the deny list for audio code, though it is too strict for ordinary code.

Control-thread code in the same crate, such as loading and validation, may use `unwrap` legitimately. A ratchet on the count per file is often better than a blanket deny.

## Thread boundary

The UI thread never blocks the audio thread. They talk only through lock-free structures: single-producer single-consumer ring buffers (`rtrb`, `ringbuf`), a triple buffer or atomics. Splitting the code into crates by thread makes this structural:

| Crate | Runs on | Must not depend on |
| --- | --- | --- |
| DSP core | Audio thread | Allocation, UI, async runtimes |
| Engine | Audio thread | UI, async runtimes, locks |
| Bridge | Both | Anything but lock-free channel crates |
| UI | UI thread | Engine internals |

## Feedback delay

A patch graph with a cycle needs a delay somewhere in the loop. This is a property of the graph, which exists at runtime, so static analysis cannot see it. Two checks cover it:

- The graph compiler either rejects a cycle without a delay, or inserts one and shows where. Either way, the choice is deterministic.
- A property test generates thousands of random graphs. After removing delay edges, a topological sort must always succeed.

## Numerical correctness

- **Tolerances.** Compare floats with a tolerance. Exact equality breaks on harmless reordering of math.
- **Reference renders.** Render a short patch and compare it with a stored buffer. This catches an agent "tidying" a filter and changing its sound.
- **Measurable criteria.** Write specs as numbers, for example "−3 dB at cutoff, ±0.1 dB." Each criterion then maps to a test.
- **Named constants.** Filter coefficients are named constants that cite their source.

## Performance budget

At 64 samples and 48 kHz, each block has about 1.33 ms for the whole graph. Timing benchmarks are noisy in CI, so use instruction counts instead. They are deterministic, so they work with a ratchet. Note that `iai-callgrind` needs Valgrind, which does not run on Apple Silicon; run it in Linux CI.

## Complexity in DSP code

Dense math is not the same as complex logic. A filter coefficient function can be long and flat. Rely on cognitive complexity and the ratchet more than on line counts, and expect a few legitimate waivers.

## Decisions to record

Every project using this profile records these decisions, ideally as architecture decision records:

| Decision | Why it matters |
| --- | --- |
| Feedback delay: one sample or one block | One sample gives correct feedback at audio rates, but cycles must run sample by sample. One block is faster, but the sound then depends on block size. |
| How the DSP core stays free of allocation, locks and I/O | `no_std` is the strongest check. If the core needs `std`, another layer must do the job. |
| Which channel types cross the thread boundary | A fixed allowlist lets a rule reject anything else. |

For a worked answer to all three, see the [LoomDSP example](examples-loomdsp.md).
