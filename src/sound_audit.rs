//! Registry-wide sound audit (the follow-up to `effects_audit`): every app in `apps/` is classified by role, and every
//! app that is meant to make sound must make finite, non-silent audio after its own natural first action (a pad press,
//! a note, PLAY) at its default settings. A hybrid (an instrument that also takes an audio input, Starlab) must also
//! sound with the Test Tone patched in. An app that is silent by design is on `SILENT_BY_DESIGN` with its reason; a
//! manifest that is on no list fails the test, so a new app cannot slip in unclassified or silent.
//! `SOUND_AUDIT_PRINT=1 cargo test --release sound_audit -- --nocapture` prints the table the report quotes.

use crate::app::{App, Input};
use crate::effects_audit::{Out, Rig, Sig};
use crate::instances::tests::TURN;

const AUDIBLE: f32 = 0.002;

/// Why an app may be silent when it is opened and played at its defaults. Everything not listed must sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Why {
    /// CV, gate, clock or note output only: it makes other apps sound, or patches onto their inputs.
    Controller,
    /// Meters, readouts, converters of CV, system pages: no sound of their own.
    Utility,
    /// Plays a file, a stream or a recording the player has to bring or make first (and the screen says so).
    NeedsContent,
    /// Runs only while the project clock runs (PLAY starts it); proven by its own test, because the rig cannot drive a clock.
    Clocked,
}

/// What a person does first with an app, to make it sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action { Pad, Note, Play }

fn print_on() -> bool { std::env::var("SOUND_AUDIT_PRINT").is_ok() }

fn press(pad: usize) -> Input { Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() } }
fn note(n: u8) -> Input { let mut i = Input::default(); i.midi_keys.0[n as usize] = 100; i }

/// The app is on screen at its defaults; `how` is done to it; the peak over the following blocks (the whole run counts).
fn after(rig: &mut Rig, i: usize, how: Action) -> Out {
    rig.apps[i].1.on_enter();
    for _ in 0..3 { rig.apps[i].1.tick(&Input::default()); }
    let out = match how {
        Action::Pad => {
            // The bottom-left pad first (the lowest note), then the others a person might reach for.
            let mut best = Out { finite: true, ..Out::default() };
            for pad in [12usize, 13, 14, 15, 8, 9, 10, 11, 4, 0] {
                let o = rig.run_with(i, 36, Sig::Muted, 0, |b, app| {
                    if b < 3 { app.tick(&press(pad)); } else { app.tick(&Input::default()); }
                });
                best.finite &= o.finite;
                if o.peak > best.peak { best = Out { finite: best.finite, ..o }; }
                if best.peak >= AUDIBLE { break; }
                rig.apps[i].1.stop_sound();
            }
            best
        }
        Action::Note => {
            let mut best = Out { finite: true, ..Out::default() };
            for n in [60u8, 48, 36, 72] {
                let o = rig.run_with(i, 36, Sig::Muted, 0, |b, app| {
                    if b < 3 { app.tick(&note(n)); } else { app.tick(&Input::default()); }
                });
                best.finite &= o.finite;
                if o.peak > best.peak { best = Out { finite: best.finite, ..o }; }
                if best.peak >= AUDIBLE { break; }
                rig.apps[i].1.stop_sound();
            }
            best
        }
        Action::Play => {
            rig.apps[i].1.toggle_running();
            rig.run_with(i, 400, Sig::Muted, 0, |_, app| app.tick(&Input::default()))
        }
    };
    rig.apps[i].1.stop_sound();
    rig.apps[i].1.on_exit();
    out
}

