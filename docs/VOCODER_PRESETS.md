# Vocoder presets

Source: `src/apps/vocoder_presets.rs` (the values), `src/apps/vocoder_preset_tests.rs` (the measurement).

## What a preset is

The Vocoder has a **Preset** row (menu row 3, after Modulator and Carrier) and a preset strip on the play view
(`<`, the name, `>`; a tap on the name steps on; knob 1 press = next, knob 2 press = previous). The list is
Default, 12 factory presets and the user slots that hold something (4 slots, `SAVE` fills the slot being edited,
else the first empty one, else the oldest). A preset sets the 13 shaping rows: Mode, Bands, Formant, Release,
Sibilance, Hold, Carrier wave, Breath, Octave, Width, Mix, Mod gain, Level.

**Keep sources rule:** a preset never touches the Modulator and Carrier rows (mic, Plaits, ...). A preset can carry
`Src::Builtin` for either role to put the demo voice / built-in synth back; none of the shipped ones does.
A star after the name (`Choir*`) means a row was moved since the preset was applied. The last preset and every row
persist with the instance (`instance_params`); the user slots live in `saves/<save_key("vocoder")>/user.json`
(per copy of the app).

## The bar

Every factory preset (and the Default) is run for 6 s through the real audio processor with a speech-like
modulator (glottal pulse train, 110 Hz +-15 Hz, through the formants of a, i, u, e, o; 0.25 s syllables with a
raised-cosine envelope, an "s"-like noise burst before every third syllable, a pause after every fifth) at 0.05 and
0.2 peak (a quiet and a hot mic), with three carriers: the built-in synth holding C3 E3 G3, a 110 Hz saw from
another app at 0.15 peak (Plaits-like), and a three-saw chord from another app at 0.15 peak.

| Measure | Bar | Why |
|---|---|---|
| Output peak (left) | 0.25 to 0.90 | audible, and no flat-topped clipping; the limiter keeps it near 0.83 |
| Active RMS | 0.04 to 0.35 | RMS over the 20 ms windows where the speech is active (pauses and consonant gaps left out) |
| Envelope correlation | >= 0.60 | mean over 8 half-octave analysis bands (250 Hz to 6.3 kHz) of the Pearson correlation between the modulator's band envelope and the output's, 100 frames/s, the analysis bands moved by the preset's Formant (the vocoder moves them by design). The control (the same envelopes 0.37 s out of step) lands at -0.17 to -0.06, and a plain vocoder with the right band count lands at 0.8 to 0.9, so 0.6 sits far above chance and under what a smeared (long release) preset can still reach. Choir, Pad Talker and Ghost are the long-release presets and sit at 0.62 to 0.70 |
| Silent without a modulator | <= 0.002 peak | |
| Silent without a carrier | <= 0.002 peak, after removing the dry share `(1 - Mix) x modulator` | the wet part must be silent |

Range over the six runs (3 carriers x 2 mic levels):

| Preset | Peak | Active RMS | Envelope corr. | Control | Silent (no mod / no carrier) |
|---|---|---|---|---|---|
| Default | 0.80 to 0.83 | 0.052 to 0.148 | 0.73 to 0.78 | -0.12 to -0.08 | 0.00000 / 0.00000 |
| Classic Robot | 0.53 to 0.83 | 0.057 to 0.181 | 0.81 to 0.87 | -0.09 to -0.09 | 0.00000 / 0.00000 |
| Clear Speech | 0.82 to 0.83 | 0.064 to 0.180 | 0.81 to 0.87 | -0.09 to -0.08 | 0.00000 / 0.00000 |
| Choir | 0.70 to 0.83 | 0.054 to 0.144 | 0.64 to 0.70 | -0.14 to -0.09 | 0.00000 / 0.00000 |
| Whisper | 0.74 to 0.83 | 0.106 to 0.172 | 0.79 to 0.84 | -0.10 to -0.07 | 0.00000 / 0.00000 |
| Deep Giant | 0.81 to 0.83 | 0.054 to 0.108 | 0.68 to 0.73 | -0.12 to -0.09 | 0.00000 / 0.00000 |
| Chipmunk | 0.69 to 0.83 | 0.061 to 0.158 | 0.80 to 0.85 | -0.09 to -0.07 | 0.00000 / 0.00000 |
| Talk Box | 0.62 to 0.83 | 0.059 to 0.250 | 0.79 to 0.85 | -0.11 to -0.08 | 0.00000 / 0.00000 |
| Pad Talker | 0.74 to 0.83 | 0.059 to 0.157 | 0.65 to 0.70 | -0.15 to -0.10 | 0.00000 / 0.00000 |
| Plaits Voice | 0.82 to 0.83 | 0.113 to 0.225 | 0.78 to 0.82 | -0.08 to -0.07 | 0.00000 / 0.00000 |
| Gated Rhythm | 0.81 to 0.83 | 0.051 to 0.153 | 0.81 to 0.88 | -0.08 to -0.07 | 0.00000 / 0.00000 |
| Ghost | 0.62 to 0.69 | 0.056 to 0.104 | 0.62 to 0.67 | -0.14 to -0.10 | 0.00000 / 0.00005 |
| Subtle Double | 0.45 to 0.51 | 0.041 to 0.092 | 0.71 to 0.76 | -0.10 to -0.09 | 0.00000 / 0.00041 |

Preset values (Mode / Bands / Formant / Release x5 ms / Sibilance / Hold / Wave / Breath / Octave / Width / Mix / Mod gain / Level):
see the table in `vocoder_presets.rs` (one line per preset, with a one-line purpose that the menu shows).

## DSP fixes the presets needed

1. **Output limiter** (`LIMIT`, `LIMIT_RELEASE` in `vocoder.rs`). The sum of vocoded bands of a saw-like carrier is a
   pulse train with a peak 10 to 25 times its average. The old hard `tanh` at the end saturated those pulses
   (peaks at 0.95 to 0.999 with the average at -30 dBFS) and made the output both distorted and quiet. The wet signal
   now goes through a gain that drops at once and recovers in 15 ms, ceiling 1.2 before the (now rarely reached)
   `tanh`; peaks land at 0.83 and the average rises.
2. **Modulator leveller also turns a hot mic down** (`AGC_MIN` 0.2). It only ever boosted, so a hot mic drove the bands
   four times harder than a quiet one and the output level depended on the mic. Now the level is nearly the same
   for 0.05 and 0.2 peak mics.
3. **Breath on another app's carrier.** Breath only roughened the built-in synth, so Whisper (and any Breath setting)
   did nothing with Plaits. Above 25% it now adds noise to an external carrier while that carrier sounds (judged on
   the carrier itself, so the noise cannot hold itself open). Below 25% nothing changes: Modern's carrier whitening
   would blow a faint noise floor in an empty band up to full level (found while testing; the sibilance test
   caught it).

Not changed (looked at, measured fine): the band spacing (Modern 80 Hz to 12 kHz, 16 to 20 bands gives 0.81 to 0.87
correlation; Classic 140 Hz to 5.5 kHz the same), the consonant path (Sibilance, 6 kHz and up), release smoothing.
