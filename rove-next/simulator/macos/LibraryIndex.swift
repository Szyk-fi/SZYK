import Foundation

// Display-only hierarchy. Stable engine, release and endpoint IDs remain
// the selection values; no category or label enters the runtime protocol.
struct LibraryChoice<Value: Hashable>: Identifiable {
    let value: Value
    let title: String
    let path: [String]
    var detail: String = ""
    // Only durable identities opt into disk-backed browsing history.
    var historyKey: String? = nil
    var preview: LibraryPreview? = nil
    var presetSource: LibraryPresetSource? = nil
    var id: Value { value }
}

/// User-selected preset identity, separate from persisted browsing history.
struct LibraryPresetSource: Equatable {
    let url: URL
    let releaseKey: String
}

enum LibraryIndex {
    // The existing super slots protocol exposes package IDs, not engine IDs.
    private static let plaitsPackages: [String: String] = [
        "rove_analog_vcf": "plaits_vcf",
        "rove_phase_warp": "plaits_pd",
        "rove_fm_bass": "plaits_six_bass",
        "rove_fm_keys": "plaits_six_keys",
        "rove_fm_texture": "plaits_six_texture",
        "rove_wave_terrain": "plaits_terrain",
        "rove_string_machine": "plaits_string_machine",
        "rove_chiptune": "plaits_chiptune",
        "rove_analog": "plaits_va",
        "rove_wavefold": "plaits_ws",
        "rove_feedback_fm": "plaits_fm",
        "rove_grainlets": "plaits_grain",
        "rove_partials": "plaits_additive",
        "rove_wave_atlas": "plaits_wavetable",
        "rove_chord": "plaits_chord",
        "rove_phonemes": "plaits_speech",
        "rove_swarm": "plaits_swarm",
        "rove_clocked_noise": "plaits_noise",
        "rove_particles": "plaits_particle",
        "rove_string_resonator": "plaits_string",
        "rove_resonator": "plaits_modal",
        "rove_bass_drum": "plaits_bass_drum",
        "rove_snare_drum": "plaits_snare_drum",
        "rove_hi_hat": "plaits_hi_hat",
    ]

