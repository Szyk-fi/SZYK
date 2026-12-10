# ROVE DJ — professional native performance revision

This revision keeps the existing four real PCM decks, hot cues, EQ, reverse,
beat jumps, loops, custom crossfader and bottom performance banks. The native
Slint panel is true black (#000000) for AMOLED; spectral colours have a job,
and the same controls remain available in TALL/WIDE. The shared rail itself
retains its existing shared styling.

- On track load, a worker measures onset envelopes and uses normalized
  autocorrelation with fractional-lag refinement to estimate a constant
  60–200 BPM grid. Low correlation leaves the grid unconfirmed. Edit BPM
  and grid offset manually; half/double errors and variable tempo remain
  possible. No beat/downbeat or phrase classifier is claimed.
- Scrolling eight-beat detail shows measured low/mid/high band envelopes,
  a fixed playhead and beat markers. The independent whole-track overview
  remains a seek surface. This is band-energy detail, not a full-resolution
  Serato waveform clone.
- BEAT: choose a loaded, gridded deck as clock master, or SYNC OFF. Sync
  matches tempo and initial phase, then applies bounded rate correction
  at audio-block boundaries while both decks play. Manual rate/grid edits
  and reverse disengage following; cyclic references are not allowed.
  Rate still changes pitch. QUANTIZE snaps newly set cues and manual loop
  endpoints to the nearest grid beat; seeking is intentionally free.
- SAVE GRID / CUES writes the selected track's grid and eight cue times
  through a background worker; wait for its saved status before reloading.
  Preparation files are versioned, validated and atomically replaced under
  saves/dj/tracks. A changed canonical path or duration invalidates recall.
  Edits are not automatically saved, and cues do not yet have custom names.
- Offline FFT peak chroma and major/minor profile correlation estimate
  musical key; weak/ambiguous results display a dash. Key estimation is a
  heuristic, not a validated commercial key detector, and reflects source
  pitch rather than playback-rate transposition.
- REC / STOP REC records DJ's own post-crossfade, post-clamp master bus to
  32-bit float WAV at the actual callback format under saves/dj/recordings.
  It does not record unrelated ROVE apps. A background writer drains the
  existing lock-free RecTap; overrun/format-change errors are reported
  and partial files retained. Wait for the Saved status before exiting.
  No audio-thread file I/O.

Native Rust tests added for onset grids, key profiles, quantized cues,
clock following, preparation validation and capture sample order.
Source-level integration checks only: no Rust/Slint compiler available in
the editing environment. Real files, long recordings, device performance,
sync stability, stereo/headphone routing and visual layout require tests.

Remaining release blockers: variable-tempo/downbeat/phrase grids, key lock
and high-quality pitch shift, isolated stems, full searchable crates and
metadata, modular per-deck FX and sampler/sequencer, independent cue
monitoring, hardware scratch/platter/DVS, arrangement/session relinking,
and video mixing. No dummy controls added for these. This is not yet
Serato DJ Pro parity.

## Earlier native notes (historical)

# ROVE DJ — native performance banks

The two visible decks (A/B or C/D), waveforms, transport, cues and master
crossfader remain visible across every bank. Drag or tap the horizontal
selector to switch only the lower faders. This matches the shallow
interaction of Beads and Liquid Light. TALL/WIDE rearranges the same
surface. Track loading uses the lower Library bank, not a separate
full-screen list.

- MIX: gain, rate, three-band EQ.
- BEAT: manual source BPM (60–200), editable grid offset within one beat,
  one-shot match to the tempo and phase of another loaded forward deck.
  This changes rate and seeks to the nearest matching beat phase; it is
  not a phase-locked sync engine or automatic beat detection.
- LOOP: 1/4 to 8 beat loop length, beat loop toggle, actual reverse PCM
  playback, ±1 and ±16 beat jump buttons, clear cues.
  Loop boundaries depend on the entered BPM/grid. Loops near track edges
  can be shorter. Rate changes pitch.
- CURVE: equal-power, linear, cut or custom crossfade; five editable
  gain points per side with linear interpolation.
- LIBRARY: rescan, page and drag-select a file from the eight entries;
  load into selected deck. The waveforms never disappear.

K1/K2 select/edit faders in Mix, Beat, Loop and Curve. Native mix still
publishes to the ROVE AudioBus. Previous browser suite remains in the
tree. Still outstanding: automatic tempo/beatgrid analysis, Audio DNA,
key lock, imported stems, sampler/sequencer, recording and arrangement,
scratch/platter control, video, and full native session management.
Source integration checks passed, native Rust tests added for beat loops,
reverse and curves, but no native compiler or actual playback available
in this environment. No claim of full prior feature parity.

## Previous native and browser reference notes

# ROVE DJ / native performance surface

The regular DJ launcher now opens the integrated Slint panel, not the
browser. This is the first native playback and interaction slice of
the earlier DJ Performance 2 suite.

## Play

Put local audio in the checkout's media/ directory (or set
PORTAMAX_MEDIA_DIR to your library folder). Open Utilities > DJ.
Tap LIBRARY, choose A–D and tap a track. A background worker decodes
the file using the existing Collection audio decoder. Tap PLAY.
Tap/drag a measured waveform to seek, tap a numbered cue to set or
recall it, or use LOOP IN / OUT / EXIT. A/B and C/D are visible pairs;
all four transports can play at once. The X button on each deck changes
its crossfader side. ALL STOP pauses every deck.

