use super::engine::TEST_INPUT;
use super::settings::*;
use super::shared::*;
use super::*;
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use std::sync::{Arc, Mutex};

pub const SR: f32 = 48_000.0;

/// An app, its processor and a bus source the test writes its guitar into.
pub struct Rig {
    pub app: BuskerApp,
    pub proc: Box<dyn AudioProcessor>,
    pub input: Arc<Mutex<Vec<f32>>>,
    pub t: u64,
    pub out: Vec<f32>,
}

impl Rig {
    pub fn new() -> Rig {
        let bus = Arc::new(AudioBus::new());
        let input = bus.register("Test In");
        let idx = bus.index_of("Test In").unwrap();
        let mut app = BuskerApp::on_bus(Arc::clone(&bus));
        app.set_bus_input(bus, idx);
        let proc = app.audio_processor().unwrap();
        Rig { app, proc, input, t: 0, out: Vec::new() }
    }

    /// One 512-frame block of `sig(t)` (seconds) in, the mono output kept.
    pub fn block(&mut self, sig: &mut dyn FnMut(f32) -> f32) {
        self.block_n(512, sig)
    }

    pub fn block_n(&mut self, n: usize, sig: &mut dyn FnMut(f32) -> f32) {
        {
            let mut b = self.input.lock().unwrap();
            b.clear();
            for i in 0..n {
                b.push(sig((self.t + i as u64) as f32 / SR));
            }
        }
        let mut buf = vec![0.0f32; n * 2];
        self.proc.process(&mut buf, 2, SR);
        self.out.clear();
        self.out.extend(buf.chunks(2).map(|f| f[0]));
        self.t += n as u64;
        self.app.tick(&Input::default());
    }

    /// `secs` of `sig`, returning the output's peak.
    pub fn run(&mut self, secs: f32, sig: &mut dyn FnMut(f32) -> f32) -> f32 {
        let blocks = (secs * SR / 512.0).ceil() as usize;
        let mut peak = 0.0f32;
        for _ in 0..blocks {
            self.block(sig);
            for x in &self.out {
                assert!(x.is_finite());
                peak = peak.max(x.abs());
            }
        }
        peak
    }

    pub fn pad(&mut self, i: usize) {
        let mut inp = Input::default();
        inp.grid[i] = true;
        self.app.tick(&inp);
        self.app.tick(&Input::default());
    }

    pub fn state(&self, t: usize) -> u8 {
        self.app.sh.st.track_state[t].load(std::sync::atomic::Ordering::Relaxed)
    }
}

pub fn silence(_: f32) -> f32 {
    0.0
}

/// A plucked chord: each note a decaying sum of harmonics (1/n), restruck every `period` seconds.
pub fn strum(notes: &'static [i32], period: f32, level: f32) -> impl FnMut(f32) -> f32 {
    move |t: f32| {
        let age = t % period;
        let env = (-age * 3.0).exp() * level;
        let mut s = 0.0;
        for n in notes {
            let f = 440.0 * 2f32.powf((*n - 69) as f32 / 12.0);
            for h in 1..=6 {
                s += (std::f32::consts::TAU * f * h as f32 * t).sin() / h as f32;
            }
        }
        s * env / notes.len() as f32
    }
}

#[test]
fn the_test_guitar_goes_through_the_rig_and_out() {
    let mut app = BuskerApp::bare();
    app.set_test_input();
    let mut p = app.audio_processor().unwrap();
    let mut buf = vec![0.0f32; 1024];
    let mut peak = 0.0f32;
    for _ in 0..200 {
        p.process(&mut buf, 2, SR);
        app.tick(&Input::default());
        for x in &buf {
            assert!(x.is_finite());
            peak = peak.max(x.abs());
        }
    }
    assert!(peak > 0.01, "the test guitar is heard: {peak}");
    assert!(peak < 1.0);
    assert_eq!(app.sh.source.load(std::sync::atomic::Ordering::Relaxed), TEST_INPUT);
}