    static func engine(_ id: String) -> [String] {
        let lower = id.lowercased()
        let key = plaitsPackages[lower] ?? lower
        switch key {
        case "harmonic_bank":
            return ["Instruments", "Digital synthesis"]
        case "sndkit_fm_pair":
            return ["Instruments", "FM"]
        case "floating_wavetable":
            return ["Instruments", "Digital synthesis"]
        case "glottal_voice":
            return ["Instruments", "Digital synthesis"]
        case "oral_voice":
            return ["Instruments", "Physical modelling"]
        case "collision_shaker":
            return ["Instruments", "Percussion"]
        case "struck_membrane":
            return ["Instruments", "Percussion"]
        case "struck_metal_bar":
            return ["Instruments", "Percussion"]
        case "water_drop":
            return ["Instruments", "Percussion"]
        case "particle_cloud":
            return ["Instruments", "Noise & texture"]
        case "bowed_string", "reed_pipe":
            return ["Instruments", "Physical modelling"]
        case "reference_poly", "plaits_va", "plaits_ws", "braids_fold", "plaits_pd",
             "phase_instrument", "plaits_chiptune", "plaits_swarm":
            return ["Instruments", "Oscillators & analog"]
        case "fm_six", "plaits_fm", "plaits_six_bass", "plaits_six_keys", "plaits_six_texture":
            return ["Instruments", "FM"]
        case "plaits_additive", "plaits_wavetable", "plaits_terrain", "plaits_chord",
             "plaits_speech", "plaits_grain", "plaits_vcf", "plaits_string_machine":
            return ["Instruments", "Digital synthesis"]
        case "plaits_string", "plaits_modal", "plaits_physical_string", "modal_instrument",
             "string_instrument", "rings_body", "elements_body":
            return ["Instruments", "Physical modelling"]
        case "plaits_bass_drum", "plaits_snare_drum", "plaits_hi_hat", "sndkit_noise_percussion":
            return ["Instruments", "Percussion"]
        case "plaits_noise", "plaits_particle":
            return ["Instruments", "Noise & texture"]
        case "sample_player", "sample_bank", "sampler", "sample_grain_bank", "sample_loop_bank":
            return ["Instruments", "Sampling"]
        // BEGIN GENERATED NATIVE EFFECT CATEGORIES
        case "stereo_width":
            return ["Effects", "Stereo imaging"]
        case "stereo_crossfeed":
            return ["Effects", "Stereo imaging"]
        case "sine_auto_pan":
            return ["Effects", "Stereo imaging"]
        case "stereo_decorrelator":
            return ["Effects", "Stereo imaging"]
        case "transient_shaper":
            return ["Effects", "Dynamics"]
        case "noise_gate":
            return ["Effects", "Dynamics"]
        case "downward_expander":
            return ["Effects", "Dynamics"]
        case "multiband_compressor":
            return ["Effects", "Dynamics"]
        case "multiband_expander":
            return ["Effects", "Dynamics"]
        case "lookahead_limiter":
            return ["Effects", "Dynamics"]
        case "harmonic_exciter":
            return ["Effects", "Distortion & modulation"]
        case "adaa_hard_clip":
            return ["Effects", "Distortion & modulation"]
        case "adaa_soft_clip":
            return ["Effects", "Distortion & modulation"]
        case "adaa_rectifier":
            return ["Effects", "Distortion & modulation"]
        case "sine_tremolo":
            return ["Effects", "Distortion & modulation"]
        case "sine_ring_mod":
            return ["Effects", "Distortion & modulation"]
        case "daisy_flanger":
            return ["Effects", "Distortion & modulation"]
        case "daisy_phaser":
            return ["Effects", "Distortion & modulation"]
        case "daisy_decimator":
            return ["Effects", "Distortion & modulation"]
        case "daisy_wavefolder":
            return ["Effects", "Distortion & modulation"]
        case "daisy_overdrive":
            return ["Effects", "Distortion & modulation"]
        case "warps_wavefold":
            return ["Effects", "Distortion & modulation"]
        case "warps_analog_ring":
            return ["Effects", "Distortion & modulation"]
        case "warps_digital_ring":
            return ["Effects", "Distortion & modulation"]
        case "warps_xor":
            return ["Effects", "Distortion & modulation"]
        case "warps_comparator":
            return ["Effects", "Distortion & modulation"]
        case "warps_crossfade":
            return ["Effects", "Distortion & modulation"]
        case "direct_hard_clip":
            return ["Effects", "Distortion & modulation"]
        case "direct_soft_clip":
            return ["Effects", "Distortion & modulation"]
        case "direct_wavefold":
            return ["Effects", "Distortion & modulation"]
        case "morph_filter":
            return ["Effects", "Filters"]
        case "three_band_eq":
            return ["Effects", "Filters"]
        case "peak_eq_bank":
            return ["Effects", "Filters"]
        case "vowel_morph":
            return ["Effects", "Filters"]
        case "comb_filter":
            return ["Effects", "Filters"]
        case "one_pole_lowpass":
            return ["Effects", "Filters"]
        case "one_pole_highpass":
            return ["Effects", "Filters"]
        case "svf_notch":
            return ["Effects", "Filters"]
        case "svf_allpass":
            return ["Effects", "Filters"]
        case "sndkit_parametric_eq":
            return ["Effects", "Filters"]
        case "sndkit_formant":
            return ["Effects", "Filters"]
        case "dc_reject":
            return ["Effects", "Filters"]
        case "sndkit_chorus":
            return ["Effects", "Delay & reverb"]
        case "daisy_stereo_chorus":
            return ["Effects", "Delay & reverb"]
        case "clock_delay":
            return ["Effects", "Delay & reverb"]
        case "multi_tap_delay":
            return ["Effects", "Delay & reverb"]
        case "allpass_diffuser":
            return ["Effects", "Delay & reverb"]
        case "spring_reverb":
            return ["Effects", "Delay & reverb"]
        case "plate_reverb":
            return ["Effects", "Delay & reverb"]
        case "shimmer_reverb":
            return ["Effects", "Delay & reverb"]
        case "short_convolution":
            return ["Effects", "Delay & reverb"]
        case "partitioned_convolution":
            return ["Effects", "Delay & reverb"]
        case "pitch_octave_up":
            return ["Effects", "Granular & spectral"]
        case "pitch_octave_down":
            return ["Effects", "Granular & spectral"]
        case "pitch_fifth_up":
            return ["Effects", "Granular & spectral"]
        case "spectral_gate":
            return ["Effects", "Granular & spectral"]
        case "spectral_blur":
            return ["Effects", "Granular & spectral"]
        case "magnitude_freeze":
            return ["Effects", "Granular & spectral"]
        case "phase_freeze":
            return ["Effects", "Granular & spectral"]
        case "spectral_dynamics":
            return ["Effects", "Granular & spectral"]
        case "harmonic_mask":
            return ["Effects", "Granular & spectral"]
        case "spectral_delay":
            return ["Effects", "Granular & spectral"]
        case "live_grain_cloud":
            return ["Effects", "Granular & spectral"]
        case "reverse_grain_cloud":
            return ["Effects", "Granular & spectral"]
        case "capture_loop":
            return ["Effects", "Granular & spectral"]
        case "spectral_cross_synthesis":
            return ["Effects", "Granular & spectral"]
        case "spectral_morph":
            return ["Effects", "Granular & spectral"]
        case "spectral_onset_gate":
            return ["Effects", "Granular & spectral"]
        // END GENERATED NATIVE EFFECT CATEGORIES
        case "stereo_delay", "stereo_reverb":
            return ["Effects", "Delay & reverb"]
        case "cloud_grains", "bead_grains", "texture_effect", "spectral_effect":
            return ["Effects", "Granular & spectral"]
        case "daisy_ladder":
            return ["Effects", "Filters"]
        case "warps_cross", "morph_effect", "daisy_texture":
            return ["Effects", "Distortion & modulation"]
        case "adsr", "stages_segment":
            return ["Modulation", "Envelopes"]
        case "quad_ramp", "quad_slope", "tides_classic", "peaks_dual_lfo":
            return ["Modulation", "LFOs & function generators"]
        case "frames_morph", "marbles_motion", "streams_flux", "dsp_hold_lab":
            return ["Modulation", "Random, CV & utilities"]
        case "sndkit_metro":
            return ["Sequencing", "Clock & arpeggiation"]
        case "trigger_divider":
            return ["Sequencing", "Clock & arpeggiation"]
        case "euclidean_rhythm":
            return ["Sequencing", "Clock & arpeggiation"]
        case "timed_gate":
            return ["Sequencing", "Clock & arpeggiation"]
        case "probability_gate":
            return ["Modulation", "Random, CV & utilities"]
        case "trigger_random":
            return ["Modulation", "Random, CV & utilities"]
        case "random_line":
            return ["Modulation", "Random, CV & utilities"]
        case "random_jitter":
            return ["Modulation", "Random, CV & utilities"]
        case "trigger_counter":
            return ["Sequencing", "Clock & arpeggiation"]
        case "kastle_rungler":
            return ["Modulation", "Random, CV & utilities"]
        case "table_sequence":
            return ["Sequencing", "Clock & arpeggiation"]
        case "triggered_ahr":
            return ["Modulation", "Envelopes"]
        case "exponential_ahr":
            return ["Modulation", "Envelopes"]
        case "kastle_swing":
            return ["Sequencing", "Clock & arpeggiation"]
        case "kastle_pattern":
            return ["Sequencing", "Clock & arpeggiation"]
        case "kastle_sequencer":
            return ["Sequencing", "Clock & arpeggiation"]
        case "plinky_traversal":
            return ["Sequencing", "Clock & arpeggiation"]
        case "plinky_random_arp":
            return ["Sequencing", "Clock & arpeggiation"]
        case "cv_threshold":
            return ["Modulation", "Random, CV & utilities"]
        case "trigger_switch":
            return ["Modulation", "Random, CV & utilities"]
        case "signed_increment":
            return ["Modulation", "Random, CV & utilities"]
        case "quantized_glide":
            return ["Modulation", "Random, CV & utilities"]
        case "cv_step_quantizer", "cv_deadband", "cv_dual_hold", "daisy_dust_trigger":
            return ["Modulation", "Random, CV & utilities"]
        case "gate_edge_detector":
            return ["Sequencing", "Clock & arpeggiation"]
        case "exponential_cv_map", "cv_track_hold", "cv_portamento":
            return ["Modulation", "Random, CV & utilities"]
        case "sndkit_clock", "yarns_chord":
            return ["Sequencing", "Clock & arpeggiation"]
        case "foundry_lanes", "foundry_sources", "foundry_spatial", "program_stereo":
            return ["Tools", "Routing & DSP construction"]
        default:
            return ["Other", "Unclassified"]
        }
    }

