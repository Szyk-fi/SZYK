"""Boards A: Clean & Country, Jangle & Surf, Blues & Crunch, Classic Rock."""


def boards(B):
    C = "Clean & Country"
    B(C, "Front Porch", "warm", "Squeezed country chime into a glassy clean amp with a short spring and a hint of slap.", 100,
      "squeeze_comp SENSITIVITY=0.55,OUTPUT=0.5,BLEND=0.7", "glass_amp GAIN=0.3,TREBLE=0.6,MASTER=0.55", "cab_212",
      "spring_tank MIX=0.2,DECAY=0.4", "slap_back TIME=0.3,MIX=0.2")
    B(C, "Pickin' Parlour", "bright", "Snappy comp, bright clean amp and a small room: fingerstyle and chicken pickin' detail.", 110,
      "studio_comp THRESHOLD=0.5,RATIO=0.3,ATTACK=0.5,MAKEUP=0.3", "glass_amp GAIN=0.25,BRIGHT=ON,TREBLE=0.65", "cab_112 MIC=0.4",
      "room_tone SIZE=0.3,MIX=0.18")
    B(C, "Nashville Sheen", "polished", "Studio-clean Nashville tone: opto levelling, a touch of tube push and plate shine.", 96,
      "opto_level PEAK REDUCTION=0.45,GAIN=0.5", "tube_push DRIVE=0.2,TREBLE=0.55", "glass_amp GAIN=0.3,MASTER=0.5", "cab_212",
      "plate_hall DECAY=0.3,MIX=0.18,ROOM=PLATE")
    B(C, "Twang Barn", "twangy", "Tweed-flavoured twang with spring splash, built for hybrid-picked double stops.", 120,
      "squeeze_comp SENSITIVITY=0.45,BLEND=0.8", "tweed_amp GAIN=0.35,TREBLE=0.6,MASTER=0.6", "cab_112 MIC=0.35",
      "spring_tank MIX=0.28,DWELL=0.55,TANK=MEDIUM")
    B(C, "Slapback Alley", "rockabilly", "Short tape slap on a clean tweed: stand-up-bass era rhythm and pickin'.", 140,
      "tweed_amp GAIN=0.4,MASTER=0.6", "cab_112", "slap_back TIME=0.4,REPEATS=0.3,MIX=0.5,CHARACTER=TAPE", "spring_tank MIX=0.15")
    B(C, "Pedal Steel Dream", "singing", "Volume swells and glowing chorus-less reverb to fake a pedal steel sigh.", 72,
      "auto_swell SENSE=0.5,RISE=0.55", "glow_comp SQUASH=0.4", "glass_amp GAIN=0.25,TREBLE=0.45", "cab_212",
      "plate_hall DECAY=0.5,MIX=0.3", "bucket_echo BLEND=0.2,FEEDBACK=0.3")
    B(C, "Dobro Moon", "hollow", "Mid-hump boost and a tiny cab simulate resonator bite for slide and lap licks.", 90,
      "mid_push BOOST=0.5,FREQ=0.55,WIDTH=0.5,LEVEL=0.45", "warm_pre GAIN=0.35", "cab_tiny", "slap_back TIME=0.3,MIX=0.25,CHARACTER=WARM")
    B(C, "Chicken Pickin'", "snappy", "Fast compressor attack and bright amp for percussive hybrid-picking snap.", 132,
      "fast_grip INPUT=0.5,OUTPUT=0.5,ATTACK=0.15,RELEASE=0.3", "treble_booster GAIN=0.2,TONE=0.6,LEVEL=0.45",
      "glass_amp GAIN=0.3,TREBLE=0.65,BRIGHT=ON", "cab_112", "slap_back TIME=0.25,MIX=0.25")
    B(C, "Prairie Wide", "wide", "Stereo-wide clean: dimension chorus plus twin delay for big open strumming.", 100,
      "studio_comp THRESHOLD=0.4,MAKEUP=0.3", "glass_amp GAIN=0.3", "cab_212", "dimension_wide DEPTH=0.4,WIDTH=0.8,MIX=0.4",
      "twin_delay TIME A=0.3,TIME B=0.45,FEEDBACK=0.25,MIX=0.25")
    B(C, "Dusty Road", "vintage", "Worn tweed with tape heat and a wobbling tape echo, like an old record from a pickup truck.", 88,
      "tape_heat DRIVE=0.3,WARMTH=0.6", "tweed_amp GAIN=0.4", "cab_112", "wobble_tape TIME=0.4,FEEDBACK=0.3,WOW=0.45,MIX=0.28")
    B(C, "Bluegrass Bright", "crisp", "Hot treble and tight dynamics to cut through banjo and fiddle at speed.", 150,
      "velvet_mu THRESHOLD=0.5,ATTACK=0.3,RELEASE=0.4", "glass_amp GAIN=0.22,TREBLE=0.7,PRESENCE=0.6,BRIGHT=ON", "cab_112 MIC=0.45")
    B(C, "Honky Tonk Spring", "springy", "Drippy long spring tank for roadhouse splash chords.", 112,
      "squeeze_comp BLEND=0.8", "tweed_amp GAIN=0.38,TREBLE=0.55", "cab_212",
      "spring_tank MIX=0.4,DWELL=0.7,DECAY=0.65,TANK=LONG,DRIP=0.7")
    B(C, "Tremolo Waltz", "pulsing", "Opto tremolo on a clean amp for swaying three-four ballads.", 78,
      "glass_amp GAIN=0.28", "cab_212", "opto_trem RATE=0.3,DEPTH=0.55", "spring_tank MIX=0.2", "plate_hall MIX=0.1")
    B(C, "Gospel Glow", "soulful", "Round clean with a swirl of slow vibe and a gentle hall for church-style comping.", 70,
      "opto_level PEAK REDUCTION=0.4", "warm_pre GAIN=0.3,TREBLE=0.45", "glass_amp GAIN=0.25,TREBLE=0.45", "cab_212",
      "swirl_vibe SPEED=0.3,INTENSITY=0.4", "great_hall MIX=0.2,DECAY=0.4")
    B(C, "Country Double", "doubled", "Voice-doubler thickening for solo lines and sing-along lead breaks.", 108,
      "clean_lift GAIN=0.35", "glass_amp GAIN=0.32", "cab_112", "voice_double SPREAD=0.45,MIX=0.4", "slap_back MIX=0.2")
    J = "Jangle & Surf"
    B(J, "Twelve-String Dream", "chiming", "Compressed jangle: fast comp, bright amp, a pinch of doubling for ringing chords.", 126,
      "fast_grip INPUT=0.5,RATIO=4:1,ATTACK=0.2", "treble_booster GAIN=0.25,TONE=0.65,LEVEL=0.45", "glass_amp GAIN=0.3,TREBLE=0.65,BRIGHT=ON",
      "cab_212", "voice_double SPREAD=0.3,MIX=0.35", "plate_hall MIX=0.15")
    B(J, "Folk Rock Chime", "jangly", "In the spirit of 60s folk-rock jangle: squash, chime and a short hall.", 118,
      "squeeze_comp SENSITIVITY=0.6,BLEND=0.9,TREBLE LIFT=ON", "glass_amp GAIN=0.35,TREBLE=0.7", "cab_112 MIC=0.4", "room_tone MIX=0.2")
    B(J, "Beach Reverb", "wet", "Heavy spring and tremolo: classic surf rhythm with a deep wet splash.", 150,
      "glass_amp GAIN=0.3,TREBLE=0.6", "cab_212", "pulse_trem RATE=0.45,DEPTH=0.4,TYPE=BIAS", "spring_tank MIX=0.55,DWELL=0.8,DECAY=0.7,TANK=LONG")
    B(J, "Wave Rider", "surf", "Tremolo-picking surf lead tone with big reverb tails.", 160,
      "treble_booster GAIN=0.3,TONE=0.6,LEVEL=0.45", "glass_amp GAIN=0.38,TREBLE=0.65", "cab_212", "spring_tank MIX=0.5,DWELL=0.75,DECAY=0.7",
      "slap_back TIME=0.3,MIX=0.15")
    B(J, "Barrel Rush", "aggressive", "Fast gliding surf attack with plate depth and punchy mids.", 175,
      "mid_push BOOST=0.4,FREQ=0.5", "glass_amp GAIN=0.4,MID=0.5", "cab_212", "spring_tank MIX=0.45,DECAY=0.6", "slap_back MIX=0.2")
    B(J, "Drive-In Western", "cinematic", "Twangy western-movie lead with trembling reverb and a long tape echo.", 90,
      "glass_amp GAIN=0.32,TREBLE=0.55", "cab_112", "opto_trem RATE=0.25,DEPTH=0.4", "tape_echo TIME=0.55,REPEATS=0.35,ECHO=0.35",
      "spring_tank MIX=0.35")
    B(J, "Lagoon Chorus", "dreamy", "Slow chorus and soft spring for dreamy lagoon rhythm guitar.", 92,
      "squeeze_comp BLEND=0.8", "glass_amp GAIN=0.28", "cab_212", "chorale RATE=0.25,DEPTH=0.5", "spring_tank MIX=0.3")
    B(J, "Garage Sixties", "gritty", "Bit of fuzz-boost grit with spring and tremolo, a 60s garage-band basement.", 138,
      "round_fuzz FUZZ=0.3,LEVEL=0.45", "tweed_amp GAIN=0.4", "cab_112", "spring_tank MIX=0.3", "pulse_trem RATE=0.4,DEPTH=0.3")
    B(J, "Reef Break", "shimmering", "Sparkly clean with dimension widening and subtle slap echo.", 130,
      "clean_lift MODE=BRIGHT", "glass_amp GAIN=0.3,TREBLE=0.65", "cab_112", "dimension_wide DEPTH=0.35,MIX=0.35", "slap_back MIX=0.22")
    B(J, "Indie Chime", "bright", "Modern indie ring: lightly pushed clean, quick delay and ambient bloom.", 124,
      "tube_push DRIVE=0.25,TREBLE=0.6", "glass_amp GAIN=0.35,TREBLE=0.65", "cab_212", "pong_delay TIME=0.35,FEEDBACK=0.3,MIX=0.25",
      "plate_hall MIX=0.16")
    B(J, "Sunset Strip Vibe", "wavy", "Swirl vibrato wash for slow-motion beach nostalgia.", 80,
      "glass_amp GAIN=0.28", "cab_112", "swirl_vibe SPEED=0.35,INTENSITY=0.5,MODE=VIBRATO", "spring_tank MIX=0.3")
    B(J, "Reverse Surf", "odd", "Reverse echo with spring: haunted-surf intros and soundtrack stings.", 100,
      "glass_amp GAIN=0.3", "cab_212", "reverse_echo TIME=0.55,FEEDBACK=0.3,MIX=0.4", "spring_tank MIX=0.3")
    B(J, "Phase Jangle", "swooshy", "Script-style phaser on a bright clean: 70s soft-rock jangle.", 110,
      "squeeze_comp BLEND=0.8", "glass_amp GAIN=0.3,TREBLE=0.6", "cab_212", "phase_four SPEED=0.25,INTENSITY=SCRIPT,DEPTH=0.6")
    B(J, "Twin Sand", "spacious", "Stereo twin delays and spring for open-road surf ballads.", 96,
      "glass_amp GAIN=0.3", "cab_212", "twin_delay TIME A=0.4,TIME B=0.55,FEEDBACK=0.35,MIX=0.3", "spring_tank MIX=0.35")

    K = "Blues & Crunch"
    B(K, "Delta Water Crunch", "raw", "Blues crunch: pushed tweed with sag, short spring and a touch of slap.", 82,
      "gilded_boost GAIN=0.3,TREBLE=0.5", "tweed_amp GAIN=0.55,MASTER=0.65", "cab_112", "spring_tank MIX=0.2", "slap_back MIX=0.15")
    B(K, "Lone Star Flood", "fat", "Hard-driven clean-ish amp for fat single-note blues in the spirit of Texas players.", 76,
      "blue_keys GAIN=0.4,VOICING=FAT", "glass_amp GAIN=0.5,MASTER=0.7", "cab_212", "spring_tank MIX=0.25,DECAY=0.5")
    B(K, "Chicago Backroom", "smoky", "Warm, round, low-gain club amp tone with vibrato and small room.", 88,
      "warm_pre GAIN=0.4,BASS=0.55", "tweed_amp GAIN=0.45,TREBLE=0.4", "cab_112 ROOM=0.25", "swirl_vibe SPEED=0.3,INTENSITY=0.3,MODE=VIBRATO")
    B(K, "Overdrive Blues", "touchy", "Touch-sensitive overdrive into a clean amp: dynamics from whisper to bite.", 90,
      "amber_drive DRIVE=0.4,TONE=0.5,LEVEL=0.5", "glass_amp GAIN=0.3,MASTER=0.55", "cab_212", "plate_hall MIX=0.15")
    B(K, "Slow Blues Sustain", "singing", "Mid-boost sustain for long bent notes, with a tape echo tail.", 62,
      "amber_drive DRIVE=0.5,TONE=0.45", "mid_push BOOST=0.4,FREQ=0.45", "brit_amp GAIN=0.45", "cab_212",
      "tape_echo TIME=0.45,REPEATS=0.3,ECHO=0.3", "plate_hall MIX=0.18")
    B(K, "Juke Joint", "dirty", "Cranked small amp crunch with grungy room for low-down juke-joint rhythm.", 100,
      "crunch_box GAIN=0.55,VOICE=LOOSE", "tweed_amp GAIN=0.6,MASTER=0.7", "cab_tiny", "room_tone SIZE=0.3,MIX=0.25")
    B(K, "Pushed Tweed", "dynamic", "Gilded boost slamming a tweed: edge of breakup rhythm that cleans up with the volume knob.", 108,
      "gilded_boost GAIN=0.45,OUTPUT=0.5", "tweed_amp GAIN=0.5,MASTER=0.6", "cab_112")
    B(K, "Hill Country Fuzz", "buzzy", "Fuzz and tweed for droning one-chord hill-country grooves.", 96,
      "round_fuzz FUZZ=0.55,LEVEL=0.5,TRANSISTORS=GERMANIUM", "tweed_amp GAIN=0.4", "cab_112", "slap_back TIME=0.35,MIX=0.2")
    B(K, "Cutting Blues Lead", "biting", "Cutting blues lead: bright drive and brit amp, quick tape slap.", 94,
      "blue_keys GAIN=0.5,VOICING=TOUCHY", "brit_amp GAIN=0.5,TREBLE=0.6", "cab_212", "tape_echo TIME=0.35,REPEATS=0.25,ECHO=0.3")
    B(K, "Roadhouse Rhythm", "punchy", "Crunchy brit amp rhythm with plate air for bar-band boogie.", 128,
      "crunch_box GAIN=0.4,VOICE=BITE", "brit_amp GAIN=0.45,MASTER=0.55", "cab_212", "room_tone MIX=0.15")
    B(K, "Gravel Road", "rough", "Tight crunch with a gritty low cut, for slide guitar rhythm.", 104,
      "orange_dist DIST=0.35,TONE=0.5,LEVEL=0.5,CLIPPING=LED", "tweed_amp GAIN=0.45", "cab_112", "spring_tank MIX=0.25")
    B(K, "Soul Quack", "quacky", "Quack filter and clean amp for funky-blues rhythm.", 98,
      "squeeze_comp BLEND=0.8", "glass_amp GAIN=0.35", "cab_212", "quack_filter SENSITIVITY=0.5,PEAK=0.45,MIX=0.4", "spring_tank MIX=0.2")
    B(K, "Swamp Slide", "greasy", "Dirty slide tone with fuzz-ish drive, a bluesy tremble and room spill.", 72,
      "bender_fuzz FUZZ=0.4,LEVEL=0.5,SAG=0.6", "tweed_amp GAIN=0.5", "cab_112", "opto_trem RATE=0.25,DEPTH=0.35", "room_tone MIX=0.25")
    B(K, "Late Night Club", "mellow", "Mellow jazz-blues dirt: low gain, tape warmth and soft hall.", 66,
      "tape_heat DRIVE=0.3,WARMTH=0.65", "warm_pre GAIN=0.35", "glass_amp GAIN=0.3", "cab_212", "plate_hall DECAY=0.35,MIX=0.2")
    B(K, "Boogie Shuffle", "driving", "Gentle crunch with slap and tight gate for relentless shuffle rhythm.", 136,
      "quiet_gate THRESHOLD=0.5", "crunch_box GAIN=0.5,VOICE=TIGHT", "brit_amp GAIN=0.4", "cab_212", "slap_back MIX=0.18")

    R = "Classic Rock"
    B(R, "Brit Stack Roar", "british", "Pushed brit amp: classic-rock crunch with spring-flavoured plate in the spirit of 70s stacks.", 120,
      "treble_booster GAIN=0.4,TONE=0.5,LEVEL=0.45", "brit_amp GAIN=0.6,MASTER=0.6", "cab_412", "room_tone MIX=0.15")
    B(R, "Arena Crunch", "big", "Big open-chord rock crunch with a short hall and a bright cab.", 126,
      "crunch_box GAIN=0.5,VOICE=BITE", "brit_amp GAIN=0.55", "cab_412 MIC=0.4", "great_hall MIX=0.15,DECAY=0.3")
    B(R, "Dirty Boogie", "bouncy", "Mid-forward Brit crunch for riff-driven boogie.", 134,
      "orange_dist DIST=0.35,TONE=0.5,LEVEL=0.5", "brit_amp GAIN=0.5,MID=0.6", "cab_212")
    B(R, "Hard Blues Riff", "heavy", "Slightly cranked amp with sag; the riff is the song.", 100,
      "gilded_boost GAIN=0.4", "roar_amp GAIN=0.5,MASTER=0.6", "cab_412", "plate_hall MIX=0.1")
    B(R, "Stadium Chorus", "wide", "Chorus-widened crunch for 80s arena rock.", 110,
      "crunch_box GAIN=0.45", "brit_amp GAIN=0.5", "cab_412", "chorale RATE=0.3,DEPTH=0.4", "great_hall MIX=0.2,DECAY=0.4")
    B(R, "Flange Rocker", "jet", "Jet flanger swooshing over a crunchy lead riff.", 118,
      "orange_dist DIST=0.4", "brit_amp GAIN=0.55", "cab_212", "jet_flanger RATE=0.15,WIDTH=0.6,REGEN=0.5,MIX=0.4")
    B(R, "Garage Punk", "snotty", "Tight, fast punk crunch with minimum effects and a high cut.", 180,
      "slam_dist DIST=0.45,TONE=0.55,CLIPPING=HARD", "brit_amp GAIN=0.4", "cab_212 HIGH CUT=0.7")
    B(R, "Glam Stomp", "swaggering", "Phased crunch for glam stomps and sleazy riffs.", 112,
      "amber_drive DRIVE=0.5", "brit_amp GAIN=0.55", "cab_412", "phase_four SPEED=0.2,INTENSITY=BLOCK", "room_tone MIX=0.15")
    B(R, "Power Pop Edge", "punchy", "Clean-leaning crunch with bite for power-pop leads and hooks.", 132,
      "treble_booster GAIN=0.25,TONE=0.6", "brit_amp GAIN=0.4,TREBLE=0.6", "cab_212", "voice_double SPREAD=0.3,MIX=0.25", "plate_hall MIX=0.12")
    B(R, "70s Solo Cry", "vocal", "Vocal-like wah-less lead: mids, sustain, delay.", 80,
      "mid_push BOOST=0.45,FREQ=0.5", "amber_drive DRIVE=0.45", "brit_amp GAIN=0.55", "cab_412", "tape_echo TIME=0.45,REPEATS=0.35,ECHO=0.35")
    B(R, "Wah Pedal Rock", "talking", "Cry wah up front for funky rock rhythm and solo vocalisation.", 108,
      "cry_wah POSITION=0.5,RESONANCE=0.55,MIX=0.9", "crunch_box GAIN=0.45", "brit_amp GAIN=0.5", "cab_212")
    B(R, "Rotary Rock", "swirling", "Rotary speaker on a mild crunch: organ-like swells in a rock band.", 90,
      "tube_push DRIVE=0.3", "brit_amp GAIN=0.4", "whirl_rotary DRIVE=0.3,MIX=0.8", "room_tone MIX=0.12")
    B(R, "Stack and Room", "live", "Wall-four cab and room mic: the sound of a stack in a rehearsal room.", 120,
      "treble_booster GAIN=0.3", "roar_amp GAIN=0.5", "cab_412", "cab_room ROOM=0.6,MIC=0.3")
    B(R, "Soft Rock Gold", "smooth", "Smooth sustained gold-era lead with chorus and plate.", 76,
      "glow_comp SQUASH=0.5", "amber_drive DRIVE=0.35", "brit_amp GAIN=0.4", "cab_212", "chorale RATE=0.2,DEPTH=0.4", "plate_hall MIX=0.25")