#[test]
fn the_first_loop_sets_the_tempo_and_plays_back() {
    let mut r = Rig::new();
    r.app.sh.set(C_SHADOW, 0.0);
    r.run(0.2, &mut silence);
    r.pad(5); // stomp: record
    let mut tone = |t: f32| 0.3 * (std::f32::consts::TAU * 220.0 * t).sin();
    r.run(4.0, &mut tone);
    assert_eq!(r.state(0), T_REC);
    r.pad(5); // stomp: play
    r.run(0.1, &mut silence);
    assert_eq!(r.state(0), T_PLAY);
    let bar = r.app.sh.st.bar.load(std::sync::atomic::Ordering::Relaxed);
    assert!(bar > 0);
    let bpm = r.app.sh.get(C_TEMPO);
    assert!((75.0..=150.0).contains(&bpm), "tempo {bpm}");
    let peak = r.run(1.0, &mut silence);
    assert!(peak > 0.05, "the loop plays back with no input: {peak}");
}

// ---------------------------------------------------------------------------------------------- the looper

fn st(r: &Rig) -> &Status {
    &r.app.sh.st
}
fn ld(a: &std::sync::atomic::AtomicU32) -> u32 {
    a.load(std::sync::atomic::Ordering::Relaxed)
}
use std::sync::atomic::Ordering::Relaxed;

/// A rig with a first loop of about 2.5 s on track 1 (the tempo set from it) and Shadow off.
fn rig_with_loop() -> Rig {
    let mut r = Rig::new();
    r.app.sh.set(C_SHADOW, 0.0);
    r.app.sh.set(C_FILLS, 0.0);
    // the drums out of the mix, so what is heard is the loops
    r.app.sh.set(C_DRUMS, 0.0);
    r.run(0.1, &mut silence);
    r.pad(5);
    let mut tone = |t: f32| 0.25 * (std::f32::consts::TAU * 196.0 * t).sin();
    r.run(2.5, &mut tone);
    r.pad(5);
    // past the double-stomp window, so the next stomp is a single one
    r.run(0.6, &mut silence);
    assert_eq!(r.state(0), T_PLAY);
    r
}

#[test]
fn a_later_take_starts_and_ends_on_bar_lines() {
    let mut r = rig_with_loop();
    let bar = ld(&st(&r).bar) as u64;
    assert!(bar > 0);
    // record on track 3 (a hold on its pad arms it), part-way through a bar
    let mut inp = Input::default();
    inp.grid[10] = true;
    for _ in 0..40 {
        r.app.tick(&inp);
    }
    r.app.tick(&Input::default());
    r.run(0.3, &mut silence);
    r.pad(5);
    r.run(0.05, &mut silence);
    assert_eq!(r.state(2), T_ARMED, "the take waits for the bar line");
    let mut tone = |t: f32| 0.2 * (std::f32::consts::TAU * 330.0 * t).sin();
    let secs = bar as f32 / SR * 2.0;
    r.run(secs, &mut tone);
    assert_eq!(r.state(2), T_REC);
    r.run(0.3, &mut tone);
    r.pad(5);
    r.run(bar as f32 / SR * 1.2, &mut tone);
    assert_eq!(r.state(2), T_PLAY);
    let len = ld(&st(&r).track_len[2]) as u64;
    assert!(len > 0 && len % bar == 0, "the take is a whole number of bars: {len} samples, bar {bar}");
}

#[test]
fn overdub_undo_half_and_double() {
    let mut r = rig_with_loop();
    let len0 = ld(&st(&r).track_len[0]);
    r.pad(5); // overdub
    r.run(0.05, &mut silence);
    assert_eq!(r.state(0), T_DUB);
    let mut tone = |t: f32| 0.2 * (std::f32::consts::TAU * 440.0 * t).sin();
    r.run(1.0, &mut tone);
    assert!(st(&r).track_layer[0].load(Relaxed));
    // undo (a short press on pad 7)
    r.pad(6);
    r.run(0.05, &mut silence);
    assert!(!st(&r).track_layer[0].load(Relaxed), "undo takes the overdub away");
    assert_eq!(r.state(0), T_PLAY);
    // double, then half, through the Length setting
    r.app.sh.set(C_TRACK, 0.0);
    r.app.edit(C_BARS, 1);
    r.run(0.05, &mut silence);
    assert_eq!(ld(&st(&r).track_len[0]), len0 * 2);
    r.app.edit(C_BARS, -1);
    r.run(0.05, &mut silence);
    assert_eq!(ld(&st(&r).track_len[0]), len0);
}

