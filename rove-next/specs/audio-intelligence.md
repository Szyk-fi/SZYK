# Audio intelligence and DSP research track

Owner source: https://github.com/BillyDM/awesome-audio-dsp
Maintained catalog: https://codeberg.org/BillyDM/awesome-audio-dsp
Reviewed GitHub mirror revision: 0d13798e1af3fdd4ab2fbe7d4ac1f4c2de22e4e7
Sections: NON_GENERATIVE_MACHINE_LEARNING.md and CODE_LIBRARIES.md.
The catalog is a discovery source, not a blanket license for linked code.
See migration/audio-intelligence-inventory.tsv for 20 candidates and references
(including related projects discovered while reviewing the catalog).

## Product direction
Non-generative local audio intelligence should analyze, classify, transcribe,
restore, separate or transform existing audio under musician control.
No cloud service, generative music model or artist-impersonation feature is
required for this track. User files remain local by default. Training and
model captures must have appropriate rights and provenance.

## Execution boundaries
- CPU real-time candidates: small fixed-shape, bounded, prepared inference
  such as amp/pedal models. Measure actual worst-case time in the existing
  48 kHz/128-frame budget (2.667 ms for the entire audio graph).
  No file IO, dynamic model parsing, unbounded allocations, locks or
  synchronous accelerator calls in the callback. Use bypass on failure.
- Buffered worker candidates: speech enhancement, transcription, classification,
  beat/key/tempo analysis and other tasks with windowed processing. Explicit
  window/hop, latency, timestamps, bounded queues and cancellation.
- Offline workers: source separation and heavier analysis. Preserve original
  audio; produce separate media assets with provenance. Do not promise
  real-time stem separation before hardware benchmarks.
- NPU experiment: evaluate RKNN Toolkit2 on RK3588S2, checking conversion,
  supported operators, quantization accuracy, buffer transfer, driver and
  redistribution terms, and actual sustained latency/power. A CPU fallback
  is mandatory. NPU throughput is not evidence of real-time audio safety.

## Integration priorities
1. Sampler and DJ: waveform features, transient/onset, tempo and key detection;
   compare conventional DSP baselines against learned estimators. Sample
   tagging, similarity search and editable transcription via Basic Pitch.
2. Effects and recording: RTNeural/NAM-compatible bounded amp or pedal
   inference, speech-only RNNoise/DeepFilterNet comparison (do not assume
   voice denoisers preserve music). Independent code, weights and captures
   license audit; DeepFilterNet checkpoint terms require confirmation.
3. DJ/Sampler: offline stem extraction, individual stem audition, alignment
   and artifact evaluation before live mixing.
4. App Maker: expose validated typed capabilities, model identities, resource
   limits and parameter metadata. No arbitrary model executables or native
   plugins in the trusted audio process.

## Immediate DSP migration opportunity
https://github.com/sourcebox/mi-plaits-dsp-rs/tree/d615458aab7239eee544811de8d76ae7ac6b07db
is an MIT-licensed no_std Rust port of Plaits firmware 1.2 with 24 engines,
48 kHz native behavior, and WAV-generating tests. Its manifest includes
dyn-clone, num-traits with libm, and spin; its README explicitly documents
lint suppressions. Audit allocations, lazy initialization, unsafe code,
lint exceptions, tables and engine parity before considering reuse.
Prefer vetted primitives and comparison against upstream C++ rather than
blindly adding a crate or repeating an existing port. No dependency or
harness exception is authorized by this research. Firewheel, FunDSP,
HexoDSP and the Surge MIT oscillator subset are additional references.

## Acceptance and licensing
Pin every selected source and model revision, retain original notices,
verify training/capture redistribution rights, define a bounded manifest
with sample rate, shape, state bytes, maximum compute, latency and license
provenance, and test malformed inputs, deterministic state/reset,
reference equivalence, dropout fallback, cancellation and multi-instance
performance. No executable models, dependencies or protected policy changes
in this documentation-only batch. The existing CI failure must be
diagnosed before new executable engines are accepted.