The seven permanent sliders control selected-deck gain, playback rate,
low/mid/high EQ, crossfader and master. The current deck is chosen
directly from A–D, not a settings hierarchy. Native Slint Slider controls
match the recent visual panels and the shared RowShape ranges expose
real normalized values. K1 moves the focused slider, K2 edits it.
Pads 1–8 set/recall cues, 9–12 select decks, 13 play/pause,
14 loop, 15 stop the selected deck, 16 pause all. The waveforms are
64 measured peak bins per loaded track, not invented data.

TALL / WIDE rearranges the same controls. In the RK3588 screen-only
simulator it also requests 540×960 or 960×540 logical window dimensions
and the portrait viewport. In the full enclosure view only the layout
is rearranged. Physical display orientation and OS rotation are not
implemented or tested here. The native panel uses flat pure black and
deck accents; the lower control positions stay constant.

## Audio

The four decks read real decoded stereo PCM, with linear interpolation
for sample-rate conversion and playback-rate changes. Three one-pole
band components sum to unity at flat EQ; gain and equal-power crossfade
are smoothed while playing. Playback-rate changes pitch; no pitch
preserving time stretch in this native slice. The native master is
published as DJ on the AudioBus for the mixer/visual sources. The DSP
does no file I/O, allocation, or blocking mutex acquisition; the UI
can cause a missed deck block if a nonblocking lock is contended.
The current decoder loads whole tracks into memory, not streamed SD
audio. Real-time load, latency, seek/loop click behavior and RK3588
performance need measurement.

## Retained prior suite

ROVE_DJ.html, dj_core.js and dj_performance.js remain in this folder,
unchanged, as the Performance 2 reference and optional desktop-only
prototype. The native launcher never opens them. Native feature parity
is incomplete: automatic BPM/beatgrid analysis, sync, phrase tools,
Audio DNA spectral colors, imported-stem mixer, sampler/sequencer,
capture/arrangement, custom curves, physical or simulated scratch
engine, video compositor and session relinking still need native
ports. No nonfunctional tabs are shown for missing features.

## Verification

Native unit tests for sample output, stop, cue recall, slider range
and equal-power center are included in src/apps/dj.rs. This session
has no Rust/Slint toolchain, so the tests, build, real audio and both
layouts have not been executed. Source-level integration checks only.
Run in the actual checkout:

```sh
cargo test --release --lib apps::dj::tests
cargo check --release --example slint_home_live
cargo run --release --example slint_home_live -- --view pixel-perfect
```

Start each revision from current main, preserve unrelated work, test,
merge non-forcibly to main, and verify the actual installed source
files. A browser mock or unmerged branch is not a native release.
