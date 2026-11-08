# Tessera

An original wavetable / granular / resonator / kernel polysynth for Rove, "Iridium-class by feature set" (see
`IRIDIUM_CLASS_SPEC.md` for the checklist with sources and the done / partial / not done status). Code:
`src/apps/tessera/`; manifest `apps/tessera/manifest.toml`; look: the glass family (`TESSERA` in `src/flavour/glass.rs`).

## Layout of the code
| File | Role |
|---|---|
| `tables.rs`, `samples.rs`, `fft.rs` | generated wavetable pyramid (34 tables x 64 frames x 8 mips) and 16 samples; no third-party material |
| `osc*.rs` | the five oscillator models: wavetable, waveform (PolyBLEP/BLAMP VA), particle, resonator (8-lane modal bank), kernels |
| `filter.rs` | zero-delay-feedback filters (SVF, ladder, diode, formant; 12 modes) and the 10-mode former |
| `modsrc.rs` | 6 envelopes, 6 LFOs, Komplex |
| `fx.rs` | 8 effects, 5 slots per layer |
| `patch.rs`, `engine.rs` | typed patch, mod matrix (40 slots, 29 sources, 83 destinations, via scaler), voices, allocation, unison, layers |
| `arp.rs` | arpeggiator, rhythms, 32-step sequencer |
| `params.rs` | the flat 0..1 parameter store (about 1,700 values), encode / decode |
| `presets.rs` | the 58 original factory programs (kept first, so old saved program numbers still point at the same sounds), the `Entry` list and the category table |
| `bank.rs`, `bank_gains.rs` | the generator for the other 272 programs, its measurement harness and the baked per-program loudness trims |
| `mod.rs` | the Rove app: play screen, navigation, persistence, MIDI, audio processor |

## The panel
Two levels, never more: a **strip of eight sections** that is always on screen, and **one row of chips** for the section you are on.
That is two taps from anywhere to any unit of any page; a chip with more than twelve controls, or several units (a kernel,
three matrix slots, a step), adds a **pager** at the right end of the chip row that steps through its views and wraps.

| Section | Chips | Pager |
|---|---|---|
| OSC | OSC 1, OSC 2, OSC 3, MIX | OSC pages have 16 controls: PAGE 1/2, 2/2 |
| KERNEL | OSC 1, OSC 2, OSC 3 | K1..K6, two views each |
| FILTER | FILTER 1, FILTER 2, FORMER | |
| ENV | ENV 1..6 | |
| MOD | LFO 1..6, KOMPLEX, MATRIX | KOMPLEX 1/2, 2/2; MATRIX M1-3 .. M40 |
| FX | FX 1..5 | |
| ARP | ARP, STEPS | STEP 1..32 |
| MASTER | MACROS, VOICE | |

Beside the strip, **LAYER A / B** flips the layer the layered pages edit (it is always one tap away). Under the chips are **twelve
dials in four fixed columns and three fixed rows**: the same twelve places on every view, empty slots only at the end
(`LAYOUT_STABILITY.md`). A drag of 120 px is the full range of a dial (up or right raises it, a stepped dial sweeps all its
choices), a double tap puts it back to the program's value. Each tab remembers the chip it was last on.
The foot has `PADS: <layer>` (what the pads do, the same toggle as F2... on the controller) and `MENU` (the knob menu below).

The **patch bar** is always at the top: previous, the program's name with its category, character and place in the list (a dot after
the name means it was edited), next, and a star. A tap on the name opens the preset sheet (also F2 held), which is the program
browser: see "Finding a program".
The strip is a different way to set the same state as the Page / Unit / Bank / Layer dials of the knob menu (`MENU`, or R1), not a second
state: every control index, the saves and the controller settings are unchanged. `nav.rs` owns the zones; the drawing is
`examples/slint_common/flavour_glass_tessera.slint`. The hardware framebuffer menu is the old list.

## Finding a program
Tap the patch name (or hold F2): the sheet opens over the 330 programs and the user slots. Category chips are ALL, FAV, RECENT and the
23 categories, eight on screen at a time; the arrows page eight at a time and wrap, so any category is at most three taps from the open
sheet (checked by `PORTAMAX_VERIFY=tessera_menu`: the worst case over all 26 chips). The letter filter, the page arrows and the star are on
the sheet. Each factory program has a **character** (snappy / soft / slow, bright / warm / dark, moving, spacious, layered, arp ...) and a
**purpose line** (what its category is for, what it is built from, what macros 1 and 2 do), both derived from the program's own values
(`describe.rs`), so a change to a program changes its description. The previous / next arrows on the patch bar step through the same list the
knob-menu Category dial filters.

