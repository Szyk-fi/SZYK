"""The preset tables of DREAD (see gen_dread.py): Drone, Bass, Pad, Lead, Impact, Texture, Choir, Arp.
Names are original; every preset is a real patch built from the controls in the unit the control shows."""


def load(g):
    P, BASE = g.P, g.BASE

    # ------------------------------------------------------------------ DRONE: always on, slow, low, enormous
    BASE["Drone"] = dict(level=0.8, mode="POLY", voices=3, ampattack=1.6, ampdecay=3.0, ampsustain=1.0, amprelease=3.5, awave="SAW",
                         avoices=12, adetune=12, aspread=0.9, sublevel=0.5, cutoff=700, reso=0.2, hallmix=0.35, halldecay=7,
                         hallsize=0.8, ensmix=0.3, drift=0.5, evolverate=0.08)
    P("Drone", "Undertow", "crushing", "Sixteen detuned saws over a brown sub; the filter breathes with a slow LFO.",
      avoices=16, adetune=18, sublevel=0.6, noiselevel=0.15, noisecolor=0.1, cutoff=380, lfo1rate=0.06,
      mm=[("LFO1", "CUTOFF", 0.3), ("EVOLVE", "A DETUNE", 0.3)])
    P("Drone", "Ash Cathedral", "vast", "A table-morphing organ of ash with a faint choir in the stone hall.",
      awave="TABLE", atable=0.35, avoices=8, adetune=8, choirlevel=0.3, vowel=0.2, cutoff=1400, hallmix=0.5, halldecay=9, hallsize=0.95,
      mm=[("EVOLVE", "A TABLE", 0.5)])
    P("Drone", "Slow Collapse", "sinking", "A drone that slowly closes its own filter and never quite finishes.",
      avoices=10, adetune=22, blevel=0.7, bwave="PULSE", boct="-1", bvoices=4, cutoff=2500, filtenv=-0.5, env2decay=6.0, env2sustain=0.2,
      mm=[("ENV2", "CUTOFF", -0.5), ("ENV2", "A DETUNE", 0.4)])
    P("Drone", "Iron Tide", "metallic", "Frequency-modulated iron: slow-moving sidebands pushed through a gentle fold.",
      awave="FM", afm=0.55, afmratio="1.5", avoices=6, adetune=6, bwave="FM", blevel=0.5, bfm=0.4, bfmratio="3", fold=0.2, cutoff=1800,
      lfo2rate=0.09, mm=[("LFO2", "FM AMT", 0.35)])
    P("Drone", "Hollow Earth", "heavy", "Almost nothing above the floor: a sub-heavy pulse sunk under a closed filter.",
      awave="PULSE", apw=0.35, avoices=4, adetune=6, sublevel=0.95, suboct=0.3, cutoff=250, reso=0.1, halldecay=5, hallmix=0.25, ensmix=0.1)
    P("Drone", "Cold Furnace", "grinding", "Brown noise, a comb and a ringing metal layer: a furnace heard through steel.",
      avoices=3, adetune=4, sublevel=0.3, noiselevel=0.45, noisecolor=0.15, metallevel=0.35, metaldecay=0.85, f2mode="COMB", f2freq=0.35, f2mix=0.6,
      cutoff=900)
    P("Drone", "Vigil", "still", "A near-pure low tone with a slow shimmer rising off it, like a held breath.",
      awave="TABLE", atable=0.0, avoices=2, adetune=2, aspread=0.3, sublevel=0.6, cutoff=500, abyssmix=0.4, abyssshimmer=0.5, abysspitch="+12",
      abyssdecay=12, hallmix=0.2)
    P("Drone", "Black Meridian", "wide", "Two saw banks a fifth apart, thickened by the ensemble into a slab.",
      avoices=14, adetune=15, blevel=0.8, bvoices=10, bdetune=14, btune=7, bspread=0.9, ensmix=0.5, ensdepth=0.7, cutoff=1100)
    P("Drone", "Low Orbit", "circling", "A steady tone that wobbles its pitch and widens in slow circles.",
      avoices=8, adetune=10, ensmix=0.45, ensrate=0.12, lfo1rate=0.14, lfo1shape="SMOOTH", cutoff=900,
      mm=[("LFO1", "PITCH", 0.08), ("EVOLVE", "SPREAD", 0.4)])
    P("Drone", "Sunken Bell", "tolling", "A struck-metal resonance that keeps ringing under a thick FM wash.",
      awave="FM", afm=0.3, afmratio="5", avoices=3, metallevel=0.7, metaldecay=0.95, metaltone=0.45, metaloct="0", sublevel=0.4, cutoff=2200,
      halldecay=9, hallmix=0.45)
    P("Drone", "Wraith Bed", "ghostly", "Breathy vowels over a thin saw; the vowel drifts without being asked.",
      avoices=6, adetune=10, sublevel=0.3, choirlevel=0.55, vowel=0.4, noiselevel=0.12, noisecolor=0.6, cutoff=1600, lfo2rate=0.1,
      mm=[("LFO2", "VOWEL", 0.4)])
    P("Drone", "Deepwater Hum", "dank", "A pulse whose width drifts, low and wet, with a long cavernous tail.",
      awave="PULSE", apw=0.5, avoices=6, adetune=7, cutoff=320, hallmix=0.5, halldecay=9, lfo2rate=0.07, lfo2shape="TRI",
      mm=[("LFO2", "PULSE W", 0.4)])
    P("Drone", "Last Light", "bright", "A saw wall that opens slowly toward a pale edge and then holds.",
      avoices=12, adetune=14, cutoff=500, filtenv=0.7, env2attack=2.2, env2decay=2.5, env2sustain=0.7, reso=0.25, sublevel=0.35, hallmix=0.4)
    P("Drone", "Lung", "breathing", "Filtered noise that inhales and exhales through the amplifier.",
      avoices=2, adetune=3, sublevel=0.25, noiselevel=0.6, noisecolor=0.45, cutoff=1300, lfo1rate=0.17, lfo1shape="SINE", ensmix=0.2,
      mm=[("LFO1", "AMP", 0.35), ("LFO1", "CUTOFF", 0.25)])
    P("Drone", "Grave Pedal", "grim", "A single fat low note, pushed into saturation and folded just enough to growl.",
      avoices=8, adetune=9, sublevel=0.6, drive=0.45, fold=0.15, cutoff=600, reso=0.3, hallmix=0.3)
    P("Drone", "Tectonic", "seismic", "Sub weight with a slow heave and a rumbling grit layered through it.",
      avoices=6, adetune=11, sublevel=0.9, impact=0.5, gritmix=0.3, gritbits=8, gritrate=3, cutoff=420, lfo1rate=0.05,
      mm=[("LFO1", "SUB", 0.3), ("LFO1", "DRIVE", 0.3)])
    P("Drone", "Pressure Hull", "claustrophobic", "A tight, dry, groaning stack with very little air around it.",
      avoices=16, adetune=7, aspread=0.5, sublevel=0.5, cutoff=520, reso=0.35, hallmix=0.08, halldecay=1.5, hallsize=0.3, ensmix=0.15,
      drive=0.25, f2mode="FORMANT", f2freq=0.25, f2mix=0.35)

    # ------------------------------------------------------------------ BASS: low, heavy, played
    BASE["Bass"] = dict(level=0.8, mode="MONO", glide=0.04, ampattack=0.004, ampdecay=0.6, ampsustain=0.8, amprelease=0.35, awave="SAW",
                        avoices=5, adetune=8, aspread=0.5, sublevel=0.6, cutoff=500, reso=0.2, filtenv=0.4, env2attack=0.003, env2decay=0.4,
                        env2sustain=0.2, hallmix=0.1, halldecay=2.0, ensmix=0.0, drift=0.2)
    P("Bass", "Subterra", "deep", "A plain, enormous sub: a short saw layer on a sine floor.",
      avoices=2, adetune=2, sublevel=0.95, suboct=0.0, cutoff=240, filtenv=0.1, hallmix=0.03)
    P("Bass", "Hammerfall", "hard", "A heavy hit that stays on: saw stack, hard attack, tight envelope.",
      avoices=9, adetune=10, cutoff=420, filtenv=0.6, env2decay=0.25, env2sustain=0.15, drive=0.4, impact=0.4, ampdecay=0.45)
    P("Bass", "Maw", "growling", "A wide, snarling bass with formant movement from the second filter.",
      avoices=7, adetune=12, f2mode="FORMANT", f2freq=0.5, f2res=0.6, f2mix=0.7, drive=0.35, cutoff=700, lfo1rate=2.2, lfo1shape="SMOOTH",
      mm=[("LFO1", "FILT2", 0.45)])
    P("Bass", "Concrete Rain", "rough", "Square-edged and gritty: a pulse bank bit-crushed into gravel.",
      awave="PULSE", apw=0.4, avoices=6, adetune=7, gritmix=0.5, gritbits=7, gritrate=2.5, cutoff=900, reso=0.15, drive=0.3)
    P("Bass", "Pitch Black", "dark", "A closed-down saw sub with the top end stripped away.",
      avoices=4, adetune=5, sublevel=0.8, cutoff=180, filtenv=0.2, reso=0.1, hallmix=0.05)
    P("Bass", "Rust Belt", "gnarled", "Two banks slightly out of tune, folded back on themselves.",
      avoices=8, adetune=14, blevel=0.7, bwave="PULSE", bvoices=4, btune=-0.4, fold=0.35, cutoff=650, filtenv=0.45, drive=0.2)
    P("Bass", "Crushing Depth", "pressure", "A heavy, compressed low end with an octave stacked underneath.",
      avoices=6, adetune=8, sublevel=0.85, suboct=0.7, impact=0.55, cutoff=380, drive=0.3, ampsustain=0.9)
    P("Bass", "Grinder", "abrasive", "A table-driven bass that chews its way through the filter envelope.",
      awave="TABLE", atable=0.55, avoices=5, adetune=6, cutoff=550, filtenv=0.7, env2decay=0.35, reso=0.35, drive=0.45, fold=0.1,
      mm=[("ENV2", "A TABLE", 0.4)])
    P("Bass", "Black Ice", "brittle", "Cold, hard and clean: FM metal on top of a clipped sub.",
      awave="FM", afm=0.35, afmratio="2", avoices=3, adetune=3, sublevel=0.7, cutoff=1500, filtenv=0.35, env2decay=0.2, hallmix=0.05)
    P("Bass", "Gutter", "filthy", "Low and filthy: noise under the saw, drive on top.",
      avoices=6, adetune=11, noiselevel=0.2, noisecolor=0.25, drive=0.55, gritmix=0.2, gritbits=10, cutoff=620)
    P("Bass", "Behemoth", "colossal", "Everything at once: wide unison, sub octave and a hall that barely lets go.",
      avoices=12, adetune=16, aspread=0.8, sublevel=0.9, suboct=0.5, impact=0.4, cutoff=450, hallmix=0.2, halldecay=3.5, ensmix=0.2,
      ampsustain=0.9, drive=0.2)
    P("Bass", "Thunder Floor", "rolling", "A swelling low rumble with a slow tremor under the note.",
      avoices=5, adetune=9, sublevel=0.8, noiselevel=0.15, noisecolor=0.05, cutoff=330, lfo1rate=5.0, lfo1shape="SINE", ampattack=0.02,
      mm=[("LFO1", "AMP", 0.2), ("LFO1", "SUB", 0.2)])
    P("Bass", "Siren Low", "warning", "A pitched wail in the lows: glide and a rising filter on every note.",
      awave="PULSE", apw=0.3, avoices=3, adetune=4, glide=0.35, mode="LEGATO", cutoff=700, filtenv=0.6, env2attack=0.3, env2decay=1.0, reso=0.4)
    P("Bass", "Foghorn", "bellowing", "A slow, huge bellow with the attack leaned in and the edges rounded.",
      awave="TABLE", atable=0.15, avoices=4, adetune=5, ampattack=0.08, cutoff=360, filtenv=0.5, env2attack=0.12, sublevel=0.7, hallmix=0.2, halldecay=4)
    P("Bass", "Cavern Wobble", "wet", "A bass that drifts through a cave: slow filter wobble and a deep room.",
      avoices=7, adetune=9, cutoff=480, reso=0.4, lfo1rate=1.2, lfo1shape="TRI", hallmix=0.25, halldecay=4.5,
      mm=[("LFO1", "CUTOFF", 0.5)])
    P("Bass", "Reactor", "burning", "A hot reactor core: resonant, driven and held close to its own limit.",
      avoices=8, adetune=10, cutoff=800, reso=0.6, drive=0.6, fold=0.2, filtdrive=0.5, sublevel=0.5, hallmix=0.05)
    P("Bass", "Pavement", "dry", "A short, dry, tight sub-punch that leaves room around it.",
      avoices=3, adetune=3, sublevel=0.9, cutoff=300, ampdecay=0.18, ampsustain=0.0, amprelease=0.12, env2decay=0.12, filtenv=0.3, hallmix=0.0)

    # ------------------------------------------------------------------ PAD: wide, slow beds
    BASE["Pad"] = dict(level=0.8, mode="POLY", voices=5, ampattack=1.3, ampdecay=2.0, ampsustain=0.9, amprelease=3.0, awave="SAW", avoices=10,
                       adetune=14, aspread=0.9, sublevel=0.25, cutoff=1800, reso=0.15, filtenv=0.2, env2attack=1.5, env2decay=3.0, env2sustain=0.4,
                       ensmix=0.4, ensdepth=0.6, hallmix=0.4, halldecay=7, hallsize=0.85, drift=0.45, width=0.8)
    P("Pad", "Smoke Veil", "hazy", "A soft smoke of detuned saws behind a long, damp hall.",
      cutoff=1300, halldamp=0.6, noiselevel=0.05, noisecolor=0.5)
    P("Pad", "Winter Glass", "icy", "Thin bright glass: a table pad with a cold shimmer over it.",
      awave="TABLE", atable=0.6, cutoff=5000, abyssmix=0.35, abyssshimmer=0.5, abysspitch="+12", abyssdecay=10, sublevel=0.0,
      mm=[("EVOLVE", "A TABLE", 0.4)])
    P("Pad", "Ember Fields", "warm", "Warm low-passed saws with a slow glow on the filter.",
      cutoff=900, filtenv=0.6, env2attack=2.4, env2sustain=0.6, blevel=0.6, bvoices=6, bdetune=12, ensmix=0.5, hallmix=0.35)
    P("Pad", "Hollow Light", "empty", "A pulse pad with the middle taken out: wide, airy and pale.",
      awave="PULSE", apw=0.28, adetune=10, cutoff=2600, lfo2rate=0.15, lfo2shape="TRI", f2mode="COMB", f2freq=0.55, f2mix=0.4,
      mm=[("LFO2", "PULSE W", 0.4)])
    P("Pad", "Dust Halo", "grainy", "A halo of fine grit around a rounded centre.",
      cutoff=2000, noiselevel=0.18, noisecolor=0.7, gritmix=0.2, gritbits=9, gritrate=2, hallmix=0.45)
    P("Pad", "Monolith Pad", "massive", "Huge, square-shouldered and very slow to open or close.",
      avoices=14, adetune=18, sublevel=0.5, cutoff=1000, ampattack=2.4, amprelease=4.5, hallmix=0.4, drive=0.2, mass=0.4)
    P("Pad", "Eclipse", "sinking", "A pad that swallows its own light: the filter dims as you hold.",
      cutoff=4500, filtenv=-0.7, env2attack=0.01, env2decay=3.8, env2sustain=0.1, hallmix=0.45, abyssmix=0.2, abyssdecay=9,
      mm=[("ENV2", "CUTOFF", -0.4)])
    P("Pad", "Tidal Bed", "swelling", "Two banks swelling against each other like slow water.",
      blevel=0.8, bvoices=8, bdetune=20, btune=0.2, lfo1rate=0.12, lfo1shape="SINE", cutoff=1500,
      mm=[("LFO1", "A LEVEL", 0.3), ("LFO1", "B LEVEL", -0.3)])
    P("Pad", "Sacrament", "solemn", "A lit, organ-like pad with a distant choir breathing in it.",
      awave="TABLE", atable=0.25, choirlevel=0.35, vowel=0.15, cutoff=2400, hallmix=0.5, halldecay=9, ensmix=0.35)
    P("Pad", "Bone Strings", "taut", "A thin, sawing string-like pad with the ensemble doing the work.",
      avoices=7, adetune=9, cutoff=3400, reso=0.1, ensmix=0.7, ensdepth=0.8, ensrate=0.45, hallmix=0.3, sublevel=0.1)
    P("Pad", "Nightfall", "falling", "A slow, evening-grey pad that darkens as the note rings on.",
      cutoff=3200, filtenv=-0.35, env2decay=5.0, env2sustain=0.15, hallmix=0.45, dark=0.3, evolverate=0.1)
    P("Pad", "Frozen Lake", "still", "Wide and immobile: a clear table sound under a freezing hall.",
      awave="TABLE", atable=0.8, avoices=6, adetune=6, cutoff=6500, hallmix=0.55, halldecay=9, halldamp=0.2, sublevel=0.0)
    P("Pad", "Vapor Choir", "breathy", "A pad that turns slowly into voices and back again.",
      cutoff=2200, choirlevel=0.4, vowel=0.3, lfo2rate=0.1, ensmix=0.4, mm=[("LFO2", "VOWEL", 0.5), ("LFO2", "CHOIR", 0.2)])
    P("Pad", "Obsidian", "glossy", "Dark and polished: a driven, tight-edged pad, black as glass.",
      avoices=9, adetune=11, cutoff=1100, reso=0.3, drive=0.35, ensmix=0.3, hallmix=0.3, filtdrive=0.35)
    P("Pad", "Distant Mass", "faraway", "A huge pad heard from the next valley: dull, wide and slow.",
      avoices=12, adetune=16, cutoff=800, hallmix=0.65, halldecay=9, hallsize=1.0, hallpre=0.4, ensmix=0.5, ampattack=2.2)
    P("Pad", "Carbon Veil", "taut", "Fine carbon threads: a thin FM pad that shimmers at the edges.",
      awave="FM", afm=0.25, afmratio="4", adetune=8, cutoff=4000, ensmix=0.5, hallmix=0.35, abyssmix=0.15, abyssshimmer=0.3)
    P("Pad", "Altar Wash", "ritual", "A sweeping wash with the delay thrown wide across the room.",
      cutoff=1700, dlymix=0.3, dlytime="1/4D", dlyfdbk=0.45, dlyspread=0.9, hallmix=0.4, ensmix=0.35)

    # ------------------------------------------------------------------ LEAD: melody lines with menace
    BASE["Lead"] = dict(level=0.8, mode="MONO", glide=0.06, ampattack=0.01, ampdecay=0.8, ampsustain=0.85, amprelease=0.5, awave="SAW",
                        avoices=5, adetune=9, aspread=0.6, sublevel=0.15, cutoff=3200, reso=0.2, filtenv=0.35, env2attack=0.005, env2decay=0.6,
                        env2sustain=0.4, hallmix=0.22, halldecay=3.5, dlymix=0.12, dlytime="1/8D", dlyfdbk=0.35, drift=0.3)
    P("Lead", "Razor Flag", "sharp", "A thin, cutting saw lead that stays bright and clear over a mix.",
      avoices=3, adetune=6, cutoff=5500, reso=0.15, drive=0.15)
    P("Lead", "Cold Siren", "icy", "A cold pulse siren, glided and wide, with a ghost of delay.",
      awave="PULSE", apw=0.3, glide=0.2, mode="LEGATO", cutoff=4200, lfo1rate=5.2, lfo1shape="SINE", dlymix=0.2,
      mm=[("LFO1", "PITCH", 0.05)])
    P("Lead", "Bone Lead", "stark", "Hollow and bony: a table lead that sings in its upper register.",
      awave="TABLE", atable=0.5, avoices=2, adetune=4, cutoff=3600, reso=0.25, ampattack=0.02)
    P("Lead", "Scream Glass", "harsh", "A screaming, folded lead, bright and breaking.",
      avoices=4, adetune=7, cutoff=4800, reso=0.45, drive=0.5, fold=0.3, filtdrive=0.4)
    P("Lead", "Distant Horn", "brassy", "A swelling horn-like lead that arrives from far away.",
      awave="TABLE", atable=0.2, avoices=3, adetune=5, ampattack=0.18, cutoff=1500, filtenv=0.6, env2attack=0.2, env2decay=0.8, hallmix=0.4,
      halldecay=4.5)
    P("Lead", "Needle", "piercing", "A very small, very sharp pulse lead for the top of the stack.",
      awave="PULSE", apw=0.15, avoices=2, adetune=3, cutoff=6500, reso=0.1, sublevel=0.0, ampdecay=0.4, ampsustain=0.7)
    P("Lead", "Warhead", "violent", "A heavily driven wedge of saws that hits like a closing door.",
      avoices=8, adetune=12, cutoff=2600, reso=0.35, drive=0.6, impact=0.3, filtenv=0.6, env2decay=0.3, hallmix=0.15)
    P("Lead", "Banshee", "wailing", "A sliding, wailing voice with plenty of vibrato and a deep tail.",
      awave="PULSE", apw=0.35, glide=0.28, mode="LEGATO", avoices=3, cutoff=3800, lfo1rate=5.8, lfo1shape="SINE", choirlevel=0.2, vowel=0.5,
      hallmix=0.4, mm=[("LFO1", "PITCH", 0.06), ("MOD WHL", "VOWEL", 0.3)])
    P("Lead", "Trumpet Ash", "burnt", "Brass-like and burnt at the edges, with a slow rise on every note.",
      awave="TABLE", atable=0.3, ampattack=0.12, cutoff=1900, filtenv=0.55, env2attack=0.15, env2decay=0.5, drive=0.25, hallmix=0.3)
    P("Lead", "Burning Wire", "buzzing", "A fine buzzing wire: very bright, slightly crushed and always alive.",
      avoices=4, adetune=14, cutoff=7000, gritmix=0.25, gritbits=10, gritrate=1.8, reso=0.1, lfo2rate=7.0, mm=[("LFO2", "PITCH", 0.03)])
    P("Lead", "Lone Signal", "far", "A single clear tone with an echo and a faraway room behind it.",
      avoices=1, adetune=1, aspread=0.0, cutoff=3000, sublevel=0.0, dlymix=0.3, dlytime="1/4", dlyfdbk=0.5, hallmix=0.4, halldecay=5)
    P("Lead", "Brass Ghost", "haunting", "A brassy lead with an FM ghost that follows it a fifth above.",
      awave="FM", afm=0.3, afmratio="1.5", avoices=2, adetune=4, cutoff=2800, ampattack=0.06, filtenv=0.5, env2decay=0.5, hallmix=0.3)
    P("Lead", "Sinew", "tense", "A tight, stretched lead, glided and slightly choked.",
      avoices=3, adetune=5, glide=0.14, mode="LEGATO", cutoff=2200, reso=0.5, filtenv=0.3, ampdecay=0.5, ampsustain=0.6)
    P("Lead", "Ritual Flute", "hollow", "A breathy, vowel-coloured tone with air on every attack.",
      awave="TABLE", atable=0.1, avoices=2, adetune=4, noiselevel=0.12, noisecolor=0.8, choirlevel=0.2, vowel=0.1, cutoff=3500, ampattack=0.05)
    P("Lead", "Iron Choir Lead", "stacked", "A chorus of saws stacked high and glossed with the ensemble.",
      avoices=12, adetune=16, aspread=0.9, cutoff=3000, ensmix=0.5, hallmix=0.3, sublevel=0.25)
    P("Lead", "Flatline", "cold", "A level, unmoving tone: no vibrato, no movement, nothing human.",
      awave="PULSE", apw=0.5, avoices=1, adetune=1, aspread=0.0, drift=0.0, cutoff=2400, sublevel=0.0, ampdecay=1.2, filtenv=0.0, hallmix=0.1)
    P("Lead", "Rising Dread", "building", "A pitch-bent lead that climbs as you lean on the stick.",
      avoices=5, adetune=10, cutoff=3000, drive=0.2, hallmix=0.3, mm=[("STICK Y", "PITCH", 0.25), ("MOD WHL", "CUTOFF", 0.4)])

    # ------------------------------------------------------------------ IMPACT: one hit, huge decay
    BASE["Impact"] = dict(level=0.85, mode="HIT", voices=3, ampattack=0.002, ampdecay=2.0, ampsustain=0.0, amprelease=1.5, awave="SAW", avoices=6,
                          adetune=10, aspread=0.8, sublevel=0.8, suboct=0.3, impact=0.5, cutoff=1400, reso=0.15, filtenv=0.6, env2attack=0.001,
                          env2decay=0.6, env2sustain=0.0, hallmix=0.4, halldecay=5, hallsize=0.9, noiselevel=0.2, noisecolor=0.3, drive=0.2)
    P("Impact", "Slam", "blunt", "A single heavy slam: a sub boom with a short crack on top.",
      ampdecay=1.4, noiselevel=0.3, cutoff=2200, env2decay=0.25, drive=0.35)
    P("Impact", "Cave-In", "collapsing", "A long falling roar: noise and stone dropping into a huge hall.",
      ampdecay=4.0, noiselevel=0.5, noisecolor=0.2, cutoff=1800, env2decay=3.5, filtenv=-0.2, hallmix=0.55, halldecay=8, impact=0.6)
    P("Impact", "Door of Iron", "metallic", "A struck iron door: metal ring and a thud underneath.",
      metallevel=0.7, metaldecay=0.7, metaltone=0.35, sublevel=0.7, ampdecay=2.5, cutoff=2600, f2mode="COMB", f2freq=0.4, f2mix=0.5)
    P("Impact", "Depth Strike", "deep", "A deep, clean strike with the sub octave dragged down after it.",
      sublevel=1.0, suboct=0.6, ampdecay=2.4, cutoff=500, filtenv=0.3, mm=[("ENV3", "PITCH", -0.08)], env3attack=0.001, env3decay=0.35)
    P("Impact", "Sub Drop", "falling", "The floor goes: a sine drop that falls an octave and keeps falling.",
      sublevel=1.0, suboct=0.9, avoices=1, adetune=1, ampdecay=2.2, cutoff=300, noiselevel=0.0, impact=0.4,
      mm=[("ENV3", "PITCH", -0.12)], env3attack=0.001, env3decay=0.6, hallmix=0.2)
    P("Impact", "Thunderhead", "rolling", "A huge, slowly rolling crack with the hall taking it away.",
      ampdecay=5.0, noiselevel=0.45, noisecolor=0.1, cutoff=900, env2decay=2.5, hallmix=0.6, halldecay=9, hallsize=1.0, impact=0.45)
    P("Impact", "Collapse", "total", "Everything falls at once: wide saws, crushed grit and a closing filter.",
      avoices=14, adetune=18, ampdecay=3.2, cutoff=4200, filtenv=-0.5, env2decay=1.6, gritmix=0.35, gritbits=8, gritrate=2.5, impact=0.55)
    P("Impact", "Rift", "tearing", "A tearing hit: FM sidebands collapse as the sound dies.",
      awave="FM", afm=0.65, afmratio="3", avoices=4, adetune=6, ampdecay=2.4, env2decay=0.8, mm=[("ENV2", "FM AMT", -0.5)], cutoff=3200,
      fold=0.2)
    P("Impact", "Anvil", "ringing", "A bright, hard hammer on steel with a short ring-out.",
      metallevel=0.8, metaldecay=0.6, metaltone=0.7, sublevel=0.4, ampdecay=1.2, noiselevel=0.35, noisecolor=0.7, cutoff=4500, hallmix=0.25)
    P("Impact", "Blackout", "sudden", "A short, total hit: all weight, no air, gone almost at once.",
      ampdecay=0.9, amprelease=0.4, hallmix=0.1, halldecay=1.6, sublevel=0.95, impact=0.7, cutoff=700, noiselevel=0.1)
    P("Impact", "Shockfront", "wide", "A wide pressure wave that opens outward from the centre.",
      avoices=12, adetune=22, aspread=1.0, ampdecay=3.0, noiselevel=0.4, noisecolor=0.45, cutoff=1000, filtenv=0.7, env2decay=1.2, width=1.0,
      ensmix=0.3, hallmix=0.5)
    P("Impact", "Ground Zero", "annihilating", "The loudest thing in the room: a huge sub, a bright crack and a long wash.",
      sublevel=1.0, suboct=0.5, impact=0.8, noiselevel=0.5, noisecolor=0.35, ampdecay=3.5, cutoff=3000, hallmix=0.5, halldecay=8, drive=0.35)
    P("Impact", "Cannon Echo", "booming", "A cannon shot followed by its own long echoes down a canyon.",
      ampdecay=1.3, noiselevel=0.35, dlymix=0.35, dlytime="1/4", dlyfdbk=0.5, hallmix=0.45, halldecay=7, cutoff=1900)
    P("Impact", "Hollow Slam", "empty", "A slam with nothing in it: just the room and the weight.",
      sublevel=0.9, noiselevel=0.05, avoices=2, ampdecay=1.8, hallmix=0.7, halldecay=9, hallsize=1.0, cutoff=800, impact=0.6)
    P("Impact", "Final Blow", "decisive", "One decisive strike with a bell-like ring that outlasts it.",
      metallevel=0.45, metaldecay=0.95, metaltone=0.4, sublevel=0.8, ampdecay=2.6, cutoff=2400, hallmix=0.45, halldecay=7)
    P("Impact", "Tremor Hit", "shaking", "A hit that keeps shaking after it lands: a wobbling sub tail.",
      sublevel=0.9, lfo1rate=7.0, lfo1shape="SINE", ampdecay=3.0, cutoff=600, mm=[("LFO1", "SUB", 0.4), ("LFO1", "AMP", 0.3)])

    # ------------------------------------------------------------------ TEXTURE: sound design beds
    BASE["Texture"] = dict(level=0.8, mode="POLY", voices=4, ampattack=1.0, ampdecay=2.0, ampsustain=0.9, amprelease=3.0, awave="SAW", avoices=6,
                           adetune=20, aspread=0.9, alevel=0.5, sublevel=0.1, noiselevel=0.3, noisecolor=0.5, cutoff=2000, reso=0.3, ensmix=0.3,
                           hallmix=0.4, halldecay=7, drift=0.7, lfo2rate=0.3, evolverate=0.3)
    P("Texture", "Static Rain", "hissing", "Filtered static falling gently over a faint pad.",
      noiselevel=0.7, noisecolor=0.8, alevel=0.2, cutoff=6000, lfo1rate=0.4, lfo1shape="S&H", mm=[("LFO1", "CUTOFF", 0.3)])
    P("Texture", "Glass Dust", "brittle", "Fine glass particles: FM sparkle with a noise grit.",
      awave="FM", afm=0.5, afmratio="7", adetune=30, noiselevel=0.25, noisecolor=0.9, cutoff=7000, gritmix=0.15, gritbits=11, hallmix=0.5)
    P("Texture", "Tar Pit", "sticky", "Thick, slow, sticky: low noise, a closed filter and drifting pitch.",
      noiselevel=0.5, noisecolor=0.1, cutoff=450, reso=0.45, lfo1rate=0.08, mm=[("LFO1", "CUTOFF", 0.4), ("EVOLVE", "PITCH", 0.06)])
    P("Texture", "Insect Ritual", "swarming", "A swarm of clicking, buzzing partials that never settles.",
      awave="PULSE", apw=0.12, avoices=14, adetune=45, aspread=1.0, noiselevel=0.2, noisecolor=0.9, cutoff=4500, lfo1rate=11, lfo1shape="S&H",
      mm=[("LFO1", "CUTOFF", 0.4), ("EVOLVE", "SPREAD", 0.5)])
    P("Texture", "Frozen Wire", "tense", "A single taut wire, held in the air and slowly detuning.",
      avoices=2, adetune=18, alevel=0.4, metallevel=0.7, metaldecay=0.97, metaltone=0.8, cutoff=5500, noiselevel=0.05, hallmix=0.5,
      mm=[("EVOLVE", "A DETUNE", 0.5)])
    P("Texture", "Ghost Machine", "mechanical", "A machine heard through a wall: a pulse, a hum and a ghost.",
      awave="PULSE", avoices=2, adetune=6, noiselevel=0.2, f2mode="FORMANT", f2freq=0.3, f2mix=0.6, cutoff=1400, lfo1rate=3.0, lfo1shape="SQUARE",
      mm=[("LFO1", "FILT2", 0.35)])
    P("Texture", "Radio Grave", "distant", "Dead stations in the dark: crushed noise and a drifting formant.",
      noiselevel=0.6, noisecolor=0.6, alevel=0.1, f2mode="FORMANT", f2freq=0.55, f2res=0.7, f2mix=0.8, gritmix=0.4, gritbits=6, gritrate=6,
      cutoff=5000, lfo2rate=0.2, mm=[("LFO2", "FILT2", 0.4)])
    P("Texture", "Ash Fall", "drifting", "Fine grey ash falling through a vast hall.",
      noiselevel=0.45, noisecolor=0.7, alevel=0.3, cutoff=3500, hallmix=0.6, halldecay=9, hallsize=1.0, lfo1rate=0.2, lfo1shape="S&H")
    P("Texture", "Breathing Wall", "alive", "A wall of tone that breathes in and out on a slow cycle.",
      avoices=10, adetune=25, noiselevel=0.3, cutoff=1200, lfo1rate=0.14, ensmix=0.5, mm=[("LFO1", "AMP", 0.3), ("LFO1", "CUTOFF", 0.3)])
    P("Texture", "Rust Whisper", "quiet", "A whisper of rust: filtered noise barely above silence.",
      noiselevel=0.5, noisecolor=0.65, alevel=0.0, sublevel=0.0, cutoff=2800, reso=0.5, level=0.9, hallmix=0.4)
    P("Texture", "Dead Channel", "empty", "A dead signal: hum, hiss and an occasional dropout.",
      awave="PULSE", apw=0.5, avoices=2, adetune=3, noiselevel=0.4, noisecolor=0.85, cutoff=3000, gritmix=0.5, gritbits=5, gritrate=10,
      lfo1rate=1.3, lfo1shape="S&H", mm=[("LFO1", "AMP", 0.3)])
    P("Texture", "Cold Spectrum", "cold", "Hold a chord and switch SPEC FREEZE on: the spectrum stops and hangs in the air.",
      awave="TABLE", atable=0.7, avoices=8, noiselevel=0.15, cutoff=4500, specmix=0.6, hallmix=0.3,
      mm=[("EVOLVE", "A TABLE", 0.4)])
    P("Texture", "Mirage Tape", "wavering", "A warped tape of an old pad: wobbling pitch and a thin crunch.",
      avoices=6, adetune=24, cutoff=2400, lfo1rate=0.6, lfo1shape="SMOOTH", gritmix=0.15, gritbits=11, drive=0.15,
      mm=[("LFO1", "PITCH", 0.05), ("EVOLVE", "PITCH", 0.04)])
    P("Texture", "Hive", "buzzing", "A hive of slightly detuned, buzzing voices in a stone room.",
      avoices=16, adetune=35, aspread=1.0, cutoff=2600, noiselevel=0.1, ensmix=0.5)
    P("Texture", "Pulse Fog", "murky", "A slow pulse in a thick fog: a wavering tone you hear more than see.",
      awave="PULSE", avoices=4, adetune=9, cutoff=700, lfo1rate=1.8, lfo1shape="TRI", hallmix=0.55, halldecay=8, noiselevel=0.2,
      mm=[("LFO1", "AMP", 0.4)])
    P("Texture", "Tinnitus", "piercing", "A high, thin, steady whine with a faint beating under it.",
      avoices=2, adetune=3, alevel=0.2, metallevel=0.5, metaldecay=0.98, metaltone=0.95, metaloct="+2", noiselevel=0.05, cutoff=9000, hallmix=0.25,
      level=0.7)
    P("Texture", "Crawlspace", "tight", "Close and airless: low noise rubbing against a closed filter.",
      noiselevel=0.5, noisecolor=0.2, avoices=3, adetune=5, cutoff=600, reso=0.55, hallmix=0.05, halldecay=1.2, hallsize=0.2, drive=0.2,
      lfo1rate=0.6, mm=[("LFO1", "RESO", 0.3)])

    # ------------------------------------------------------------------ CHOIR: formant voices
    BASE["Choir"] = dict(level=0.85, mode="POLY", voices=5, ampattack=0.9, ampdecay=2.0, ampsustain=0.9, amprelease=2.5, awave="SAW", avoices=7,
                         adetune=10, aspread=0.8, alevel=0.4, sublevel=0.25, choirlevel=0.8, vowel=0.2, cutoff=3200, reso=0.1, ensmix=0.4,
                         hallmix=0.5, halldecay=8, hallsize=0.9, drift=0.5, lfo1rate=5.0)
    P("Choir", "Ash Voices", "somber", "A low, ashen choir singing one vowel in a long hall.",
      vowel=0.1, choirlevel=0.85, cutoff=2000, hallmix=0.55)
    P("Choir", "Hollow Chant", "monkish", "A hollow, droning chant: open vowels and very little else.",
      vowel=0.35, alevel=0.2, avoices=4, choirlevel=0.9, ampattack=0.5, cutoff=2500)
    P("Choir", "Low Congregation", "crowded", "A crowd of low voices, thick and slightly out of tune.",
      avoices=12, adetune=22, choirshift=-0.4, choirlevel=0.85, vowel=0.15, sublevel=0.4, cutoff=1600, ensmix=0.55)
    P("Choir", "Funeral Light", "mournful", "A slow, mourning chord with the vowel sliding between two colours.",
      vowel=0.2, lfo2rate=0.07, cutoff=2600, mm=[("LFO2", "VOWEL", 0.45)], ampattack=1.6)
    P("Choir", "Vowel Pit", "cavernous", "Vowels dropped into a pit: dark, huge, and echoing back.",
      choirshift=-0.5, vowel=0.5, cutoff=1500, hallmix=0.65, halldecay=9, hallsize=1.0, dlymix=0.2, dlytime="1/2")
    P("Choir", "Ritual Breath", "breathy", "Breath and voice together: noise-shaped vowels moving slowly.",
      noiselevel=0.25, noisecolor=0.7, vowel=0.45, choirlevel=0.7, ampattack=0.7, lfo1rate=0.2, mm=[("LFO1", "VOWEL", 0.3)])
    P("Choir", "Stone Mouths", "rigid", "Statue-like voices: fixed vowels, hard edges and very little movement.",
      awave="PULSE", apw=0.4, vowel=0.7, choirlevel=0.9, drift=0.0, ensmix=0.15, cutoff=3800, drive=0.15)
    P("Choir", "Descent", "falling", "A choir that sinks as it sings: the vowel closes and the filter falls.",
      vowel=0.8, cutoff=4500, filtenv=-0.5, env2decay=3.8, env2sustain=0.1, mm=[("ENV2", "VOWEL", -0.5)], ampattack=0.4)
    P("Choir", "Frozen Hymn", "icy", "A glassy, high hymn with a shimmering ghost above it.",
      vowel=0.6, choirshift=0.4, choirlevel=0.75, abyssmix=0.35, abysspitch="+12", abyssshimmer=0.5, abyssdecay=10, cutoff=5000, alevel=0.2)
    P("Choir", "Basilica", "sacred", "A great stone space: a slow, wide choir swelling into the dome.",
      avoices=10, vowel=0.25, ensmix=0.5, hallmix=0.65, halldecay=9, hallsize=1.0, hallpre=0.3, ampattack=1.9, cutoff=2800)
    P("Choir", "Whisper Choir", "hushed", "A choir at a whisper: mostly breath, a hint of pitch.",
      noiselevel=0.5, noisecolor=0.75, choirlevel=0.5, alevel=0.0, sublevel=0.0, vowel=0.3, cutoff=4000, level=1.0)
    P("Choir", "Dark Lament", "grieving", "A bowed, lamenting line with a tight, tense vibrato.",
      choirshift=-0.2, vowel=0.15, cutoff=1800, lfo1rate=5.4, mm=[("LFO1", "PITCH", 0.04), ("LFO1", "CHOIR", 0.15)], glide=0.1, mode="LEGATO")
    P("Choir", "Cantor", "solo", "A single leading voice with only a little hall behind it.",
      avoices=2, adetune=4, vowel=0.3, choirlevel=0.9, alevel=0.1, sublevel=0.1, hallmix=0.3, ensmix=0.1, ampattack=0.2, cutoff=2800)
    P("Choir", "Veil Chorus", "soft", "A soft curtain of voices, almost the sound of air itself.",
      vowel=0.55, choirshift=0.2, ensmix=0.65, ensdepth=0.8, noiselevel=0.1, noisecolor=0.8, cutoff=3800, hallmix=0.55)
    P("Choir", "Marrow", "bonelike", "A thin, dry, bony chant with the room taken out of it.",
      vowel=0.75, choirshift=0.5, hallmix=0.1, halldecay=1.5, hallsize=0.3, cutoff=4200, alevel=0.15, ensmix=0.15)
    P("Choir", "Solemn Machine", "cold", "An unfeeling choir: stepped, synthetic, folded and unforgiving.",
      awave="PULSE", vowel=0.5, choirlevel=0.8, fold=0.2, gritmix=0.2, gritbits=9, cutoff=3500, lfo1rate=2.0, lfo1shape="SQUARE", drift=0.1,
      mm=[("LFO1", "VOWEL", 0.25)])
    P("Choir", "Ghost Mass", "spectral", "A mass sung from very far off: dim, vast and gently wavering.",
      vowel=0.3, cutoff=1400, hallmix=0.7, halldecay=9, hallsize=1.0, abyssmix=0.25, abyssdecay=9, abyssshimmer=0.35, ampattack=1.4, level=0.95)

    # ------------------------------------------------------------------ ARP: sequenced pulses and runs
    BASE["Arp"] = dict(level=0.85, mode="ARP", voices=4, arprate="1/16", arpdir="UP", arpoct=2, arpgate=0.5, arppattern="ALL", ampattack=0.004, ampdecay=0.3,
                       ampsustain=0.3, amprelease=0.4, awave="SAW", avoices=4, adetune=8, aspread=0.6, sublevel=0.3, cutoff=2200, reso=0.3, filtenv=0.5,
                       env2attack=0.002, env2decay=0.25, env2sustain=0.1, dlymix=0.2, dlytime="1/8D", dlyfdbk=0.4, hallmix=0.3, halldecay=4)
    P("Arp", "Clockwork Dread", "ticking", "A mechanical, clipped arpeggio that goes round and round.",
      arpoct=2, arpgate=0.35, cutoff=2600, reso=0.35)
    P("Arp", "Pulse Engine", "driving", "A driving sixteenth pulse with the filter snapping on every step.",
      awave="PULSE", apw=0.3, arprate="1/16", arpoct=1, arpgate=0.4, cutoff=1400, filtenv=0.7, env2decay=0.15, drive=0.25, ampdecay=0.12, ampsustain=0.0, amprelease=0.1)
    P("Arp", "Rising Tide Arp", "climbing", "An arpeggio that climbs three octaves, then starts again.",
      arpoct=3, arprate="1/8T", arpgate=0.55, ampdecay=0.45, cutoff=3000, hallmix=0.4, halldecay=5)
    P("Arp", "Steel Rain", "bright", "Bright metallic pings falling in a regular rain.",
      awave="FM", afm=0.3, afmratio="5", avoices=2, arpdir="DOWN", arpoct=3, arpgate=0.25, ampdecay=0.25, cutoff=5000, metallevel=0.3,
      metaldecay=0.6, metaltone=0.8, dlymix=0.3)
    P("Arp", "Gallop Black", "galloping", "A galloping pattern in the low register, heavy on the downbeat.",
      arppattern="GALLOP", arprate="1/16", arpoct=1, cutoff=900, sublevel=0.6, drive=0.3, arpgate=0.5, filtenv=0.5)
    P("Arp", "Ticking Vault", "dry", "Dry and close: tight little pulses in a very small room.",
      awave="PULSE", apw=0.2, avoices=2, adetune=3, arpgate=0.2, arprate="1/16", cutoff=3500, hallmix=0.05, dlymix=0.1, ampdecay=0.12)
    P("Arp", "Stutter Dawn", "broken", "A stuttering, syncopated line that only half arrives.",
      arppattern="SYNCOPATE", arpdir="RANDOM", arpoct=2, cutoff=2400, gritmix=0.2, gritbits=9, arpswing=0.3)
    P("Arp", "Machine Heart", "beating", "A steady heartbeat of a pulse, deep and regular, with a metal edge.",
      arppattern="PULSE", arprate="1/8", arpoct=1, sublevel=0.8, cutoff=700, filtenv=0.4, metallevel=0.15, metaldecay=0.5, arpgate=0.6, ampdecay=0.5)
    P("Arp", "Glass Climb", "crystalline", "Crystalline steps going up and up through a bright hall.",
      awave="TABLE", atable=0.7, avoices=2, arpoct=4, arprate="1/16T", arpgate=0.4, cutoff=6000, ampdecay=0.2, ampsustain=0.0, hallmix=0.3, abyssmix=0.1,
      abyssshimmer=0.4)
    P("Arp", "Siren Run", "urgent", "An urgent, alarm-like run that never lets up.",
      awave="PULSE", arpdir="UPDN", arpoct=2, arprate="1/16", arpgate=0.7, cutoff=2800, reso=0.45, glide=0.02, lfo1rate=0.3,
      mm=[("LFO1", "CUTOFF", 0.3)])
    P("Arp", "Ratchet", "clipped", "A fast, clipped ratchet: thirty-second ticks with a hard edge.",
      arprate="1/16T", arpgate=0.25, arpoct=1, cutoff=2000, ampdecay=0.08, ampsustain=0.0, drive=0.25, hallmix=0.1)
    P("Arp", "Dust Sequence", "sparse", "A sparse, dusty sequence: a few notes in a lot of room.",
      arppattern="SPARSE", arprate="1/8", arpoct=2, ampdecay=0.7, cutoff=1800, hallmix=0.5, halldecay=7, noiselevel=0.08, dlymix=0.3)
    P("Arp", "Night Shift", "steady", "A steady overnight pattern: low, patient and slightly sinister.",
      arppattern="OFFBEAT", arprate="1/8", arpoct=1, cutoff=1100, sublevel=0.5, filtenv=0.4, arpgate=0.55, dlymix=0.25)
    P("Arp", "Cold Circuit", "synthetic", "A clean, cold circuit: precise steps with no warmth at all.",
      awave="PULSE", apw=0.5, avoices=1, adetune=1, aspread=0.0, drift=0.0, arprate="1/16", arpoct=2, arpgate=0.45, cutoff=3200, dlymix=0.3,
      dlytime="1/8", hallmix=0.15)
    P("Arp", "Falling Lattice", "cascading", "A latticework that cascades downward through a wide delay.",
      arpdir="DOWN", arpoct=3, arprate="1/8T", arpgate=0.45, cutoff=3500, dlymix=0.4, dlyspread=1.0, dlyfdbk=0.5, hallmix=0.35)
    P("Arp", "Orbit Pulse", "circling", "A pulse that circles: the notes converge on the middle of the held chord.",
      arpdir="CONVERGE", arpoct=2, arprate="1/16", arpgate=0.5, cutoff=2300, ensmix=0.35, lfo1rate=0.2, mm=[("LFO1", "SPREAD", 0.4)])
    P("Arp", "Chain Gang", "heavy", "Heavy, marching steps with a drive that grinds on each beat.",
      arppattern="DRIVE", arprate="1/8", arpoct=1, cutoff=900, drive=0.5, impact=0.3, sublevel=0.7, ampdecay=0.22, ampsustain=0.0, arpgate=0.5, hallmix=0.15)

    # ================================================================== 50 more: 80s dark-synth and film-score additions
    # ------------------------------------------------------------------ DRONE (+4)
    P("Drone", "Reactor Sleep", "humming", "A reactor idling in the dark: a fat saw stack under a narrow band that slowly sweeps.",
      avoices=12, adetune=9, sublevel=0.7, cutoff=620, reso=0.3, f2mode="FORMANT", f2freq=0.3, f2mix=0.4, lfo1rate=0.07, lfo1shape="SMOOTH",
      mm=[("LFO1", "FILT2", 0.5), ("LFO1", "CUTOFF", 0.2)])
    P("Drone", "Crypt Pedal", "funereal", "An organ-like table drone on one low note, with a faint choir and a long stone tail.",
      awave="TABLE", atable=0.1, avoices=5, adetune=5, choirlevel=0.22, vowel=0.1, sublevel=0.8, suboct=0.2, cutoff=900, hallmix=0.55, halldecay=9, hallsize=1.0)
    P("Drone", "Cinder Floor", "smouldering", "A bed of hot ash: sub weight, coarse grit and a pulse that slowly burns down.",
      awave="PULSE", apw=0.45, avoices=7, adetune=13, sublevel=0.85, gritmix=0.25, gritbits=9, gritrate=3.5, cutoff=480, reso=0.25, lfo2rate=0.06,
      mm=[("LFO2", "PULSE W", 0.5)])
    P("Drone", "Hollow Siren", "wailing", "A far-off siren slowed to a drone: a gliding pulse pair that rises and falls without end.",
      awave="PULSE", apw=0.3, avoices=4, adetune=14, blevel=0.6, bwave="PULSE", bvoices=3, btune=0.5, cutoff=1500, sublevel=0.3, lfo1rate=0.1, lfo1shape="TRI",
      mm=[("LFO1", "PITCH", 0.1), ("LFO1", "CUTOFF", 0.3)])

    # ------------------------------------------------------------------ BASS (+3)
    P("Bass", "Subway Rumble", "rolling", "A rumbling low pulse with a noise wash, like a train under the street.",
      avoices=6, adetune=8, sublevel=0.8, noiselevel=0.2, noisecolor=0.08, cutoff=360, reso=0.3, lfo1rate=3.2, lfo1shape="SINE", ampattack=0.015,
      mm=[("LFO1", "AMP", 0.25), ("LFO1", "CUTOFF", 0.3)])
    P("Bass", "Dead Zone", "hollow", "A cold, hollow pulse bass with all the warmth removed and a sharp, short filter snap.",
      awave="PULSE", apw=0.22, avoices=3, adetune=4, sublevel=0.7, cutoff=520, reso=0.4, filtenv=0.65, env2decay=0.18, ampdecay=0.3, ampsustain=0.4, hallmix=0.0)
    P("Bass", "Iron Lung", "wheezing", "A heaving, breathing bass: the filter and level pump together on every held note.",
      avoices=7, adetune=10, sublevel=0.7, cutoff=450, reso=0.45, lfo1rate=1.6, lfo1shape="TRI", drive=0.3, ampsustain=0.95,
      mm=[("LFO1", "CUTOFF", 0.45), ("LFO1", "AMP", 0.2)])

    # ------------------------------------------------------------------ PAD (+3)
    P("Pad", "Cold Harbor", "grey", "A wide grey pad with a faint foghorn rolling through the filter.",
      cutoff=1100, avoices=11, adetune=15, ampattack=2.0, lfo1rate=0.09, lfo1shape="SMOOTH", hallmix=0.5, noiselevel=0.04, noisecolor=0.3,
      mm=[("LFO1", "CUTOFF", 0.35), ("LFO1", "A DETUNE", 0.2)])
    P("Pad", "Chromium Fog", "metallic", "A bright metallic haze: FM sidebands diffused by the hall and a cold ensemble.",
      awave="FM", afm=0.3, afmratio="3", adetune=10, cutoff=3800, ensmix=0.55, ensdepth=0.8, hallmix=0.55, halldecay=8, sublevel=0.1, metallevel=0.1, metaldecay=0.9)
    P("Pad", "Quiet Orbit", "slow", "A very slow, wide pad that circles through the room while the filter barely moves.",
      avoices=9, adetune=12, cutoff=1600, ensmix=0.5, ensrate=0.1, ampattack=2.6, amprelease=4.5, width=1.0, lfo1rate=0.05, mm=[("LFO1", "SPREAD", 0.5)])

    # ------------------------------------------------------------------ LEAD (+3)
    P("Lead", "Evil Saw", "wicked", "A detuned, snarling saw lead stab with a hard filter bite and a short, dark hall.",
      avoices=9, adetune=17, aspread=0.8, cutoff=1500, reso=0.35, filtenv=0.75, env2decay=0.25, ampdecay=0.35, ampsustain=0.6, drive=0.4, hallmix=0.15, dlymix=0.0)
    P("Lead", "Tyrant Stab", "commanding", "A heavy, brassy stab of table and saw voices: short, proud and a little cruel.",
      awave="TABLE", atable=0.55, blevel=0.5, bwave="PULSE", bvoices=4, bdetune=10, btune=-0.5, mode="LEGATO", glide=0.1, cutoff=1050, filtenv=0.5, env2attack=0.12, env2decay=0.7, ampattack=0.07, ampdecay=1.0, ampsustain=0.7, amprelease=0.5, hallmix=0.4, halldecay=6, dlymix=0.2, dlytime="1/4", impact=0.2)
    P("Lead", "Neon Dagger", "slashing", "A thin, bright slicing pulse lead with a fast vibrato and a bit of grit at the edge.",
      awave="PULSE", apw=0.25, avoices=3, adetune=7, cutoff=6200, reso=0.3, gritmix=0.12, gritbits=11, lfo1rate=6.5, lfo1shape="SINE", dlymix=0.08,
      mm=[("LFO1", "PITCH", 0.04)])

    # ------------------------------------------------------------------ IMPACT (+3)
    P("Impact", "Overpass Boom", "echoing", "A big concrete boom that bounces away under a bridge.",
      awave="PULSE", apw=0.3, avoices=4, ampdecay=3.2, noiselevel=0.25, cutoff=700, sublevel=1.0, suboct=0.6, dlymix=0.2, dlytime="1/2", dlyfdbk=0.6, hallmix=0.3, halldecay=6, impact=0.7)
    P("Impact", "Steel Gong", "shimmering", "A struck, slowly blooming sheet of metal, huge in the hall.",
      metallevel=0.85, metaldecay=0.97, metaltone=0.55, metaloct="-1", sublevel=0.5, ampdecay=3.4, noiselevel=0.15, noisecolor=0.6, cutoff=3500, hallmix=0.55, halldecay=9)
    P("Impact", "Rubble Hit", "crushed", "A hit smashed into gravel: crushed noise and a folded sub that gives out in pieces.",
      ampdecay=1.6, noiselevel=0.55, noisecolor=0.2, gritmix=0.55, gritbits=5, gritrate=5, fold=0.3, drive=0.4, cutoff=1800, hallmix=0.25, impact=0.6)

    # ------------------------------------------------------------------ TEXTURE (+3)
    P("Texture", "Dystopian Neon", "buzzing", "A flickering neon sign heard from the street: a buzzing pulse, hiss and slow dropouts.",
      awave="PULSE", apw=0.18, avoices=4, adetune=20, noiselevel=0.3, noisecolor=0.85, cutoff=5200, lfo1rate=7.5, lfo1shape="S&H", lfo2rate=0.25,
      mm=[("LFO1", "AMP", 0.15), ("LFO2", "CUTOFF", 0.35)])
    P("Texture", "Spectral Smear", "smeared", "Held chords smeared into a spectral cloud that drifts and never repeats; an extreme setting.",
      awave="TABLE", atable=0.8, avoices=8, adetune=35, noiselevel=0.2, cutoff=6000, specmix=0.85, hallmix=0.5, evolverate=0.6,
      mm=[("EVOLVE", "A TABLE", 0.6), ("EVOLVE", "CUTOFF", 0.3)])
    P("Texture", "Glitch Cathedral", "fractured", "A cathedral that stutters: crushed voices and a sample-and-hold ripple through the hall.",
      avoices=8, adetune=18, gritmix=0.45, gritbits=6, gritrate=7, choirlevel=0.4, vowel=0.35, cutoff=3500, lfo1rate=9.0, lfo1shape="S&H",
      hallmix=0.65, halldecay=9, hallsize=1.0, mm=[("LFO1", "VOWEL", 0.4), ("LFO1", "CUTOFF", 0.2)])

    # ------------------------------------------------------------------ CHOIR (+2)
    P("Choir", "Abyssal Choir", "bottomless", "A choir sunk an octave and a half down, fed into the Abyss until the voices turn to water.",
      choirshift=-0.7, vowel=0.5, choirlevel=0.9, sublevel=0.4, noiselevel=0.12, noisecolor=0.3, cutoff=800, abyssmix=0.55, abysspitch="-12", abyssdecay=12, hallmix=0.45, ampattack=2.0, awave="PULSE", apw=0.4)
    P("Choir", "Abyss Mass", "monumental", "Huge, slow voices rising from far below, the shimmer climbing above them.",
      avoices=12, adetune=14, choirshift=-0.3, vowel=0.35, choirlevel=0.8, cutoff=2200, abyssmix=0.4, abysspitch="+12", abyssshimmer=0.6, abyssdecay=12,
      hallmix=0.6, halldecay=9, hallsize=1.0, ampattack=2.2)

    # ------------------------------------------------------------------ ARP (+3)
    P("Arp", "Dead Reckoning", "navigating", "A steady, cold sixteenth line that goes up and down through three octaves.",
      awave="PULSE", apw=0.35, avoices=2, adetune=4, arpdir="UPDN", arpoct=3, arprate="1/16", arpgate=0.4, cutoff=2600, reso=0.35, dlymix=0.25, dlytime="1/8")
    P("Arp", "Pale Oscillator", "wavering", "A pale triplet pattern with slow pulse-width drift and a thin echo.",
      awave="PULSE", apw=0.4, arprate="1/8T", arpoct=2, arpgate=0.5, cutoff=3200, lfo2rate=0.2, mm=[("LFO2", "PULSE W", 0.5)], dlymix=0.3, dlytime="1/8D", hallmix=0.35)
    P("Arp", "Flicker Gate", "stuttering", "A heavily gated, random-order flicker like a failing lamp.",
      arpdir="RANDOM", arpoct=2, arprate="1/32", arpgate=0.25, cutoff=4200, reso=0.4, gritmix=0.15, gritbits=10, ampdecay=0.1, ampsustain=0.0, hallmix=0.2)

    # ------------------------------------------------------------------ PULSE: relentless sequenced basses and arps (new category)
    BASE["Pulse"] = dict(level=0.85, mode="ARP", voices=4, arprate="1/16", arpdir="UP", arpoct=1, arpgate=0.45, arppattern="ALL", ampattack=0.003,
                         ampdecay=0.25, ampsustain=0.0, amprelease=0.15, awave="SAW", avoices=5, adetune=8, aspread=0.5, sublevel=0.7, suboct=0.2,
                         cutoff=700, reso=0.3, filtenv=0.55, env2attack=0.002, env2decay=0.16, env2sustain=0.0, drive=0.2, hallmix=0.12, halldecay=3.0,
                         dlymix=0.12, dlytime="1/8D", dlyfdbk=0.3, drift=0.25)
    P("Pulse", "Chase Scene", "frantic", "A relentless sixteenth saw bass that never lets up, filter snapping on each step.",
      arprate="1/16", arpdir="UP", cutoff=800, filtenv=0.7)
    P("Pulse", "Neon Gridlock", "locked", "A tight, clipped eighth-note pulse with a bright edge, stuck in place.",
      awave="PULSE", apw=0.3, arprate="1/8", arpgate=0.3, cutoff=1300, filtenv=0.6, env2decay=0.12, ampdecay=0.12, drive=0.3)
    P("Pulse", "Subway Run", "rushing", "A low, galloping run with the sub on every step and a noise whisper behind it.",
      arppattern="GALLOP", sublevel=0.85, noiselevel=0.1, noisecolor=0.2, cutoff=600, arpgate=0.5)
    P("Pulse", "Red Line", "urgent", "An urgent alternating up-and-down pulse, hot with drive and resonance.",
      awave="PULSE", apw=0.2, avoices=3, arpdir="UPDN", arprate="1/8T", arpgate=0.8, cutoff=1900, reso=0.6, drive=0.45, filtdrive=0.35, sublevel=0.3, filtenv=0.4, ampdecay=0.3, lfo1rate=0.4, mm=[("LFO1", "CUTOFF", 0.3)])
    P("Pulse", "Overnight Freight", "heavy", "A slow, ponderous quarter-note thump with an enormous sub and a long hall.",
      arprate="1/4", arpgate=0.7, sublevel=0.95, suboct=0.4, cutoff=420, ampdecay=0.6, env2decay=0.4, hallmix=0.3, halldecay=5, impact=0.4)
    P("Pulse", "Cold Reactor", "mechanical", "A cold, dry two-bank pulse that ticks over like a machine at rest.",
      awave="PULSE", apw=0.5, blevel=0.7, bwave="SAW", bvoices=3, btune=-0.5, arprate="1/16", arpgate=0.3, cutoff=1500, hallmix=0.03, dlymix=0.0)
    P("Pulse", "Drive Time", "cruising", "A steady offbeat pulse with a warm sub, made for a late-night drive.",
      arppattern="OFFBEAT", arprate="1/8", cutoff=950, filtenv=0.5, arpgate=0.6, ensmix=0.25, dlymix=0.25, dlytime="1/8D")
    P("Pulse", "Concrete Heartbeat", "throbbing", "A slow double-beat heart in the walls: a pulse pattern, deep and dry.",
      arppattern="PULSE", arprate="1/8", sublevel=0.95, cutoff=380, ampdecay=0.5, arpgate=0.5, filtenv=0.3, hallmix=0.05, avoices=3)
    P("Pulse", "Slow Burn Pulse", "smouldering", "A sluggish syncopated pulse that smoulders: long gates, open filter, deep room.",
      arppattern="SYNCOPATE", arprate="1/8", arpgate=0.8, cutoff=1100, filtenv=0.45, ampdecay=0.5, hallmix=0.35, halldecay=6, dlymix=0.2)
    P("Pulse", "Tower Block", "stacked", "Stacked octaves climbing a tower: a three-octave sixteenth run with a hard edge.",
      arpoct=3, arprate="1/16", cutoff=1700, filtenv=0.6, awave="PULSE", apw=0.35, drive=0.3, arpgate=0.4)
    P("Pulse", "Checkpoint", "stern", "A strict, mid-tempo pulse of FM metal over a dry sub, one note at a time.",
      awave="FM", afm=0.3, afmratio="2", avoices=2, adetune=3, arprate="1/8", arpgate=0.35, cutoff=1800, hallmix=0.08, dlymix=0.0)
    P("Pulse", "Rain Chase", "wet", "A fast pulse through a wet room: crisp steps with the echoes washing over each other.",
      arprate="1/16", arpdir="DOWN", arpoct=2, cutoff=1900, filtenv=0.55, dlymix=0.4, dlytime="1/8D", dlyfdbk=0.5, dlyspread=0.9, hallmix=0.4, halldecay=5)
    P("Pulse", "Black Chrome", "polished", "A glossy, driven sixteenth line, black and shiny and cutting.",
      awave="TABLE", atable=0.45, arprate="1/16", arpoct=2, cutoff=2400, reso=0.35, drive=0.35, fold=0.1, arpgate=0.4, sublevel=0.5)
    P("Pulse", "Last Exit", "falling", "A descending, ever-repeating bass run that drops toward the floor at the end of each loop.",
      arpdir="DOWN", arpoct=2, arprate="1/8T", arpgate=0.6, cutoff=700, sublevel=0.85, ampdecay=0.35, filtenv=0.45, hallmix=0.2)

    # ------------------------------------------------------------------ NOIR: 80s dark-synth film-score colours (new category)
    BASE["Noir"] = dict(level=0.8, mode="POLY", voices=5, ampattack=1.0, ampdecay=2.0, ampsustain=0.9, amprelease=2.5, awave="SAW", avoices=8,
                        adetune=12, aspread=0.85, sublevel=0.2, cutoff=1800, reso=0.15, filtenv=0.25, env2attack=1.2, env2decay=3.0, env2sustain=0.45,
                        ensmix=0.4, ensdepth=0.6, hallmix=0.4, halldecay=6, hallsize=0.8, drift=0.4, width=0.8)
    P("Noir", "Wet Pavement", "reflective", "A slow minor-feeling pad, dark and shiny like a street after rain, with a long soft hall.",
      avoices=10, adetune=13, cutoff=1400, ampattack=1.5, ensmix=0.5, hallmix=0.5, halldecay=7, lfo1rate=0.1, mm=[("LFO1", "CUTOFF", 0.25)])
    P("Noir", "Rain City", "cold", "A cold, glassy bed with a hiss of rain, lit from far above.",
      awave="TABLE", atable=0.6, avoices=7, cutoff=4200, noiselevel=0.12, noisecolor=0.8, hallmix=0.55, abyssmix=0.15, abyssshimmer=0.4, sublevel=0.05)
    P("Noir", "Cold Neon Lead", "lonely", "A lonely, singing mono lead with slow vibrato and a long, patient sustain.",
      mode="LEGATO", glide=0.12, avoices=4, adetune=7, cutoff=2900, reso=0.2, ampattack=0.04, ampdecay=1.0, ampsustain=0.9, amprelease=0.9, lfo1rate=5.0,
      lfo1shape="SINE", hallmix=0.35, dlymix=0.0, mm=[("LFO1", "PITCH", 0.05), ("MOD WHL", "PITCH", 0.05)], env2attack=0.1)
    P("Noir", "Lonely Horn", "distant", "A single distant horn call, soft at the front and rounded, sinking into the hall.",
      mode="MONO", glide=0.08, awave="TABLE", atable=0.2, avoices=3, adetune=4, cutoff=1300, filtenv=0.55, env2attack=0.35, env2decay=1.2,
      ampattack=0.3, ampdecay=1.2, ampsustain=0.7, amprelease=1.8, hallmix=0.55, halldecay=7)
    P("Noir", "Siren Hotel", "swelling", "A huge brass-like swell with a wide, detuned bloom, for the moment the lights go out.",
      avoices=14, adetune=16, blevel=0.7, bvoices=8, bdetune=11, btune=0.2, cutoff=1000, filtenv=0.8, env2attack=2.5, env2decay=2.5, env2sustain=0.7,
      ampattack=1.8, amprelease=2.5, reso=0.2, drive=0.2, hallmix=0.45)
    P("Noir", "Dead Mall", "abandoned", "Muzak after closing: a faded table pad with the ensemble worn thin and the top end gone.",
      awave="TABLE", atable=0.35, avoices=6, adetune=9, cutoff=1500, ensmix=0.65, ensdepth=0.7, ensrate=0.25, gritmix=0.1, gritbits=12, dark=0.3, hallmix=0.4)
    P("Noir", "Last Tram", "melancholy", "A warm minor wash that opens slowly and then closes, as if passing under lamplight.",
      cutoff=900, filtenv=0.7, env2attack=3.0, env2decay=4.0, env2sustain=0.35, ampattack=2.0, blevel=0.6, bvoices=7, bdetune=13, hallmix=0.5, ensmix=0.5)
    P("Noir", "Glass Elevator", "rising", "A glassy, rising pad of bright table tones with a shimmer above and a slow lift.",
      awave="TABLE", atable=0.5, avoices=7, adetune=8, cutoff=3000, filtenv=0.5, env2attack=3.5, env2decay=3.0, env2sustain=0.7, ampattack=1.6,
      abyssmix=0.3, abysspitch="+12", abyssshimmer=0.55, abyssdecay=9, mm=[("EVOLVE", "A TABLE", 0.3)])
    P("Noir", "Night Bus", "steady", "A smooth, warm glide lead that rolls between notes, with a soft pulse tone and little else.",
      mode="LEGATO", glide=0.3, awave="PULSE", apw=0.4, avoices=3, adetune=6, cutoff=2200, reso=0.3, ampattack=0.05, ampdecay=1.0, ampsustain=0.85,
      amprelease=0.7, filtenv=0.3, env2attack=0.05, hallmix=0.3, dlymix=0.15, dlytime="1/4")
    P("Noir", "Tension Rise", "building", "A riser: the pitch, filter and noise all climb over seven seconds while you hold the note.",
      noiselevel=0.3, noisecolor=0.6, cutoff=300, reso=0.35, filtenv=0.95, env2attack=7.0, env2decay=3.0, env2sustain=1.0, ampattack=4.0, hallmix=0.4,
      mm=[("ENV2", "PITCH", 0.2), ("ENV2", "DRIVE", 0.3)], env3attack=7.0, env3decay=3.0, env3sustain=1.0)
    P("Noir", "Long Fall", "sinking", "A descending fall: bright and loud at the front, sinking in pitch and in filter for several seconds.",
      ampattack=0.01, ampdecay=6.0, ampsustain=0.2, amprelease=3.5, cutoff=5000, filtenv=-0.7, env2attack=0.01, env2decay=6.0, env2sustain=0.0,
      mm=[("ENV3", "PITCH", -0.15)], env3attack=0.01, env3decay=5.0, env3sustain=0.0, hallmix=0.45)
    P("Noir", "Rooftop Signal", "faint", "A faint repeating tone across the city: a pale pulse with a slow, hollow delay.",
      awave="PULSE", apw=0.3, avoices=2, adetune=4, cutoff=2600, ampattack=0.4, ampdecay=1.5, ampsustain=0.6, amprelease=2.0, dlymix=0.45, dlytime="1/4D",
      dlyfdbk=0.55, dlyspread=0.8, hallmix=0.5, halldecay=8)

    # ================================================================== 100 more (185 -> 285): the whole engine, macro-ready
    # Every preset below goes through N(), which also checks that the five macros have something musical to act on:
    #   MASS   raises B Level, so the B bank is chosen on purpose (wave, octave, tuning or voices) even where it starts silent;
    #   MOTION speeds and deepens LFO 1, LFO 2 and Evolve, so at least one of them is routed in the matrix;
    #   DEPTH  raises the delay and the Abyss, so the delay time and the Abyss pitch are chosen per preset;
    #   DARK and HEAT act on the filter and the drive stage, which every preset has.
    NEW = {}

    def N(cat, name, character, why, mm=(), xp=None, **kw):
        NEW[name] = (kw, list(mm))
        P(cat, name, character, why, mm=mm, xp=xp, **kw)

    # ------------------------------------------------------------------ DRONE (+12)
    N("Drone", "Abyssal Engine", "colossal", "Latched (DRONE mode): sixteen saws an octave down over a pulse bank two octaves down, fed to the sub-harmonic Impact; the drive heaves on a slow LFO.",
      mode="DRONE", avoices=16, adetune=16, aoct=-1, blevel=0.55, bwave="PULSE", boct=-2, bvoices=4, bdetune=6, bpw=0.4, sublevel=0.75, suboct=0.5,
      cutoff=340, reso=0.25, filtdrive=0.35, drive=0.3, impact=0.55, lfo1rate=0.05, lfo1shape="SMOOTH", hallmix=0.3, halldecay=8, dlytime="1/2",
      abysspitch=-12, abyssdecay=10, mm=[("LFO1", "DRIVE", 0.35), ("LFO1", "CUTOFF", 0.15), ("EVOLVE", "B LEVEL", 0.3), ("MOD WHL", "SUB", 0.3)])
    N("Drone", "Glacier Organ", "frozen", "Two wavetable banks an octave apart behind a 12 dB filter; the tables creep, and the Abyss answers a fifth above.",
      awave="TABLE", atable=0.22, avoices=6, adetune=5, bwave="TABLE", btable=0.7, boct=1, bvoices=4, blevel=0.45, filtmode="LP12", cutoff=1600,
      sublevel=0.55, abyssmix=0.3, abysspitch=7, abyssshimmer=0.45, abyssdecay=11, ensmix=0.25, hallmix=0.45, halldecay=9, hallsize=0.95,
      lfo2rate=0.05, dlytime="1/2", mm=[("EVOLVE", "A TABLE", 0.5), ("LFO2", "B LEVEL", 0.3), ("KEY", "CUTOFF", 0.2)])
    N("Drone", "Buried Transformer", "humming", "Mains hum under concrete: a band-passed pulse an octave down, a half-ratio FM growl and a slow beat in the level.",
      level=0.9, filtmode="BP", cutoff=170, reso=0.45, awave="PULSE", apw=0.5, avoices=3, adetune=3, aoct=-1, bwave="FM", bfm=0.5, bfmratio="0.5",
      blevel=0.4, bvoices=2, sublevel=0.9, noiselevel=0.25, noisecolor=0.1, gritmix=0.2, gritbits=10, gritrate=2, lfo1rate=0.9, lfo1shape="SINE",
      lfo2rate=0.07, hallmix=0.15, halldecay=2.5, hallsize=0.4, ensmix=0.1, drift=0.2, dlytime="1/4", abysspitch=-12,
      mm=[("LFO1", "AMP", 0.12), ("EVOLVE", "CUTOFF", 0.12), ("LFO2", "PULSE W", 0.3)])
    N("Drone", "Tungsten Monks", "ritual", "A low choir and a struck-metal resonance an octave down through a tuned comb; the left hand opens the vowel.",
      choirlevel=0.6, vowel=0.1, choirshift=-0.6, metallevel=0.45, metaldecay=0.97, metaltone=0.3, metaloct=-1, avoices=5, adetune=7, alevel=0.5,
      bwave="SAW", boct=-1, blevel=0.3, f2mode="COMB", f2freq=0.3, f2res=0.6, f2mix=0.35, sublevel=0.5, cutoff=1100, lfo2rate=0.06,
      hallmix=0.5, halldecay=9, dlytime="1/4D", abysspitch=-12, mm=[("LFO2", "VOWEL", 0.35), ("EVOLVE", "FILT2", 0.15)],
      xp={11: ("HAND L", "VOWEL", 0.5)})
    N("Drone", "Fault Line Hum", "grinding", "Two pulse banks a semitone apart grinding against each other over a stacked sub; no ensemble, almost no room.",
      awave="PULSE", apw=0.5, avoices=2, adetune=2, aspread=0.4, bwave="PULSE", btune=1, bvoices=2, bdetune=2, blevel=0.8, bpw=0.45, sublevel=0.85,
      suboct=0.6, filtmode="LP12", cutoff=500, reso=0.15, impact=0.3, lfo1rate=0.11, lfo2rate=0.04, lfo2shape="TRI", hallmix=0.2, halldecay=4,
      ensmix=0.0, drift=0.15, dlytime="1/2", abysspitch=-12, mm=[("LFO2", "PULSE W", 0.35), ("EVOLVE", "B DETUNE", 0.3), ("LFO1", "SUB", 0.2)])
    N("Drone", "Red Shift Slab", "reddening", "Half-ratio FM that takes twenty seconds to grow its sidebands and its fold: hold it and it slowly turns red.",
      awave="FM", afm=0.15, afmratio="0.5", avoices=4, adetune=5, bwave="FM", bfmratio="1.5", bfm=0.3, blevel=0.4, boct=-1, bvoices=3,
      env3attack=20, env3decay=10, env3sustain=0.6, fold=0.05, cutoff=1500, reso=0.2, sublevel=0.6, lfo2rate=0.05, hallmix=0.4, abyssmix=0.15,
      abysspitch=5, dlytime="1/4D", mm=[("ENV3", "FM AMT", 0.5), ("ENV3", "FOLD", 0.3), ("LFO2", "SPREAD", 0.3), ("EVOLVE", "B LEVEL", 0.25)])
    N("Drone", "Monsoon Turbine", "chopping", "Rotor blades in heavy rain: a key-synced ramp LFO chops the level and the filter of two saw banks and a noise bed.",
      avoices=9, adetune=20, bwave="SAW", boct=-1, bvoices=5, blevel=0.5, bdetune=15, noiselevel=0.3, noisecolor=0.25, lfo1rate=7, lfo1shape="SAW",
      lfo1sync="KEY", cutoff=800, reso=0.3, sublevel=0.6, hallmix=0.3, ensmix=0.2, dlymix=0.15, dlytime="1/8T", abysspitch=-12,
      mm=[("LFO1", "AMP", 0.45), ("LFO1", "CUTOFF", 0.2), ("EVOLVE", "NOISE", 0.3)])
    N("Drone", "Salt Mine Echo", "dripping", "A plain low tone through a sweeping notch; a slow sample-and-hold nudges the level and every nudge echoes down the gallery.",
      awave="TABLE", atable=0.05, avoices=2, adetune=3, aspread=0.6, filtmode="NOTCH", cutoff=600, reso=0.5, bwave="TABLE", btable=0.5, boct=1,
      blevel=0.25, bvoices=2, sublevel=0.6, dlymix=0.4, dlytime="1/2", dlyfdbk=0.55, dlytone=0.35, dlyspread=1.0, hallmix=0.2, halldecay=5,
      ensmix=0.1, lfo1rate=0.13, lfo1shape="SINE", lfo2rate=0.35, lfo2shape="S&H", abyssmix=0.1, abysspitch=7,
      mm=[("LFO1", "CUTOFF", 0.3), ("LFO2", "AMP", 0.35)])
    N("Drone", "Hangar Flange", "jetlike", "A saw wall through a resonant comb that a very slow triangle sweeps: a jet idling at the far end of a hangar.",
      avoices=14, adetune=10, bwave="SAW", boct=1, bvoices=6, blevel=0.3, f2mode="COMB", f2freq=0.6, f2res=0.85, f2mix=0.6, lfo1rate=0.04,
      lfo1shape="TRI", noiselevel=0.15, noisecolor=0.5, cutoff=2400, sublevel=0.55, ensmix=0.2, hallmix=0.35, dlytime="1/4", abysspitch=12,
      mm=[("LFO1", "FILT2", 0.25), ("EVOLVE", "SPREAD", 0.3)])
    N("Drone", "Drowned Radio", "garbled", "A station under water: a crushed saw and hiss through a formant that a sample-and-hold keeps retuning, on a sub floor.",
      noiselevel=0.3, noisecolor=0.75, avoices=4, adetune=9, alevel=0.5, bwave="PULSE", boct=1, bpw=0.2, blevel=0.2, bvoices=2, f2mode="FORMANT",
      f2freq=0.5, f2res=0.7, f2mix=0.7, gritmix=0.45, gritbits=5, gritrate=8, lfo1rate=1.7, lfo1shape="S&H", lfo2rate=0.08, cutoff=1800,
      sublevel=0.8, hallmix=0.3, dlymix=0.15, dlytime="1/8D", abysspitch=5,
      mm=[("LFO1", "FILT2", 0.4), ("LFO2", "GRIT", 0.3), ("EVOLVE", "NOISE", 0.25)])
    N("Drone", "Gravity Well", "sinking", "The pitch never quite holds: Evolve drags it down, the sub is stacked to the floor and the Abyss feeds back an octave below.",
      avoices=8, adetune=12, bwave="SAW", boct=-1, bvoices=6, bdetune=18, blevel=0.5, sublevel=0.95, suboct=1.0, cutoff=420, reso=0.2, impact=0.4,
      lfo1rate=0.08, lfo2rate=0.03, lfo2shape="TRI", abyssmix=0.45, abysspitch=-12, abyssdecay=12, abyssshimmer=0.5, hallmix=0.3, dlytime="1/2",
      mm=[("EVOLVE", "PITCH", -0.05), ("LFO2", "B DETUNE", 0.4), ("LFO1", "CUTOFF", 0.2)])
    N("Drone", "Furnace Hymn", "searing", "A choir inside a furnace: voices and saws driven hard into a ladder that whistles as a slow LFO leans on the resonance.",
      choirlevel=0.45, vowel=0.3, choirshift=-0.3, avoices=10, adetune=11, bwave="TABLE", btable=0.4, bvoices=4, blevel=0.3, cutoff=900, reso=0.55,
      filtdrive=0.5, drive=0.5, fold=0.1, heat=0.25, lfo1rate=0.09, lfo1shape="SMOOTH", lfo2rate=0.05, sublevel=0.5, hallmix=0.4, halldecay=8,
      dlytime="1/4D", abysspitch=7, abyssmix=0.1, mm=[("LFO1", "RESO", 0.3), ("LFO2", "VOWEL", 0.3), ("EVOLVE", "DRIVE", 0.2)])

    # ------------------------------------------------------------------ BASS (+12)
    N("Bass", "Twin Engine Growl", "snarling", "Two seven-voice saw banks a third of a semitone apart, beating under a slowly moving ladder; the wheel opens it.",
      mode="LEGATO", glide=0.08, avoices=7, adetune=18, aspread=0.7, bwave="SAW", bvoices=7, bdetune=22, btune=-0.3, blevel=0.8, bspread=0.8,
      cutoff=620, reso=0.3, filtenv=0.25, lfo2rate=0.35, lfo2shape="SINE", drive=0.3, filtdrive=0.3, sublevel=0.5, ampsustain=0.95, dlytime="1/8",
      abysspitch=-12, mm=[("LFO2", "CUTOFF", 0.22), ("LFO2", "B DETUNE", 0.3), ("MOD WHL", "CUTOFF", 0.4)])
    N("Bass", "Molten Girder", "clangorous", "Half-ratio FM steel: the envelope and the velocity throw sidebands at the front of each note, then it cools to a sine.",
      awave="FM", afmratio="0.5", afm=0.25, avoices=2, adetune=4, bwave="FM", bfmratio=2, bfm=0.3, boct=-1, blevel=0.35, bvoices=2, cutoff=1400,
      filtenv=0.3, env2decay=0.5, drive=0.45, sublevel=0.7, dlytime="1/8D", abysspitch=-12,
      mm=[("ENV2", "FM AMT", 0.4), ("VELOCITY", "FM AMT", 0.3), ("EVOLVE", "FM AMT", 0.15)])
    N("Bass", "Quarry Saw Wall", "brutal", "Sixteen saws forty cents wide over a pulse bank an octave down, driven; MASS is already leaning on it.",
      avoices=16, adetune=42, aspread=1.0, bwave="PULSE", boct=-1, bvoices=6, bdetune=20, blevel=0.6, bpw=0.5, cutoff=950, reso=0.15, filtenv=0.35,
      env2decay=0.9, env2sustain=0.5, drive=0.5, mass=0.3, sublevel=0.7, ensmix=0.2, hallmix=0.15, lfo2rate=0.5, ampsustain=0.9, dlytime="1/8",
      abysspitch=-12, mm=[("LFO2", "PULSE W", 0.3), ("VELOCITY", "CUTOFF", 0.25)])
    N("Bass", "Mandible Bass", "talking", "A bass with a jaw: the formant choir an octave down says a vowel on every note, and the wheel holds the mouth open.",
      choirlevel=0.7, vowel=0.15, choirshift=-0.5, alevel=0.5, avoices=3, adetune=6, bwave="PULSE", boct=-1, blevel=0.3, bvoices=2, env2attack=0.12,
      env2decay=0.35, env2sustain=0.3, lfo1rate=2.5, lfo1shape="SMOOTH", cutoff=1500, filtenv=0.2, drive=0.35, sublevel=0.7, dlytime="1/8",
      abysspitch=-12, mm=[("ENV2", "VOWEL", 0.6), ("LFO1", "VOWEL", 0.2), ("MOD WHL", "VOWEL", 0.4)])
    N("Bass", "Comb Serpent", "hissing", "A pulse bass through a resonant comb that the third envelope drags downward on each note: a pitched, hollow slither.",
      mode="LEGATO", glide=0.15, awave="PULSE", apw=0.3, avoices=4, adetune=9, bwave="SAW", boct=1, blevel=0.2, bvoices=3, f2mode="COMB", f2freq=0.35,
      f2res=0.8, f2mix=0.65, env3attack=0.01, env3decay=0.7, env3sustain=0.2, lfo1rate=0.8, cutoff=1100, reso=0.25, sublevel=0.65, drive=0.2,
      dlytime="1/8T", abysspitch=5, mm=[("ENV3", "FILT2", 0.35), ("LFO1", "FILT2", 0.1)])
    N("Bass", "Bedrock Sine", "subsonic", "Almost only fundamentals: one sine-like table voice on a sub stacked an octave lower, with velocity letting a little edge through.",
      awave="TABLE", atable=0.0, avoices=1, adetune=1, aspread=0.0, alevel=0.6, bwave="TABLE", btable=0.1, boct=1, blevel=0.12, bvoices=1, sublevel=1.0,
      suboct=0.85, filtmode="LP12", cutoff=300, filtenv=0.15, env2decay=0.1, reso=0.05, impact=0.35, hallmix=0.02, drift=0.05, lfo2rate=0.2,
      dlytime="1/4", abysspitch=-12, mm=[("VELOCITY", "CUTOFF", 0.3), ("LFO2", "SUB", 0.08)])
    N("Bass", "Acid Sewer", "squelching", "One saw, a ladder on the edge of whistling and a short, deep envelope: play legato and the glide and the squelch do the rest.",
      mode="LEGATO", glide=0.09, avoices=1, adetune=1, aspread=0.0, bwave="PULSE", boct=-1, bvoices=1, cutoff=260, reso=0.78, filtenv=0.75,
      env2decay=0.22, env2sustain=0.05, keytrack=0.5, filtdrive=0.45, drive=0.3, sublevel=0.35, ampdecay=0.4, ampsustain=0.6, lfo2rate=0.15,
      dlymix=0.12, dlytime="1/8D", abysspitch=12, mm=[("VELOCITY", "CUTOFF", 0.35), ("LFO2", "CUTOFF", 0.12), ("MOD WHL", "RESO", 0.2)])
    N("Bass", "Gravel Processor", "shredded", "A pulse bass ground down to four bits at a thirteenth of the sample rate, with an LFO working the wavefolder.",
      awave="PULSE", apw=0.45, avoices=3, adetune=5, bwave="SAW", boct=-1, bvoices=2, blevel=0.4, gritmix=0.7, gritbits=4, gritrate=13, fold=0.15,
      lfo1rate=3, lfo1shape="TRI", cutoff=1500, sublevel=0.6, drive=0.25, dlytime="1/16", abysspitch=-12,
      mm=[("LFO1", "FOLD", 0.3), ("ENV2", "GRIT", 0.3)])
    N("Bass", "Stepped Vault", "stepping", "A key-synced sample-and-hold steps the filter and the FM of the second bank eight times a second: a bass that sequences itself.",
      avoices=4, adetune=8, bwave="FM", bfmratio=3, bfm=0.4, blevel=0.35, bvoices=2, lfo1rate=8, lfo1shape="S&H", lfo1sync="KEY", cutoff=600, reso=0.5,
      filtenv=0.2, sublevel=0.6, drive=0.2, ampsustain=0.9, dlymix=0.1, dlytime="1/16", abysspitch=7,
      mm=[("LFO1", "CUTOFF", 0.28), ("LFO1", "FM AMT", 0.3)])
    N("Bass", "Basalt Pluck", "struck", "A short stone pluck: the metal resonator an octave down rings under a saw that closes at once; velocity sets the brightness.",
      metallevel=0.6, metaldecay=0.45, metaltone=0.3, metaloct=-1, avoices=3, adetune=6, alevel=0.7, bwave="PULSE", boct=1, bpw=0.25, blevel=0.15,
      bvoices=2, ampdecay=0.35, ampsustain=0.0, amprelease=0.25, cutoff=700, filtenv=0.6, env2decay=0.15, env2sustain=0.0, sublevel=0.8,
      hallmix=0.12, dlytime="1/8", abysspitch=-12, mm=[("VELOCITY", "CUTOFF", 0.3), ("RANDOM", "CUTOFF", 0.08), ("LFO2", "SPREAD", 0.2)])
    N("Bass", "Notch Hound", "phasing", "A nine-saw stack with a deep notch prowling through it instead of a low-pass: all the weight, a moving hole in the middle.",
      filtmode="NOTCH", cutoff=500, reso=0.6, avoices=9, adetune=15, bwave="PULSE", boct=1, bpw=0.35, bvoices=3, blevel=0.3, lfo2rate=0.22,
      lfo2shape="SINE", drive=0.35, sublevel=0.65, filtenv=0.3, ensmix=0.15, dlytime="1/8", abysspitch=-12,
      mm=[("LFO2", "CUTOFF", 0.3), ("ENV2", "CUTOFF", 0.2)])
    N("Bass", "Octave Hammer", "pounding", "A kick built into a bass: the third envelope throws the pitch down in fifty milliseconds onto saws, an octave-down pulse and Impact.",
      avoices=5, adetune=7, bwave="PULSE", boct=-1, bpw=0.5, bvoices=3, blevel=0.7, sublevel=0.9, suboct=0.5, env3attack=0.001, env3decay=0.05,
      env3sustain=0.0, impact=0.65, cutoff=480, filtenv=0.65, env2decay=0.12, env2sustain=0.1, noiselevel=0.12, noisecolor=0.4, drive=0.35,
      ampdecay=0.5, ampsustain=0.7, dlytime="1/8", abysspitch=-12,
      mm=[("ENV3", "PITCH", 0.2), ("ENV2", "NOISE", 0.3), ("EVOLVE", "B DETUNE", 0.2)])

    # ------------------------------------------------------------------ PAD (+12)
    N("Pad", "Aurora Lattice", "shifting", "A wavetable bank that morphs on a slow LFO under a soft FM bank an octave up that Evolve fades in and out, with the Abyss a fourth above.",
      awave="TABLE", atable=0.4, avoices=6, adetune=8, bwave="FM", bfmratio=2, bfm=0.15, boct=1, bvoices=4, bdetune=6, blevel=0.45, filtmode="LP12",
      cutoff=5200, lfo2rate=0.09, abyssmix=0.3, abysspitch=5, abyssshimmer=0.5, abyssdecay=10, sublevel=0.1, dlymix=0.1, dlytime="1/4D",
      mm=[("LFO2", "A TABLE", 0.35), ("EVOLVE", "B LEVEL", 0.3), ("KEY", "CUTOFF", 0.15)])
    N("Pad", "Velvet Sediment", "soft", "A dark pulse-width pad that follows the keys with its filter, so low notes stay muffled and high notes stay soft.",
      awave="PULSE", apw=0.42, avoices=8, adetune=12, bwave="PULSE", boct=-1, bpw=0.5, bvoices=4, blevel=0.4, bdetune=9, cutoff=620, reso=0.3,
      keytrack=0.85, filtenv=0.3, lfo1rate=0.2, lfo2rate=0.11, lfo2shape="TRI", sublevel=0.45, hallmix=0.45, halldamp=0.65, ensmix=0.5,
      dlytime="1/4", abysspitch=-12, mm=[("LFO2", "PULSE W", 0.35), ("LFO1", "CUTOFF", 0.1)])
    N("Pad", "Halogen Bloom", "radiant", "A high-passed saw cloud with no floor at all; the second envelope lowers the high-pass as you hold, so the body blooms in late.",
      filtmode="HP", cutoff=700, reso=0.2, filtenv=-0.3, env2attack=2.5, env2sustain=0.8, avoices=14, adetune=18, bwave="SAW", boct=1, bvoices=6,
      bdetune=14, blevel=0.4, noiselevel=0.08, noisecolor=0.9, sublevel=0.0, abyssmix=0.3, abysspitch=12, abyssshimmer=0.55, abyssdecay=10,
      hallmix=0.5, lfo2rate=0.1, dlytime="1/4D", mm=[("EVOLVE", "SPREAD", 0.3), ("LFO2", "CUTOFF", 0.08)])
    N("Pad", "Paper Lantern", "glowing", "A soft FM pad with a bell at the front: velocity and the second envelope add sidebands that fade into dotted echoes.",
      awave="FM", afm=0.12, afmratio=2, avoices=2, adetune=5, bwave="FM", bfmratio=4, bfm=0.1, boct=1, bvoices=2, blevel=0.2, env2attack=0.01,
      env2decay=1.5, env2sustain=0.1, filtmode="LP12", cutoff=3000, filtenv=0.1, ampattack=0.3, ampdecay=3, ampsustain=0.6, amprelease=2.5,
      dlymix=0.3, dlytime="1/4D", dlyfdbk=0.45, dlytone=0.5, lfo1rate=0.3, sublevel=0.15, ensmix=0.25, hallmix=0.4, abysspitch=12, abyssmix=0.1,
      mm=[("VELOCITY", "FM AMT", 0.25), ("ENV2", "FM AMT", 0.2), ("LFO1", "SPREAD", 0.3)])
    N("Pad", "Rust Orchestra", "worn", "A string machine through a tired amplifier: saws in fifths, a fast ensemble, drive, a little crush and a string vibrato.",
      avoices=8, adetune=12, bwave="SAW", btune=7, bvoices=6, bdetune=10, blevel=0.5, gritmix=0.22, gritbits=11, gritrate=2.5, drive=0.35,
      filtdrive=0.3, ensmix=0.65, ensdepth=0.8, ensrate=0.5, cutoff=2600, filtenv=0.3, env2attack=0.6, ampattack=0.5, amprelease=2.0, lfo1rate=5.2,
      sublevel=0.3, dlytime="1/4", abysspitch=7, mm=[("LFO1", "PITCH", 0.012), ("EVOLVE", "GRIT", 0.2), ("AFTERTCH", "CUTOFF", 0.3)])
    N("Pad", "Phase Estuary", "swirling", "A wide saw and pulse pad with a resonant notch sweeping through it: each voice phases on its own slow tide.",
      filtmode="NOTCH", cutoff=1200, reso=0.55, filtenv=0.0, lfo1rate=0.08, lfo1shape="SINE", lfo2rate=0.13, avoices=12, adetune=16, bwave="PULSE",
      bpw=0.3, bvoices=6, blevel=0.4, ensmix=0.3, hallmix=0.45, sublevel=0.2, dlymix=0.12, dlytime="1/4", abysspitch=5,
      mm=[("LFO1", "CUTOFF", 0.3), ("LFO2", "SPREAD", 0.3)])
    N("Pad", "Sleepwalker Comb", "hollow", "A wavetable pad through a comb tuned above the note; each voice gets its own slightly different comb, so chords shimmer oddly.",
      f2mode="COMB", f2freq=0.72, f2res=0.75, f2mix=0.5, lfo2rate=0.1, awave="TABLE", atable=0.3, avoices=6, adetune=9, bwave="SAW", boct=-1,
      bvoices=4, blevel=0.3, cutoff=3200, hallmix=0.5, abyssmix=0.15, abysspitch=12, sublevel=0.15, dlytime="1/4D",
      mm=[("LFO2", "FILT2", 0.06), ("RANDOM", "FILT2", 0.05), ("EVOLVE", "A TABLE", 0.3)])
    N("Pad", "Thousand Yard Pad", "vacant", "Half of it is the spectral smear: a detuned table chord dissolved into a cloud that Evolve keeps repainting.",
      specmix=0.55, awave="TABLE", atable=0.55, avoices=8, adetune=20, bwave="TABLE", btable=0.2, boct=-1, bvoices=4, blevel=0.35, cutoff=2200,
      evolverate=0.25, ampattack=2.2, amprelease=4.5, hallmix=0.55, halldecay=9, hallsize=1.0, dlytime="1/2", abysspitch=7, abyssmix=0.1,
      mm=[("EVOLVE", "A TABLE", 0.45), ("EVOLVE", "CUTOFF", 0.15)])
    N("Pad", "Breath of Iron", "ferrous", "Metal, breath and a far choir through a band-pass: the ring of the resonator is the pad and the saws are only its shadow.",
      metallevel=0.35, metaldecay=0.96, metaltone=0.5, metaloct=0, choirlevel=0.2, vowel=0.6, noiselevel=0.15, noisecolor=0.6, filtmode="BP",
      cutoff=1400, reso=0.3, avoices=6, adetune=10, alevel=0.6, bwave="FM", bfmratio="1.5", bfm=0.25, blevel=0.25, bvoices=3, ampattack=2.0,
      lfo1rate=0.1, lfo2rate=0.08, hallmix=0.5, sublevel=0.2, dlytime="1/4D", abysspitch=7, abyssmix=0.12,
      mm=[("LFO2", "VOWEL", 0.3), ("EVOLVE", "NOISE", 0.2), ("LFO1", "CUTOFF", 0.12)])
    N("Pad", "Low Sun", "amber", "A warm low pad: nine saws an octave down under a soft table, a filter that takes six seconds to rise and MASS already part way up.",
      awave="TABLE", atable=0.15, avoices=7, adetune=10, bwave="SAW", boct=-1, bvoices=9, bdetune=16, blevel=0.7, sublevel=0.5, cutoff=500,
      filtenv=0.65, env2attack=6.0, env2decay=4, env2sustain=0.7, reso=0.2, mass=0.3, ampattack=2.0, amprelease=4.0, drive=0.15, lfo2rate=0.06,
      hallmix=0.45, dlytime="1/2", abysspitch=-12, abyssmix=0.1, mm=[("EVOLVE", "B DETUNE", 0.3), ("LFO2", "A TABLE", 0.2)])
    N("Pad", "Sodium Vapor", "flickering", "Street light through fog: very narrow pulses whose width and filter a slow sample-and-hold keeps nudging, with a faint crush.",
      awave="PULSE", apw=0.1, avoices=5, adetune=7, bwave="PULSE", boct=1, bpw=0.3, bvoices=3, blevel=0.3, lfo1rate=0.6, lfo1shape="S&H",
      lfo2rate=0.1, cutoff=2800, reso=0.3, gritmix=0.08, gritbits=12, ensmix=0.3, hallmix=0.4, sublevel=0.1, dlymix=0.15, dlytime="1/8D",
      abysspitch=12, mm=[("LFO1", "CUTOFF", 0.08), ("LFO1", "PULSE W", 0.2), ("LFO2", "B LEVEL", 0.3)])
    N("Pad", "Marble Stair", "cascading", "Every note lands on a different wavetable (RANDOM picks it) and runs down a triplet delay into the Abyss a fifth above.",
      awave="TABLE", atable=0.9, avoices=2, adetune=4, bwave="TABLE", btable=0.6, boct=1, bvoices=2, blevel=0.3, ampattack=0.12, ampdecay=1.5,
      ampsustain=0.5, amprelease=2.0, cutoff=4500, filtenv=0.2, env2attack=0.05, env2decay=1.0, dlymix=0.45, dlytime="1/8T", dlyfdbk=0.6,
      dlyspread=1.0, dlytone=0.7, abyssmix=0.2, abysspitch=7, abyssshimmer=0.4, lfo2rate=0.07, ensmix=0.2, hallmix=0.35, sublevel=0.1,
      mm=[("RANDOM", "A TABLE", 0.5), ("LFO2", "DELAY", 0.15)])

    # ------------------------------------------------------------------ LEAD (+10)
    N("Lead", "Mercury Thread", "glassy", "One FM voice at ratio 3 with a ratio 7 glint an octave up: velocity and a short envelope decide how much glass is in the attack.",
      awave="FM", afmratio=3, afm=0.2, avoices=1, adetune=1, aspread=0.0, bwave="FM", bfmratio=7, bfm=0.15, boct=1, blevel=0.2, bvoices=1,
      env2decay=0.35, env2sustain=0.1, lfo1rate=5.5, filtmode="LP12", cutoff=9000, filtenv=0.1, keytrack=0.6, sublevel=0.0, ampdecay=1.2,
      ampsustain=0.6, dlymix=0.25, dlytime="1/8D", hallmix=0.3, abysspitch=12, abyssmix=0.12,
      mm=[("ENV2", "FM AMT", 0.3), ("VELOCITY", "FM AMT", 0.2), ("LFO1", "PITCH", 0.02)])
    N("Lead", "Chrome Howl", "howling", "A wavetable through a resonant band-pass into the folder: the envelope folds each attack and the wheel folds the whole note.",
      mode="LEGATO", glide=0.1, awave="TABLE", atable=0.65, avoices=3, adetune=6, bwave="SAW", boct=-1, bvoices=3, blevel=0.3, filtmode="BP",
      cutoff=1800, reso=0.5, filtenv=0.4, fold=0.25, env2decay=0.5, lfo1rate=6, drive=0.4, hallmix=0.25, dlytime="1/8D", abysspitch=7,
      mm=[("ENV2", "FOLD", 0.4), ("MOD WHL", "FOLD", 0.4), ("LFO1", "PITCH", 0.03), ("EVOLVE", "A TABLE", 0.2)])
    N("Lead", "Struck Seraph", "ringing", "A plucked lead that is mostly the metal resonator an octave up, with a thin pulse to give the pitch and bright dotted echoes.",
      level=0.9, metallevel=0.7, metaldecay=0.55, metaltone=0.75, metaloct=1, awave="PULSE", apw=0.3, avoices=2, adetune=5, alevel=0.5, bwave="TABLE",
      btable=0.8, boct=1, blevel=0.15, bvoices=2, ampdecay=0.7, ampsustain=0.3, cutoff=5200, filtenv=0.3, env2decay=0.3, dlymix=0.3, dlytime="1/8D",
      dlyfdbk=0.45, hallmix=0.35, abyssmix=0.15, abysspitch=12, sublevel=0.0, mm=[("VELOCITY", "CUTOFF", 0.2), ("LFO2", "SPREAD", 0.3)])
    N("Lead", "Throat Blade", "vocal", "A singing formant lead: the choir carries the line, the wheel opens the vowel and a slow LFO never lets it sit on one.",
      mode="LEGATO", glide=0.12, choirlevel=0.75, vowel=0.35, choirshift=0.2, alevel=0.45, avoices=3, adetune=6, bwave="PULSE", bpw=0.2, blevel=0.15,
      bvoices=2, lfo1rate=5.6, lfo2rate=0.7, lfo2shape="SINE", cutoff=4200, drive=0.25, hallmix=0.3, dlytime="1/4", abysspitch=5,
      mm=[("MOD WHL", "VOWEL", 0.5), ("LFO2", "VOWEL", 0.2), ("LFO1", "PITCH", 0.035), ("ENV2", "VOWEL", 0.3)])
    N("Lead", "Hornet Octaves", "stinging", "Two seven-saw banks an octave apart with the lows cut off by a high-pass: angry, wide and all edge.",
      avoices=7, adetune=16, bwave="SAW", boct=1, bvoices=7, bdetune=20, blevel=0.7, filtmode="HP", cutoff=220, reso=0.15, filtenv=0.0,
      lfo1rate=6.3, lfo2rate=0.4, drive=0.3, gritmix=0.1, gritbits=11, sublevel=0.0, dlymix=0.15, dlytime="1/8", hallmix=0.2, abysspitch=12,
      mm=[("LFO1", "PITCH", 0.03), ("LFO2", "B DETUNE", 0.3), ("AFTERTCH", "PITCH", 0.08)])
    N("Lead", "Magnesium Flare", "blazing", "Pulse banks a fifth apart that scoop up into every note from three semitones below, driven until they burn white.",
      awave="PULSE", apw=0.5, avoices=3, adetune=6, bwave="PULSE", btune=7, bpw=0.4, bvoices=3, blevel=0.55, env3attack=0.001, env3decay=0.09,
      env3sustain=0.0, cutoff=2600, reso=0.3, filtenv=0.55, env2decay=0.4, drive=0.45, lfo2rate=0.9, sublevel=0.2, hallmix=0.25, dlytime="1/8D",
      abysspitch=7, mm=[("ENV3", "PITCH", -0.25), ("LFO2", "PULSE W", 0.3), ("MOD WHL", "CUTOFF", 0.3)])
    N("Lead", "Glass Cutter", "whistling", "A resonant high-pass that tracks the keyboard exactly, so every note is a thin, hard whistle with a wavetable inside it.",
      level=0.9, filtmode="HP", cutoff=500, reso=0.6, keytrack=1.0, filtenv=0.2, awave="TABLE", atable=0.85, avoices=2, adetune=3, bwave="FM", bfmratio=5,
      bfm=0.2, boct=1, blevel=0.12, bvoices=1, lfo1rate=5, sublevel=0.0, dlymix=0.2, dlytime="1/8T", hallmix=0.35, abyssmix=0.2, abysspitch=12,
      abyssshimmer=0.5, mm=[("LFO1", "PITCH", 0.02), ("EVOLVE", "RESO", 0.15), ("VELOCITY", "CUTOFF", 0.2)])
    N("Lead", "Aerial Wire", "eerie", "A hand-played wail: one pure voice with a long glide and a wide vibrato; the left hand bends the pitch and the right hand fades it.",
      mode="LEGATO", glide=0.3, awave="TABLE", atable=0.0, avoices=1, adetune=1, aspread=0.0, bwave="TABLE", btable=0.05, boct=1, blevel=0.08,
      bvoices=1, lfo1rate=5.8, noiselevel=0.02, noisecolor=0.8, cutoff=5000, filtenv=0.0, ampattack=0.08, amprelease=0.7, sublevel=0.0, hallmix=0.45,
      halldecay=5, abyssmix=0.12, abysspitch=12, dlymix=0.1, dlytime="1/4", drift=0.1,
      mm=[("LFO1", "PITCH", 0.045), ("LFO1", "AMP", 0.1), ("ENV2", "NOISE", 0.08)],
      xp={11: ("HAND L", "PITCH", 0.5), 12: ("HAND R", "AMP", -0.6)})
    N("Lead", "Riot Unison", "massive", "Sixteen saws thirty cents wide that lurch up four semitones into each note, over a pulse-width bank an octave down.",
      mode="LEGATO", glide=0.08, avoices=16, adetune=32, aspread=1.0, bwave="PULSE", boct=-1, bpw=0.5, bvoices=4, blevel=0.6, lfo2rate=1.5,
      env3attack=0.001, env3decay=0.12, env3sustain=0.0, cutoff=4200, filtenv=0.3, drive=0.5, sublevel=0.4, ensmix=0.3, hallmix=0.25,
      dlytime="1/8", abysspitch=12, mm=[("LFO2", "PULSE W", 0.4), ("ENV3", "PITCH", -0.33)])
    N("Lead", "Crystal Relay", "sparkling", "A key-synced sample-and-hold picks a new wavetable twelve times a second, so a held note glitters and the sixteenth echoes scatter it.",
      level=0.9, awave="TABLE", atable=0.5, avoices=2, adetune=4, bwave="TABLE", btable=0.9, boct=1, bvoices=2, blevel=0.3, lfo1rate=12, lfo1shape="S&H",
      lfo1sync="KEY", cutoff=5000, reso=0.3, ampdecay=0.6, ampsustain=0.5, dlymix=0.3, dlytime="1/16", dlyfdbk=0.5, dlyspread=1.0, hallmix=0.3,
      abysspitch=7, abyssmix=0.1, sublevel=0.0, mm=[("LFO1", "A TABLE", 0.4), ("LFO1", "CUTOFF", 0.12), ("VELOCITY", "B LEVEL", 0.2)])

    # ------------------------------------------------------------------ IMPACT (+10)
    N("Impact", "Bulkhead Clang", "clanging", "A steel bulkhead struck with a girder: the metal resonator an octave down, a tuned comb and FM that sags in pitch as it rings.",
      metallevel=0.85, metaldecay=0.9, metaltone=0.3, metaloct=-1, f2mode="COMB", f2freq=0.3, f2res=0.8, f2mix=0.5, avoices=3, alevel=0.5,
      bwave="FM", bfmratio="1.5", bfm=0.5, blevel=0.4, boct=-1, bvoices=2, env3attack=0.001, env3decay=0.5, env3sustain=0.0, ampdecay=3,
      cutoff=2000, lfo1rate=3, noiselevel=0.25, hallmix=0.45, halldecay=6, dlytime="1/8", abysspitch=-12,
      mm=[("ENV3", "PITCH", 0.1), ("LFO1", "FILT2", 0.1)])
    N("Impact", "Brass Avalanche", "monumental", "The trailer hit: twenty-four saws in two octaves, a ladder that slams open and takes three seconds to close, drive and Impact.",
      avoices=16, adetune=20, bwave="SAW", boct=-1, bvoices=8, bdetune=16, blevel=0.8, cutoff=380, filtenv=0.85, env2attack=0.05, env2decay=2.8,
      env2sustain=0.0, reso=0.25, drive=0.5, filtdrive=0.4, ampattack=0.01, ampdecay=4.5, amprelease=2, noiselevel=0.05, sublevel=0.9, impact=0.6,
      hallmix=0.45, halldecay=7, mass=0.3, dlytime="1/4", abysspitch=-12, abyssmix=0.15,
      mm=[("EVOLVE", "A DETUNE", 0.3), ("ENV2", "DRIVE", 0.2)])
    N("Impact", "Falling Star Hit", "plummeting", "Bright FM that starts an octave high and falls for two seconds onto a sub boom, with triplet echoes and an Abyss an octave below.",
      awave="FM", afmratio=4, afm=0.5, avoices=3, adetune=8, bwave="FM", bfmratio=7, bfm=0.4, boct=1, blevel=0.3, bvoices=2, env3attack=0.001,
      env3decay=2.2, env3sustain=0.0, env2decay=1.5, cutoff=4000, filtenv=0.2, ampdecay=2.8, noiselevel=0.1, noisecolor=0.8, sublevel=0.9,
      dlymix=0.25, dlytime="1/8T", dlyfdbk=0.5, abyssmix=0.25, abysspitch=-12, hallmix=0.4,
      mm=[("ENV3", "PITCH", 1.0), ("ENV2", "FM AMT", 0.3), ("LFO2", "SPREAD", 0.3)])
    N("Impact", "Window Burst", "shattering", "Glass over a boom: blue noise, a high metal ring two octaves up and a jittering filter on top of a full sub and Impact.",
      noiselevel=0.5, noisecolor=0.9, metallevel=0.5, metaldecay=0.5, metaltone=0.95, metaloct=2, cutoff=9000, filtenv=0.3, env2decay=0.3,
      avoices=2, alevel=0.3, bwave="TABLE", btable=0.9, boct=2, blevel=0.2, bvoices=2, sublevel=1.0, suboct=0.4, impact=0.7, ampdecay=1.6,
      lfo1rate=22, lfo1shape="S&H", gritmix=0.2, gritbits=8, gritrate=4, hallmix=0.35, halldecay=4, dlymix=0.2, dlytime="1/16", dlyfdbk=0.45,
      abysspitch=12, abyssmix=0.15, mm=[("LFO1", "CUTOFF", 0.15)])
    N("Impact", "Twin Ram Hit", "doubled", "Two blows an eighth apart: a short, dry sub hit and one loud repeat from the delay, then nothing.",
      ampdecay=0.45, amprelease=0.3, dlymix=0.6, dlytime="1/8", dlyfdbk=0.15, dlytone=0.5, dlyspread=0.2, sublevel=1.0, cutoff=900, filtenv=0.6,
      env2decay=0.2, noiselevel=0.3, avoices=4, bwave="PULSE", boct=-1, blevel=0.5, bvoices=2, impact=0.7, hallmix=0.2, halldecay=2.5, drive=0.4,
      abysspitch=-12, mm=[("LFO2", "SPREAD", 0.2)])
    N("Impact", "Subsonic Toll", "tolling", "A bell the size of a building: ratio 7 FM that mellows as it rings, a long metal resonance, a slow beat and a nine-second hall.",
      awave="FM", afmratio=7, afm=0.45, avoices=2, adetune=3, alevel=0.6, bwave="FM", bfmratio=3, bfm=0.3, boct=-1, blevel=0.5, bvoices=2,
      env2decay=2.5, metallevel=0.55, metaldecay=0.985, metaltone=0.4, metaloct=0, ampdecay=6, amprelease=3, cutoff=3000, filtenv=0.2,
      noiselevel=0.03, sublevel=0.9, suboct=0.2, hallmix=0.6, halldecay=9, hallsize=1.0, lfo1rate=1.3, abyssmix=0.2, abysspitch=-12, abyssdecay=10,
      dlytime="1/2", impact=0.3, mm=[("ENV2", "FM AMT", 0.4), ("LFO1", "AMP", 0.12)])
    N("Impact", "Dry Floor Thump", "tight", "A drum, not an explosion: one sine-like voice whose pitch drops eleven semitones in seventy milliseconds, a click of noise, no room.",
      awave="TABLE", atable=0.0, avoices=1, adetune=1, aspread=0.0, bwave="TABLE", btable=0.1, boct=-1, blevel=0.3, bvoices=1, env3attack=0.001,
      env3decay=0.07, env3sustain=0.0, ampdecay=0.5, amprelease=0.2, noiselevel=0.08, env2decay=0.03, cutoff=700, filtenv=0.5, sublevel=0.9,
      suboct=0.0, hallmix=0.03, halldecay=1, impact=0.3, drive=0.3, dlytime="1/8", abysspitch=-12,
      mm=[("ENV3", "PITCH", 0.9), ("ENV2", "NOISE", 0.2), ("LFO2", "SPREAD", 0.1)])
    N("Impact", "Chapel Shout", "shouted", "The whole choir shouts one open vowel and it closes as it dies, into a nine-second hall and an Abyss an octave below.",
      choirlevel=0.95, vowel=0.7, choirshift=-0.2, alevel=0.4, avoices=10, adetune=18, bwave="SAW", boct=-1, bvoices=6, blevel=0.4, env2decay=1.2,
      ampattack=0.02, ampdecay=2.2, cutoff=3200, filtenv=0.3, noiselevel=0.15, noisecolor=0.6, sublevel=0.8, hallmix=0.65, halldecay=9,
      hallsize=1.0, abyssmix=0.3, abysspitch=-12, abyssdecay=10, dlytime="1/4D", impact=0.4,
      mm=[("ENV2", "VOWEL", -0.5), ("LFO2", "VOWEL", 0.1)])
    N("Impact", "Scrapyard Slide", "clattering", "A pile of scrap letting go: four-bit noise and metal with a 26 Hz sample-and-hold throwing the pitch and the filter around as it slides down.",
      gritmix=0.6, gritbits=4, gritrate=9, lfo1rate=26, lfo1shape="S&H", noiselevel=0.5, noisecolor=0.4, metallevel=0.4, metaldecay=0.7,
      metaltone=0.6, metaloct=0, ampdecay=3.5, env3attack=3.0, env3decay=1, env3sustain=0.0, cutoff=2500, filtenv=-0.3, env2decay=3, sublevel=0.9,
      impact=0.6, bwave="PULSE", boct=-1, bpw=0.2, blevel=0.4, bvoices=3, hallmix=0.3, dlymix=0.15, dlytime="1/16", abysspitch=-12,
      mm=[("LFO1", "CUTOFF", 0.3), ("LFO1", "PITCH", 0.3), ("ENV3", "PITCH", -0.3)])
    N("Impact", "Rail Discharge", "electric", "A zap and a boom: the envelope throws a pulse and ratio 5 FM through the wavefolder while the pitch snaps down, then it ricochets in sixteenths.",
      awave="PULSE", apw=0.5, avoices=2, adetune=4, bwave="FM", bfmratio=5, bfm=0.6, boct=1, blevel=0.4, bvoices=2, env2decay=0.5, fold=0.1,
      env3attack=0.001, env3decay=0.15, env3sustain=0.0, cutoff=5000, filtenv=0.4, ampdecay=1.8, noiselevel=0.15, noisecolor=0.7, sublevel=0.95,
      impact=0.6, dlymix=0.35, dlytime="1/16", dlyfdbk=0.55, dlyspread=1.0, hallmix=0.3, abysspitch=5, abyssmix=0.1, drive=0.3,
      mm=[("ENV2", "FOLD", 0.8), ("ENV3", "PITCH", 0.5), ("LFO2", "SPREAD", 0.3)])

    # ------------------------------------------------------------------ TEXTURE (+10)
    N("Texture", "Isotope Garden", "ticking", "A counter in a hot room: a hair-thin pulse four octaves down is a train of clicks, and a sample-and-hold keeps changing how fast it ticks.",
      level=1.0, transpose=-24, awave="PULSE", apw=0.03, aoct=-2, avoices=1, adetune=1, alevel=0.9, aspread=0.5, noiselevel=0.04, noisecolor=0.9,
      bwave="PULSE", boct=-1, bpw=0.05, btune=7, blevel=0.3, bvoices=1, lfo1rate=3, lfo1shape="S&H", filtmode="HP", cutoff=900, reso=0.2,
      f2mode="COMB", f2freq=0.9, f2res=0.7, f2mix=0.4, hallmix=0.35, dlymix=0.2, dlytime="1/16", sublevel=0.0, ampattack=0.05, abysspitch=12,
      mm=[("LFO1", "PITCH", 0.7), ("LFO2", "FILT2", 0.1)])
    N("Texture", "Deep Sonar Song", "calling", "Slow rising calls in deep water: each voice slides up six semitones and fades, over and over, into a long Abyss a fourth above.",
      awave="TABLE", atable=0.05, avoices=2, adetune=6, alevel=0.7, noiselevel=0.05, bwave="TABLE", btable=0.2, btune=7, boct=1, blevel=0.2,
      bvoices=1, lfo1rate=0.12, lfo1shape="SAW", cutoff=2200, abyssmix=0.5, abysspitch=5, abyssshimmer=0.5, abyssdecay=12, hallmix=0.5,
      halldecay=9, dlymix=0.25, dlytime="1/2", dlyfdbk=0.5, sublevel=0.2, ensmix=0.2,
      mm=[("LFO1", "PITCH", 0.5), ("LFO1", "AMP", -0.5), ("EVOLVE", "PITCH", 0.1)], xp={12: ("HAND R", "DELAY", 0.5)})
    N("Texture", "Cicada Current", "chirring", "Ratio 7 FM whose index a 17 Hz triangle shakes, thirty cents wide and high-passed: summer insects on a power line.",
      awave="FM", afmratio=7, afm=0.5, avoices=6, adetune=30, alevel=0.5, lfo1rate=17, lfo1shape="TRI", filtmode="HP", cutoff=1400, reso=0.2,
      noiselevel=0.15, noisecolor=0.9, bwave="FM", bfmratio=5, bfm=0.5, boct=1, blevel=0.3, bvoices=4, lfo2rate=0.2, hallmix=0.35, sublevel=0.0,
      dlytime="1/16", abysspitch=12, mm=[("LFO1", "FM AMT", 0.4), ("LFO1", "AMP", 0.3), ("EVOLVE", "CUTOFF", 0.2), ("LFO2", "SPREAD", 0.4)])
    N("Texture", "Sunken Ballroom", "waterlogged", "A dance band under forty feet of water: saws in fifths smeared by the spectral freeze, drifting in pitch, dull and very far away.",
      specmix=0.7, avoices=6, adetune=14, alevel=0.6, bwave="SAW", btune=7, bvoices=4, blevel=0.4, gritmix=0.15, gritbits=11, gritrate=2,
      lfo1rate=0.5, lfo1shape="SMOOTH", noiselevel=0.12, noisecolor=0.3, cutoff=1500, reso=0.2, halldamp=0.7, hallmix=0.6, halldecay=9, drift=1.0,
      dlymix=0.2, dlytime="1/4D", dlytone=0.3, abysspitch=-12, abyssmix=0.15, sublevel=0.2,
      mm=[("EVOLVE", "PITCH", 0.03), ("LFO1", "PITCH", 0.02)])
    N("Texture", "Wind Through Rebar", "whistling", "No oscillators: noise through a comb close to singing, so the wind has a pitch that Evolve bends. Play it like a flute made of gusts.",
      level=0.95, noiselevel=0.7, noisecolor=0.55, alevel=0.0, sublevel=0.0, f2mode="COMB", f2freq=0.55, f2res=0.92, f2mix=0.8, evolverate=0.2,
      filtmode="BP", cutoff=1800, reso=0.35, lfo1rate=0.15, lfo1shape="SMOOTH", bwave="SAW", bvoices=5, blevel=0.0, hallmix=0.45, dlytime="1/4",
      abysspitch=7, abyssmix=0.15, mm=[("EVOLVE", "FILT2", 0.2), ("LFO2", "FILT2", 0.05), ("LFO1", "CUTOFF", 0.2), ("LFO1", "NOISE", 0.2)])
    N("Texture", "Coded Beacon", "signalling", "A lamp sending a message nobody reads: a square LFO keys one pulse voice on and off while a sample-and-hold retunes the filter, in triplet echoes.",
      awave="PULSE", apw=0.5, avoices=1, adetune=1, alevel=0.6, aspread=0.2, noiselevel=0.05, lfo1rate=6, lfo1shape="SQUARE", lfo1sync="KEY",
      lfo2rate=1.1, lfo2shape="S&H", cutoff=2400, reso=0.45, bwave="PULSE", btune=7, boct=1, blevel=0.2, bvoices=1, dlymix=0.35, dlytime="1/8T",
      dlyfdbk=0.5, dlyspread=0.9, hallmix=0.45, sublevel=0.0, ampattack=0.01, abysspitch=7, ensmix=0.1,
      mm=[("LFO1", "AMP", 0.95), ("LFO2", "CUTOFF", 0.25), ("LFO2", "PULSE W", 0.3)])
    N("Texture", "Magma Bubbles", "bubbling", "A ladder close to self-oscillation that a fast sample-and-hold and RANDOM keep kicking: thick, low bubbles bursting in brown noise.",
      cutoff=300, reso=0.85, filtdrive=0.3, lfo1rate=9, lfo1shape="S&H", lfo2rate=0.4, noiselevel=0.45, noisecolor=0.15, alevel=0.3, avoices=3,
      adetune=12, aoct=-1, bwave="PULSE", boct=-1, bpw=0.3, blevel=0.2, bvoices=2, sublevel=0.4, hallmix=0.25, halldecay=4, drive=0.25,
      dlymix=0.12, dlytime="1/8T", abysspitch=-12, mm=[("LFO1", "CUTOFF", 0.25), ("RANDOM", "CUTOFF", 0.15), ("LFO2", "RESO", 0.1)])
    N("Texture", "Frost Filament", "crystalline", "Nothing below three kilohertz: a metal ring two octaves up and a bright table, high-passed, in a shimmer that climbs an octave each pass.",
      level=0.9, metallevel=0.6, metaldecay=0.97, metaltone=0.95, metaloct=2, awave="TABLE", atable=0.95, avoices=4, adetune=12, alevel=0.3, aoct=1,
      filtmode="HP", cutoff=2800, reso=0.3, noiselevel=0.08, noisecolor=1.0, abyssmix=0.5, abysspitch=12, abyssshimmer=0.7, abyssdecay=12,
      lfo1rate=0.23, lfo2rate=0.15, hallmix=0.4, bwave="TABLE", btable=0.7, boct=2, blevel=0.15, bvoices=2, sublevel=0.0, dlymix=0.15,
      dlytime="1/8D", mm=[("EVOLVE", "A TABLE", -0.3), ("LFO2", "SPREAD", 0.4), ("LFO1", "AMP", 0.3)])
    N("Texture", "Engine Room Bleed", "throbbing", "Below decks: a needle pulse two octaves down becomes a motor, a key-synced ramp opens the filter three times a second, a formant gives it a throat.",
      awave="PULSE", apw=0.08, avoices=2, adetune=4, aoct=-2, alevel=0.7, bwave="SAW", boct=-1, bvoices=3, blevel=0.3, lfo1rate=3.2, lfo1shape="SAW",
      lfo1sync="KEY", f2mode="FORMANT", f2freq=0.2, f2res=0.6, f2mix=0.5, noiselevel=0.2, noisecolor=0.2, drive=0.35, cutoff=900, reso=0.4,
      sublevel=0.3, hallmix=0.2, halldecay=3, dlytime="1/8", abysspitch=-12,
      mm=[("LFO1", "CUTOFF", 0.25), ("LFO1", "AMP", 0.2), ("EVOLVE", "FILT2", 0.2), ("LFO2", "PULSE W", 0.05)])
    N("Texture", "Tin Roof Drizzle", "pattering", "Rain on sheet metal: blue noise through a resonant band-pass that a 14 Hz sample-and-hold retunes and gates into drops, scattered by sixteenth echoes.",
      level=0.95, noiselevel=0.65, noisecolor=0.85, alevel=0.0, filtmode="BP", cutoff=5500, reso=0.6, lfo1rate=14, lfo1shape="S&H", metallevel=0.2,
      metaldecay=0.4, metaltone=0.8, metaloct=2, dlymix=0.3, dlytime="1/16", dlyfdbk=0.35, dlyspread=1.0, hallmix=0.3, bwave="TABLE", btable=0.9,
      boct=2, blevel=0.0, bvoices=2, sublevel=0.0, abysspitch=12,
      mm=[("LFO1", "CUTOFF", 0.2), ("LFO1", "AMP", 0.6), ("RANDOM", "AMP", 0.3), ("EVOLVE", "NOISE", 0.2)])

    # ------------------------------------------------------------------ CHOIR (+8)
    N("Choir", "Iron Vespers", "tolling", "Evening voices with a bell inside them: the choir over a long metal resonance and a quiet comb tuned to the note.",
      metallevel=0.4, metaldecay=0.97, metaltone=0.45, metaloct=0, choirlevel=0.75, vowel=0.25, f2mode="COMB", f2freq=0.5, f2res=0.5, f2mix=0.25,
      lfo2rate=0.09, alevel=0.25, bwave="TABLE", btable=0.3, boct=1, blevel=0.15, bvoices=3, cutoff=3000, ampattack=0.6, hallmix=0.55,
      dlytime="1/4D", abysspitch=7, abyssmix=0.15, mm=[("LFO2", "VOWEL", 0.3), ("EVOLVE", "FILT2", 0.05)])
    N("Choir", "Tidewater Requiem", "surging", "Each voice swells and falls on its own six-second tide while Evolve walks the vowel; dotted echoes carry the last wave out.",
      lfo1rate=0.16, lfo1shape="SINE", evolverate=0.15, choirshift=-0.15, vowel=0.45, awave="PULSE", apw=0.4, avoices=6, bwave="SAW", boct=-1,
      bvoices=5, blevel=0.3, dlymix=0.25, dlytime="1/4D", dlyfdbk=0.5, dlytone=0.4, cutoff=2400, sublevel=0.35, ampattack=1.4, abysspitch=-12,
      abyssmix=0.1, mm=[("LFO1", "AMP", 0.45), ("LFO1", "CUTOFF", 0.15), ("EVOLVE", "VOWEL", 0.4)])
    N("Choir", "Cinder Throat", "guttural", "Throat singing in a burnt room: the formants pushed as low as they go, driven and folded, the vowel rolling just under once a second.",
      choirshift=-1.0, vowel=0.1, choirlevel=0.9, drive=0.5, fold=0.2, filtdrive=0.3, lfo2rate=0.8, lfo2shape="SINE", alevel=0.5, avoices=3,
      adetune=5, aoct=-1, bwave="PULSE", boct=-1, bpw=0.3, blevel=0.3, bvoices=2, sublevel=0.5, cutoff=1100, reso=0.3, hallmix=0.3, halldecay=4,
      ensmix=0.15, ampattack=0.25, dlytime="1/4", abysspitch=-12,
      mm=[("LFO2", "VOWEL", 0.35), ("LFO1", "PITCH", 0.01), ("MOD WHL", "VOWEL", 0.4)], xp={11: ("HAND L", "VOWEL", 0.6)})
    N("Choir", "Icicle Novices", "pure", "High, thin, young voices with the formants shifted up and the body high-passed away; the vowel follows the keyboard, the Abyss a fifth above.",
      choirshift=0.8, vowel=0.7, choirlevel=0.8, filtmode="HP", cutoff=500, alevel=0.2, awave="TABLE", atable=0.8, aoct=1, avoices=4, bwave="TABLE",
      btable=0.9, boct=2, blevel=0.1, bvoices=2, abyssmix=0.35, abysspitch=7, abyssshimmer=0.55, abyssdecay=10, lfo2rate=0.12, sublevel=0.0,
      hallmix=0.5, ampattack=0.7, dlymix=0.1, dlytime="1/8D", noiselevel=0.06, noisecolor=0.9,
      mm=[("LFO2", "VOWEL", 0.2), ("KEY", "VOWEL", 0.3)])
    N("Choir", "Stutter Liturgy", "chopped", "A sung chord cut into sixths of a second by a key-synced square LFO, each slice on a different vowel, with dotted echoes filling the gaps.",
      lfo1rate=6, lfo1shape="SQUARE", lfo1sync="KEY", lfo2shape="S&H", lfo2rate=3, vowel=0.5, ampattack=0.15, dlymix=0.3, dlytime="1/8D",
      dlyfdbk=0.45, cutoff=3600, bwave="PULSE", bpw=0.3, blevel=0.2, bvoices=3, hallmix=0.4, halldecay=5, ensmix=0.2, abysspitch=12,
      mm=[("LFO1", "AMP", 0.8), ("LFO2", "VOWEL", 0.4)])
    N("Choir", "Vowel Cascade", "unfolding", "No two singers agree: the key and RANDOM give every voice its own vowel, and the second envelope slides them all open over three seconds.",
      vowel=0.15, env2attack=3.5, env2decay=3, env2sustain=0.3, awave="PULSE", apw=0.35, avoices=5, lfo2rate=0.2, bwave="PULSE", boct=1, bpw=0.2,
      blevel=0.15, bvoices=3, cutoff=3400, ampattack=0.5, dlymix=0.2, dlytime="1/4", abysspitch=5, abyssmix=0.1, hallmix=0.45,
      mm=[("KEY", "VOWEL", 0.5), ("RANDOM", "VOWEL", 0.4), ("ENV2", "VOWEL", 0.5), ("LFO2", "PULSE W", 0.3)])
    N("Choir", "Bronze Canticle", "burnished", "Voices through a second mouth: the choir and a soft FM bank inside a band-pass and the formant filter, which a very slow LFO reshapes.",
      f2mode="FORMANT", f2freq=0.65, f2res=0.6, f2mix=0.5, awave="FM", afmratio=2, afm=0.2, avoices=4, adetune=7, alevel=0.35, choirlevel=0.7,
      vowel=0.4, choirshift=-0.25, filtmode="BP", cutoff=1300, reso=0.2, lfo2rate=0.07, bwave="FM", bfmratio=3, bfm=0.2, boct=-1, blevel=0.2,
      bvoices=2, sublevel=0.3, drive=0.2, ampattack=1.1, hallmix=0.55, dlytime="1/4D", abysspitch=-12, abyssmix=0.1,
      mm=[("LFO2", "FILT2", 0.25), ("EVOLVE", "FM AMT", 0.15)])
    N("Choir", "Final Exhale Choir", "fading", "One long breath out: the choir swells for two and a half seconds, then the vowel closes and the level falls away into a spectral haze.",
      ampattack=2.5, ampdecay=5, ampsustain=0.3, amprelease=3.5, specmix=0.5, noiselevel=0.2, noisecolor=0.7, vowel=0.7, env2attack=2.5,
      env2decay=5, env2sustain=0.0, filtenv=0.3, cutoff=2200, lfo2rate=0.1, bwave="SAW", boct=-1, bvoices=6, blevel=0.25, hallmix=0.6,
      halldecay=9, abyssmix=0.2, abysspitch=-12, abyssdecay=10, dlytime="1/2",
      mm=[("ENV2", "VOWEL", -0.5), ("EVOLVE", "NOISE", 0.2), ("LFO2", "CHOIR", 0.15)])

    # ------------------------------------------------------------------ ARP (+8)
    N("Arp", "Prism Ladder", "refracting", "Every step lands on a different wavetable and the filter follows the pitch, so the pattern changes colour as it closes on the middle.",
      awave="TABLE", atable=0.5, avoices=2, adetune=5, lfo2rate=0.1, arpdir="CONVERGE", arpoct=3, bwave="TABLE", btable=0.8, boct=1, blevel=0.25,
      bvoices=2, cutoff=3800, ampdecay=0.35, ampsustain=0.1, dlymix=0.3, dlytime="1/8D", dlyspread=1.0, abysspitch=12, abyssmix=0.12, hallmix=0.3,
      mm=[("RANDOM", "A TABLE", 0.5), ("KEY", "CUTOFF", 0.25), ("LFO2", "A TABLE", 0.2)])
    N("Arp", "Rivet Regiment", "hammering", "Rivets going in up and down the hull: almost all struck metal, short and hard, in the DRIVE pattern.",
      metallevel=0.85, metaldecay=0.5, metaltone=0.5, metaloct=0, alevel=0.15, arppattern="DRIVE", arpdir="UPDN", arpgate=0.3, ampdecay=0.25,
      ampsustain=0.0, cutoff=3000, filtenv=0.4, bwave="PULSE", boct=-1, bpw=0.3, blevel=0.2, bvoices=2, sublevel=0.4, drive=0.25, hallmix=0.2,
      dlymix=0.15, dlytime="1/8", abysspitch=-12, mm=[("VELOCITY", "CUTOFF", 0.2), ("LFO2", "SPREAD", 0.3)])
    N("Arp", "Voltage Rosary", "chiming", "Bells counted one by one in the order you played them: ratio 4 FM that rings at the front of each step, with a shimmer above.",
      awave="FM", afmratio=4, afm=0.3, avoices=1, adetune=1, env2decay=0.2, arprate="1/8", arpdir="ORDER", arpgate=0.3, ampdecay=0.12,
      ampsustain=0.0, amprelease=0.15, bwave="FM", bfmratio=7, bfm=0.2, boct=1, blevel=0.2, bvoices=1, filtmode="LP12", cutoff=6000, filtenv=0.1,
      abyssmix=0.2, abysspitch=12, abyssshimmer=0.5, abyssdecay=8, hallmix=0.3, halldecay=5, sublevel=0.1, dlymix=0.1, dlytime="1/4",
      mm=[("ENV2", "FM AMT", 0.4), ("LFO2", "SPREAD", 0.3), ("VELOCITY", "FM AMT", 0.2)])
    N("Arp", "Broken Escalator", "lurching", "Four octaves downward in a triplet pattern with heavy swing: crushed pulses whose width jumps at random, like steps that are not all there.",
      arpswing=0.6, arppattern="TRIPLET", arpdir="DOWN", arpoct=4, awave="PULSE", apw=0.3, avoices=2, lfo2rate=4, lfo2shape="S&H", gritmix=0.3,
      gritbits=7, gritrate=5, bwave="SAW", boct=-1, blevel=0.3, bvoices=2, cutoff=2600, ampdecay=0.15, ampsustain=0.0, hallmix=0.2, dlymix=0.2,
      dlytime="1/8T", abysspitch=5, mm=[("LFO2", "PULSE W", 0.35), ("RANDOM", "CUTOFF", 0.2)])
    N("Arp", "Moth Swarm", "fluttering", "Thirty-second notes in random order over three octaves, tiny and high-passed: wings against a lamp, with the hall as the night around it.",
      level=0.9, arprate="1/32", arpdir="RANDOM", arpoct=3, arpgate=0.2, filtmode="HP", cutoff=600, awave="TABLE", atable=0.8, avoices=2,
      adetune=10, ampattack=0.002, ampdecay=0.08, ampsustain=0.0, amprelease=0.08, bwave="TABLE", btable=0.4, boct=1, blevel=0.2, bvoices=1,
      lfo2rate=0.25, hallmix=0.5, halldecay=5, dlymix=0.25, dlytime="1/16", sublevel=0.0, abysspitch=12, abyssmix=0.15,
      mm=[("LFO2", "CUTOFF", 0.2), ("RANDOM", "SPREAD", 0.5)])
    N("Arp", "Vowel Turnstile", "chanting", "A choir that takes turns: each off-beat step is sung on a vowel that RANDOM picks, up and down two octaves.",
      choirlevel=0.85, alevel=0.25, vowel=0.3, lfo2rate=0.15, arprate="1/8", arppattern="OFFBEAT", arpdir="UPDN", ampattack=0.01, ampdecay=0.35,
      ampsustain=0.2, amprelease=0.3, cutoff=3200, filtenv=0.3, bwave="PULSE", boct=-1, bpw=0.4, blevel=0.2, bvoices=2, hallmix=0.4, dlymix=0.25,
      dlytime="1/8D", abysspitch=7, mm=[("RANDOM", "VOWEL", 0.6), ("LFO2", "VOWEL", 0.2)])
    N("Arp", "Slow Nave Steps", "processional", "Quarter notes climbing three octaves in a great stone room: a soft table with a fifth above it, mostly hall and a shimmer.",
      arprate="1/4", arpoct=3, arpdir="UP", arpgate=0.6, awave="TABLE", atable=0.25, avoices=4, adetune=9, bwave="SAW", btune=7, bvoices=3,
      blevel=0.3, ampattack=0.01, ampdecay=0.3, ampsustain=0.05, amprelease=0.9, cutoff=1600, filtenv=0.5, env2decay=0.5, hallmix=0.5, halldecay=8,
      hallsize=1.0, abyssmix=0.2, abysspitch=12, abyssdecay=9, dlymix=0.2, dlytime="1/4D", sublevel=0.4, mm=[("EVOLVE", "A TABLE", 0.3)])
    N("Arp", "Squelch Turnpike", "rubbery", "One saw into a ladder about to whistle, in a syncopated up-and-down line; a slow triangle opens the road and closes it again.",
      avoices=1, adetune=1, aspread=0.0, cutoff=400, reso=0.75, filtenv=0.7, env2decay=0.14, env2sustain=0.0, filtdrive=0.4, drive=0.35,
      arppattern="SYNCOPATE", arpdir="UPDN", arpgate=0.55, lfo2rate=0.08, lfo2shape="TRI", bwave="PULSE", boct=-1, bpw=0.5, blevel=0.2, bvoices=1,
      sublevel=0.3, ampdecay=0.2, ampsustain=0.2, dlymix=0.25, dlytime="1/8D", dlyfdbk=0.45, hallmix=0.15, abysspitch=12,
      mm=[("LFO2", "CUTOFF", 0.2), ("VELOCITY", "CUTOFF", 0.2), ("RANDOM", "RESO", 0.1)])

    # ------------------------------------------------------------------ PULSE (+8)
    N("Pulse", "Piston Metronome", "pumping", "The DRIVE pattern on a pulse bank an octave down; the envelope pushes each step through the wavefolder, Impact adds the floor.",
      awave="PULSE", apw=0.5, avoices=3, adetune=5, aoct=-1, arppattern="DRIVE", fold=0.2, bwave="SAW", bvoices=3, blevel=0.4, sublevel=0.8,
      cutoff=600, filtenv=0.6, impact=0.35, lfo2rate=0.1, drive=0.35, hallmix=0.08, dlymix=0.05, dlytime="1/16", abysspitch=-12,
      mm=[("ENV2", "FOLD", 0.3), ("LFO2", "CUTOFF", 0.12)])
    N("Pulse", "Strobe Corridor", "strobing", "Sixteenth triplets through a resonant band-pass that a square LFO throws between two positions twice a second: light, dark, light.",
      filtmode="BP", cutoff=1200, reso=0.55, filtenv=0.35, lfo2rate=2, lfo2shape="SQUARE", lfo1rate=0.7, arprate="1/16T", arpgate=0.35, ampdecay=0.1, awave="PULSE",
      apw=0.5, avoices=2, bwave="PULSE", boct=1, bpw=0.2, blevel=0.3, bvoices=2, sublevel=0.5, hallmix=0.2, dlymix=0.2, dlytime="1/8T", abysspitch=7,
      mm=[("LFO2", "CUTOFF", 0.18), ("LFO1", "PULSE W", 0.3)])
    N("Pulse", "Midnight Courier", "rolling", "A running bass line in the order you hold the notes, two octaves, with a filter that takes twenty seconds to open and close again.",
      arpdir="ORDER", arpoct=2, arpgate=0.7, avoices=5, bwave="PULSE", boct=1, bpw=0.3, bvoices=3, blevel=0.35, lfo2rate=0.05, lfo2shape="TRI",
      cutoff=600, filtenv=0.5, env2decay=0.2, reso=0.35, ensmix=0.3, dlymix=0.3, dlytime="1/4D", dlyfdbk=0.4, sublevel=0.6, ampdecay=0.3,
      ampsustain=0.2, hallmix=0.2, abysspitch=12, mm=[("LFO2", "CUTOFF", 0.3)])
    N("Pulse", "Hydraulic Press", "stamping", "One stamp a beat: the pitch drops six semitones in a tenth of a second onto a stacked sub, with a burst of noise and a steel ring.",
      arppattern="SPARSE", arpgate=0.8, env3attack=0.001, env3decay=0.1, env3sustain=0.0, impact=0.7, sublevel=1.0, suboct=0.4, noiselevel=0.3,
      noisecolor=0.5, metallevel=0.3, metaldecay=0.6, metaltone=0.3, metaloct=-1, ampdecay=0.5, cutoff=900, filtenv=0.6, env2decay=0.25, drive=0.4,
      bwave="PULSE", boct=-1, blevel=0.4, bvoices=2, hallmix=0.25, halldecay=3, dlytime="1/8", abysspitch=-12,
      mm=[("ENV3", "PITCH", 0.5), ("ENV2", "NOISE", 0.3), ("LFO2", "SPREAD", 0.2)])
    N("Pulse", "Chainlink Run", "rattling", "A downward triplet-pattern run of FM plucks through a resonant comb: every step rattles the fence it runs along.",
      awave="FM", afmratio="1.5", afm=0.35, avoices=2, adetune=4, arppattern="TRIPLET", arpdir="DOWN", arpoct=2, f2mode="COMB", f2freq=0.6,
      f2res=0.7, f2mix=0.4, lfo2rate=0.13, bwave="FM", bfmratio=3, bfm=0.2, boct=1, blevel=0.2, bvoices=1, cutoff=2000, filtenv=0.4, sublevel=0.5,
      hallmix=0.15, dlymix=0.2, dlytime="1/8D", abysspitch=5, mm=[("ENV2", "FM AMT", 0.35), ("LFO2", "FILT2", 0.1)])
    N("Pulse", "Pressure Valve", "venting", "A syncopated industrial line: each step is a thin pulse and a jet of noise that the envelope crushes and folds as it opens.",
      noiselevel=0.4, noisecolor=0.7, awave="PULSE", apw=0.2, avoices=2, alevel=0.6, gritmix=0.2, gritbits=6, gritrate=8, fold=0.15,
      arppattern="SYNCOPATE", lfo2rate=0.2, bwave="SAW", boct=-1, blevel=0.3, bvoices=2, cutoff=1800, reso=0.4, filtenv=0.5, sublevel=0.5,
      ampdecay=0.15, hallmix=0.15, dlymix=0.15, dlytime="1/16", abysspitch=-12,
      mm=[("ENV2", "GRIT", 0.5), ("ENV2", "FOLD", 0.3), ("LFO2", "NOISE", 0.3)])
    N("Pulse", "Low Tide Motor", "submerged", "Felt more than heard: eighth triplets of almost pure sub under a 220 Hz filter, swelling and sinking once every four seconds.",
      awave="TABLE", atable=0.0, avoices=1, adetune=1, aspread=0.0, alevel=0.6, sublevel=1.0, suboct=0.5, arprate="1/8T", arpgate=0.7,
      filtmode="LP12", cutoff=220, filtenv=0.3, env2decay=0.2, reso=0.1, lfo2rate=0.25, lfo2shape="SINE", bwave="TABLE", btable=0.15, boct=1,
      blevel=0.1, bvoices=1, ampdecay=0.3, ampsustain=0.3, hallmix=0.2, halldecay=4, drive=0.1, impact=0.3, dlymix=0.0, dlytime="1/4",
      abysspitch=-12, mm=[("LFO2", "AMP", 0.4), ("LFO2", "SUB", 0.2)])
    N("Pulse", "Ember Dispatch", "glinting", "A bright up-and-down wavetable line over three octaves whose filter is different on every step (RANDOM and velocity), with wide dotted echoes.",
      arpdir="UPDN", arpoct=3, cutoff=1500, reso=0.45, filtenv=0.5, lfo2rate=0.07, awave="TABLE", atable=0.65, avoices=3, adetune=10, bwave="SAW", boct=1, bvoices=3,
      bdetune=14, blevel=0.3, sublevel=0.4, dlymix=0.35, dlytime="1/8D", dlyfdbk=0.45, dlyspread=1.0, ensmix=0.3, hallmix=0.25, ampdecay=0.2,
      abysspitch=12, abyssmix=0.08, mm=[("RANDOM", "CUTOFF", 0.25), ("VELOCITY", "CUTOFF", 0.15), ("LFO2", "CUTOFF", 0.15)])

    # ------------------------------------------------------------------ NOIR (+10)
    N("Noir", "Venetian Shadow", "striped", "Light through blinds: a dim pulse-width pad with a three-a-second tremor in the level and a dull, dotted echo.",
      awave="PULSE", apw=0.35, avoices=6, adetune=10, lfo2rate=3, lfo2shape="TRI", lfo1rate=0.3, bwave="SAW", boct=-1, bvoices=5, blevel=0.35,
      cutoff=1300, reso=0.25, ampattack=0.6, hallmix=0.45, halldamp=0.6, dlymix=0.15, dlytime="1/4D", dlytone=0.35, abysspitch=-12, sublevel=0.3,
      mm=[("LFO2", "AMP", 0.25), ("LFO1", "PULSE W", 0.3)])
    N("Noir", "Alley Reed", "smoky", "A reed played in a doorway: one narrow pulse through a fixed formant, breath on the attack, vibrato, and aftertouch to lean into it.",
      mode="LEGATO", glide=0.09, awave="PULSE", apw=0.18, avoices=1, adetune=1, aspread=0.1, f2mode="FORMANT", f2freq=0.45, f2res=0.5, f2mix=0.55,
      noiselevel=0.06, noisecolor=0.6, env2attack=0.01, env2decay=0.3, env2sustain=0.3, lfo1rate=5.2, cutoff=2300, filtenv=0.35, reso=0.2,
      bwave="PULSE", boct=-1, bpw=0.3, blevel=0.15, bvoices=1, ampattack=0.04, ampdecay=0.8, ampsustain=0.8, amprelease=0.4, ensmix=0.1,
      hallmix=0.5, halldecay=5, dlymix=0.15, dlytime="1/4", abysspitch=5, sublevel=0.1, drive=0.2,
      mm=[("ENV2", "NOISE", 0.12), ("LFO1", "PITCH", 0.03), ("VELOCITY", "FILT2", 0.15), ("AFTERTCH", "CUTOFF", 0.3)])
    N("Noir", "Switchblade Brass", "stabbing", "A brass section sting: saws in two octaves, a filter that snaps open in fifty milliseconds and velocity deciding how hard it cuts.",
      avoices=7, adetune=11, bwave="SAW", boct=-1, bvoices=5, bdetune=9, blevel=0.6, cutoff=500, filtenv=0.75, env2attack=0.05, env2decay=0.45,
      env2sustain=0.35, ampattack=0.015, ampdecay=0.8, ampsustain=0.7, amprelease=0.35, reso=0.2, drive=0.3, filtdrive=0.3, lfo1rate=5.5,
      ensmix=0.15, hallmix=0.3, halldecay=3.5, dlymix=0.08, dlytime="1/8D", abysspitch=7, sublevel=0.3,
      mm=[("VELOCITY", "CUTOFF", 0.25), ("LFO1", "PITCH", 0.012), ("EVOLVE", "A DETUNE", 0.2)])
    N("Noir", "Stairwell Riser", "climbing", "Hold it for eight seconds: the pitch climbs an octave while an upper saw bank, the fold, the noise and the hall all come up with it.",
      env3attack=8, env3decay=2, env3sustain=1.0, blevel=0.1, bwave="SAW", boct=1, bvoices=7, bdetune=20, noiselevel=0.1, noisecolor=0.8,
      cutoff=400, filtenv=0.9, env2attack=8, env2decay=2, env2sustain=1.0, ampattack=3, avoices=12, adetune=22, lfo1rate=9, lfo1shape="SAW",
      hallmix=0.4, reso=0.3, abyssmix=0.2, abysspitch=12, dlymix=0.1, dlytime="1/16", sublevel=0.3,
      mm=[("ENV3", "PITCH", 1.0), ("ENV3", "B LEVEL", 0.6), ("ENV3", "FOLD", 0.4), ("ENV3", "NOISE", 0.4), ("ENV3", "HALL", 0.3), ("LFO1", "AMP", 0.3)])
    N("Noir", "Smoke Room Keys", "mellow", "An electric piano at the end of the night: soft FM with a tine an octave up, velocity for the bark, a slow tremolo and a chorus.",
      voices=6, awave="FM", afmratio=1, afm=0.12, avoices=2, adetune=6, env2attack=0.001, env2decay=0.5, env2sustain=0.0, bwave="FM", bfmratio=7,
      bfm=0.15, boct=1, blevel=0.12, bvoices=1, ampattack=0.003, ampdecay=2.5, ampsustain=0.0, amprelease=0.6, lfo2rate=4.5, lfo2shape="SINE",
      filtmode="LP12", cutoff=2600, filtenv=0.2, ensmix=0.35, ensrate=0.6, hallmix=0.35, dlymix=0.1, dlytime="1/4", abysspitch=12, sublevel=0.15,
      drive=0.15, mm=[("VELOCITY", "FM AMT", 0.3), ("ENV2", "FM AMT", 0.25), ("LFO2", "AMP", 0.2)])
    N("Noir", "Fire Escape Bells", "distant", "Bells heard from the fire escape: a metal resonator an octave up with inharmonic FM, dotted echoes and a shimmer hanging over the street.",
      level=1.0, metallevel=0.7, metaldecay=0.93, metaltone=0.7, metaloct=1, awave="FM", afmratio=5, afm=0.25, avoices=1, alevel=0.4, env2attack=0.001,
      env2decay=0.8, env2sustain=0.0, bwave="FM", bfmratio="1.5", bfm=0.3, boct=1, blevel=0.2, bvoices=1, ampattack=0.002, ampdecay=3,
      ampsustain=0.0, amprelease=2, cutoff=6000, filtenv=0.1, dlymix=0.35, dlytime="1/4D", dlyfdbk=0.5, dlyspread=0.9, abyssmix=0.2, abysspitch=12,
      abyssshimmer=0.4, hallmix=0.45, sublevel=0.0, ensmix=0.15,
      mm=[("ENV2", "FM AMT", 0.3), ("LFO2", "SPREAD", 0.3), ("RANDOM", "FM AMT", 0.15)])
    N("Noir", "Long Black Car", "gliding", "A low legato line that slides between notes: saws over a bank an octave down, a dark ladder and the wheel for the headlights.",
      mode="LEGATO", glide=0.25, avoices=5, adetune=9, bwave="SAW", boct=-1, bvoices=3, bdetune=6, blevel=0.7, sublevel=0.5, cutoff=700, reso=0.3,
      filtenv=0.4, env2attack=0.08, env2decay=1.2, env2sustain=0.4, ampattack=0.02, ampdecay=1, ampsustain=0.9, amprelease=0.6, lfo1rate=4.8,
      lfo2rate=0.12, drive=0.3, ensmix=0.2, hallmix=0.3, halldecay=4, dlymix=0.12, dlytime="1/4", abysspitch=-12,
      mm=[("LFO2", "CUTOFF", 0.1), ("MOD WHL", "CUTOFF", 0.35), ("LFO1", "PITCH", 0.015)])
    N("Noir", "Dockside Strings", "bowed", "A string section through a deep, fast ensemble: saws in two octaves, a bow-speed attack, vibrato, and aftertouch for the upper desk.",
      avoices=6, adetune=10, bwave="SAW", boct=1, bvoices=5, bdetune=12, blevel=0.45, ensmix=0.8, ensdepth=0.9, ensrate=0.55, filtmode="LP12",
      cutoff=3600, filtenv=0.15, ampattack=0.35, amprelease=1.6, lfo1rate=5.6, hallmix=0.35, halldecay=4.5, sublevel=0.1, dlytime="1/4",
      abysspitch=12, noiselevel=0.03, noisecolor=0.7,
      mm=[("VELOCITY", "CUTOFF", 0.2), ("LFO1", "PITCH", 0.01), ("AFTERTCH", "B LEVEL", 0.3), ("EVOLVE", "SPREAD", 0.2)])
    N("Noir", "Back Room Organ", "spinning", "A table organ with a fifth on top and a click on every key, through an ensemble spinning like a fast rotor; the wheel is the overdrive.",
      voices=8, awave="TABLE", atable=0.12, avoices=2, adetune=3, bwave="TABLE", btable=0.3, btune=7, blevel=0.35, bvoices=1, sublevel=0.5,
      ensmix=0.7, ensdepth=0.85, ensrate=2.4, ampattack=0.004, ampdecay=0.5, ampsustain=0.9, amprelease=0.08, env3attack=0.001, env3decay=0.04,
      env3sustain=0.0, cutoff=3500, filtenv=0.0, drive=0.3, hallmix=0.25, halldecay=2.5, dlytime="1/8", abysspitch=12, drift=0.1,
      mm=[("ENV3", "B LEVEL", 0.4), ("MOD WHL", "DRIVE", 0.3), ("LFO2", "SPREAD", 0.2)])
    N("Noir", "Shattered Mirror Sting", "jarring", "The scare: two saw banks a tritone apart and a high metal ring hit once, the filter falling, triplet echoes and an Abyss an octave below.",
      mode="HIT", avoices=6, adetune=16, bwave="SAW", btune=6, bvoices=6, bdetune=14, blevel=0.8, noiselevel=0.1, noisecolor=0.9, ampattack=0.002,
      ampdecay=3.2, ampsustain=0.0, amprelease=2, cutoff=6000, filtenv=-0.4, env2attack=0.001, env2decay=2.5, env2sustain=0.0, metallevel=0.4,
      metaldecay=0.9, metaltone=0.9, metaloct=1, dlymix=0.35, dlytime="1/8T", dlyfdbk=0.55, dlyspread=1.0, abyssmix=0.3, abysspitch=-12,
      abyssdecay=9, lfo1rate=7, env3attack=2, hallmix=0.45, reso=0.3, sublevel=0.2, ensmix=0.2,
      mm=[("LFO1", "PITCH", 0.02), ("ENV3", "PITCH", -0.04)])

    # ------------------------------------------------------------------ the checks N() promises (see the comment above the first N)
    b_keys = {"bwave", "boct", "btune", "bvoices"}
    for name, (kw, mm) in NEW.items():
        words = name.split()
        assert 2 <= len(words) <= 3, f"{name}: a new name is two or three words"
        assert b_keys & set(kw), f"{name}: MASS brings in the B bank, so choose it (one of {sorted(b_keys)})"
        assert "dlytime" in kw and "abysspitch" in kw, f"{name}: DEPTH brings in the delay and the Abyss, so choose dlytime and abysspitch"
        assert any(src in ("LFO1", "LFO2", "EVOLVE") for src, _, _ in mm), f"{name}: MOTION needs an LFO or Evolve routed in the matrix"
    assert len(NEW) == 100, f"{len(NEW)} new presets"
