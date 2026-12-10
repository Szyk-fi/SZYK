# ROVE DJ / Performance 2

Canonical DJ workstation: apps/dj/ROVE_DJ.html, dj_core.js and dj_performance.js.
All three files must remain together. Launch Utilities > DJ > DJ workstation,
or on macOS run `open apps/dj/ROVE_DJ.html` from the checkout.

The mobile performance-suite branch is the source of this revision. It
supersedes the original two-deck companion without removing its local playback,
EQ, gain or crossfade functionality.

## Workspaces

- PERFORM: four decks, optional two-deck view, measured spectral-color waveforms,
  estimated BPM and adjustable beat anchor, phase alignment, phrase navigation,
  eight cues per deck, beat loops, key lock, EQ and crossfader assignments.
- LIBRARY: local track assignment, four waveform palettes and versioned session
  files. Relink local media on restore.
- STEMS: manually import aligned externally separated drums, bass, music and
  vocals; individual level, mute and solo. No automatic AI separation.
- REMIX: eight imported sample pads and sixteen-step patterns with Web Audio
  lookahead scheduling.
- ARRANGE: browser master recording, timestamped supported control events,
  editable event timeline and JSON export/import.
- VIDEO: local two-source image/video compositor with blend modes, crossfader
  following, audio zoom and selectable resolution up to 3840 × 2160.
- HARDWARE: simulated motor reference and manual record position, forward and
  reverse PCM scratch grains for the first five minutes of a decoded track.
  No physical motor or sensor connection.
- MASTER: editable five-point crossfade curves per side.

True-black responsive interface, solid waveform colors, portrait/landscape.
Browser audio is independent of native ROVE mixer and PSYCHE. Beat estimates
need manual correction; media loops, stem alignment, arrangement timing and
scratch grains are not sample-accurate DJ DSP. No native headphone cue,
automatic stem separation, physical platter tracking, projection mapping or
native integrated visual engine is claimed. Video rendering at 4K is not a
performance guarantee. Session files omit media and require relinking.

## Verification

Syntax parsed for the three exact committed browser sources. Seven pure
logic checks passed for measured 700-bin waveform, synthetic 120 BPM fixture,
beat alignment, custom curve, reverse PCM, pattern validation and arrangement
sorting. Native Rust compilation, full browser playback, UI and hardware
remain unverified in this session. Run apps/dj/test_dj.py locally with
Playwright/Chromium. The Rust launcher verifies all three source files exist.

## Integration rule

Every completed DJ revision must be committed to a branch based on latest
main, checked, merged non-forcibly to main and verified there, preserving
unrelated ROVE changes. A chat preview or branch commit alone is not an
installed revision. Do not claim features that are not in the repository.