/// Apps that make no sound by themselves at their defaults, by design, each with the reason. An app on this list that
/// starts to sound fails the test (take it off); an app that is on no list and is silent fails it too.
/// Classification of everything else (the test prints it with SOUND_AUDIT_PRINT=1):
///   Effect     = category `effect` with an audio input: `effects_audit` feeds each one noise, a sine and the test tone;
///   Hybrid     = an instrument that also takes an audio input (Starlab, Duet, Pomplemouse; Elements and Rings as processors):
///                it must sound from its own first action AND with the Test Tone patched in;
///   Instrument = sounds from pads, a note or PLAY (the first action that works is printed).
/// `oc` (Hemisphere applets) is outside the rig (its own screen and clock) and is CV and gates only.
const SILENT_BY_DESIGN: &[(&str, Why, &str)] = &[
    ("app_maker", Why::NeedsContent, "the pads play the app it has made or loaded; nothing is made until MAKE APP or TEST APP (its own test proves it then sounds)"),
    ("adsr", Why::Controller, "CV envelope: outputs a control voltage, patched onto another app's input"),
    ("chance", Why::Controller, "CV / gate random source"),
    ("compare", Why::Controller, "CV comparator and logic"),
    ("contour", Why::Controller, "CV shaper"),
    ("cv_out", Why::Controller, "sends CV to the hardware outputs"),
    ("cv_tools", Why::Controller, "CV utilities"),
    ("gesture", Why::Controller, "turns hand / stick gestures into CV"),
    ("pads", Why::Controller, "pads as CV and note sources"),
    ("pams", Why::Controller, "clock and gate generator"),
    ("marbles", Why::Controller, "random note / CV generator: plays other apps through the note bus"),
    ("scale_snap", Why::Controller, "quantises notes and CV"),
    ("turing_machine", Why::Controller, "shift-register note / CV sequencer: plays other apps"),
    ("loom", Why::Controller, "polymetric sequencer: sends notes, V/Oct, gates and mods to other apps (it has no voice of its own)"),
    ("tides", Why::Controller, "four envelopes / LFOs on CV outputs; only its Audio range is audible (set Range)"),
    ("stages", Why::Controller, "segment generator: CV outputs"),
    ("yarns", Why::Controller, "MIDI-to-CV interface"),
    ("blinds", Why::Utility, "CV attenuverter / polarizer (patch it, no audio of its own)"),
    ("ears", Why::Utility, "envelope follower: listens, makes CV"),
    ("frames", Why::Utility, "keyframe mixer for CV"),
    ("kinks", Why::Utility, "CV logic utility"),
    ("links", Why::Utility, "CV multiple utility"),
    ("shades", Why::Utility, "CV mixer utility"),
    ("veils", Why::Utility, "VCA utility for patched signals (silent with nothing patched)"),
    ("scope", Why::Utility, "shows the sound of other apps"),
    ("studio", Why::Utility, "arranger: plays recorded lanes (empty at start)"),
    ("tempo", Why::Utility, "clock: tempo and transport, no audio"),
    ("arc", Why::Utility, "controller page for a connected Arc"),
    ("arc_knobs", Why::Utility, "controller page for a connected Arc"),
    ("cards", Why::Utility, "system page"),
    ("probe", Why::Utility, "I/O card tool list and SD file browser; the card tools are inert until their drivers exist"),
    ("controller", Why::Utility, "controller setup page"),
    ("midi_learn", Why::Utility, "MIDI assignment page"),
    ("mixer", Why::Utility, "the Mixer page (it mixes what the others make)"),
    ("now_playing", Why::Utility, "shows the playing sources"),
    ("settings", Why::Utility, "system settings"),
    ("grid", Why::Utility, "monome grid utility: hands the grid to another app"),
    ("projects", Why::Utility, "saves and loads projects"),
    ("master", Why::Utility, "A/B compare and finish of the Mixer's own bus: nothing to hear until other apps play"),
    ("emcee", Why::Clocked, "follows the project clock: PLAY starts it (proved by emcee::tests::play_starts_the_clock_and_the_voice_speaks; the rig has no clock to drive)"),
    ("chop", Why::NeedsContent, "sample chopper: record or load a sample first (the screen says so)"),
    ("slicer", Why::NeedsContent, "clip slicer: load a clip first (the screen says: No clip yet)"),
    ("soundfont", Why::NeedsContent, "needs an SF2 bank in soundfonts/ (none is committed; the row reads (none in soundfonts/))"),
    ("retro", Why::NeedsContent, "plays a ROM the player supplies"),
    ("radio", Why::NeedsContent, "a stream: needs a network and a station"),
    ("field", Why::NeedsContent, "records the world: starts silent until recording"),
    ("samples", Why::NeedsContent, "audition browser: plays the file you pick"),
    ("files", Why::NeedsContent, "file browser: plays the WAV you pick"),
    ("sorter", Why::NeedsContent, "sample library sorter: plays the sample you pick"),
    ("sample_hunter", Why::NeedsContent, "captures a sound first"),
    ("memories", Why::NeedsContent, "plays back saved recordings: empty at start"),
];

