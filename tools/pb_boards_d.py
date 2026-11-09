"""Boards D: Synth Guitar & Lo-Fi, Experimental, Looper & Utility."""


def boards(B):
    S = "Synth Guitar & Lo-Fi"
    B(S, "Saw Lead Guitar", "synthy", "Growl synth blended under a clean guitar for monosynth-like leads.", 110,
      "growl_synth FILTER=0.6,BLEND=0.7,WAVE=SAW", "glass_amp GAIN=0.3", "cab_212", "tap_four TIME=0.35,PATTERN=DOTTED,FEEDBACK=0.3,MIX=0.25")
    B(S, "Pulse Bass Guitar", "fat", "Octave-down pulse synth tone from the low strings.", 100,
      "growl_synth WAVE=PULSE,OCTAVE=-1,FILTER=0.4,BLEND=0.8", "bass_deck GAIN=0.3", "cab_bass")
    B(S, "Step Arp Guitar", "arpish", "Step filter chops sustained chords into rhythmic arpeggios.", 120,
      "tube_push DRIVE=0.25", "step_filter RATE=0.5,RANGE=0.7,RESO=0.55,MIX=0.85", "glass_amp GAIN=0.3", "cab_212", "pong_delay TIME=0.35,MIX=0.2")
    B(S, "Trance Gate Chords", "pulsing", "Rhythmic gate pulses over bright chords for trance-style stabs.", 130,
      "glass_amp GAIN=0.35", "cab_212", "trance_gate RATE=0.55,DEPTH=0.95,PATTERN=OFFBEAT", "plate_hall MIX=0.2")
    B(S, "Vowel Choir", "vocal", "Vowel filter with rising sweeps gives guitar a vocal choir quality.", 80,
      "glass_amp GAIN=0.3", "cab_212", "vowel_talker VOWEL=0.45,SWEEP=0.5,RATE=0.25,MIX=0.8", "great_hall MIX=0.3")
    B(S, "FM Bells", "bell-like", "Ring modulation at a high range for bell-like pitched chimes.", 96,
      "glass_amp GAIN=0.25", "cab_112", "ring_core FREQ=0.65,MIX=0.4,RANGE=HIGH,LFO AMT=0.2", "plate_hall MIX=0.25")
    B(S, "Octave Organ", "organish", "Octave fuzz and rotary give an organ-ish sustaining pad from picked chords.", 90,
      "octa_fuzz FUZZ=0.5,OCTAVE=0.55", "tweed_amp GAIN=0.35", "whirl_rotary MIX=0.7", "room_tone MIX=0.2")
    B(S, "Lo-Fi Bedroom", "cassette", "Worn cassette and gentle chorus: a bedroom-recorded sound.", 84,
      "glass_amp GAIN=0.3", "cab_112", "tape_loss MODEL=WORN,NOISE=MILD,WOW=0.45,SATURATE=0.4", "chorale RATE=0.2,DEPTH=0.3")
    B(S, "Dusty Sample", "crackly", "Crush lo-fi with crackle and soft room: a dusty sample vibe.", 76,
      "glass_amp GAIN=0.3", "cab_112", "crush_lofi RATE=0.55,BITS=0.6,NOISE=CRACKLE,SURFACE=0.45", "room_tone MIX=0.2")
    B(S, "Chillhop Keys", "mellow", "Warbling vinyl, mild crush and soft chorus: lo-fi chillhop guitar.", 78,
      "warble_vinyl RPM=0.3,DEPTH=0.4,MIX=0.8", "glass_amp GAIN=0.28", "cab_112", "crush_lofi RATE=0.7,BITS=0.7,MIX=0.6", "plate_hall MIX=0.15")
    B(S, "8-Bit Arcade", "digital", "Heavy bit-crush for chiptune-style guitar.", 140,
      "bit_fuzz FUZZ=0.35,BITS=0.4,RATE=0.5,LEVEL=0.5", "glass_amp GAIN=0.3", "cab_112")
    B(S, "Boombox Demo", "boxy", "Tiny speaker, tape saturation and room: a boombox taped band.", 110,
      "tape_heat DRIVE=0.5", "glass_amp GAIN=0.35", "cab_tiny HIGH CUT=0.6", "room_tone MIX=0.25")
    B(S, "Broken Tape", "failing", "Heavy tape failure and wobble: guitar like a dying cassette.", 70,
      "glass_amp GAIN=0.3", "cab_112", "tape_loss MODEL=WORN,FAILURE=0.6,WOW=0.6,FLUTTER=0.5,NOISE=HEAVY", "wobble_tape WOW=0.5,MIX=0.25")
    B(S, "Pixel Echo", "glitchy", "Pixelated crushed echo repeats with a clean amp.", 108,
      "glass_amp GAIN=0.3", "cab_212", "pixel_delay TIME=0.4,FEEDBACK=0.5,CRUSH=0.6,MIX=0.4")
    B(S, "Sub Synth Octaver", "deep", "Two octaves below plus saw growl for synth-bass guitar.", 96,
      "sub_octaver DRY=0.4,OCT -1=0.7,OCT -2=0.5", "growl_synth WAVE=SQUARE,BLEND=0.5", "bass_deck GAIN=0.3", "cab_bass")
    X = "Experimental"
    B(X, "Random Glitch", "chaotic", "Random filter with glitch smoothing and a pitch scatter, for sonic chaos.", 130,
      "glass_amp GAIN=0.3", "cab_112", "random_filter RATE=0.7,RESO=0.65,GLIDE=0.1,MIX=0.9", "grain_cloud SIZE=0.2,PITCH SCATTER=0.5,MIX=0.35")
    B(X, "Zap Gun", "laser", "Pitch zaps triggered by pick attack for laser sound effects.", 120,
      "glass_amp GAIN=0.3", "cab_112", "zap_shift RANGE=0.9,TIME=0.35,MIX=0.7", "tape_echo ECHO=0.3")
    B(X, "Frequency Storm", "metallic", "Frequency shifter feedback tears into metallic noise.", 100,
      "fold_fuzz FUZZ=0.5,FOLD=0.5", "glass_amp GAIN=0.35", "cab_112", "freq_shifter SHIFT=0.75,FEEDBACK=0.55,MIX=0.5", "great_hall MIX=0.25")
    B(X, "Worn Echo Scan", "scanning", "Echo Collector with a slowly scanning, worn-out tape: old echoes drift in and out.", 84,
      "glass_amp GAIN=0.3", "cab_112", "echo_collector MEMORY=ECHO,SCAN=0.5,SPREAD=0.5,MIX=0.55,REPEATS=0.4,WORN=0.6")
    B(X, "Overdub Memory", "layered", "Echo Collector in overdub mode stacks repeats like a mini looper.", 72,
      "glass_amp GAIN=0.3", "cab_212", "echo_collector MEMORY=OVERDUB,TIME=0.55,REPEATS=0.6,MIX=0.5", "slow_wash MIX=0.25")
    B(X, "Static Bloom", "noisy", "Gated fuzz into bloom reverb: static buzz opens into light.", 90,
      "velcro_gate FUZZ=0.7,GATE=0.3,DECAY=0.5", "glass_amp GAIN=0.4", "cab_212", "bloom_verb SIZE=0.8,SWELL=0.6,MIX=0.5")
    B(X, "Void Fuzz Spit", "spitting", "Void Fuzz in gated mode spits notes in dying bursts.", 110,
      "void_fuzz FUZZ=0.65,CHARACTER=GATED,SPUTTER=0.7", "glass_amp GAIN=0.35", "cab_112", "pong_delay TIME=0.3,FEEDBACK=0.4,MIX=0.25")
    B(X, "Reverse Pitch Maze", "disorienting", "Reverse echo through shifting pitch for disorienting loops.", 94,
      "glass_amp GAIN=0.3", "cab_112", "reverse_echo TIME=0.55,FEEDBACK=0.5,MIX=0.5", "interval_echo INT 1=0.8,INT 2=0.3,MIX=0.4,REGEN=0.5")
    B(X, "Bell Ringer", "clangorous", "High ring-mod and long reverb for clangorous bell towers.", 80,
      "glass_amp GAIN=0.25", "cab_112", "ring_core FREQ=0.7,MIX=0.55,DRIVE=0.3", "cathedral MIX=0.35,DECAY=0.6")
    B(X, "Granular Rain", "scattered", "Dense grains with pitch scatter and spray: rainfall from guitar.", 70,
      "glass_amp GAIN=0.3", "cab_212", "grain_cloud SIZE=0.25,DENSITY=0.8,SPRAY=0.7,PITCH SCATTER=0.35,MIX=0.65", "plate_hall MIX=0.2")
    B(X, "Noise Wall", "harsh", "Metal distortion into frequency shift and fuzz for a wall of harsh noise.", 150,
      "iron_metal DIST=0.8", "wall_fuzz SUSTAIN=0.8", "roar_amp GAIN=0.6", "cab_412", "freq_shifter SHIFT=0.55,MIX=0.35")
    B(X, "Vowel Storm", "mutant", "Fast vowel sweeps on a gritty fuzz, mutant guitar talk.", 118,
      "bender_fuzz FUZZ=0.5", "vowel_talker VOWEL=0.5,RATE=0.6,SWEEP=0.6", "glass_amp GAIN=0.35", "cab_212")
    B(X, "Interval Cascade", "stepping", "Two pitch voices cascading through a regenerating delay.", 100,
      "glass_amp GAIN=0.3", "cab_112", "interval_echo INT 1=0.75,INT 2=0.25,REGEN=0.6,MIX=0.55,SMOOTH=GLITCH", "plate_hall MIX=0.2")
    B(X, "Tape Death Drone", "decaying", "Heavy tape wobble and failure with a growling drone.", 60,
      "wall_fuzz SUSTAIN=0.7", "tweed_amp GAIN=0.4", "cab_112", "tape_loss FAILURE=0.5,WOW=0.7,MODEL=WORN", "wobble_tape WOW=0.7,MIX=0.3")

    U = "Looper & Utility"
    B(U, "Loop Station Crunch", "layered", "Crunch tone captured by the looper; the loop plays through the same amp.", 120,
      "crunch_box GAIN=0.45", "brit_amp GAIN=0.45", "cab_212", "loop_station MODE=STOP,DECAY=0.9", "plate_hall MIX=0.1")
    B(U, "Stutter Slicer", "stuttering", "Stutter Box repeats a short slice of the incoming riff for rhythmic stutters.", 130,
      "crunch_box GAIN=0.4", "brit_amp GAIN=0.4", "cab_212", "stutter_box LENGTH=0.12,PITCH=0.65,GATE=0.7,MIX=0.9")
    B(U, "Phrase Freeze", "captured", "Phrase Catch captures a phrase and plays it on repeat.", 100,
      "glass_amp GAIN=0.3", "cab_212", "phrase_catch LENGTH=0.5,MIX=0.8", "plate_hall MIX=0.15")
    B(U, "Half-Speed Phrase", "downshifted", "Phrase Catch at half speed: a moody slowed-down loop texture.", 80,
      "glass_amp GAIN=0.3", "cab_212", "phrase_catch LENGTH=0.45,MIX=0.7", "slow_wash MIX=0.3")
    B(U, "Volume Pedal Pad", "controlled", "Volume foot plus long tails: swell, hold and fade hands-free.", 66,
      "volume_foot VOLUME=0.75,TAPER=AUDIO", "glass_amp GAIN=0.3", "cab_212", "slow_wash MIX=0.4,DECAY=0.6")
    B(U, "Clean Amp Only", "plain", "Just a clean amp and cab: the reference tone to build from.", 100,
      "glass_amp GAIN=0.25", "cab_212")
    B(U, "Buffer Boost", "transparent", "Buffer with a gentle top lift: transparent and honest.", 100,
      "clean_buffer LEVEL=0.5,TILT=0.6,HIGH CUT=0.9")
    B(U, "Wide Mood Mixdown", "wide", "Stereo widening with air: pad-friendly mix glue.", 100,
      "clean_buffer", "wide_mood WIDTH=0.7,AIR=0.5", "glass_amp GAIN=0.25", "cab_212")
    B(U, "Tilt Warm", "warm", "Tilt EQ rolls the highs off for a warm, dark tone.", 100,
      "tilt_balance TILT=0.3,PIVOT=0.5", "glass_amp GAIN=0.25", "cab_212")
    B(U, "Mid Cut Scoop", "scooped", "Seven-band EQ scoop for a modern open sound.", 100,
      "seven_band 100=0.6,400=0.4,800=0.3,3.2K=0.65,6.4K=0.7", "glass_amp GAIN=0.25", "cab_212")
    B(U, "Gate Tight", "tightened", "Gate and hard ceiling to keep noisy rigs under control.", 100,
      "quiet_gate THRESHOLD=0.6", "hard_ceiling GAIN=0.3,CEILING=0.75", "glass_amp GAIN=0.3", "cab_212")
    B(U, "Loop Station Drone Bed", "layered", "Looper under a washed shimmer: set MODE to REC, play a chord, then PLAY and solo over the bed.", 70,
      "glass_amp GAIN=0.3", "cab_212", "loop_station MODE=STOP,DECAY=0.85,LOOP LEVEL=0.7", "shimmer_cloud SHIMMER=0.4,MIX=0.4,DECAY=0.6", "slow_wash MIX=0.3")