    static func parameter(_ id: String) -> String {
        let key = id.lowercased()
        let tokens = Set(key.split(separator: "_").map { token in
            String(token.drop(while: { $0.isNumber }).reversed().drop(while: { $0.isNumber }).reversed())
        })
        func has(_ terms: [String]) -> Bool {
            !tokens.isDisjoint(with: terms)
        }
        if let first = key.split(separator: "_").first,
           first.hasPrefix("op"), first.dropFirst(2).first?.isNumber == true {
            return "FM operators"
        }
        if has(["attack", "decay", "sustain", "release", "envelope", "hold", "curve"]) {
            return "Envelopes & curves"
        }
        if has(["cutoff", "resonance", "filter", "q", "passband", "hp", "lp", "band"]) {
            return "Filters"
        }
        if has(["pitch", "frequency", "freq", "transpose", "octave", "octaves", "detune", "tune", "note"]) {
            return "Pitch & tuning"
        }
        if has(["wave", "waveform", "shape", "osc", "oscillator", "carrier", "algorithm", "fold", "timbre", "harmonics"]) {
            return "Oscillators & timbre"
        }
        if has(["rate", "clock", "sync", "tempo", "division", "pattern", "direction", "steps", "gate", "trigger", "reset"]) {
            return "Timing & triggers"
        }
        if has(["grain", "density", "position", "size", "freeze", "reverse", "random", "scatter", "deja", "spread"]) {
            return "Texture & randomness"
        }
        if has(["mix", "gain", "level", "volume", "pan", "balance", "mute", "velocity", "output", "depth"]) {
            return "Levels & output"
        }
        if has(["feedback", "delay", "diffusion", "drive", "crush", "downsample", "damping", "reverb"]) {
            return "Effects"
        }
        if has(["lfo", "mod", "modulation", "phase", "source", "bias", "correlation"]) {
            return "Modulation"
        }
        return "Other controls"
    }