fn is_silent_by_design(id: &str) -> Option<&'static str> {
    SILENT_BY_DESIGN.iter().find(|(i, _, _)| *i == id).map(|(_, _, why)| *why)
}

fn manifests() -> Vec<crate::manifest::AppManifest> {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    crate::manifest::discover(dir).into_iter().collect()
}

/// An instrument that is also a processor (the registry gives it the Test Tone): Starlab, Elements, Rings. (Duet and
/// Pomplemouse listen to a voice to follow it; they do not process it, and the Test Tone is not written for them.)
fn is_hybrid(m: &crate::manifest::AppManifest) -> bool {
    m.category != "effect" && crate::registry::is_processor(m)
}

/// Every audio input port this app answers to, patched to bus source `src`.
fn patch_ports(app: &mut dyn App, src: usize) -> usize {
    (0..4).filter(|p| app.set_audio_input(*p, Some(src))).count()
}

#[test]
fn every_app_is_classified_and_every_instrument_sounds_after_its_first_action() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = rig_ms();
    for (id, _, why) in SILENT_BY_DESIGN {
        assert!(!why.is_empty());
        assert!(ms.iter().any(|m| m.id == *id), "SILENT_BY_DESIGN names {id}, which is not an app (any more)");
    }
    let mut rig = Rig::new();
    let (mut bad, mut table) = (Vec::new(), Vec::new());
    for (i, m) in ms.iter().enumerate() {
        let listed = is_silent_by_design(&m.id);
        if m.category == "effect" && m.audio_in {
            table.push(format!("{:<16} effect      (effects_audit: noise, sine, presets, test tone, STOP)", m.id));
            continue;
        }
        let mut results: Vec<(Action, Out)> = Vec::new();
        for a in [Action::Pad, Action::Note, Action::Play] {
            let o = after(&mut rig, i, a);
            if !o.finite { bad.push(format!("{}: {a:?} gives non-finite samples", m.id)); }
            if o.peak > 8.0 { bad.push(format!("{}: {a:?} runaway (peak {:.2})", m.id, o.peak)); }
            let loud = o.peak >= AUDIBLE;
            results.push((a, o));
            if loud { break; }
        }
        let best = results.iter().filter(|(_, o)| o.peak >= AUDIBLE).map(|(a, o)| (*a, o.peak)).next();
        match (listed, best) {
            (Some(why), None) => table.push(format!("{:<16} silent      by design: {why}", m.id)),
            (Some(why), Some((a, p))) => bad.push(format!("{}: is on SILENT_BY_DESIGN ({why}) but sounds from {a:?} (peak {p:.3}): take it off the list", m.id)),
            (None, Some((a, p))) => {
                let role = if is_hybrid(m) { "hybrid" } else { "instrument" };
                table.push(format!("{:<16} {role:<11} first action {a:?}, peak {p:.3}", m.id));
            }
            (None, None) => bad.push(format!("{} ({}): silent after a pad, a note and PLAY at its defaults, and not on SILENT_BY_DESIGN: root-cause it, or list it with a reason", m.id, m.category)),
        }
    }
    if print_on() { for l in &table { eprintln!("CLASS {l}"); } }
    assert!(bad.is_empty(), "sound audit:\n{}", bad.join("\n"));
    assert!(table.len() >= ms.len(), "{} of {} apps classified", table.len(), ms.len());
}

