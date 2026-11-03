# Rove app ports (from manifests)

Notes = played notes in. Every sound app also has a Mixer level input (omitted). Numbered runs are collapsed.


## cv

- **CV Out** — in: 1–32 (32) | out: —
- **CV Tools** — in: — | out: —
- **O&C** — in: CV 1–4 (4), TR 1–4 (4) | out: notes O&C, A, B, C, D
- **ADSR** — in: Gate, Trig, Attack, Decay, Sustain, Release | out: Envelope
- **Pads** — in: — | out: notes Pads, V/Oct, Gate, Trig, Pad 1–16 (16), Joystick X, Joystick Y, Hand L, Hand R

## effect

- **Beads** — in: Time, Size, Shape, Pitch, Density, Feedback, Dry/Wet, Reverb, Seed Gate, Freeze Gate | out: audio Beads
- **Umbra** — in: — | out: audio Umbra
- **Clouds** — in: Input 1–128 Level (128), Position, Size, Pitch, Density, Texture, Dry/Wet, Feedback, Reverb, Freeze Gate, Trig | out: audio Clouds
- **Master** — in: A / B reference, Auto match, Bass dB, Presence dB, Drive, Ceiling dB | out: audio Master
- **Natural Gate** — in: Ch1–2 Decay CV (2), Ch1–2 Ctrl CV (2) | out: audio Natural Gate: Ch1, audio Natural Gate: Ch2
- **Singularity** — in: Input 1–128 Level (128), Amount, Mix | out: audio Singularity
- **Streams** — in: notes, A Function, A Shape, A Response, A Alternate, B Function, B Shape, B Response, B Alternate | out: audio Streams, Gain A, Freq A, Gain B, Freq B
- **Vector Filter** — in: Cutoff, Resonance, Drive | out: audio Vector Filter
- **Warps** — in: Algorithm, Timbre, Level 1–2 (2) | out: audio Warps, audio Warps (Aux)

## instrument

- **Atlas** — in: notes, Character, Color, Motion, Space, Shape, Energy, Texture, Morph, Level | out: audio Atlas
- **Wisp** — in: notes, V/Oct, Trig, Level | out: audio Wisp
- **Braids** — in: notes, Shape, Timbre, Color, FM, Attack, Decay, Env > Timbre, Env > Color, Env > Pitch, Env > VCA, Bits, Sample rate, V/Oct, Trig, Level | out: audio Braids
- **Chop** — in: notes, V/Oct, Trig, Level | out: audio Chop
- **Chordsmith** — in: — | out: audio Chordsmith, notes Chordsmith
- **Constellation** — in: notes, Root note, Octave spread, Inversion, Glide, Tension, Voices, Tone color, V/Oct, Trig, Level | out: audio Constellation, notes Constellation
- **Dexed** — in: notes, V/Oct, Trig, Level, Bend, Mod, Pressure | out: audio Dexed
- **Dream** — in: notes, Tempo, Dwell bars, Transition chance, Complexity, Tension, Note chance, Tone color, V/Oct, Trig, Level | out: audio Dream, notes Dream
- **Elements** — in: notes, Contour, Bow, Bow Timbre, Blow, Flow, Blow Timbre, Strike, Mallet, Strike Timbre, Geometry, Brightness, Damping, Position, Space, Model, FM, V/Oct, Trig, Level | out: audio Elements
- **Hydra** — in: notes, V/Oct, Trig, Level, Cutoff, Ladder Cutoff, Resonance, Drive, Pitch, Mod Wheel, Detune, Delay Mix, Reverb Mix, Macro 1–4 (4) | out: audio Hydra
- **June-60** — in: notes, Cutoff, Resonance, Level, LFO Rate, Env, Mod Wheel, Bend, PWM, V/Oct | out: audio June-60
- **Keyboard** — in: notes | out: audio Keyboard, notes Keyboard
- **Mouth Drums** — in: — | out: audio Mouth Drums
- **Norns** — in: — | out: audio Norns, notes Norns
- **Orbit** — in: notes, Tempo, Orbit ratio, Gravity / pitch, Gate length, Probability, Swing, Tone color, V/Oct, Trig, Level | out: audio Orbit, notes Orbit
- **Plaits** — in: notes, Harmonics, Timbre, Morph, Decay, LPG Colour, Model, FM, V/Oct, Trig, Level | out: audio Plaits
- **Rev2** — in: notes, V/Oct, Trig, Level, A Cutoff, A Resonance, A Osc 1–2 Shape Mod (2), A Osc Mix, A Sub, A Noise, A Filter Env Amount, B Cutoff, B Resonance, B Osc 1–2 Shape Mod (2), B Osc Mix, B Sub, B Noise, B Filter Env Amount | out: audio Rev2
- **Rings** — in: notes, Structure, Brightness, Damping, Position, Model, Polyphony, FM, Peace FX, V/Oct, Trig, Level | out: audio Rings
- **SoundFont** — in: notes, V/Oct, Trig, Level, Bend, Pan | out: audio SoundFont
- **Starlab** — in: notes, V/Oct, Trig, Level | out: audio Starlab
- **Swarm** — in: notes, Voices, Cohesion, Pitch spread, Root note, Mutation, Release, Tone color, V/Oct, Trig, Level | out: audio Swarm, notes Swarm
- **Tinkertone** — in: notes, V/Oct, Trig, Level, Volume, Accomp Volume, Tempo | out: audio Tinkertone
- **Vistas** — in: notes, Trig, Level, Variation, Complexity, Duration, Reverb, Space, Delay, Density, Width | out: audio Vistas

