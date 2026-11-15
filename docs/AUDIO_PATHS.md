# Audio paths: who hears what, where it is tapped, and what it costs in time

This is the map of every audio path in the simulator: an app's sound, the bus tap an effect reads, the
Mixer, the master. It exists because of one bug report ("Plaits is not going THROUGH the vocoder: turn Plaits
down and the vocoder's input goes down, and I can't hear the vocoder alone") and one measurement ("260-500 ms
of lag on the mic in the Vocoder"). Both are fixed in the runtime, not app by app. Tests: `src/audio_paths_audit.rs`,
`src/audio_devices.rs` (capture tests), `src/audio_bus.rs`.

## 1. The three rules

1. **The tap is pre-fader.** What a processor reads from another app is that app's raw output, taken before the
   Mixer strip (fader, mute, solo, Mixer-level modulation), before the dry gate and before STOP fades. Nothing the
   Mixer does to the source changes what the processor hears.
2. **A source a processor reads is heard only through the processor** (default). The moment a processor reads an
   app (a Source row, or a patch cable), that app's *direct* sound leaves the Mixer. You hear the vocoder, not
   Plaits plus the vocoder. The source keeps running; only its path to the master closes.
3. **You can always bring the original back.** Two switches, both on the Mixer page:
   **MONITOR** on the source strip (`FX ONLY` / `DIRECT`) and **HEAR** on the processor strip
   (`PROCESSED` / `DRY` / `BOTH`).

## 2. The diagram

```
                       raw block, mono sum, PRE-FADER
 App A (instrument) --------------------------------------> AudioBus source "A"  --(bus.get, same callback
   |  its DSP (level, jacks, ADSR ...)                           ^                   or the previous one)--> Processor P
   |                                                             | published by the app                      (Vocoder, Clouds ...)
   v                                                             | (PublishingProcessor / the app itself)       |
 app fader   x  Mixer strip level (MixerBus)  [applied INSIDE the app, after it published]                      |
   v                                                                                                          v
 LazyApp wrapper (DeferredProcessor):                                                           P's own raw block -> bus "P"
   x dry send (Patch cable rule)                                                                             |
   x MONITOR factor  (0 while a processor reads A and DIRECT is off)                                        v
   x HEAR factor     (0 on a processor whose HEAR = DRY)                                          P fader x Mixer strip
   x STOP / leave fade (20 ms ramp)                                                                         v
   v                                                                                            P wrapper: dry x MONITOR x HEAR x STOP
 MixBus: per slot NaN scrub -> tanh -> sum  -->  master volume  -->  tanh  -->  sound card
```

`LazyApp::audio_processor` (src/app_runtime.rs) is the one place every app passes through on the way to the
MixBus; MONITOR, HEAR, the dry send and STOP all live there, so no app has code of its own for them.

## 3. Every path

| Path | Tap point | Fader / strip | Reaches the master | Delay to the reader |
|---|---|---|---|---|
| Instrument or sequencer -> Mixer | n/a | strip x dry x MONITOR x STOP | yes (unless a processor reads it and DIRECT is off) | n/a |
| App A -> bus source "A" | A's raw block, mono (L+R)/2, written every block by A | **pre-fader** (audited for 27 sounding apps, see 6) | no, it is a copy | 0 or 1 block |
| Processor P reads A (Source row) | `AudioBus::get(A)` on the audio thread | independent of A's strip | P's output goes through its own strip | see 5 |
| Processor P reads A (Patch cable) | same tap | independent of A's strip; the cable closes A's dry send | same | same |
| Mic / line in -> Vocoder, Looper ... | bus source "Hardware input" | none (never mixed to the master) | only through a processor | ring + 0 blocks, see 5 |
| P -> bus source "P" | P's own raw block | pre-fader (so P can feed a third app) | yes, through P's strip | 0 or 1 block |

### Processors (apps that take another app as a source)

A processor is an app whose manifest category is `effect`, plus Elements and Rings (instruments with an audio
exciter / resonator input). `registry.rs::is_processor` decides; nothing else is needed for a new effect.

| App (id) | Takes | Chosen with | Notes |
|---|---|---|---|
| Vocoder (`vocoder`) | Modulator, Carrier | Source rows (play-view buttons or menu rows 1 and 2); cable ports Modulator, Carrier | Mic = "Mic / line in" (bus source "Hardware input"). Built-in voice / synth when a role has no source. |
| Clouds (`clouds`), Beads (`beads`, left and right) | one source | Source row | |
| Warps (`warps`) | Carrier, Modulator | Source rows / ports | |
| Vector Filter (`vector_filter`) | one source | Source row (menu row 1) | |
| Streams (`streams`), Natural Gate (`natural_gate`, hit and in) | sources | Source rows | |
| Singularity (`singularity`), Umbra (`black_hole`) | one source | Source row | |
| Neural Amp (`amp_neural`), Pedalboard (`pedalboard`), Looper (`looper`) | one source | Source row | Pedalboard is stereo; cables carry its mono sum plus Left and Right. |
| Elements (`elements`), Rings (`rings`) | exciter / resonator input | Source row | Instruments, treated as processors while a source is set. |
| Mosaic, Squeeze, Airwindows, Tonestack, Rainmaker, Nautilus, Magnito, Prism | | | **Not installed in this build** (no manifest in `apps/`, or only in the attic). They get the behaviour for free the day they ship as `category = "effect"`. |

Apps that read the bus but only listen (Tuner, Analyzer, Studio, the CV followers, Frames) are not processors:
reading a source does not take it out of the Mixer.

## 4. MONITOR and HEAR

State lives in `audio_bus::SourceGate`, one per bus source, shared with the app's wrapper:

* `keep_direct` (**MONITOR**): off (`FX ONLY`) by default. On (`DIRECT`) the source stays in the Mixer beside the processor.
* `hear` (**HEAR**, on the processor): `PROCESSED` (default) = only the processor, `DRY` = only the original (the
  processor keeps running and reading; its output is just not mixed), `BOTH`.
* Consumption is detected, not declared. A processor's wrapper sets a thread-local while its `process()` runs
  (`ReaderScope`); every `AudioBus::get` inside it marks the source. The source's wrapper reads those marks once
  per block (`MonitorTrack::update`): consumed for `CONSUMED_HOLD_S` = 0.25 s after the last read. So picking a
  source in a Source row closes its direct path within a block, and choosing "none" gives it back after a quarter
  of a second. No app code is involved; atomics only, no lock, no allocation on the audio thread.
* The source's Mixer gain is `dry send x MONITOR x HEAR-demand x own-HEAR x STOP`, ramped over the block. MONITOR is
  open when nothing reads the source, or DIRECT is on, or any processor reading it has HEAR = DRY or BOTH. A
  processor on DRY has its own gain closed (while it is reading something; with no source it plays normally).
* Cables: with a Patch cable the dry send (existing rule, docs/PATCH_MANUAL.md section 5) governs and the
  strip's `FX ONLY / DIRECT` button flips it (same as "SEND TO THE MIXER").
* Persistence: DIRECT and HEAR are saved by source name in `saves/sound.json` (`"monitor"`), next to stop-on-leave and
  pins, and come back with the source. Defaults are not written.

### Where the controls are

* **Mixer page (F4)**, touch: under M / record / S each strip has up to two small buttons. `FX ONLY` / `DIRECT`
  appears while an effect reads that app. `FX HEAR` / `DRY` / `BOTH` appears while that app is itself reading a source;
  tap to step processed, dry, both.
* **Mixer page, list rows**: the strip's value reads `100% TO FX` (read by an effect, direct closed), `100% +FX`
  (direct also in the Mixer), and ` DRY` / ` BOTH` for a processor.
* **Hardware: R1** (the second shoulder key, `shoulder_press[1]`) on the Mixer, on the selected strip: on a processor that is reading a
  source it steps HEAR; on a source an effect reads it flips DIRECT / FX ONLY. The Mixer's hint line says so.
* `Input::board_touch` actions 20 (MONITOR) and 21 (HEAR) are what the screen sends.

STOP and PANIC are unchanged: they act on the wrapper's mute (a 20 ms ramp) after all of the above, a muted-direct
source is an ordinary running app (`enabled` stays set because `bus.requested` keeps it awake), a patched or read
source is never stopped by leaving it, and a hard STOP stays down until the player touches the app (the earlier
un-latch rules are untouched). Tests: `the_muted_source_keeps_running_when_left_and_stop_still_stops_it`.

## 5. Time

Every number is in `cargo test --release --lib audio_devices audio_paths_audit -- --nocapture`.

**Per-hop delay on the bus.** All apps run once per callback, in `MixBus` order. A reader sees the producer's block
of the same callback when the producer runs first (**0 blocks**) and the previous callback's block otherwise
(**1 block**: 2.7 ms at 128 frames, 5.3 ms at 256, 48 kHz). Never more: each source holds one block, overwritten
every callback (`the_bus_adds_at_most_one_block_between_two_apps`). A chain A -> B -> C costs at most one block per hop.

**The mic path** (src/audio_devices.rs). Capture callback -> lock-free `InputRing` -> `InputReader` (first in the
mix, so the Vocoder in the same callback reads the block with 0 extra blocks) -> bus "Hardware input" -> app.

Root cause of 260-500 ms: the capture side pushed into a `Mutex<VecDeque>` (capped at one second) and the output
side popped from it with no target. Whatever head start the capture had when the output began (the input stream is
started first, the first output callbacks come later, and any later stall adds more) stayed in the queue as delay for
good; the cap only limited it to one second. The queue also used `try_lock` on both sides, so a contended callback
silently dropped a whole capture chunk. Nothing steered the fill.

Now: the ring is steered to a **target fill**, `max(INPUT_TARGET_MS, one output block + one capture chunk)`;
above `INPUT_MAX_MS` the oldest audio is dropped down to the target; between, the resampling step is nudged up to
+-1 % (`SERVO_MAX`) so a capture clock that runs fast or slow is absorbed instead of accumulating; before the fill
reaches the target the reader plays silence (priming) and re-primes after a stall. The simulator also asks the sound
card for `DEVICE_BLOCK_FRAMES` = 256 frames for output and input when the device offers it (falls back to the
platform default).

| Constant | Value | Meaning |
|---|---|---|
| `INPUT_TARGET_MS` | 8 ms | floor of the steady fill |
| `INPUT_MAX_MS` | 30 ms | above this the oldest audio is dropped |
| `SERVO_MAX` | 1 % | largest resampling nudge |
| `DEVICE_BLOCK_FRAMES` | 256 | block requested from the sound card |
| `CONSUMED_HOLD_S` | 0.25 s | how long a source stays "read" after the last read |

Measured (48 kHz, impulse in on the capture side -> out, includes waiting for the capture chunk):

| Output block | Capture chunk | Ring latency (worst, steady) | Underruns |
|---|---|---|---|
| 128 | 128 / 256 / 480 / 512 | 8.0 / 9.4 / 17.3 / 18.1 ms | 0 |
| 256 | 128 / 256 / 480 / 512 | 8.0 / 13.3 / 20.0 / 22.0 ms | 0 |

Mic to master through a pass-through app (real `MixBus`, capture chunk = block): block 128: **9.3 ms** with the
reader first (as the app adds it), 12.0 ms last; block 256: **12.0 ms** first, 17.3 ms last. The Vocoder itself adds
no delay line (IIR bands, no look-ahead), so its own latency is the bus hop above. A 400 ms capture head start is trimmed within the
first callback and the late impulses are back under 25 ms (`a_capture_head_start_does_not_stay_as_delay`); a capture clock 0.2 % fast or
slow stays under 30 ms over 30 s (`a_capture_clock_that_runs_fast_or_slow_is_steered_not_accumulated`). The sound card's own
buffers (a few ms, set by the OS) come on top and are outside the simulator.

## 6. What was audited, and what it found

`every_taps_level_is_independent_of_its_mixer_fader` builds every installed app (except O&C) twice, with every strip
at unity and at 0, holds a MIDI key and hits the pads, and compares each bus tap. 27 apps sounded; the only app whose
tap followed its strip was **Rev2** (its voice level, which includes the strip, was written to the bus); fixed in
`src/apps/prophet/dsp.rs` (the bus now carries the voice with the Level jack only). The other 26 publish before their strip. Apps that stay silent without other input
(effects with no source, players with no content) cannot show it and are skipped; the rule for a new app is
"publish before `mix_level`", and this test fails if it does not.

Known limits: an instrument's *own* musical level (a velocity, an ADSR, a Level jack) is part of its sound and is in
the tap by design; only the Mixer strip, mute, solo, dry send and STOP are outside it. After a processor lets go of
its source the direct sound returns after `CONSUMED_HOLD_S`. STOP on a processor makes it stop reading, so its
source's direct sound returns after the same quarter second; use PANIC (or STOP on both) to silence everything.

## 7. Do the new defaults change a saved patch? (checked 2026-11-07)

Question: the Source-row default (a processor's source leaves the Mixer, FX ONLY) is new; before it only a Patch cable did that. Does any patch lose sound?

* **The five bundled patches** (`assets/factory_patches`: Garden, Acid Line, Beat Factory, Drift Cathedral, Orch Shredder) and every patch under `saves/patches` (15 files) were read. None stores a Source, Carrier or Modulator row, a MONITOR / HEAR choice or an open dry send: a patch is boxes, cables and the copies' parameters. So no processor in a patch reads its input through a Source row, and the new default has nothing to act on.
* **Cabled sources behave exactly as before.** A cable closes the source's dry send (`SourceGate::feeds() > 0`, docs/PATCH_MANUAL.md section 5) and the processor plays the source; commit 5a8bca2 only added the same closing for rows and made `feeds() > 0` open the same gate it always did. Every cabled source in the five bundled patches is FX ONLY by that old rule (for example Garden: Plaits 2 into Clouds 2; Acid Line: Warps into Clouds; Drift Cathedral: Braids into Warps; Orch Shredder: Slicer into Warps), and its sound reaches the master through the effect. Nothing needed DIRECT or HEAR Both, so no patch data or generator change was made.
* **Test:** `factory_patches::the_source_muting_default_leaves_every_bundled_patch_sounding_as_designed` opens all five patches, renders 120 blocks, and asserts for every audio cable that the source is counted as a feed, is FX ONLY as before (dry send closed, no HEAR = Dry), and that the effect it ends in is not itself silenced; it also asserts that no bundled patch stores a Source / Carrier / Modulator row. The older `a_few_seconds_of_every_bundled_patch_is_finite_and_the_report_says_what_sounds` asserts the master has energy for each patch (Orch Shredder is silent by design until a clip is loaded in Slicer; unchanged).
* **A patch you make yourself** that sets a Source row on an app which is also in the patch is a user choice, saved by name in `saves/sound.json` (DIRECT / HEAR), not in the patch.


## The test tone (2026-11-15)

An effect with no source patched is silent, so it used to look broken. `audio_bus::TEST_TONE` is a source on the bus ("Test Tone", 220 Hz at 0.25) that any effect can pick, in its own source row or from a cable on the Patch map. It is written by the effect's own runtime wrapper (`app_runtime::ToneWriter`, no allocation, `try_lock` only) and only while that effect is on screen; off screen it is written as silence, so patched effects that are left stay as quiet as they were and no app plays by itself when opened (`registry::no_app_plays_by_itself_when_opened` is unchanged). STOP fades the effect's own output as usual.
Opening an effect that listens to nothing flashes "NO INPUT PATCHED: PICK TEST TONE AS THE SOURCE TO HEAR IT" (`App::audio_input_source` says what each input hears; the registry gives the tone to every manifest `effect` with `audio_in`). `effects_audit` feeds every such effect noise and a sine, at its defaults and at every factory preset, with a cable and on the test tone, and checks a peak above a floor, finite samples, no stuck DC, and an output that differs from a muted input's.

## Hybrids and the sound audit (2026-11-15, follow-up)

A **hybrid** is an instrument that also processes an audio input: Starlab (a string voice plus a reverb tank), Elements (exciter in) and Rings (exciter in). `registry::is_processor` treats them as processors, so they read the bus through the Mixer rules above and get the Test Tone like an effect; their manifests say `audio_in = true` and `set_audio_input` / `audio_input_source` answer for port 0 (the same pick as the menu's Source / Input / Exciter row). Opening Starlab with nothing patched flashes "NO INPUT PATCHED: PADS PLAY THE STRING. PICK A SOURCE (TEST TONE) FOR THE REVERB"; Elements and Rings open silently on their internal exciters.

Why Starlab was silent: (1) its default voice was DELAY mode, where a pad only taps the echo time, and the echo has nothing to echo without a source, so a pad made no sound at all; (2) the manifest had no `audio_in`, no `set_audio_input` and no test tone, so the reverb could not be patched from the Patch map and the Source row defaulted to nothing without saying so; (3) a pad pressed and released between two audio blocks never reached the audio thread (only the held state was read), so a quick tap lost its pluck. Now the string is the default voice, the pad edge is latched, and the input and notice exist. Emcee was silent for a different reason: it follows the project clock, and nothing on its own screen started it; PLAY (F3) now starts the clock and STOP stops it.

`sound_audit` classifies every manifest and fails when a new one is on no list: each app that is not an effect with an input must sound (finite, above a floor) after a pad, a note or PLAY at its defaults, or be listed in `SILENT_BY_DESIGN` with a reason (CV and clock tools, utilities, apps that play a file, a stream or a recording the player brings or makes first). Hybrids must also sound with the Test Tone patched in. `SOUND_AUDIT_PRINT=1 cargo test --release --lib sound_audit -- --nocapture` prints the table.