#[test]
fn a_muted_track_goes_quiet_and_a_part_change_brings_it_back() {
    let mut r = rig_with_loop();
    assert!(r.run(0.5, &mut silence) > 0.05);
    r.pad(8); // mute track 1
    r.run(0.1, &mut silence);
    let quiet = r.run(0.5, &mut silence);
    assert!(quiet < 0.01, "muted: {quiet}");
    r.pad(0); // intro again: mutes are cleared at the part change
    let bar = ld(&st(&r).bar) as f32 / SR;
    r.run(bar * 2.2, &mut silence);
    assert!(r.run(0.5, &mut silence) > 0.05);
}

// ---------------------------------------------------------------------------------------------- the song

#[test]
fn the_stomp_runs_the_song_record_play_overdub_next_part_and_the_end() {
    let mut r = rig_with_loop();
    let bar = ld(&st(&r).bar) as f32 / SR;
    assert_eq!(st(&r).part.load(Relaxed), 0);
    r.pad(5); // overdub
    r.run(0.3, &mut silence);
    r.pad(5); // next part
    r.run(bar * 2.2, &mut silence);
    assert_eq!(st(&r).part.load(Relaxed), 1, "the verse");
    assert_eq!(st(&r).armed.load(Relaxed), 1, "the verse records track 2");
    // jump to the outro: it records nothing, so its stomp ends the song
    r.pad(4);
    r.run(bar * 2.2, &mut silence);
    assert_eq!(st(&r).part.load(Relaxed), 4);
    r.pad(5);
    r.run(bar * 2.2, &mut silence);
    assert!(st(&r).ended.load(Relaxed), "the song ended at the bar");
    assert!(!r.app.running_now());
    // the next stomp starts song 2 with empty loops, recording
    r.pad(5);
    r.run(0.2, &mut silence);
    assert_eq!(r.app.song(), 1);
    assert_eq!(r.app.songs_done, 1);
    assert_eq!(r.state(0), T_REC, "a new song's first stomp records its first loop");
    assert!(r.app.set_secs() > 0.0);
}

#[test]
fn a_double_stomp_stops_and_takes_back_the_overdub_it_began() {
    let mut r = rig_with_loop();
    r.pad(5);
    r.run(0.05, &mut silence);
    assert_eq!(r.state(0), T_DUB);
    r.pad(5); // within the double-tap window
    r.run(0.05, &mut silence);
    assert!(!r.app.running_now(), "stopped");
    assert_eq!(r.state(0), T_PLAY);
    assert!(!st(&r).track_layer[0].load(Relaxed), "the overdub it began is taken back");
    for _ in 0..40 {
        r.app.tick(&Input::default());
    }
    r.pad(5); // a single stomp starts the loops again
    r.run(0.1, &mut silence);
    assert!(r.app.running_now());
}

// ---------------------------------------------------------------------------------------------- drums

#[test]
fn the_drums_play_the_part_and_stop_with_the_transport() {
    let mut r = Rig::new();
    r.app.sh.set(C_SHADOW, 0.0);
    r.app.toggle_running();
    let peak = r.run(2.0, &mut silence);
    let hits = ld(&st(&r).drum_hits);
    assert!(hits > 4 && peak > 0.05, "drums play: {hits} hits, peak {peak}");
    r.app.toggle_running();
    r.run(1.5, &mut silence);
    let h2 = ld(&st(&r).drum_hits);
    let tail = r.run(0.5, &mut silence);
    assert_eq!(h2, ld(&st(&r).drum_hits), "no hits once stopped");
    assert!(tail < 0.01, "and they ring out: {tail}");
    // a part with its drums off is silent
    r.app.sh.set(C_PART, 0.0);
    r.app.set_ctl(C_PDRUMS, 0.0);
    r.app.toggle_running();
    r.run(1.0, &mut silence);
    let h3 = ld(&st(&r).drum_hits);
    r.run(1.0, &mut silence);
    assert_eq!(h3, ld(&st(&r).drum_hits));
}

