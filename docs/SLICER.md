# Slicer

Takes a sound clip, cuts it into one slice per note it finds, puts the slices on the 16 pads (or on MIDI keys) and plays them like an instrument. App id `slicer`, code in `src/apps/slicer/`, manifest `apps/slicer/manifest.toml`.

## New and existing

New (written for this app):
- `analysis.rs`: note segmentation. Spectral-flux onsets (log magnitude, SuperFlux style), energy-rise onsets, YIN pitch tracking (frame 1024, threshold 0.15, FFT autocorrelation), pitch-change cuts (runs of at least 5 frames that differ by more than a sensitivity-scaled number of semitones, localised by period consistency), zero-crossing snap, tail trim at -30 dB, level gate. Sensitivity and minimum length are the two dials. Pitch per slice in cents and note name.
- `model.rs`: slices, pad map (128 pads = 8 banks of 16), split / merge / delete / edge moves that keep the pad map pointing at the right slices, JSON save format.
- `engine.rs`: the audio processor. 16 voices, per-slice tune, gain, reverse, one-shot / gate / loop (96-frame crossfaded loop seam), attack / decay / sustain / release, choke groups, polyphony limit with oldest-voice stealing, notes modes, jacks, mod outputs, recording from an audio-bus source.
- `ui.rs`: the four screens (SLICE, PADS, TONE, FILE) as items for the generic Loom `Seq` panel and the pointer handling.
- `mod.rs`: the `App`, background load/detect jobs, save/load, keyboard rows.

Existing and reused:
- The generic `SlintExtra::Seq` panel (`examples/slint_common/seq_panel.slint`, kind 50, already excluded from ParamListColumn). No new Slint panel, no new panel kind.
- `chop::write_wav` and the audio decoder conventions of Chop / Samples (the file reader is its own small `read_audio`: mono, 48 kHz, up to 120 s; the Chop engine is not reused because it has fixed 16 equal-ish pads, no segmentation, no envelopes).
- `ModuleJacks`, `ModBus`, `MixerBus`, `NoteBus`, `AudioBus` (the audio output is auto-published from the manifest by the runtime).
- The Studio's counting allocator (`studio::tests::alloc_guard`) for the no-allocation test.

## Controls

Screens: R1 cycles SLICE / PADS / TONE / FILE (or touch the tabs). Up/down moves between rows, left/right changes the focused row, L1 makes steps fine, Select activates.
- SLICE: the waveform with cut lines. Tap to select a slice and place the cursor; drag a cut line to move it (a cut shared by two slices moves both). SPLIT cuts at the cursor, MERGE joins with the next slice, DELETE removes. DETECT runs the analysis again, SENS and MIN set sensitivity and minimum length. ZOOM / FIT / scroll bar. ST and END buttons nudge the selected slice edges. PLAY SLICE / PLAY CLIP audition.
- PADS: the 4x4 grid for the current bank (bank buttons, PAGE for more than 16 slices). Mode chips: PLAY, ASSIGN (pick a slice, then press a pad), SWAP (press two pads), CLEAR. DEAL: ORDER, BY PITCH (low to high, unpitched last), CLEAR ALL. On the hardware pads, L1 + pad selects the slice without sounding it.
- TONE: tune, gain, attack, decay, sustain, release sliders; ONE-SHOT / GATE / LOOP, REVERSE; choke group; polyphony; note mode (PADS: note n is pad n minus the lowest note; SLICES: note n is slice n; TUNED: the selected slice is played at the note's pitch relative to its detected pitch); lowest note.
- FILE: library list (SD card `samples/`, local `samples/`, `media/`), load, record from an audio source, save / load slice sets.

## Patch map

Manifest ports (synced with `tools/sync_manifests.sh`): Notes in, Audio out `Slicer`; inputs `Slicer: V/Oct` (added to every note at its start), `Slicer: Trig` (plays the selected slice, held while high), `Slicer: Level`, plus the Mixer's `Slicer Level`; outputs `Slicer: Gate 1..16` (high while the slice with that index sounds), `Slicer: V/Oct Out` (pitch of the latest slice, 0.2 = an octave above middle C), `Slicer: Env Out`.

## Save format

`saves/slicer/<name>.json` (SD card root when present): version, clip reference (relative path, name, frame count, FNV digest of the samples), slice set (slices, tones, pad map, assignment), settings (sensitivity, minimum length, polyphony, note mode, lowest note). Loading a set loads the clip, checks the digest and says "changed" if the file is not the one the set was made on (the set is still applied). A recording is saved beside its set as a WAV.

## Real-time

`process` never allocates, locks or frees. The UI talks to it with atomic cells (per-slice parameters), a lock-free event ring, and `try_lock` hand-overs for clips and recordings (the retired clip comes back in the same slot and is dropped on the UI thread; the recording buffer is reserved at 30 s). Test: `the_audio_path_never_allocates_or_frees`. It found one real problem: on macOS a std `Mutex` allocates on its first lock, so `Shared::new` locks every mutex once up front.

## Tests

`src/apps/slicer/tests.rs` (45): segmentation on synthetic clips (gapped melody, legato pitch change, half-step vs vibrato, repeated notes, silence/noise, clip starting mid-note, sensitivity, minimum length, pitch naming), assignment (order, pitch, banks, manual, swap, clear, structural edits), save round trip and changed-clip detection, playback timing (first frame, exact length, tune, reverse), modes, envelope, choke, polyphony, notes modes, jacks, mod outputs, recording, zero allocation, screens inside the panel, hints under the control contract, touch and keyboard paths.

## Gaps and caveats

- Segmentation is monophonic. Chords, dense mixes and drums are cut by onsets only (spectral flux and level rises, which do not need a pitch) and get no reliable pitch: a slice of a chord is reported unpitched or as one of its partials, so for chords or polyphonic material use the pads/slices note modes (not Tuned) and, if a pitch matters, set the tone's tune by hand. The pitch-change cuts only fire inside two stable single-pitch runs, so a chord change with no new attack is not cut: raise the sensitivity or split by hand. Pitch is only as good as YIN: very low notes (below about 50 Hz) and noisy input are reported as unpitched.
- Cuts are tuned on synthetic notes, now also on a synthesised bowed phrase (ten harmonics, 90 ms soft attacks, vibrato, bow noise that is louder in the attack, a room-noise bed, legato joins and gaps; three noise seeds, `a_noisy_bowed_phrase_with_soft_attacks...`): the default sensitivity (0.5) finds every note once within its attack and makes no extra cuts, so the default was kept. A real library of recordings has still not been tried; the dial is the answer for anything the defaults miss.
- Clips can be up to 300 s (`MAX_CLIP_SECS`). Any sample rate is resampled to 48 kHz on load with a band-limited (Hann-windowed sinc) resampler whose cutoff is the lower Nyquist, so a 96 or 192 kHz file does not alias. A stereo file is cut on its mono mix and plays in stereo from the same slice positions (a `STEREO / MONO MIX` button on the Tone view and a row of the same name; files whose channels are identical are stored mono). Slice start and end are sample-accurate; the one-shot tail is faded over the last frames of the slice.
- Tuned note mode transposes by resampling (the slice gets shorter as it goes up); there is no time-stretch.
- Gate outputs: `Slicer: Gate 1..16` (slices 1-16) and `Slicer: Bank 1..8 Gate` (high while any slice of that bank of 16 sounds, so slices 17-128 can be patched too).
- Analysis runs on a background thread; a 2 minute clip takes a moment and the screen says so.
- The minifb OS shell does not show the Seq panel (Slint shell only), like Loom.