## The factory bank (330 programs, 23 categories)
Counts: Bass 20, Lead 18, Pad 21, Keys 18, Pluck 18, Bells 17, Texture 14, Rhythm 6, FX 17, Organic 13, Strings 14, Brass 12,
Organ 12, Choir 12, Drone 12, Ambient 14, Chiptune 14, Cinematic 14, Experimental 14, Soundscape 10, Percussion 16, Arp 16,
Template 8. The first 58 are the hand-written programs of the first release (Bass .. Organic, order unchanged). The other 272 come from
`bank.rs`: every category has a generator of hand-designed *archetypes* (a Bass archetype is a sub sine, a reese, an FM pluck-bass ...)
and each archetype is expanded into *colours* by per-category design rules (which tables, ratios, envelopes, filters, effects and
registers suit that category). A final voicing step gives later colours their own room (reverb, chorus, delay, phaser, flanger on the
spare effect slot), release and register, so the colours of one archetype are different instruments, not parameter jitter. Names are
an adjective plus a category noun (no brand names; checked against a banned-word list).
Loudness: the generator renders every program through the engine (arpeggiator and sequencer included, exactly as the app drives
it) and `bank::tests::tune_gains` (ignored, about 4 minutes) iterates a per-program gain to a 0.55 peak. The result is baked into
`bank_gains.rs` and applied through a new global parameter, **Trim** (-24..+24 dB, appended at the end of the parameter layout so
every saved index keeps its meaning; an old save without it loads at 0 dB). Re-run `cargo test --release bank::tests::tune_gains -- --ignored`
after changing any generator and commit the new `bank_gains.rs`.

## The knob menu (R1 / MENU)
Rows (the dial list): **Preset** (turn = next/previous in the current list), **Category** (All, 23 categories, Favourites, User,
Recent), **Search** (a word that names at least three programs, such as Glass or Choir; turn or drag to pick, double-tap clears),
**Jump** (turn = 10 programs forward or back, wraps), **Recent** (turn steps through the last 16 programs loaded without
reordering them), **Letter** (A-Z on the first letter), **Favourite**. Filters combine. The program that was loaded last (factory or
user) is restored when the app opens. The browsing state is written to the per-copy save a moment after the last change, not on every step.
Touch targets and fixed layout come from the shared dial list, which never changes shape; the render check (`layout_stability`) covers it.

## Real-time rules
The audio thread allocates nothing and takes no locks (the note queue and bus are `try_lock`; tables and samples are built
on the UI thread in `new`). The patch is decoded from the atomic store only when a control moved. Control rate is every 16 samples.

## CPU (release build, Apple silicon, 48 kHz, % of one core, from `engine::bench::cpu_report`)
| Case | 1 voice | 16 voices | per voice |
|---|---|---|---|
| idle | 0.04% | | |
| wavetable | 2.72% | 5.77% | 0.36% |
| waveform | 0.31% | 4.42% | 0.28% |
| particle | 1.11% | 3.88% | 0.24% |
| resonator | 0.33% | 4.68% | 0.29% |
| kernels | 0.47% | 6.97% | 0.44% |
| heavy (3 osc, 2 filters, former, 20 slots) | | 13.80% | 0.86% |
Effects add 0.06% (EQ) to 0.28% (phaser) each. Run: `cargo test --release --bin portamax-sim tessera::engine::bench -- --ignored --nocapture`.

## Tests
85 DSP and engine tests next to the code (pitch across the keyboard, alias energy, band-limited mips, every model and
filter mode finite and bounded, voice stealing, matrix routing, arpeggiator and sequencer timing, every preset sounds
and stays in range), the bank tests in `bank.rs` and 13 app tests in `tests.rs` (every preset sounds through the real audio path, pitch, MIDI velocity
and release, a matrix route, save / restore and user slots, navigation shape, every control under edits, filters, mod inputs).

### Measured over all 330 programs
* `bank::sanity::counts_names_and_fingerprints`: at least 300 programs, every category populated, unique names, no banned brand words, and no two programs closer than 1.0 in summed normalised parameter distance (the closest pair is 1.11; the 8 Templates are exempt because they are meant to be near-initial).
* `bank::sanity::measured_rules` (about 45 s): each program is played (note 60, bass note 36) for 4 s and released for 7 s through the engine with its arpeggiator. Peak between 0.25 and 0.9, silent after release (tail RMS < 0.002), and per category: Bass low-frequency energy and centroid, Lead centroid and sustain, Pad slow attack and sustain, Pluck / Bells / Percussion decay, Drone / Organ / Strings / Brass / Choir sustain, Ambient / Soundscape swell, Chiptune and Organ fast speech. Result on this commit: 0 violations.
* `tests::every_factory_program_is_loud_enough_finite_ends_on_release_and_cheap`: the same level, finiteness, release and CPU checks through the app's audio processor; prints worst and mean CPU.
* CPU of one held note plus its release, in the app, on Apple silicon: worst 1.7% of one core (Marble Dread), mean 0.6%. Polyphonic worst cases are in the table above.

## Not verified by ear
Everything is verified by measurement (spectra, pitch, levels, envelopes), not listening. Whether each of the 330 programs is
musical, whether the names fit the sounds, whether the categories feel right and how the programs balance against each other
when switching, as well as the character of the filters and effects, need a human ear. The loudness trim equalises peak level,
not perceived loudness.

## Known gaps
MPE and polyphonic aftertouch, Scala tuning, sample / wavetable import, speech synthesis, step recording, effect
parameters in the matrix, sequencer timing is quantised to the audio block (about 2.7 ms at 128 frames).
