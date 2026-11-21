#!/usr/bin/env python3
"""Writes assets/presets/chipset.json: factory presets for CHIPSET (the chiptune instrument).

A preset names raw settings (the labels are the ones src/apps/chipset/model.rs DEFS uses); the file stores each as 0..1
(where the setting sits between its ends). Voice is an index of src/apps/chipset/voices.rs VOICES:
 0 Square Lead, 1 Narrow Lead, 2 Duty Sweep, 3 Bite Lead, 4 Saw Lead, 5 Triangle Bass, 6 Pulse Bass, 7 Wobble Bass,
 8 Major Arp, 9 Minor Arp, 10 Octave Jump, 11 Fifth Stack, 12 Duty Pad, 13 Glass Pad, 14 Choir Pad, 15 Organ,
 16 Hat Noise, 17 Snare Noise, 18 Kick Drop, 19 Tom Pulse, 20 Laser, 21 Coin, 22 Power Up, 23 Engine.
Wave is an index of WAVE_NAMES (0 = the voice's own). Only the SOUND settings are in a preset: the look (Theme, Look, View) is
left to the player. Every voice is trimmed to the same loudness (voices.rs), so presets differ in feel, not in level.
"""
import json
import os

# label: (min, max, default)
DEFS = {
    "Voice": (0, 23, 0), "Voicing": (0, 2, 1), "Keys": (0, 2, 0), "Scale": (0, 16, 7), "Root": (0, 11, 0),
    "Low note": (24, 72, 48), "Chord": (0, 9, 0), "Arp speed": (1, 8, 2), "Arp order": (0, 3, 0), "Glide": (0, 9, 0),
    "Bass split": (0, 30, 0), "Clock": (0, 3, 0), "Tuning": (0, 1, 0), "Duty sweep": (0, 3, 0), "Decay": (0, 15, 0),
    "Length": (0, 15, 0), "Vibrato": (0, 10, 0), "Vib speed": (0, 10, 5), "Vib delay": (0, 10, 3), "Tremolo": (0, 10, 0),
    "Slide": (-12, 12, 0), "Noise mode": (0, 1, 0), "Noise pitch": (0, 16, 0), "Anti-alias": (0, 1, 0), "Mixer": (0, 1, 0),
    "Bit depth": (0, 8, 0), "Sample rate": (0, 7, 0), "Speaker": (0, 3, 0), "Pan": (0, 2, 1), "Velocity": (0, 2, 1),
    "Pressure": (0, 3, 1), "Bend range": (1, 12, 2), "Echo": (0, 10, 2), "Space": (0, 10, 2), "Wave": (0, 16, 0),
}
KEYS = {"Low": "Low note", "ArpSpeed": "Arp speed", "ArpOrder": "Arp order", "DutySweep": "Duty sweep", "VibSpeed": "Vib speed",
        "VibDelay": "Vib delay", "NoiseMode": "Noise mode", "NoisePitch": "Noise pitch", "AntiAlias": "Anti-alias", "Bits": "Bit depth",
        "Rate": "Sample rate", "BendRange": "Bend range", "Split": "Bass split"}
