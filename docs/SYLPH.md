# SYLPH: the singing synthesizer

SYLPH sings. Pick a syllable, play a note, and a synthetic voice made entirely by the app's own vocal-tract model
sings it; or choose a phrase and it sings words and melody by itself, locked to the project clock. It is an
instrument in the Rove sim (`src/apps/sylph/`, id `sylph`), playable from the pads, a MIDI keyboard, the sequencer
apps (over the note bus) and the phrase player.

There is no recorded voice and no voicebank: every sound is computed from rules, so the output is deterministic and
needs no sample data.

## How the voice is made (`engine.rs`)

- **Source**: a glottal pulse (Rosenberg shape, differentiated as the lips radiate it) with an open quotient set
  by Tension and the voice type, a one-pole spectral tilt set by Bright and the note velocity, jitter and shimmer
  from a deterministic generator, and aspiration noise for Breath.
- **Tract**: five formant resonators in cascade. F1 to F3 glide to each phoneme's targets, F4 and F5 are fixed
  (scaled with the tract length). Gender/Age scales every formant together, the way a shorter tract does. A notch
  filter gives m and n their nasal murmur.
- **Consonants**: fricatives (s, sh, f, h, z, th, v) are band-limited noise at the phoneme's own centre
  frequency, voiced ones with the voice running underneath. Stops (p, t, k, b, d, g) are a closure, a burst, and
  for unvoiced ones a short aspiration. Affricates (ch, j) are a stop into a fricative. l, r, w, y glide.
- **Syllables**: a syllable is up to three onset consonants, one or two vowels (the second is a glide, so "ai"
  moves from one vowel to the other) and up to two coda consonants. Each segment sets targets and a transition
  time, which is the coarticulation: the tract glides, it does not switch.
- **Pitch**: portamento (Glide), vibrato with its own rate, depth and onset delay, scoops and falls on phrase notes,
  and Snap, which pulls the pitch onto the nearest semitone (all the way up it is the hard auto-tune sound).
- **Voices**: Bright, Soft, Deep, Child, Robot and Glass. Each sets tract length, source tilt, open quotient,
  breathiness, bandwidth, vibrato scale and jitter. Robot has no vibrato and always snaps.
- **Choir**: two extra detuned glottal sources per voice plus a three-tap stereo chorus.
- **Polyphony**: 4 voices (Poly, Lyric) or one legato voice (Mono).
- **Real time**: fixed arrays, no allocation, no locks, no waiting on the audio thread; denormals are flushed;
  the output is soft-limited. Phrases are compiled at construction. Four choir voices cost about 0.6 % of one
  core (6 ms per second of audio, release build).

## Phonemes

Vowels: a e i o u, ae (cat), ih (sit), uh (but), oo (book), er (bird), ax (the neutral vowel).
Japanese-style vowels: a i u e o.
Consonants: m n ng l r w y h f v s z sh zh th dh p b t d k g ch j and the Japanese flap.
Typing "twin", "star" or "ka" is parsed into onset, vowel and coda. English-style spelling uses letter pairs for
vowels (ay, ee, oo, ow, oy, ie, ou); the Japanese-style table uses the gojuon rows (ka ki ku ke ko, sa shi su...).
The Syllable dial lists 137 ready syllables.

## Controls (16)

| Control | What it does |
|---|---|
| Voice | Bright, Soft, Deep, Child, Robot, Glass |
| Gender | Formant scale: low is a big tract, high is a small one |
| Breath | Aspiration noise mixed into the voice |
| Tension | Open quotient and bandwidth: relaxed and round to tense and bright |
| Vib Depth, Vib Rate, Vib Delay | Vibrato amount, speed (3.5 to 8.5 Hz) and how long after the note starts it begins |
| Glide | Portamento time (5 ms to 0.4 s) |
| Bright | Spectral tilt |
| Consonant | Consonant length (50 % to 200 %) |
| Choir | Detuned stack and chorus |
| Snap | Auto-tune style pull to the semitone |
| Mode | Mono, Poly, Lyric |
| Phrase | Off, or one of 25 phrases |
| Syllable | The syllable live notes sing |
| Key | Transposes the phrase, -12 to +12 semitones |

## Playing

- **SING layer** (the pads): 16 pads are notes of the major scale from C4. Pad pressure sets velocity.
- **SYL layer** (F2 to change layer): the pads pick the syllable, 16 per page; the Syllable dial turns the page. The
  chosen syllable sounds on C4 while held.
- **Lyric mode**: each new note takes the next syllable of the chosen phrase, so you sing the phrase's words at your
  own pitches. The highlighted syllable on screen is the one just sung.
- A MIDI keyboard and any app's notes over the note bus (SYLPH is listed as an instrument) sing too. The mod wheel
  opens the vibrato.
- Hold F2 for the preset sheet.

## Phrases (`songs.rs`)

25 phrases: traditional tunes (public domain), vocalises, chants, robot lines and short original hooks. Notation is
`note:beats:syllable`, rests `r:beats`, `^` before a syllable scoops into the note, `_` after it lets the note fall.
A phrase follows the project clock when it is running and free-runs at the clock tempo otherwise.

## Screen

Header with voice and key, the lyric line (current syllable lit), the note roll with a playhead, a chart of the
first two formants (the dot is the vowel being sung), the phoneme and note, a level bar, and the main readouts.
R1 opens the full control list.

## Presets

`assets/presets/sylph.json`, generated by `tools/gen_sylph.py` and pruned by the acceptance harness
(`src/apps/sylph/preset_tests.rs`: sounds, level band, clean release, distinct). Categories: Lead, Soft, Deep, Child,
Robot, Glass, Choir, Snap, Whisper, and Phrases (a voice, a song and settings to suit it). In the harness, "letting
go" a Phrases preset means turning Phrase to Off.

## Tests

Determinism; formant peaks per vowel at the table frequencies (F1 for five vowels, F2 where it is above 1.5 kHz);
longer tract lowers formants; consonant onsets (s noise, p closure then burst, m nasal murmur); glide between
vowels moves smoothly; sung pitch within 15 cents over six notes (measured: under 1 cent); portamento travels; vibrato
rate within 0.9 Hz and amplitude 30 to 110 cents, and none before its delay; no NaN or infinity under random abuse;
level band; CPU cost; clean release; pads, phrases, note bus and Lyric mode through the real audio processor; the
screen draws in every state.

## Caveats

Nothing here has been heard by ear: the voice is measured against its model, not judged for beauty. A synthetic
formant voice sounds synthetic; that is the design. The screen is not itself a touch keyboard: syllables are entered
by the SYL pads and the dial.
