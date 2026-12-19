//! One line per cartridge saying what it is for, shown under its name in the
//! picker. Cartridges carry no description field yet (the package format is
//! core territory), so the device keeps them here, keyed by cartridge id.
//! Where an engine is a port, the line names the original it comes from.

pub fn describe(id: &str) -> &'static str {
    match id {
        // Analog
        "rove_analog" => {
            "Classic two-oscillator analog voice from Plaits. Warm leads, basses and pads."
        }
        "rove_analog_vcf" => "Analog oscillator through a resonant low-pass filter, from Plaits.",
        "rove_ladder_lab" => {
            "Saw voice into a four-pole ladder filter. Squelchy basses and sweeps."
        }
        "rove_fold" => {
            "Braids wavefolder oscillator. Bright, buzzy tones that fold as you push it."
        }
        "rove_wavefold" => {
            "Waveshaped oscillator from Plaits, from soft and round to sharp and metallic."
        }
        "rove_phase_warp" => "Phase distortion from Plaits, the Casio CZ way of shaping a sine.",
        "rove_phase" => "Polyphonic phase-distortion synth with its own envelope.",
        "reference_poly" | "graphic_poly" | "pixel_poly" | "pulse_poly" | "reactive_poly" => {
            "Simple 16-voice test synth, each with its own screen style."
        }
        // FM
        "fm_six" => {
            "Six-operator FM synth in the DX7 tradition. Electric pianos, bells and basses."
        }
        "rove_feedback_fm" => {
            "Two-operator FM with feedback, from Plaits. Bells turning into grit."
        }
        "rove_fm_keys" => "Six-operator FM keys: electric pianos and mallets.",
        "rove_fm_bass" => "Six-operator FM basses: punchy, woody and slap sounds.",
        "rove_fm_texture" => "Six-operator FM textures: metallic and evolving.",
        // Wavetable & chords
        "rove_wave_atlas" => "Wavetable oscillator from Plaits. Sweep through banks of waveforms.",
        "rove_wave_terrain" => {
            "Wave terrain synthesis from Plaits. Traces a path over a 2D surface."
        }
        "rove_partials" => "Additive synth from Plaits. Builds the tone from harmonics.",
        "rove_chord" => "Chord engine from Plaits. One key plays a whole voiced chord.",
        // Drums
        "rove_bass_drum" => "Analog-style kick from Plaits, from tight thump to long boom.",
        "rove_snare_drum" => "Analog-style snare from Plaits, shell tone plus noise.",
        "rove_hi_hat" => "Metallic hi-hat from Plaits, closed to open.",
        "rove_noise_percussion" => "Noise-based hits for shakers, claps and hand percussion.",
        // Strings & bodies
        "rove_string" => "Plucked strings, eight voices of physically modelled waveguide.",
        "rove_string_resonator" => {
            "Karplus-Strong string from Plaits. Plucks, harps and bowed hums."
        }
        "rove_string_machine" => "Divide-down string machine from Plaits. Lush 70s ensemble pads.",
        "rove_modal" => "Struck and bowed objects: bars, bells and plates from modal physics.",
        "rove_resonator" => "Modal resonator from Plaits. Tuned bells, marimbas and glass.",
        "rove_resonant_body" => "Rings resonator. Strings and bodies that ring when you play them.",
        "rove_physical_body" => "Elements physical model: bow, blow or strike a resonating body.",
        // Noise & texture
        "rove_clocked_noise" => "Filtered noise from Plaits, from hiss to pitched whistles.",
        "rove_particles" => "Dust and particles from Plaits. Crackles, rain and droplets.",
        "rove_grainlets" => "Granular formant oscillator from Plaits. Vocal and buzzy tones.",
        "rove_swarm" => "A swarm of eight detuned saws from Plaits. Huge, thick unisons.",
        "rove_phonemes" => "Speech synthesis from Plaits. Robot voices, vowels and words.",
        "rove_chiptune" => "Chiptune from Plaits: square waves and arpeggiated chords.",
        "rove_digital_texture" => "Digital noise textures for glitchy, lo-fi beds.",
        "rove_cross_mod" => "Warps cross-modulation: ring-mod and vocoder-like hybrids.",
        // Block patches
        "rove_analog_blocks" => {
            "The Analog voice rebuilt from shared DSP blocks. Same sound, open patch."
        }
        "classic_sub" => "Block patch: two oscillators into a ladder filter. Fat subtractive bass.",
        "feedback_va" => "Block patch: an analog voice with a feedback loop for growl and drift.",
        // Effects
        "stereo_delay" => "Stereo echo with feedback. Slapback to long repeats.",
        "dj" => "Two decks and a mixer: tempo, cue, loops, three-band EQ and a filter per channel.",
        "looper" => "Four loops that record, overdub and undo, all in time with the first.",
        "clips" => "Four clips for one instrument, recorded on the studio's bar grid.",
        "stereo_reverb" => "Stereo reverb, from small rooms to big halls.",
        "stereo_memory" => "Small stereo program effect, built from the patch language.",
        "rove_cloud_field" => "Clouds granular processor. Freezes and smears sound into clouds.",
        "rove_grain_scatter" => {
            "Beads granular processor. Scatters grains for shimmer and stutter."
        }
        "rove_spectral" => "Spectral effect that works on the sound's frequencies.",
        "rove_texture" => "Live granular texture from whatever plays into it.",
        "rove_morph" => "Morphs the input against an internal harmonic carrier.",
        // Modulators
        "adsr" | "adsr_performance" | "amber_envelope" | "rove_super_envelope" => {
            "Attack-decay-sustain-release envelope for shaping other sounds."
        }
        "rove_classic_tide" => "Tides function generator: LFOs, envelopes and slopes.",
        "rove_dual_motion" => "Peaks dual LFO: two cycling shapes at once.",
        "rove_random_motion" => "Marbles random source: controlled chance and drifting values.",
        "rove_control_flux" => "Streams dynamics: envelope followers and vactrol-like gates.",
        "rove_frame_morph" => "Frames keyframer: record and morph between control states.",
        "rove_segment_lab" => "Stages segment generator: build your own envelope shapes.",
        "rove_chord_motion" => "Yarns-style chord and arpeggio motion.",
        "rove_quad_ramp" | "rove_quad_slope" => "Four ramps or slopes for slow, related movement.",
        "rove_clock_lens" => "Clock divider and multiplier for timing other things.",
        "rove_hold_lab" => "Sample and hold: steps and glides from any signal.",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unknown_cartridges_get_an_empty_line_not_a_guess() {
        assert_eq!(super::describe("not_a_cartridge"), "");
    }
}
