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

## First offline analysis slice

`rove-audio::analysis` reuses the existing Hann FFT (2048 frames, 512 hop) on both stereo channels, accumulates channel power without cancellation, and reports peak/RMS/DC/correlation, power-weighted centroid/bandwidth, mean per-window 85% rolloff and spectral flatness, and normalized local-peak chroma (not key detection). Spectral flux yields approximate transient sample positions; median inter-onset interval only yields a folded 60–180 BPM candidate if at least five onsets and 75% interval regularity. No beat-grid, downbeat, key or polyphonic pitch claim. Monophonic pitch uses a normalized difference curve on the loudest AC-energy channel/window (8192 frames maximum), first trough below 0.15, nominal 50–2000 Hz subject to available window and sampling rate; reject silence/weak periodicity. Scores are heuristic, not calibrated ML probabilities. Whole-asset analysis is bounded by the existing 1,048,576-frame sample decoder and may be slow on-device; no work belongs in callback. `media analyze STORE ID CHECKSUM` emits versioned identity-bound tab-separated analysis1, levels, feature, pitch, tempo, chroma and onset rows. Missing estimates are omitted. No persisted cache, worker scheduler, native UI or ML model yet. Synthetic tests cover antiphase tone, periodic clicks, silence and very short inputs. Longer DJ tracks need a separate streaming decoder and analysis worker, not a larger implicit sample limit.

## Rust Plaits source audit

At d615458aab7239eee544811de8d76ae7ac6b07db, `src/lib.rs` declares `extern crate alloc`; `src/voice.rs` constructs all engine implementations and selects resources at runtime, `src/engine/mod.rs` requires DynClone, and `src/utils/random.rs` uses a process-global AtomicU32 load/store LCG. That RNG is not instance-isolated and separate load/store operations can lose updates under concurrency. Voice defaults include three embedded 4096-byte SysEx banks and integrated wavetables. Their provenance requires a separate audit. Prefer selected reusable engine/primitive adaptations with per-instance state and prepared scratch, no imported assets by default, then compare main/aux against independent reference. No direct dependency or policy exception requested in this slice.

## Descriptive tagging, key candidates and bounded inference

Original scale-template correlation ranks 24 major/minor candidates, rejecting fewer than four significant pitch classes, nearly flat distributions, weak scores and small winner margins. It is not a validated full-track key detector and cannot resolve key changes, modal ambiguity or tuning offsets. Descriptive tags use duration, periodicity, spectral flatness/centroid, onset density and regular pulse. They are not instrument labels. Descriptor version 1 has 20 bounded coordinates: eight spectral/time/dynamics/periodicity values and 12 chroma values. Distance is a weighted mean absolute difference, not a learned embedding or calibrated perceptual metric. `media analyze` adds optional key and tag rows without changing existing row meanings. `media similar STORE ID CHECKSUM CANDIDATE_ID CHECKSUM ...` compares at most 16 explicitly named assets, verifies each checksum, rejects duplicates, sorts by ascending distance then ID, and reports unusable descriptors separately. No persistent index, cache or entire-library scan. The model contract is a bounded two-layer dense classifier with at most 32 ReLU hidden units and 16 output classes, versioned feature input, finite bounded coefficients and stable softmax. No external weights, model-file loader, trained recognition labels, NPU, callback or performance claims. Tests cover synthetic key profiles, tone similarity, silence, known logits and invalid parameters. Full CI is still unverified.

## Persistent feature index

The control-plane audio index stores versioned descriptor-v1 vectors as exact IEEE-754 hex fields, descriptive tags, asset IDs and FNV checksums. The 1 MiB snapshot and 1024-entry limit match the bounded media store. Build/extend requests accept 1–32 explicit assets, validate each sample's checksum before reusing or computing a descriptor, and commit all entries only on success. Silence/no-descriptor entries remain tag-searchable. Snapshots publish create-only through a synced temporary file and hard link; updates write a new snapshot so the earlier one remains available. `media index build/extend/remove/search/tag` supports bounded search (up to 64 results). Query and returned candidate identities are checked against the actual media; missing/replaced candidates encountered before the result limit are skipped and counted. Search does not redo FFTs, but validation reads/decodes WAV files. The cache is derived metadata, not trusted evidence or cryptographic authentication; externally edited indexes must not be used as evidence of actual sound properties. No implicit whole-library jobs, UI, calibrated instrument recognition, or asynchronous/NPU worker yet. Tests cover exact roundtrip, transactional updates, malformed data, immutable publication and stale candidates. Full harness acceptance remains pending.

## Sampler slice and DJ grid suggestions

`media slice-plan STORE ID CHECKSUM MIN_MS` uses identity-validated existing analysis, suggests a complete contiguous clip partition with a 10–500 ms minimum and stereo low-energy cuts within ±2 ms of each approximate onset. Close markers merge and more than 16 surviving regions return an explicit capacity error. A short clip can remain one slice. Each region receives an optional monophonic root MIDI note and playback correction in cents only when periodicity is at least 0.9. The source remains untouched. `media slice-export STORE ID CHECKSUM START END OUTPUT.wav` exports a user-selected half-open range as stereo PCM16 at source rate to a new file, without overwriting existing assets. This conversion is not lossless for higher-resolution sources. Existing bank format is not changed. The same plan provides an optional constant-tempo grid with median onset-phase alignment, ≥75% of onsets within 8% of the predicted period, and ≤512 predicted beats. Ambiguous octave-folded pulses may be rejected. No downbeat/meter, variable tempo, full-track streaming, live DJ sync or native editor claim. Tests exercise full coverage, capacity, tuning direction, phase, rejection and create-only export. Full Rust harness remains unverified.