#[test]
fn every_hybrid_also_sounds_with_the_test_tone_patched_in() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = rig_ms();
    let mut rig = Rig::new();
    let tone = rig.bus.index_of(crate::audio_bus::TEST_TONE).expect("the test tone is on the bus");
    let (mut bad, mut seen) = (Vec::new(), Vec::new());
    for (i, m) in ms.iter().enumerate() {
        if !is_hybrid(m) { continue; }
        rig.apps[i].1.on_enter();
        let ports = patch_ports(rig.apps[i].1.as_mut(), tone);
        if ports == 0 { bad.push(format!("{}: a hybrid with no audio input port that answers", m.id)); rig.apps[i].1.on_exit(); continue; }
        // The tone alone, no pad: the input path (its own, or the exciter / resonator) must pass it. Then with a pad as well.
        let alone = rig.run_with(i, 80, Sig::Muted, 40, |b, app| { if b % 8 == 0 { app.tick(&Input::default()); } });
        let with_pad = rig.run_with(i, 80, Sig::Muted, 20, |b, app| { app.tick(&if b < 3 { press(12) } else { Input::default() }); });
        if print_on() { eprintln!("HYBRID {:<12} ports {ports} tone alone {:.4} with pad {:.4}", m.id, alone.peak, with_pad.peak); }
        if !alone.finite || !with_pad.finite { bad.push(format!("{}: non-finite with the test tone", m.id)); }
        if alone.peak < AUDIBLE { bad.push(format!("{}: the Test Tone patched in is silent (peak {:.5})", m.id, alone.peak)); }
        if with_pad.peak < AUDIBLE { bad.push(format!("{}: the pad plus the Test Tone is silent (peak {:.5})", m.id, with_pad.peak)); }
        rig.apps[i].1.stop_sound();
        rig.apps[i].1.on_exit();
        seen.push(m.id.clone());
    }
    assert!(bad.is_empty(), "hybrids:\n{}", bad.join("\n"));
    assert!(seen.iter().any(|s| s == "starlab"), "Starlab must be a hybrid: {seen:?}");
}

// ---------------------------------------------------------------------------------------------------------------
// Starlab: a string voice (the pads) sharing a reverb tank that also listens to one audio input.
// ---------------------------------------------------------------------------------------------------------------

fn index_of(ms: &[crate::manifest::AppManifest], id: &str) -> usize {
    ms.iter().position(|m| m.id == id).unwrap_or_else(|| panic!("no app {id}"))
}

fn rig_ms() -> Vec<crate::manifest::AppManifest> { manifests().into_iter().filter(|m| m.id != "oc").collect() }

#[test]
fn starlab_opens_silent_says_what_to_do_and_a_pad_plucks_the_string_at_defaults() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = rig_ms();
    let i = index_of(&ms, "starlab");
    let mut rig = Rig::new();
    rig.apps[i].1.on_enter();
    // The screen says there is no input, and that the pads play the string.
    let toast = rig.bus.sound().toast().unwrap_or_default().to_uppercase();
    assert!(toast.contains("NO INPUT") && toast.contains("PAD"), "toast {toast:?}");
    // Opened, it does not play by itself.
    let idle = rig.run_with(i, 30, Sig::Muted, 0, |_, app| app.tick(&Input::default()));
    assert!(idle.peak < 1e-6, "Starlab plays by itself when opened: {}", idle.peak);
    // Every pad plucks the string within a few blocks, finite, at the default settings (no source, default dry / wet).
    for pad in 0..16 {
        rig.apps[i].1.stop_sound();
        rig.run_with(i, 80, Sig::Muted, 80, |_, _| {}); // let the STOP fade finish
        let o = rig.run_with(i, 40, Sig::Muted, 0, |b, app| app.tick(&if b < 3 { press(pad) } else { Input::default() }));
        assert!(o.finite, "pad {pad}: not finite");
        assert!(o.peak > 0.02, "pad {pad}: the string is silent at defaults (peak {:.5})", o.peak);
        assert!(o.peak < 4.0, "pad {pad}: runaway {}", o.peak);
    }
}