## library

- **Field** — in: — | out: audio Field
- **Files** — in: — | out: audio Files
- **Memories** — in: — | out: audio Memories
- **Projects** — in: — | out: —
- **Radio** — in: — | out: audio Radio
- **Sample Hunter** — in: — | out: audio Sample Hunter
- **Samples** — in: — | out: audio Samples
- **Sorter** — in: — | out: audio Sorter

## sequencer

- **Anemone** — in: Anemone 1–8: Speed (8), Anemone 1–8: Direction (8), Anemone 1–8: Outer Angle (8), Anemone 1–8: Dot Angle (8), Anemone 1–8: Ring Rotation (8) | out: audio Anemone, notes Anemone Shape 1, notes Anemone Shape 2, notes Anemone Shape 3, notes Anemone Shape 4, notes Anemone Shape 5, notes Anemone Shape 6, notes Anemone Shape 7, notes Anemone Shape 8
- **Ledger** — in: — | out: audio Ledger, notes Ledger T1, notes Ledger T2, notes Ledger T3, notes Ledger T4, notes Ledger T5, notes Ledger T6, notes Ledger T7, notes Ledger T8
- **Marbles** — in: Rate, T Bias, Jitter, Deja Vu, Length, Spread, X Bias, Steps, Gate Length, Y Divider, T Model, T Range, X Range, Scale, Deja Vu Mode, X Mode | out: notes Marbles, T1–3 (3), X1–3 (3), Y
- **Nebula** — in: Gravity, Damping | out: audio Nebula, notes Nebula
- **Orca** — in: Release, Level | out: audio Orca, notes Orca
- **Pam's Workout** — in: — | out: —
- **Tides** — in: notes, Frequency, Shape, Slope, Smoothness, Shift, Ramp, Outputs, Range, V/Oct, Trig, Level | out: audio Tides, Out 1–4 (4)
- **Turing Machine** — in: Locks CV | out: notes Turing Machine, Pulse, CV, Exp Gate, Exp CV

## system

- **Cards** — in: — | out: —
- **Controller** — in: — | out: —
- **MIDI Learn** — in: — | out: —
- **Mixer** — in: — | out: —
- **Now Playing** — in: — | out: —
- **Settings** — in: — | out: —

## utility

- **Arc** — in: — | out: —
- **Arc Knobs** — in: — | out: —
- **Grid** — in: — | out: —
- **Peaks** — in: notes, Trig A, Trig B, A Function, A Pot 1–4 (4), B Function, B Pot 1–4 (4) | out: audio Peaks, Out A, Out B
- **Scope** — in: — | out: audio Scope
- **Stages** — in: notes, Trig, Gate trigger, S1–6 Type (6), S1–6 Loop (6), S1–6 Slider (6), S1–6 Pot (6) | out: audio Stages, Value, Phase
- **Studio** — in: — | out: audio Studio
- **Tempo** — in: — | out: audio Tempo