#[test]
fn every_groove_has_three_full_bars() {
    for g in super::drums::GROOVES.iter() {
        for lvl in g.levels.iter() {
            assert!(!lvl.is_empty());
            for (v, p) in lvl.iter() {
                assert!(*v < 16);
                assert_eq!(p.len(), 16, "{} {}", g.name, p);
                assert!(p.bytes().all(|c| b"Xxo.".contains(&c)));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- Shadow: chords

fn chord_after(notes: &'static [i32], secs: f32) -> (i32, f32, f32) {
    let mut an = super::analysis::Analyzer::new();
    let mut s = strum(notes, 0.5, 0.5);
    for i in 0..(secs * SR) as usize {
        an.push(s(i as f32 / SR), SR);
    }
    (an.chord, an.score, an.contrast)
}

#[test]
fn the_chord_follower_names_common_guitar_chords() {
    let cases: [(&'static [i32], i32, &str); 7] = [
        (&[48, 52, 55, 60, 64], 0, "C"),
        (&[45, 52, 57, 60, 64], 9 * 4 + 1, "Am"),
        (&[43, 47, 50, 55, 59, 65], 7 * 4 + 2, "G7"),
        (&[50, 57, 60, 65], 2 * 4 + 3, "Dm7"),
        (&[40, 47, 52, 56, 59, 64], 4 * 4, "E"),
        (&[40, 47, 52, 55, 59, 64], 4 * 4 + 1, "Em"),
        (&[50, 57, 62, 66], 2 * 4, "D"),
    ];
    for (notes, want, name) in cases {
        let (got, score, contrast) = chord_after(notes, 1.0);
        println!("{name}: score {score:.3} contrast {contrast:.3}");
        assert_eq!(got, want, "{name}: read {} (score {score:.2})", chord_name(got));
    }
}

#[test]
fn a_held_chord_does_not_flicker_and_a_change_is_followed_within_half_a_second() {
    let mut an = super::analysis::Analyzer::new();
    let mut c = strum(&[48, 52, 55, 60, 64], 0.5, 0.5);
    let mut changes = 0;
    let mut last = -1;
    for i in 0..(3.0 * SR) as usize {
        an.push(c(i as f32 / SR), SR);
        if an.chord != last {
            changes += 1;
            last = an.chord;
        }
    }
    assert_eq!(changes, 1, "C held for 3 s is read once");
    let mut g = strum(&[43, 47, 50, 55, 59, 67], 0.5, 0.5);
    let mut at = None;
    for i in 0..(1.0 * SR) as usize {
        an.push(g(i as f32 / SR), SR);
        if an.chord == 7 * 4 && at.is_none() {
            at = Some(i as f32 / SR);
        }
    }
    let at = at.expect("G is read");
    assert!(at < 0.5, "G followed after {at:.2} s");
}

#[test]
fn silence_and_noise_name_no_new_chord() {
    let mut an = super::analysis::Analyzer::new();
    let mut s = 1u32;
    for _ in 0..(2.0 * SR) as usize {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        an.push(((s >> 8) as f32 / 8_388_608.0 - 1.0) * 0.05, SR);
    }
    assert_eq!(an.chord, -1, "white noise is no chord");
    for _ in 0..(1.0 * SR) as usize {
        an.push(0.0, SR);
    }
    assert_eq!(an.chord, -1);
}

// ---------------------------------------------------------------------------------------------- Shadow: the band

#[test]
fn shadow_starts_on_a_strum_plays_the_root_and_stops_when_you_stop() {
    let mut r = Rig::new();
    r.app.sh.set(C_STOPB, 2.0);
    r.run(0.5, &mut silence);
    assert!(!st(&r).band_on.load(Relaxed), "no band before the first strum");
    assert!(!r.app.running_now());
    // C major strummed twice a second
    let mut c = strum(&[48, 52, 55, 60, 64], 0.5, 0.5);
    r.run(3.0, &mut c);
    assert!(st(&r).band_on.load(Relaxed), "the strum started the band");
    assert!(r.app.running_now());
    assert_eq!(st(&r).chord.load(Relaxed), 0, "C read");
    assert!(ld(&st(&r).drum_hits) > 4, "the drums play");
    let note = st(&r).bass_note.load(Relaxed);
    assert!(note >= 0 && note % 12 == 0, "the bass plays C: {note}");
    // change to G: the bass follows
    let mut g = strum(&[43, 47, 50, 55, 59, 67], 0.5, 0.5);
    r.run(2.0, &mut g);
    assert_eq!(st(&r).chord.load(Relaxed), 7 * 4, "G read");
    let note = st(&r).bass_note.load(Relaxed);
    assert_eq!(note.rem_euclid(12), 7, "the bass plays G: {note}");
    // stop playing: after two beats of quiet (plus the strum's decay) the band stops
    let beat = ld(&st(&r).bar) as f32 / SR / 4.0;
    r.run(beat * 2.0 + 1.5, &mut silence);
    assert!(!st(&r).band_on.load(Relaxed), "the band stopped");
    let hits = ld(&st(&r).drum_hits);
    let tail = r.run(1.0, &mut silence);
    assert_eq!(hits, ld(&st(&r).drum_hits));
    assert!(tail < 0.02, "and it is quiet: {tail}");
    // the next strum brings it back
    let mut c = strum(&[48, 52, 55, 60, 64], 0.5, 0.5);
    r.run(1.5, &mut c);
    assert!(st(&r).band_on.load(Relaxed), "a strum restarts the band");
}

#[test]
fn harder_strumming_opens_the_drums_up() {
    let level_at = |lvl: f32| {
        let mut r = Rig::new();
        r.app.sh.set(C_FOLLOW, 100.0);
        let mut c = strum(&[48, 52, 55, 60, 64], 0.25, lvl);
        r.run(4.0, &mut c);
        (st(&r).intensity.get(), st(&r).level_now.load(Relaxed))
    };
    let (soft_i, soft_l) = level_at(0.05);
    let (hard_i, hard_l) = level_at(0.8);
    assert!(hard_i > soft_i + 0.2, "intensity soft {soft_i:.2}, hard {hard_i:.2}");
    assert!(hard_l > soft_l, "groove level soft {soft_l}, hard {hard_l}");
}

// ---------------------------------------------------------------------------------------------- gig-safe

#[test]
fn the_hunter_notches_a_steady_howl_but_not_a_plucked_note() {
    use super::analysis::Analyzer;
    use super::safe::Hunter;
    // a plucked note, restruck: decays every time, never notched
    let mut an = Analyzer::new();
    let mut h = Hunter::new();
    let mut pl = strum(&[57], 0.4, 0.8);
    for i in 0..(4.0 * SR) as usize {
        if an.push(pl(i as f32 / SR), SR) {
            let bh = an.bin_hz(1.0);
            h.look(&an.mag, bh, 0.5, SR);
        }
    }
    assert_eq!(h.count(), 0, "a played note is not feedback");
    // a steady sine growing slowly, as feedback does, at 1234 Hz over a little noise
    let mut an = Analyzer::new();
    let mut found = None;
    let mut s = 7u32;
    for i in 0..(3.0 * SR) as usize {
        let t = i as f32 / SR;
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = ((s >> 8) as f32 / 8_388_608.0 - 1.0) * 0.002;
        let x = (0.05 + 0.1 * t).min(0.4) * (std::f32::consts::TAU * 1234.0 * t).sin() + noise;
        if an.push(x, SR) {
            let bh = an.bin_hz(1.0);
            if let Some(hz) = h.look(&an.mag, bh, 0.5, SR) {
                found.get_or_insert((hz, t));
            }
        }
    }
    let (hz, t) = found.expect("the howl was found");
    assert!((hz - 1234.0).abs() < 4.0, "notch at {hz:.1} Hz");
    assert!(t < 1.5, "found after {t:.2} s");
    // the notch cuts it
    let mut peak = 0.0f32;
    for i in 0..(0.5 * SR) as usize {
        let x = 0.4 * (std::f32::consts::TAU * 1234.0 * i as f32 / SR).sin();
        let y = h.run(x);
        if i > 4800 {
            peak = peak.max(y.abs());
        }
    }
    assert!(peak < 0.4 * 0.25, "cut by more than 12 dB: {peak}");
}

#[test]
fn the_limiter_holds_its_ceiling() {
    let mut l = super::safe::Limiter::new();
    let mut peak = 0.0f32;
    for i in 0..48_000 {
        let x = 3.0 * (std::f32::consts::TAU * 100.0 * i as f32 / SR).sin();
        peak = peak.max(l.run(x, 0.7, SR).abs());
    }
    assert!(peak <= 0.7 + 1e-6 && peak > 0.6, "{peak}");
    // a quiet signal goes through untouched after the release
    let mut l = super::safe::Limiter::new();
    let mut out = Vec::new();
    for i in 0..4800 {
        out.push(l.run(0.1 * (i as f32 * 0.05).sin(), 0.7, SR));
    }
    let want = 0.1 * ((4800 - super::safe::LOOK) as f32 * 0.05).sin();
    assert!((out[4799] - want).abs() < 1e-5);
}

// ---------------------------------------------------------------------------------------------- settings

#[test]
fn every_setting_moves_and_resets_to_its_default() {
    let mut app = BuskerApp::bare();
    for c in 0..N {
        let d = &DEFS[c];
        app.reset(c);
        let v0 = app.ctl_value(c);
        assert!((v0 - d.def).abs() < 1e-4 || c == C_SOURCE, "{} resets to {} (got {v0})", d.label, d.def);
        app.set_norm(c, if app.norm(c) < 0.5 { 1.0 } else { 0.0 });
        // Source has one choice with no bus; Length and Notches show the engine's state (no loop, no notch here)
        if !matches!(c, C_SOURCE | C_BARS | C_NOTCHES) {
            assert!((app.ctl_value(c) - v0).abs() > 1e-6, "{} moves", d.label);
        }
        app.reset(c);
        assert!((app.ctl_value(c) - v0).abs() < 1e-4, "{} resets again", d.label);
    }
}

#[test]
fn settings_survive_a_save_and_restore() {
    let mut a = BuskerApp::bare();
    a.set_ctl(C_TEMPO, 133.0);
    a.set_ctl(C_DLY_T, 2.0);
    a.set_ctl(C_PART, 2.0);
    a.set_ctl(C_PDRUMS, 0.0);
    let saved = a.instance_params();
    let mut b = BuskerApp::bare();
    b.restore_params(&saved);
    assert_eq!(b.ctl_value(C_TEMPO).round(), 133.0);
    assert_eq!(b.ctl_value(C_DLY_T), 2.0);
    b.set_ctl(C_PART, 2.0);
    assert_eq!(b.ctl_value(C_PDRUMS), 0.0);
}

// ---------------------------------------------------------------------------------------------- the output

/// A whole show: a strummed chord progression with Shadow, a loop recorded and overdubbed, a part change.
fn show(block: usize) -> Vec<f32> {
    let mut r = Rig::new();
    let mut out = Vec::new();
    let mut c = strum(&[48, 52, 55, 60, 64], 0.5, 0.6);
    let mut g = strum(&[43, 47, 50, 55, 59, 67], 0.5, 0.9);
    let n = (10.0 * SR) as usize / block;
    for i in 0..n {
        if i * block == (2.0 * SR) as usize / block * block {
            r.pad(5);
        }
        if i * block == (5.0 * SR) as usize / block * block {
            r.pad(5);
        }
        let t0 = r.t;
        if t0 < (5.0 * SR) as u64 {
            r.block_n(block, &mut c);
        } else {
            r.block_n(block, &mut g);
        }
        out.extend_from_slice(&r.out);
    }
    out
}

#[test]
fn the_output_is_finite_bounded_dc_free_and_deterministic() {
    let a = show(512);
    let peak = a.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(a.iter().all(|x| x.is_finite()));
    assert!(peak < 1.0 && peak > 0.05, "peak {peak}");
    let mean = a.iter().map(|x| *x as f64).sum::<f64>() / a.len() as f64;
    assert!(mean.abs() < 0.005, "DC {mean}");
    let b = show(512);
    assert_eq!(a, b, "two runs are the same");
}

#[test]
fn the_output_does_not_depend_on_the_block_size() {
    let a = show(512);
    let b = show(256);
    let n = a.len().min(b.len());
    let mut worst = 0.0f32;
    for i in 0..n {
        worst = worst.max((a[i] - b[i]).abs());
    }
    assert!(worst < 1e-4, "512 vs 256 frames differ by {worst}");
}

#[test]
fn process_does_not_allocate_and_its_cost_is_measured() {
    let mut r = Rig::new();
    let mut c = strum(&[48, 52, 55, 60, 64], 0.5, 0.7);
    r.run(2.0, &mut c);
    r.pad(5);
    r.run(3.0, &mut c);
    r.pad(5);
    r.run(1.0, &mut c);
    // the input is written before the guard, the processor alone measured
    let mut buf = vec![0.0f32; 1024];
    let mut times = Vec::new();
    for _ in 0..400 {
        {
            let mut b = r.input.lock().unwrap();
            for (i, x) in b.iter_mut().enumerate() {
                *x = c((r.t + i as u64) as f32 / SR);
            }
        }
        let t0 = std::time::Instant::now();
        let (_, calls) = crate::apps::studio::tests::alloc_guard::count(|| r.proc.process(&mut buf, 2, SR));
        times.push(t0.elapsed().as_secs_f64() * 1e6);
        r.t += 512;
        assert_eq!(calls, 0, "process allocated");
    }
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let worst = times.iter().cloned().fold(0.0, f64::max);
    println!("busker CPU per 512-frame block at 48 kHz: mean {mean:.0} us, worst {worst:.0} us (budget 10667 us)");
}

#[test]
fn an_app_in_the_rack_is_heard_in_the_busker_mix_and_leaves_with_its_slot() {
    let mut r = Rig::new();
    let bus = Arc::clone(r.app.bus.as_ref().unwrap());
    let backing = bus.register("Backing");
    let rack = r.app.rack.as_mut().expect("the rack exists with a bus");
    rack.assign(0, "Backing", crate::rack::Role::Backing).unwrap();
    let feed = |amp: f32| {
        let mut b = backing.lock().unwrap();
        b.clear();
        b.extend((0..512).map(|i| amp * (i as f32 * 0.2).sin()));
    };
    let peak = |r: &mut Rig| {
        feed(0.5);
        r.block(&mut silence);
        r.out.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    };
    let mut heard = 0.0f32;
    for _ in 0..8 {
        heard = heard.max(peak(&mut r));
    }
    assert!(heard > 0.05, "a rack app must reach the Busker output, got {heard}");
    r.app.rack.as_mut().unwrap().clear(0);
    let mut after = 0.0f32;
    for _ in 0..4 {
        after = peak(&mut r);
    }
    assert!(after < 0.01, "a cleared slot must go quiet, got {after}");
}

#[test]
fn each_scene_remembers_its_own_rack_and_it_survives_a_save() {
    use crate::apps::busker::rackui::{CLEAR, PICK, SCENE, SELECT};
    let mut r = Rig::new();
    let bus = Arc::clone(r.app.bus.as_ref().unwrap());
    bus.register("Backing");
    bus.register("Drumz");
    // scene A: Backing in slot 0
    r.app.recall_scene(0);
    r.app.rack.as_mut().unwrap().assign(0, "Backing", crate::rack::Role::Backing).unwrap();
    r.app.rack_scenes[0] = Some(r.app.rack.as_ref().unwrap().state());
    // scene B: an edit through the screen's own codes keeps a different rack
    r.app.slint_pointer_pick((SCENE + 1) as f32, 0.0);
    assert!(r.app.rack.as_ref().unwrap().app(0).is_some(), "a scene never edited leaves the rack as it is");
    r.app.slint_pointer_pick(CLEAR as f32, 0.0);
    r.app.slint_pointer_pick((SELECT + 1) as f32, 0.0);
    r.app.slint_pointer_pick(PICK as f32 + 1.0, 0.0);
    r.app.slint_pointer_pick(CLEAR as f32, 0.0);
    assert!(r.app.rack_scenes[1].is_some());
    let in_b = r.app.rack.as_ref().unwrap().state();
    // back to A: Backing returns; to B: B's rack returns
    r.app.slint_pointer_pick(SCENE as f32, 0.0);
    assert_eq!(r.app.rack.as_ref().unwrap().app(0).map(|a| a.0), Some("Backing"));
    r.app.slint_pointer_pick((SCENE + 1) as f32, 0.0);
    assert_eq!(r.app.rack.as_ref().unwrap().state(), in_b);
    // a save and restore keeps both
    let saved = r.app.instance_params();
    let mut again = Rig::new();
    let bus2 = Arc::clone(again.app.bus.as_ref().unwrap());
    bus2.register("Backing");
    bus2.register("Drumz");
    again.app.restore_params(&saved);
    assert_eq!(again.app.rack_scenes[0], r.app.rack_scenes[0]);
    assert_eq!(again.app.rack_scenes[1], r.app.rack_scenes[1]);
}

#[test]
fn a_slot_sent_to_out_2_is_written_to_the_shared_pair_and_leaves_the_busker_mix() {
    let mut r = Rig::new();
    let bus = Arc::clone(r.app.bus.as_ref().unwrap());
    let backing = bus.register("Backing");
    r.app.rack.as_mut().unwrap().assign(0, "Backing", crate::rack::Role::Backing).unwrap();
    r.app.rack.as_mut().unwrap().set_dest(0, crate::rack::OUT2);
    let shared = crate::out_pairs::OutPairs::shared();
    let mut heard_main = 0.0f32;
    for _ in 0..8 {
        {
            let mut b = backing.lock().unwrap();
            b.clear();
            b.extend((0..512).map(|i| 0.5 * (i as f32 * 0.2).sin()));
        }
        r.block(&mut silence);
        heard_main = heard_main.max(r.out.iter().fold(0.0f32, |m, v| m.max(v.abs())));
    }
    assert!(shared.in_use(0), "the Out 2 pair must have been written");
    assert!(heard_main < 0.01, "a slot sent only to Out 2 must not be in the Busker mix, got {heard_main}");
    assert!(!shared.in_use(1));
}

#[test]
fn recalling_a_scene_walks_an_apps_dials_back_to_what_that_scene_stored() {
    use crate::app::{RowShape, Setting};
    let mut r = Rig::new();
    let bus = Arc::clone(r.app.bus.as_ref().unwrap());
    bus.register("Backing");
    let notes = Arc::new(crate::note_bus::NoteBus::new());
    let slot = notes.declare_instrument("Backing", "Backing keys").unwrap();
    r.app.notes = Some(Arc::clone(&notes));
    r.app.rack.as_mut().unwrap().assign(0, "Backing", crate::rack::Role::Backing).unwrap();
    // The app: one slider of 0.05 per click, published after every click it receives.
    let mut dial = 0.5f32;
    let publish = |d: f32| {
        notes.publish_settings(slot, vec![Setting { label: "Tone".into(), value: format!("{d:.2}") }]);
        notes.publish_setting_shapes(slot, vec![RowShape::Slider(d)]);
    };
    publish(dial);
    let mut pump = |r: &mut Rig, dial: &mut f32, n: usize| {
        for _ in 0..n {
            for (_, delta) in notes.take_setting_edits(slot) {
                *dial = (*dial + 0.05 * delta as f32).clamp(0.0, 1.0);
            }
            publish(*dial);
            r.app.tick(&crate::app::Input::default());
        }
    };
    // scene A keeps the dial at 0.2 (Focus is up on the app, so its dials are remembered)
    r.app.recall_scene(0);
    r.app.rack_ui.focus = true;
    r.app.rack_ui.selected = 0;
    dial = 0.2;
    pump(&mut r, &mut dial, 20);
    assert!(r.app.dial_scenes[0].get("Backing").is_some_and(|v| (v[0] - 0.2).abs() < 0.01));
    // scene B stores 0.8; moving between them walks the dial
    r.app.recall_scene(1);
    dial = 0.8;
    pump(&mut r, &mut dial, 20);
    r.app.recall_scene(0);
    pump(&mut r, &mut dial, 120);
    assert!((dial - 0.2).abs() <= 0.05, "scene A should bring the dial back to 0.2, got {dial}");
    r.app.recall_scene(1);
    pump(&mut r, &mut dial, 120);
    assert!((dial - 0.8).abs() <= 0.05, "scene B should bring it to 0.8, got {dial}");
}