#[test]
fn starlab_pad_tapped_between_two_audio_blocks_still_plucks_and_a_released_pad_is_not_cut_short() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = rig_ms();
    let i = index_of(&ms, "starlab");
    let mut rig = Rig::new();
    rig.apps[i].1.on_enter();
    // Press and release inside one UI frame, no audio block in between: the pluck must survive.
    let o = rig.run_with(i, 40, Sig::Muted, 0, |b, app| { if b == 0 { app.tick(&press(12)); app.tick(&Input::default()); } });
    assert!(o.peak > 0.02, "a quick tap is lost (peak {:.5})", o.peak);
    // After release the string keeps ringing: the blocks 6..20 after the pluck still have sound.
    rig.apps[i].1.stop_sound();
    rig.run_with(i, 80, Sig::Muted, 80, |_, _| {});
    let mut ring = 0.0f32;
    let _ = rig.run_with(i, 24, Sig::Muted, 24, |b, app| { if b == 0 { app.tick(&press(12)); } if b == 1 { app.tick(&Input::default()); } });
    let late = rig.run_with(i, 16, Sig::Muted, 0, |_, _| {});
    ring = ring.max(late.peak);
    assert!(ring > 0.005, "the string is killed when the pad is released (tail peak {ring:.5})");
}

#[test]
fn starlab_pads_play_again_after_stop_and_stop_is_silence() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = rig_ms();
    let i = index_of(&ms, "starlab");
    let mut rig = Rig::new();
    rig.apps[i].1.on_enter();
    let tone = rig.bus.index_of(crate::audio_bus::TEST_TONE).expect("the test tone is on the bus");
    assert!(rig.apps[i].1.set_audio_input(0, Some(tone)));
    let before = rig.run_with(i, 40, Sig::Muted, 20, |b, app| { app.tick(&if b < 3 { press(12) } else { Input::default() }); });
    assert!(before.peak > 0.02, "no sound before STOP");
    rig.apps[i].1.stop_sound();
    let after = rig.run_with(i, 80, Sig::Muted, 40, |_, app| app.tick(&Input::default()));
    assert!(after.peak < 1e-6, "{:.6} still sounding after STOP", after.peak);
    // A pad after STOP sounds again (STOP is a stop, not a mute that sticks).
    let again = rig.run_with(i, 40, Sig::Muted, 0, |b, app| { app.tick(&if b < 3 { press(13) } else { Input::default() }); });
    assert!(again.peak > 0.02, "a pad after STOP is silent (peak {:.5})", again.peak);
}

