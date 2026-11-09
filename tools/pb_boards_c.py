"""Boards C: Ambient & Worship, Psych & Space, Bass & Acoustic."""


def boards(B):
    A = "Ambient & Worship"
    B(A, "Sunday Morning Wash", "warm", "Worship staple: soft push, dotted echo and a rising shimmer behind the chords.", 72,
      "tube_push DRIVE=0.2", "glass_amp GAIN=0.3", "cab_212", "dot_cascade FEEDBACK=0.4,MIX=0.3", "shimmer_cloud SHIMMER=0.35,MIX=0.35,DECAY=0.55")
    B(A, "Open Heaven", "airy", "Wide hall, soft octave shimmer and slow swell for big worship swells.", 68,
      "auto_swell SENSE=0.5,RISE=0.6", "glass_amp GAIN=0.3", "cab_212", "great_hall MIX=0.35,DECAY=0.55", "shimmer_cloud MIX=0.3")
    B(A, "Pad Lift", "padlike", "Hold Pad freezes chord tails into a held pad to play lead over.", 70,
      "glass_amp GAIN=0.3", "cab_212", "hold_pad SIZE=0.6,SPREAD=0.7,LEVEL=0.6", "bloom_verb MIX=0.35")
    B(A, "Stained Glass", "glittering", "Glassy reverb and ringing dotted delay for light-through-glass textures.", 76,
      "clean_lift MODE=BRIGHT", "glass_amp GAIN=0.3,TREBLE=0.65", "cab_112", "tap_four TIME=0.45,PATTERN=DOTTED,FEEDBACK=0.4,MIX=0.35",
      "glass_room SIZE=0.7,DECAY=0.7,MIX=0.4,SHIMMER=0.4")
    B(A, "Slow Tide", "swelling", "Volume-swell guitar into a slow wash: no pick attack at all.", 60,
      "auto_swell SENSE=0.4,RISE=0.8", "glass_amp GAIN=0.3", "cab_212", "slow_wash DECAY=0.7,MIX=0.5,MODE=SWELL")
    B(A, "Cloud Cover", "enveloping", "Pre-delayed hall and ping-pong echo for chord-pad ambience.", 66,
      "glow_comp SQUASH=0.35", "glass_amp GAIN=0.3", "cab_212", "pong_delay TIME=0.5,FEEDBACK=0.45,MIX=0.3", "cathedral MIX=0.35,DECAY=0.5")
    B(A, "Reverse Prayer", "ghostly", "Reverse echo into reverb: notes bloom into the room before the pick.", 64,
      "glass_amp GAIN=0.3", "cab_212", "reverse_echo TIME=0.6,FEEDBACK=0.4,MIX=0.45", "great_hall MIX=0.3")
    B(A, "Granular Light", "sparkling", "Grain cloud scatters notes into fireflies behind the dry guitar.", 72,
      "glass_amp GAIN=0.3", "cab_212", "grain_cloud SIZE=0.45,DENSITY=0.65,MIX=0.45,PITCH=0.6", "slow_wash MIX=0.35")
    B(A, "Infinite Plain", "endless", "Almost infinite decays: ring a chord and walk away.", 50,
      "glass_amp GAIN=0.3", "cab_212", "slow_wash DECAY=0.9,MIX=0.55,SIZE=0.8", "cathedral MIX=0.3,DECAY=0.8")
    B(A, "Tape Hymn", "aged", "Old-tape echo into a hall: the sound of a worn hymn record.", 66,
      "tape_heat DRIVE=0.3,WARMTH=0.55", "tweed_amp GAIN=0.3", "cab_112", "wobble_tape TIME=0.5,FEEDBACK=0.4,WOW=0.4,MIX=0.35", "great_hall MIX=0.25")
    B(A, "Bridge Builder", "building", "Pitch-up shimmer with a long delay that builds a worship bridge.", 80,
      "tube_push DRIVE=0.3", "glass_amp GAIN=0.4", "cab_212", "tap_four TIME=0.4,PATTERN=DOTTED,FEEDBACK=0.5,MIX=0.35",
      "shimmer_cloud SHIMMER=0.55,MIX=0.4,DECAY=0.6")
    B(A, "Sky Bender", "floating", "Slow vibrato-wash for hanging chords in the air.", 56,
      "swirl_vibe SPEED=0.2,INTENSITY=0.4,MODE=VIBRATO", "glass_amp GAIN=0.3", "cab_212", "bloom_verb MIX=0.4,SIZE=0.8")
    B(A, "Held Breath", "still", "Hold Pad with a long fall: sustained tones that decay like breath.", 58,
      "glass_amp GAIN=0.28", "cab_212", "hold_pad SIZE=0.7,SPREAD=0.8,LEVEL=0.7,FALL=0.8", "cathedral MIX=0.3")
    B(A, "Octave Halo", "angelic", "Octave-up shimmer plus fifth for angelic overtones.", 74,
      "glass_amp GAIN=0.3", "cab_212", "shimmer_cloud INTERVAL=OCT+FIFTH,SHIMMER=0.5,MIX=0.45,DECAY=0.65", "tape_echo TIME=0.5,ECHO=0.25")
    B(A, "Dual Dream", "layered", "Parallel delay and reverb with slow modulation for shimmering ambience.", 72,
      "chorale RATE=0.25,DEPTH=0.45", "glass_amp GAIN=0.3", "cab_212", "dual_space ORDER=PARALLEL,MIX=0.5,TIME=0.45,REPEATS=0.5,REVERB=0.6")
    P = "Psych & Space"
    B(P, "Phase Eclipse", "swirling", "Sweeping phaser over a gritty drive for 70s space-rock.", 96,
      "round_fuzz FUZZ=0.4", "tweed_amp GAIN=0.45", "cab_112", "phase_twelve RATE=0.2,DEPTH=0.7,FEEDBACK=0.5,MIX=0.5", "spring_tank MIX=0.25")
    B(P, "Acid Rotor", "trippy", "Rotary and fuzz for liquid acid-rock rhythm.", 90,
      "bender_fuzz FUZZ=0.5,SAG=0.6", "tweed_amp GAIN=0.4", "whirl_rotary DRIVE=0.4,MIX=0.8", "spring_tank MIX=0.25")
    B(P, "Moon Flange", "cosmic", "Flanger plus tape echo on a clean amp for drifting guitar clouds.", 82,
      "glass_amp GAIN=0.35", "cab_212", "jet_flanger RATE=0.12,WIDTH=0.7,REGEN=0.6,MIX=0.5", "tape_echo TIME=0.5,REPEATS=0.45,ECHO=0.4")
    B(P, "Ring of Fire", "metallic", "Ring modulator at low mix for bells and clangs.", 100,
      "glass_amp GAIN=0.35", "cab_112", "ring_core FREQ=0.45,MIX=0.35,RANGE=MID", "plate_hall MIX=0.2")
    B(P, "Space Echo Lab", "hovering", "Multi-head tape echo with heavy wow for classic spaced-out echo.", 76,
      "tape_heat DRIVE=0.3", "glass_amp GAIN=0.35", "cab_112", "tape_echo TIME=0.5,REPEATS=0.42,ECHO=0.42,WOW=0.5,HEADS=ALL", "spring_tank MIX=0.25")
    B(P, "Kosmic Fuzz", "krautrock", "Phased fuzz drone with plate: a motorik trance-rhythm bed.", 130,
      "wall_fuzz SUSTAIN=0.5", "tweed_amp GAIN=0.4", "cab_212", "phase_four SPEED=0.18,INTENSITY=BLOCK", "plate_hall MIX=0.2")
    B(P, "Freq Shifted Space", "alien", "Frequency shifting with feedback creates alien clouds.", 88,
      "glass_amp GAIN=0.35", "cab_212", "freq_shifter SHIFT=0.62,FEEDBACK=0.3,MIX=0.4", "great_hall MIX=0.3")
    B(P, "Backwards Guitar", "reversed", "Reverse echo and reverse reverb give the feel of backwards tape.", 92,
      "round_fuzz FUZZ=0.4", "tweed_amp GAIN=0.4", "cab_112", "reverse_echo TIME=0.55,FEEDBACK=0.35,MIX=0.5", "reverse_verb MIX=0.3")
    B(P, "Vinyl Haze", "hazy", "Warbling vinyl and a wobbly delay for dusty 60s psychedelia.", 84,
      "warble_vinyl RPM=0.35,DEPTH=0.4,MIX=0.7", "tweed_amp GAIN=0.4", "cab_112", "wobble_tape TIME=0.4,FEEDBACK=0.4,MIX=0.3")
    B(P, "Lava Lamp", "slow", "Slow random filter and long delay; wobbling lava-lamp lights.", 70,
      "glass_amp GAIN=0.35", "cab_212", "random_filter RATE=0.25,RESO=0.45,MIX=0.5", "tape_echo TIME=0.55,REPEATS=0.4,ECHO=0.35", "slow_wash MIX=0.3")
    B(P, "Tape Flute Dreams", "flutey", "Ensemble strings and vibrato mimic tape-flute pads.", 66,
      "glow_comp SQUASH=0.35", "tweed_amp GAIN=0.3", "ensemble_strings RATE=0.3,DEPTH=0.6,MIX=0.6", "great_hall MIX=0.25")
    B(P, "Haight Tremolo", "swaying", "Harmonic tremolo with fuzz for swaying 60s San Francisco gigs.", 110,
      "round_fuzz FUZZ=0.45", "tweed_amp GAIN=0.4", "cab_112", "harmonic_trem RATE=0.45,DEPTH=0.65", "spring_tank MIX=0.3")
    B(P, "Sitar-ish Drone", "droning", "Resonant fuzz with a chorus and echo suggests sympathetic strings.", 76,
      "fold_fuzz FUZZ=0.45,FOLD=0.35", "tweed_amp GAIN=0.4", "cab_112", "chorale RATE=0.3,DEPTH=0.5", "tape_echo TIME=0.45,ECHO=0.35")
    B(P, "Prog Echo Plains", "wide", "Pitch-shifting dot echo into a long hall for prog atmosphere.", 78,
      "mid_push BOOST=0.3", "amber_drive DRIVE=0.4", "brit_amp GAIN=0.45", "cab_212", "dot_cascade FEEDBACK=0.5,PITCH=0.75,MIX=0.4", "great_hall MIX=0.25")

    BA = "Bass & Acoustic"
    B(BA, "Foundation Bass", "solid", "Clean, compressed DI-style bass tone with a clear low end.", 100,
      "studio_comp THRESHOLD=0.4,RATIO=0.3,MAKEUP=0.3", "bass_deck GAIN=0.35", "cab_bass")
    B(BA, "Growl Bass", "gritty", "Overdriven bass with grind in the mids.", 112,
      "fold_fuzz FUZZ=0.4,FOLD=0.3,LEVEL=0.5", "bass_deck GAIN=0.5,MID=0.55", "cab_bass")
    B(BA, "Sub Octave Bass", "huge", "Octave down thickens the low end for synth-bass-like weight.", 90,
      "sub_octaver DRY=0.6,OCT -1=0.7,OCT -2=0.2", "bass_deck GAIN=0.3", "cab_bass HIGH CUT=0.6", output=0.5)
    B(BA, "Vintage Thump", "round", "Warm, dark, flat-wound-like thump with tape saturation.", 96,
      "tape_heat DRIVE=0.3,WARMTH=0.6,HEAD BUMP=0.6", "bass_deck GAIN=0.3,TREBLE=0.35", "cab_bass HIGH CUT=0.5")
    B(BA, "Slap Slap", "poppy", "Scooped, punchy slap-bass tone.", 120,
      "fast_grip INPUT=0.45,ATTACK=0.2", "bass_deck GAIN=0.35,MID=0.35,TREBLE=0.65", "cab_bass")
    B(BA, "Punk Pick Bass", "driving", "Midrange pick-bass with a bit of crunch.", 170,
      "slam_dist DIST=0.35,TONE=0.5", "bass_deck GAIN=0.45", "cab_bass")
    B(BA, "Dub Bass", "deep", "Deep low-passed dub bass with a spring touch.", 70,
      "warm_pre GAIN=0.3,BASS=0.65", "bass_deck GAIN=0.3,TREBLE=0.25", "cab_bass HIGH CUT=0.35", "spring_tank MIX=0.1")
    B(BA, "Fretless Dreams", "singing", "Chorused fretless-style tone with a plate.", 84,
      "opto_level PEAK REDUCTION=0.4", "bass_deck GAIN=0.3", "cab_bass", "chorale RATE=0.2,DEPTH=0.35", "plate_hall MIX=0.15")
    B(BA, "Fuzz Bass Riot", "ugly", "Fuzz bass with a mid honk for post-punk and stoner rock.", 128,
      "wall_fuzz SUSTAIN=0.6,TONE=0.4", "bass_deck GAIN=0.4", "cab_bass")
    B(BA, "Wood Strum", "natural", "Acoustic DI sparkle with a compressed attack and hall hint.", 102,
      "glow_comp SQUASH=0.35", "wood_di GAIN=0.25,TREBLE=0.55", "cab_tiny HIGH CUT=0.9", "room_tone MIX=0.15")
    B(BA, "Fingerstyle Air", "intimate", "Open, airy acoustic fingerpicking tone with a bit of plate.", 92,
      "clean_buffer TILT=0.55", "wood_di GAIN=0.2,BASS=0.45", "cab_tiny", "plate_hall DECAY=0.3,MIX=0.2")
    B(BA, "Piezo Fix", "corrective", "Notches the piezo quack and adds body: tilt, EQ and a hint of room.", 100,
      "sweep_eq LOW=0.62,MID=0.35,MID FREQ=0.45,HIGH=0.5", "wood_di GAIN=0.25", "cab_tiny", "room_tone MIX=0.12")
    B(BA, "Coffeehouse", "warm", "Intimate coffeehouse acoustic: soft comp, warm DI, small hall.", 88,
      "studio_comp THRESHOLD=0.45,RATIO=0.25,MAKEUP=0.3", "warm_pre GAIN=0.3", "wood_di GAIN=0.25", "cab_tiny", "room_tone MIX=0.2")
    B(BA, "Steel String Shine", "bright", "Bright shimmering steel-string with a short slap.", 116,
      "treble_booster GAIN=0.15,TONE=0.6,LEVEL=0.45", "wood_di GAIN=0.25,TREBLE=0.6", "cab_tiny", "slap_back TIME=0.25,MIX=0.15")