    static func matches<Value>(_ choice: LibraryChoice<Value>, query: String) -> Bool {
        let haystack = ([choice.title, choice.detail, choice.historyKey ?? "", choice.preview?.summary ?? ""] + choice.path).joined(separator: " ")
        return query.split(whereSeparator: { $0.isWhitespace }).allSatisfy {
            haystack.localizedCaseInsensitiveContains(String($0))
        }
    }

    static func visible<Value>(_ choices: [LibraryChoice<Value>], path: [String],
                               query: String) -> [LibraryChoice<Value>] {
        choices.filter {
            (query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ? $0.path.starts(with: path) : matches($0, query: query))
        }.sorted {
            if $0.title == $1.title { return $0.detail < $1.detail }
            return $0.title.localizedStandardCompare($1.title) == .orderedAscending
        }
    }

    static func branches<Value>(_ choices: [LibraryChoice<Value>], path: [String]) -> [String] {
        Array(Set(choices.compactMap { choice in
            guard choice.path.starts(with: path), choice.path.count > path.count else { return nil as String? }
            return choice.path[path.count]
        })).sorted()
    }
}


/// UI-only preferences, scoped to the cartridge store's sibling lab directory.
/// Live instance IDs must never be written as durable history keys.
struct LibraryHistory: Codable {
    private(set) var favorites: [String] = []
    private(set) var recents: [String] = []
    static let favoriteLimit = 256
    static let recentLimit = 32
    static let byteLimit = 262_144