#[test]
fn starlab_reverb_tank_passes_the_test_tone_at_defaults_and_through_every_preset() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("PORTAMAX_SAVES_DIR", std::env::temp_dir().join(format!("portamax-sound-{}", std::process::id())));
    let ms = rig_ms();
    let i = index_of(&ms, "starlab");
    let mut rig = Rig::new();
    rig.apps[i].1.on_enter();
    let tone = rig.bus.index_of(crate::audio_bus::TEST_TONE).expect("the test tone is on the bus");
    assert_eq!(rig.apps[i].1.audio_input_source(0), Some(None), "nothing patched on open");
    assert!(rig.apps[i].1.set_audio_input(0, Some(tone)));
    assert_eq!(rig.apps[i].1.audio_input_source(0), Some(Some(tone)));
    let o = rig.run_with(i, 80, Sig::Muted, 40, |b, app| { if b % 8 == 0 { app.tick(&Input::default()); } });
    assert!(o.finite && o.peak > 0.02 && o.peak < 4.0, "the Test Tone through the tank at defaults: peak {:.5}", o.peak);
    assert!(o.dc.abs() < 0.05, "DC {}", o.dc);
    // Every factory preset: sounds from the pad alone and with the test tone patched.
    let m = &ms[i];
    let mut bad = Vec::new();
    let Some(mut session) = crate::presets::Session::open(&m.name, rig.apps[i].1.as_mut()) else { return };
    let entries = session.entries(rig.apps[i].1.as_mut());
    for (n, e) in entries.iter().enumerate() {
        if !session.load(rig.apps[i].1.as_mut(), n) { continue; }
        rig.apps[i].1.set_audio_input(0, None);
        rig.apps[i].1.stop_sound();
        rig.run_with(i, 80, Sig::Muted, 80, |_, _| {});
        let pad = rig.run_with(i, 60, Sig::Muted, 0, |b, app| { app.tick(&if b < 3 { press(12) } else { Input::default() }); });
        if !pad.finite || pad.peak < 0.01 { bad.push(format!("{} / {}: the pad is silent (peak {:.5})", e.category, e.name, pad.peak)); }
        rig.apps[i].1.stop_sound();
        rig.run_with(i, 80, Sig::Muted, 80, |_, _| {});
        rig.apps[i].1.set_audio_input(0, Some(tone));
        let thru = rig.run_with(i, 60, Sig::Muted, 30, |b, app| { if b % 8 == 0 { app.tick(&Input::default()); } });
        if !thru.finite || thru.peak < 0.01 { bad.push(format!("{} / {}: the test tone is silent (peak {:.5})", e.category, e.name, thru.peak)); }
        rig.apps[i].1.set_audio_input(0, None);
    }
    eprintln!("STARLAB PRESETS: {} presets, {} problems", entries.len(), bad.len());
    assert!(bad.is_empty(), "presets:\n{}", bad.join("\n"));
}

/// -1 dBFS: the loudest an app's own output may be after its first action at its default settings. The Mixer soft-clips
/// every app (`tanh`) and then the master, so anything near or over full scale here is heard as overblown, squashed sound.
const LEVEL_CEILING: f32 = 0.891;

/// Level check across the registry: every instrument, played the way a person first plays it (a pad, a note, PLAY) at its
/// defaults, must peak below -1 dBFS on its own output, before the Mixer's soft clip. An app over the line is listed with
/// its peak in dBFS so its output trim can be fixed at the source. `SOUND_AUDIT_PRINT=1` prints every app's peak.
#[test]
#[ignore = "level audit: run with --ignored to list hot apps"]
fn every_instrument_peaks_below_minus_1_dbfs_at_its_defaults() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = rig_ms();
    let mut rig = Rig::new();
    let mut hot = Vec::new();
    for (i, m) in ms.iter().enumerate() {
        if is_silent_by_design(&m.id).is_some() || (m.category == "effect" && m.audio_in) {
            continue;
        }
        let mut peak = 0.0f32;
        for a in [Action::Pad, Action::Note, Action::Play] {
            let o = after(&mut rig, i, a);
            peak = peak.max(o.peak);
            if o.peak >= AUDIBLE { break; }
        }
        let db = 20.0 * peak.max(1e-9).log10();
        if print_on() { eprintln!("LEVEL {:<16} peak {peak:.3} ({db:+.1} dBFS)", m.id); }
        if peak >= LEVEL_CEILING { hot.push(format!("{}: peak {peak:.3} ({db:+.1} dBFS)", m.id)); }
    }
    assert!(hot.is_empty(), "{} app(s) peak at or above -1 dBFS at their defaults:\n{}", hot.len(), hot.join("\n"));
}
