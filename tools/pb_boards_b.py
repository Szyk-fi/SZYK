"""Boards B: Hard Rock & Metal, Lead & Solo, Funk Reggae & Jazz, Shoegaze & Post-Rock."""


def boards(B):
    H = "Hard Rock & Metal"
    B(H, "Chug Machine", "tight", "Palm-muted metal rhythm: tight boosted front end, gate and a scooped wall cab.", 160,
      "quiet_gate THRESHOLD=0.65,RELEASE=0.3", "tube_push DRIVE=0.3,BASS=0.35,TREBLE=0.6", "iron_amp GAIN=0.6,MID=0.3,MASTER=0.5",
      "cab_412 MIC=0.4", "seven_band 100=0.55,400=0.35,3.2K=0.65")
    B(H, "Razor Rhythm", "sharp", "Modern thrash rhythm: tight low end, hot mids and a clamped gate.", 190,
      "iron_metal DIST=0.5,LOW=0.4,HIGH=0.6,LEVEL=0.5", "quiet_gate THRESHOLD=0.7", "iron_amp GAIN=0.5,MID=0.4", "cab_412")
    B(H, "Hammer Down", "heavy", "Mid-scooped classic heavy metal riffing with some room around.", 140,
      "treble_booster GAIN=0.4,TONE=0.55", "roar_amp GAIN=0.6,MID=0.45,MASTER=0.55", "cab_412", "room_tone MIX=0.1")
    B(H, "Hard Rock Wall", "massive", "Big hard-rock wall of sound: pushed roar stack and sag.", 118,
      "gilded_boost GAIN=0.5", "roar_amp GAIN=0.65", "cab_412 ROOM=0.2", "plate_hall MIX=0.1")
    B(H, "NWOBHM Gallop", "galloping", "Fast gallop riffing, mid-forward crunch in the spirit of 80s British metal.", 170,
      "orange_dist DIST=0.45,TONE=0.55", "brit_amp GAIN=0.6,MASTER=0.55", "cab_412", "room_tone MIX=0.12")
    B(H, "Djent Pocket", "tight", "Ultra tight low-end percussive palm mutes with expander and presence.", 150,
      "opening_expander THRESHOLD=0.75,RATIO=0.5", "iron_metal DIST=0.55,LOW=0.35,HIGH=0.55", "iron_amp GAIN=0.55,PRESENCE=0.65",
      "cab_412 LOW CUT=0.15", "hard_ceiling GAIN=0.3,CEILING=0.85")
    B(H, "Black Static", "icy", "Thin raging high-gain tremolo-picked tone with a cold reverb.", 200,
      "iron_metal DIST=0.7,LOW=0.3,HIGH=0.7", "furnace_amp GAIN=0.6,BASS=0.4", "cab_412 LOW CUT=0.2", "great_hall MIX=0.2,DECAY=0.5")
    B(H, "Death Grind", "brutal", "Crushing downtuned-feeling grind, heavy low mids and a hard gate.", 175,
      "quiet_gate THRESHOLD=0.7,MODE=CHOKE", "slam_dist DIST=0.7,CLIPPING=HARD", "iron_amp GAIN=0.7,MID=0.4", "cab_412")
    B(H, "Stoner Heavyweight", "fuzzy", "Fuzz into a big amp for stoner-rock riffs.", 100,
      "wall_fuzz SUSTAIN=0.6,TONE=0.4,MIDS=0.4", "roar_amp GAIN=0.4,BASS=0.6", "cab_412", "spring_tank MIX=0.15")
    B(H, "Mid Scoop Riff", "scooped", "Classic scooped-mid rhythm with seven-band shaping.", 144,
      "crunch_box GAIN=0.5,VOICE=TIGHT", "iron_amp GAIN=0.55,MID=0.3", "cab_412", "seven_band 200=0.5,800=0.3,6.4K=0.7")
    B(H, "Groove Metal Crunch", "chunky", "Mid-tempo chunk with a dry hall of 90s groove metal.", 110,
      "rodent_dist DISTORTION=0.45,FILTER=0.4", "roar_amp GAIN=0.55,MID=0.5", "cab_412", "plate_hall MIX=0.1")
    B(H, "Sleaze Lead Rhythm", "snarly", "Hard rock rhythm with chorus shimmer for 80s hair-band riffing.", 130,
      "treble_booster GAIN=0.35", "brit_amp GAIN=0.6", "cab_412", "chorale RATE=0.3,DEPTH=0.35", "plate_hall MIX=0.15")
    B(H, "Industrial Chop", "robotic", "Gated chopped riffs with a trance gate for stutter-metal.", 140,
      "slam_dist DIST=0.55", "iron_amp GAIN=0.5", "cab_412", "trance_gate RATE=0.55,DEPTH=0.9,PATTERN=GALLOP")
    B(H, "Thrash Lead Rhythm", "fast", "Fast aggressive crunch with a short echo for thrash solos over rhythm.", 185,
      "orange_dist DIST=0.55", "roar_amp GAIN=0.6", "cab_412", "pong_delay TIME=0.25,FEEDBACK=0.2,MIX=0.15")
    B(H, "Hall of Anvils", "epic", "Epic power-metal rhythm with a big hall and a touch of doubling.", 150,
      "treble_booster GAIN=0.3", "roar_amp GAIN=0.55", "cab_412", "voice_double SPREAD=0.4,MIX=0.3", "great_hall MIX=0.2,DECAY=0.5")

    L = "Lead & Solo"
    B(L, "Singing Lead", "sustained", "Sustained singing lead: compressed drive, brit amp, tape echo and hall.", 100,
      "long_sustain SUSTAIN=0.5", "amber_drive DRIVE=0.5,TONE=0.5", "furnace_amp GAIN=0.55", "cab_412", "tape_echo TIME=0.4,REPEATS=0.35,ECHO=0.35",
      "great_hall MIX=0.18")
    B(L, "Shred Machine", "fast", "Tight high-gain with low noise for fast legato and sweeps.", 150,
      "quiet_gate THRESHOLD=0.6", "tube_push DRIVE=0.5", "furnace_amp GAIN=0.65", "cab_412", "twin_delay TIME A=0.3,TIME B=0.4,MIX=0.15")
    B(L, "Slow Bend Soar", "expressive", "Soaring slow bends in the spirit of 70s prog solos: mid push, delay, reverb.", 70,
      "mid_push BOOST=0.4,FREQ=0.55", "round_fuzz FUZZ=0.5,LEVEL=0.5", "brit_amp GAIN=0.5", "cab_212", "dot_cascade FEEDBACK=0.35,MIX=0.3",
      "plate_hall MIX=0.2")
    B(L, "Octave Scream", "screaming", "Octave-up fuzz lead that cuts through any band.", 108,
      "octa_fuzz FUZZ=0.55,OCTAVE=0.6,TONE=0.5", "brit_amp GAIN=0.5", "cab_212", "slap_back MIX=0.2")
    B(L, "Harmony Twin Lead", "harmonised", "Instant twin-guitar harmony a third up for classic twin-lead lines.", 130,
      "crunch_box GAIN=0.5", "interval_harmony VOICE 1=0.67,LEVEL 1=0.55,DRY=0.9", "brit_amp GAIN=0.55", "cab_412", "plate_hall MIX=0.15")
    B(L, "Fifth Lead", "power", "Fifth harmony makes any riff sound huge.", 124,
      "tube_push DRIVE=0.4", "interval_harmony VOICE 1=0.79,LEVEL 1=0.5,DRY=0.9", "roar_amp GAIN=0.5", "cab_412")
    B(L, "Whammy Dive", "wild", "Pitch bender drops with a fuzz lead for dive-bomb gestures.", 128,
      "bender_fuzz FUZZ=0.5", "pitch_bender POSITION=0.3,MIX=0.8", "brit_amp GAIN=0.5", "cab_212", "slap_back MIX=0.2")
    B(L, "Wah Solo", "vocal", "Crying wah into a singing drive for expressive leads.", 98,
      "cry_wah POSITION=0.4,RESONANCE=0.6,MIX=0.9", "amber_drive DRIVE=0.55", "furnace_amp GAIN=0.5", "cab_412", "tape_echo ECHO=0.25")
    B(L, "Neo-Soul Lead", "smooth", "Warm overdriven lead with chorus and a gentle slapback.", 82,
      "blue_keys GAIN=0.45,VOICING=FAT", "glass_amp GAIN=0.5", "cab_212", "chorale RATE=0.2,DEPTH=0.3", "slap_back MIX=0.2", "plate_hall MIX=0.15")
    B(L, "Dotted Eighth Lead", "rhythmic", "U2-style dotted-eighth pulse delay lead.", 124,
      "clean_lift MODE=BRIGHT", "glass_amp GAIN=0.4,TREBLE=0.65", "cab_212", "tap_four TIME=0.4,PATTERN=DOTTED,FEEDBACK=0.35,MIX=0.35")
    B(L, "Octave Down Lead", "thick", "Octave pair thickens single-note leads.", 110,
      "gilded_boost GAIN=0.4", "octave_pair OCTAVE DOWN=0.5,OCTAVE UP=0.25,DRY=0.7", "brit_amp GAIN=0.5", "cab_412")
    B(L, "Slow Gain Solo", "gooey", "Compressed saturated solo tone with long decay, fits slow hymns and anthems.", 66,
      "glow_comp SQUASH=0.5", "amber_drive DRIVE=0.55", "furnace_amp GAIN=0.55", "cab_212", "slow_wash DECAY=0.4,MIX=0.2", "tape_echo TIME=0.45,ECHO=0.25")
    B(L, "Germanium Lead", "vintage", "Germanium fuzz with the guitar volume rolled up for 60s psychedelic leads.", 88,
      "round_fuzz FUZZ=0.7,LEVEL=0.5,TRANSISTORS=GERMANIUM", "tweed_amp GAIN=0.5", "cab_112", "spring_tank MIX=0.25", "tape_echo ECHO=0.2")
    B(L, "Rotary Lead", "organic", "Rotary-speaker lead for an organ-like swirl on top of the band.", 90,
      "amber_drive DRIVE=0.5", "brit_amp GAIN=0.5", "whirl_rotary DRIVE=0.3,MIX=0.7", "plate_hall MIX=0.15")
    F = "Funk, Reggae & Jazz"
    B(F, "Chicken Scratch", "choppy", "Fast comp, bright amp and a touch of wah for tight funk scratching.", 108,
      "fast_grip INPUT=0.5,OUTPUT=0.5,ATTACK=0.15", "cry_wah POSITION=0.45,RESONANCE=0.4,MIX=0.5", "glass_amp GAIN=0.3,BRIGHT=ON", "cab_212")
    B(F, "Auto Wah Funk", "quacky", "Envelope filter on a clean amp for classic funk quack.", 100,
      "squeeze_comp BLEND=0.8", "quack_filter SENSITIVITY=0.55,PEAK=0.5,MIX=0.7", "glass_amp GAIN=0.3", "cab_212")
    B(F, "Reggae Skank", "offbeat", "Off-beat skank with harmonic tremolo and deep spring.", 76,
      "glass_amp GAIN=0.25,BASS=0.55", "cab_212", "harmonic_trem RATE=0.4,DEPTH=0.5", "spring_tank MIX=0.35,DECAY=0.6")
    B(F, "Dub Chamber", "dubby", "Dub echo with heavy tape feedback and ducked repeats.", 72,
      "tape_heat DRIVE=0.25", "glass_amp GAIN=0.25", "cab_112", "tape_echo TIME=0.55,REPEATS=0.5,ECHO=0.45,TREBLE=0.35,HEADS=H1+3",
      "spring_tank MIX=0.3")
    B(F, "Rock Steady Pulse", "sweet", "Gentle tremolo and a plain spring tank for rock-steady strums.", 80,
      "glow_comp SQUASH=0.3", "glass_amp GAIN=0.25", "cab_212", "pulse_trem RATE=0.3,DEPTH=0.35", "spring_tank MIX=0.25")
    B(F, "Jazz Box", "round", "Dark round archtop tone: tilt balance, warm preamp and low reverb.", 120,
      "warm_pre GAIN=0.3,BASS=0.55,TREBLE=0.35", "tilt_balance TILT=0.3", "wood_di GAIN=0.3", "cab_112 HIGH CUT=0.6", "room_tone SIZE=0.3,MIX=0.15")
    B(F, "Bebop Clean", "clear", "Clear, articulate clean for fast bebop lines.", 160,
      "clean_buffer TILT=0.5", "glass_amp GAIN=0.2,TREBLE=0.5", "cab_212", "plate_hall DECAY=0.25,MIX=0.12")
    B(F, "Smooth Jazz Chorus", "glossy", "Glossy chorus on a dark clean amp: 80s smooth-jazz sheen.", 90,
      "squeeze_comp BLEND=0.7", "glass_amp GAIN=0.25,TREBLE=0.5", "cab_212", "chorale RATE=0.2,DEPTH=0.5,DUAL TAP=ON", "great_hall MIX=0.2")
    B(F, "Pocket Swing", "acoustic", "Dry bright small-body jazz tone with a little compression and no tails.", 150,
      "studio_comp THRESHOLD=0.4,RATIO=0.35,MAKEUP=0.35", "wood_di GAIN=0.3,TREBLE=0.55", "cab_tiny")
    B(F, "Wah Pocket", "groovy", "Half-open wah and a clean amp for 70s TV-theme rhythm.", 102,
      "cry_wah POSITION=0.55,RESONANCE=0.45,MIX=0.8", "glass_amp GAIN=0.3", "cab_212", "slap_back MIX=0.1")
    B(F, "Soul Revue", "warm", "Warm tweed with vibe-like swirl for old-school soul comping.", 90,
      "squeeze_comp BLEND=0.8", "tweed_amp GAIN=0.3,TREBLE=0.45", "cab_112", "swirl_vibe SPEED=0.35,INTENSITY=0.5,MODE=VIBRATO", "spring_tank MIX=0.25")
    B(F, "Offbeat Skip", "bouncy", "Tight bouncy strum with a short plate and slap.", 160,
      "glass_amp GAIN=0.3,BRIGHT=ON", "cab_112", "slap_back TIME=0.25,MIX=0.25", "plate_hall DECAY=0.2,MIX=0.12")
    B(F, "Lovers Rock", "sensual", "Slow vibrato-and-spring dreaminess, big warm bottom.", 64,
      "warm_pre GAIN=0.3,BASS=0.6", "glass_amp GAIN=0.25,BASS=0.55", "cab_212", "chorale RATE=0.2,DEPTH=0.35", "spring_tank MIX=0.3,DECAY=0.55")
    B(F, "Bossa Nylon", "soft", "Soft rounded DI-style tone for bossa chords with a faint room.", 120,
      "wood_di GAIN=0.25,BASS=0.5", "tilt_balance TILT=0.4", "cab_tiny HIGH CUT=0.7", "room_tone SIZE=0.25,MIX=0.12")
    B(F, "Talk Filter Funk", "vocal", "Vowel talker adds a human vocal vibe to funky riffs.", 106,
      "fast_grip OUTPUT=0.5", "vowel_talker VOWEL=0.3,SWEEP=0.35,MIX=0.7", "glass_amp GAIN=0.3", "cab_212")
    S = "Shoegaze & Post-Rock"
    B(S, "Wall of Bloom", "huge", "Fuzz into a long bloom reverb for classic shoegaze wall of sound.", 80,
      "fold_fuzz FUZZ=0.55,FOLD=0.3,LEVEL=0.5", "glass_amp GAIN=0.5", "cab_212", "bloom_verb SIZE=0.8,SWELL=0.55,MIX=0.5,DECAY=0.7")
    B(S, "Cathedral Fuzz", "cavernous", "Fuzz through a cathedral: a one-note chord feels like a hymn.", 70,
      "wall_fuzz SUSTAIN=0.6,TONE=0.45", "glass_amp GAIN=0.45", "cab_212", "cathedral MIX=0.4,DECAY=0.6")
    B(S, "Jet Wash", "swooshing", "Flanger into reverb with fuzz grit for dazed guitar noise.", 90,
      "round_fuzz FUZZ=0.5", "glass_amp GAIN=0.4", "cab_212", "jet_flanger RATE=0.1,WIDTH=0.7,REGEN=0.6,MIX=0.5", "slow_wash MIX=0.35")
    B(S, "Reverse Bloom", "ghostly", "Reverse reverb swells under a clean arpeggio.", 76,
      "glass_amp GAIN=0.3", "cab_212", "reverse_verb SIZE=0.7,BUILD=0.6,MIX=0.5,DECAY=0.6", "plate_hall MIX=0.2")
    B(S, "Pitch Bent Dream", "woozy", "Detuned wobble and swirling vibrato for sick-sounding shoegaze.", 84,
      "micro_detune AMOUNT=0.5,MIX=0.5", "glass_amp GAIN=0.35", "cab_212", "swirl_vibe SPEED=0.25,INTENSITY=0.6,MODE=VIBRATO", "great_hall MIX=0.3,DECAY=0.5")
    B(S, "Slow Build Crescendo", "building", "Swelling post-rock guitar with echoes layering up.", 66,
      "auto_swell SENSE=0.5,RISE=0.7", "glass_amp GAIN=0.35", "cab_212", "tape_echo TIME=0.5,REPEATS=0.5,ECHO=0.5", "bloom_verb MIX=0.4")
    B(S, "Octave Cloud", "celestial", "Octave-up shimmer cloud for post-rock leads.", 72,
      "glass_amp GAIN=0.35", "cab_212", "shimmer_cloud SHIMMER=0.5,MIX=0.45,DECAY=0.6", "tape_echo ECHO=0.25")
    B(S, "Dual Space Drone", "droning", "Series delay-then-reverb for infinite washes on held chords.", 60,
      "tube_push DRIVE=0.25", "glass_amp GAIN=0.35", "cab_212", "dual_space MIX=0.5,TIME=0.5,REPEATS=0.55,REVERB=0.6,ORDER=DLY>REV")
    B(S, "Ringing Fifths", "open", "Open fifths and a spring shimmer for post-rock chords.", 88,
      "interval_harmony VOICE 1=0.79,LEVEL 1=0.35,DRY=1.0", "glass_amp GAIN=0.3", "cab_212", "plate_hall MIX=0.3,DECAY=0.5")
    B(S, "Trem Wash", "pulsing", "Deep tremolo and big reverb for brooding dynamics.", 82,
      "gilded_boost GAIN=0.3", "glass_amp GAIN=0.4", "cab_212", "opto_trem RATE=0.3,DEPTH=0.65", "bloom_verb SIZE=0.7,MIX=0.4")
    B(S, "Post-Rock Rise", "climbing", "Crunch with an echo and delay on a long runway build.", 100,
      "orange_dist DIST=0.3,LEVEL=0.5", "brit_amp GAIN=0.45", "cab_212", "tap_four TIME=0.45,PATTERN=DOTTED,FEEDBACK=0.45,MIX=0.35", "great_hall MIX=0.25")
    B(S, "Grain Haze", "hazy", "Grain cloud under a clean amp for granular fog.", 68,
      "glass_amp GAIN=0.3", "cab_212", "grain_cloud SIZE=0.5,DENSITY=0.6,MIX=0.4", "bloom_verb MIX=0.3")
    B(S, "Vapour Feedback", "aching", "Bright feedback-prone fuzz with ping-pong echo for dreamy noise-rock.", 92,
      "fold_fuzz FUZZ=0.6", "iron_amp GAIN=0.4", "cab_212", "pong_delay TIME=0.45,FEEDBACK=0.55,MIX=0.35", "plate_hall MIX=0.3")
    B(S, "Frost Ambience", "cold", "Cold glassy reverb and slow shimmer for icy ambient picking.", 64,
      "clean_lift MODE=BRIGHT", "glass_amp GAIN=0.3,TREBLE=0.65", "cab_112", "glass_room SIZE=0.7,DECAY=0.7,MIX=0.4", "shimmer_cloud MIX=0.25")