CATS = ["Lead", "Bass", "Arp", "Pad", "Drums", "Sfx", "Lo-fi"]
# Scale 7 is the major pentatonic, 3 a natural minor (see music_scales); Chord 1 major, 2 minor, 3 sus2, 5 dom7, 6 min7, 8 dim7, 9 power.
P = [
    # ---- lead
    ("Pocket Hero", "Lead", "bright", "The default hero: two pulse channels on a pentatonic scale, a little echo.", dict(Voice=0, Scale=7, Echo=3, Space=2)),
    ("Needle", "Lead", "thin", "A 12.5 percent pulse: narrow and bitey, with a short slide in from below.", dict(Voice=1, Scale=7, Slide=-3, Vibrato=2, Echo=3)),
    ("Breathing Square", "Lead", "moving", "The duty sweeps by itself: the tone opens and closes while you hold.", dict(Voice=2, Scale=7, DutySweep=2, Echo=3, Space=3)),
    ("Bite Marks", "Lead", "aggressive", "A scooped, bitey lead with raw aliasing left in.", dict(Voice=3, Scale=3, AntiAlias=1, Echo=2)),
    ("Saw Tooth", "Lead", "buzzy", "A saw from the 32-step wave channel over a pulse. Hold the stick for vibrato.", dict(Voice=4, Scale=7, Vibrato=2, Echo=3, Space=3)),
    ("Late Vibrato", "Lead", "singing", "Vibrato that waits a beat, then blooms: a held note comes alive.", dict(Voice=0, Scale=7, Vibrato=4, VibDelay=6, VibSpeed=6, Echo=3, Space=4)),
    ("Portamento Cat", "Lead", "sliding", "A long glide between notes on one channel: it never leaves the floor.", dict(Voice=0, Scale=0, Glide=5, Voicing=0, Echo=3)),
    ("Console Lead", "Lead", "warm", "The same lead through the console mixer and the handheld speaker.", dict(Voice=0, Scale=7, Mixer=1, Speaker=1, Echo=2)),
    # ---- bass
    ("Round Triangle", "Bass", "deep", "A 4-bit triangle bass: round, a little gritty, sixteen levels only.", dict(Voice=5, Scale=3, Low=36, Echo=1, Space=1)),
    ("Pulse Pluck Bass", "Bass", "punchy", "A quarter-width pulse with a scoop: the classic walking bass.", dict(Voice=6, Scale=3, Low=36, Echo=1, Space=1)),
    ("Wobble Table", "Bass", "wobbly", "The wave channel with a pitch wobble in its macro.", dict(Voice=7, Scale=3, Low=36, Echo=2, Space=1)),
    ("Split Keys", "Bass", "layered", "Notes under the split go to the bass channel, the rest to the leads.", dict(Voice=0, Scale=7, Low=36, Split=12, Echo=2)),
    ("Register Bass", "Bass", "authentic", "Tuning snapped to the chip's timer register: low notes are a touch out, like the real thing.", dict(Voice=5, Scale=3, Low=36, Tuning=1, Echo=0, Space=0)),
    # ---- arp
    ("Major Run", "Arp", "happy", "A macro arpeggio of a major chord: three notes on one channel, 60 times a second.", dict(Voice=8, Scale=7, Echo=3, Space=2)),
    ("Minor Run", "Arp", "wistful", "The same trick on a minor chord.", dict(Voice=9, Scale=3, Echo=3, Space=3)),
    ("Octave Bounce", "Arp", "bouncy", "Jumps between the note and the one above it.", dict(Voice=10, Scale=7, Echo=3)),
    ("Fifth Stack", "Arp", "open", "Root, fifth and octave: a wide stack from one channel.", dict(Voice=11, Scale=7, Echo=3, Space=3)),
    ("Held Chord Trick", "Arp", "classic", "Hold three keys: the one channel plays them as a fast chord. Faster arp speed makes it a cloud.", dict(Voice=0, Keys=1, ArpSpeed=1, Scale=0, Echo=2)),
    ("Down the Stairs", "Arp", "falling", "Arp order DOWN, three frames a step.", dict(Voice=0, Keys=1, ArpOrder=1, ArpSpeed=3, Scale=0, Echo=3)),
    ("Ping Pong Arp", "Arp", "wide", "Up and back, hard-panned each step: sum to mono and nothing cancels.", dict(Voice=0, Keys=1, ArpOrder=2, ArpSpeed=2, Pan=2, Scale=0, Echo=3)),
    ("PAL Chord", "Arp", "european", "The frame clock at 50 Hz, as a PAL console ran it: every step is a little slower.", dict(Voice=8, Chord=1, Clock=1, Scale=7, Echo=3)),
    ("Double Time", "Arp", "frantic", "The frame clock at 120 Hz: the same macro, twice as fast.", dict(Voice=10, Clock=2, Scale=7, Echo=2)),
    # ---- pad
    ("Duty Cloud", "Pad", "hazy", "Two pulses sweeping their duty slowly over a swell.", dict(Voice=12, Scale=7, DutySweep=1, Echo=4, Space=5)),
    ("Glass Table", "Pad", "glassy", "A glassy 32-step table that swells up over a third of a second.", dict(Voice=13, Scale=7, Echo=4, Space=6)),
    ("Four Bit Choir", "Pad", "vocal", "A vowel-ish table, quantised to sixteen levels, with a shiver.", dict(Voice=14, Scale=3, Echo=4, Space=6)),
    ("Pipe Organ", "Pad", "reedy", "Organ table, held and then a quick fall.", dict(Voice=15, Scale=7, Echo=3, Space=5)),
    ("Triad Pad", "Pad", "full", "A chord shape on every key: major on three channels.", dict(Voice=13, Chord=1, Scale=7, Echo=4, Space=6)),
    ("Slow Tide", "Pad", "slow", "A long glide, long echo and a hall: notes arrive like water.", dict(Voice=12, Glide=7, Scale=3, Echo=6, Space=7)),
    # ---- drums
    ("Chip Kit", "Drums", "tight", "Sixteen drums on notes 36 to 51: kick, snare, hats, toms, a clap and a crash.", dict(Voice=18, Keys=2, Echo=1, Space=1)),
    ("Hat Machine", "Drums", "fizzy", "Hats on the noise channel: closed, pedal and open, with the short 93-step register for a metallic tick.", dict(Voice=16, Keys=2, Voicing=2, Echo=1)),
    ("Snare Roll", "Drums", "snappy", "The noise snare as a held pitched sound: hold a key and hear the register.", dict(Voice=17, Scale=7, Echo=1)),
    ("Tom Fall", "Drums", "boomy", "Pulse toms that fall from the note.", dict(Voice=19, Scale=7, Echo=2, Space=2)),
    ("Crushed Kit", "Drums", "gritty", "The kit through 6-bit, 11 kHz crush and the TV speaker.", dict(Voice=18, Keys=2, Bits=4, Rate=4, Speaker=2, Echo=0)),
    # ---- sfx
    ("Laser Tag", "Sfx", "zippy", "A falling arpeggio macro: pew.", dict(Voice=20, Scale=0, Echo=3, Space=2)),
    ("Coin Box", "Sfx", "classic", "A held note, then a jump up five semitones. Collect.", dict(Voice=21, Scale=7, Echo=2)),
    ("Level Up", "Sfx", "triumphant", "A two-octave rise in a quarter second.", dict(Voice=22, Scale=7, Echo=3, Space=3)),
    ("Idle Engine", "Sfx", "rumbling", "Short-mode noise with a low arpeggio: a motor on a long road.", dict(Voice=23, NoiseMode=1, NoisePitch=9, Echo=1)),
    ("Siren Slide", "Sfx", "urgent", "Pitch slides down from an octave on every note.", dict(Voice=0, Slide=12, Scale=0, Echo=3)),
    # ---- lo-fi
    ("Handheld Speaker", "Lo-fi", "tinny", "The CLEAN synth heard through a pocket speaker: no lows, a bright edge, 8 kHz sample rate.", dict(Voice=0, Speaker=1, Rate=5, Bits=3, Echo=1, Space=0)),
    ("TV Glow", "Lo-fi", "warm", "A tube-TV colour: rolled-off highs and a little saturation.", dict(Voice=8, Speaker=2, Echo=3, Space=3)),
    ("Raw Aliasing", "Lo-fi", "harsh", "Band-limiting off: the folded harmonics a real chip would make.", dict(Voice=2, AntiAlias=1, Scale=7, Echo=2)),
    ("Three Bit Sunset", "Lo-fi", "dusty", "3-bit, 6 kHz and a hall: everything is steps.", dict(Voice=13, Bits=6, Rate=6, Scale=3, Echo=5, Space=6)),
    ("Duty Decay", "Lo-fi", "plucky", "The hardware decay counter shortens every note by itself.", dict(Voice=0, Decay=4, Scale=7, Echo=3)),
    ("Length Counter", "Lo-fi", "staccato", "The length counter cuts each note after a few frames: every key is a blip.", dict(Voice=0, Length=5, Scale=7, Echo=3)),
    ("Power Chord", "Lo-fi", "crunchy", "Root and fifth and octave through the console mixer.", dict(Voice=3, Chord=9, Mixer=1, Scale=0, Echo=2)),
    ("Eight Channel Choir", "Lo-fi", "huge", "The eight-channel voicing: four leads, two basses, two percussion.", dict(Voice=13, Voicing=2, Chord=1, Scale=7, Echo=4, Space=5)),
]


def norm(label, v):
    lo, hi, _ = DEFS[label]
    return round((v - lo) / (hi - lo), 6)


def values(over):
    out = {}
    for k, v in over.items():
        k = KEYS.get(k, k)
        assert k in DEFS, k
        out[k] = norm(k, v)
    return out


def main():
    init = {k: norm(k, d) for k, (_, _, d) in DEFS.items()}
    names = [p[0] for p in P]
    assert len(set(names)) == len(names)
    bank = {
        "app": "chipset",
        "categories": CATS,
        "init": init,
        "presets": [
            {"name": n, "category": c, "character": ch, "purpose": pu, "values": values(o)} for (n, c, ch, pu, o) in P
        ],
    }
    out = os.path.join(os.path.dirname(__file__), "..", "assets", "presets", "chipset.json")
    with open(out, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print("wrote", len(P), "presets")


if __name__ == "__main__":
    main()