    static func valid(_ key: String) -> Bool {
        !key.isEmpty && key.utf8.count <= 256 && !key.contains(where: { $0.isNewline })
    }

    mutating func toggle(_ key: String) {
        guard Self.valid(key) else { return }
        if favorites.contains(key) {
            favorites.removeAll { $0 == key }
        } else if favorites.count < Self.favoriteLimit {
            favorites.append(key)
        }
    }

    mutating func record(_ key: String) {
        guard Self.valid(key) else { return }
        recents.removeAll { $0 == key }
        recents.insert(key, at: 0)
        recents = Array(recents.prefix(Self.recentLimit))
    }

    func available<Value>(_ choices: [LibraryChoice<Value>], recent: Bool) -> [LibraryChoice<Value>] {
        let keys = recent ? recents : favorites
        return keys.compactMap { key in choices.first { $0.historyKey == key } }
    }

    static func decode(_ data: Data) -> Self {
        guard data.count <= byteLimit,
              let value = try? JSONDecoder().decode(Self.self, from: data),
              value.favorites.count <= favoriteLimit, value.recents.count <= recentLimit,
              Set(value.favorites).count == value.favorites.count,
              Set(value.recents).count == value.recents.count,
              (value.favorites + value.recents).allSatisfy(valid) else { return Self() }
        return value
    }

    static func location(store: String) -> URL? {
        guard !store.isEmpty else { return nil }
        return URL(fileURLWithPath: store, isDirectory: true)
            .deletingLastPathComponent().appendingPathComponent("library-history.json")
    }

    static func load(at url: URL?) -> Self {
        guard let url,
              let handle = try? FileHandle(forReadingFrom: url) else { return Self() }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: byteLimit + 1) else { return Self() }
        return decode(data)
    }

    static func change(at url: URL?, fallback: Self, _ edit: (inout Self) -> Void) -> Self {
        var value = url == nil ? fallback : load(at: url)
        edit(&value)
        if let url, let data = try? JSONEncoder().encode(value) {
            try? data.write(to: url, options: .atomic)
        }
        return value
    }
}


/// Catalog-only preview. Creating this value never starts a processor.
struct LibraryPreview: Equatable {
    let symbol: String
    let summary: String
    let facts: [String]
    var action: String = "Load"

    static func cartridge(engine: String, symbol: String, release: String,
                          action: String = "Load", facts: [String] = []) -> Self {
        let path = LibraryIndex.engine(engine)
        let descriptions: [String: String] = [
            "cloud_grains": "Live granular effect with stereo capture, freeze, pitch and reverse grains.",
            "bead_grains": "Granular texture effect with regular, random and manual grain triggering.",
            "rings_body": "Struck modal physical modelling instrument.",
            "elements_body": "Physical resonator with bow, breath and strike excitation.",
            "daisy_ladder": "Nonlinear ladder filter with six selectable responses.",
            "daisy_texture": "Stereo decimation, wavefolding and overdrive effect.",
            "sndkit_noise_percussion": "Eight-voice modal percussion with three noise excitation types.",
            "sndkit_clock": "External clock recovery with phase, lock, wrap and rate outputs.",
            "frames_morph": "Four-channel keyframe modulation with selectable easing curves.",
            "marbles_motion": "Repeatable random gates and held CV modulation.",
            "stages_segment": "Six-stage programmable ramp, hold and step generator.",
            "peaks_dual_lfo": "Two independently resettable LFOs with five waveform modes.",
            "yarns_chord": "Clocked chord arpeggiation with pitch, velocity, gate and trigger outputs.",
            "warps_cross": "Cross-modulation effect with ring modulation, folding and XOR.",
            "super": "Multi-engine synthesis workspace.",
            "rack": "Modular processing workspace.",
            "arrangement": "Saved arrangement of connected cartridges."
        ]
        let summary = descriptions[engine] ?? (path.last ?? "Cartridge") + " cartridge."
        return Self(symbol: symbol, summary: summary,
                    facts: ["Release " + release, "Engine: " + engine] + facts, action: action)
    }
}
