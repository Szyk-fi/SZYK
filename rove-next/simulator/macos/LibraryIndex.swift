import Foundation

// Display-only hierarchy. Stable engine, release and endpoint IDs remain
// the selection values; no category or label enters the runtime protocol.
struct LibraryChoice<Value: Hashable>: Identifiable {
    let value: Value
    let title: String
    let path: [String]
    var detail: String = ""
    var id: Value { value }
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
        case "sample_player", "sample_bank", "sampler":
            return ["Instruments", "Sampling"]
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
        let tokens = Set(key.split(separator: "_").map(String.init))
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
        let haystack = ([choice.title, choice.detail] + choice.path).joined(separator: " ")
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
