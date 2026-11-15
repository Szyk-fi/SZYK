//! EMCEE end to end: the real app, the real audio processor, the real clock and mod bus.
use super::engine::*;
use super::flow::*;
use super::*;
use crate::apps::studio::tests::alloc_guard;
use crate::audio::AudioProcessor;
use crate::note_bus::INTERNAL;

const SR: f32 = 48_000.0;
const FR: usize = 256;

struct Rig {
    a: EmceeApp,
    p: Box<dyn AudioProcessor>,
    modbus: Arc<ModBus>,
    clock: Arc<Clock>,
}

fn rig_with(bus: Option<Arc<NoteBus>>) -> Rig {
    let modbus = Arc::new(ModBus::new());
    let clock = Arc::new(Clock::new());
    clock.set_bpm(120.0);
    let mut a = EmceeApp::new(Arc::clone(&modbus), bus, Arc::clone(&clock));
    let p = a.audio_processor().expect("a processor");
    Rig { a, p, modbus, clock }
}
fn rig() -> Rig {
    rig_with(None)
}

fn set(r: &Rig, p: usize, n: f32) {
    r.a.sh.set(p, n);
}
fn set_pick(r: &Rig, p: usize, i: usize) {
    r.a.sh.set(p, i as f32 / (steps(p) - 1) as f32);
}

struct Run {
    audio: Vec<f32>,
    outs: Vec<[f32; N_OUT]>,
}

impl Rig {
    fn start(&self) {
        self.clock.start();
        self.clock.end_block(0, SR);
    }
    fn run(&mut self, blocks: usize, advance_clock: bool) -> Run {
        let mut audio = Vec::with_capacity(blocks * FR * 2);
        let mut outs = Vec::with_capacity(blocks);
        let mut buf = vec![0.0f32; FR * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            self.p.process(&mut buf, 2, SR);
            audio.extend_from_slice(&buf);
            let mut o = [0.0; N_OUT];
            for i in 0..N_OUT {
                o[i] = self.modbus.peek_source(self.a.src[i]);
            }
            outs.push(o);
            if advance_clock {
                self.clock.end_block(FR, SR);
            }
        }
        Run { audio, outs }
    }
}

fn same_within_one(a: &[usize], b: &[usize]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (*x as i64 - *y as i64).abs() <= 1)
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn rising(outs: &[[f32; N_OUT]], k: usize) -> Vec<usize> {
    let mut v = Vec::new();
    let mut prev = 0.0;
    for (i, o) in outs.iter().enumerate() {
        if o[k] > 0.5 && prev <= 0.5 {
            v.push(i);
        }
        prev = o[k];
    }
    v
}
/// Blocks in `bars` bars at `bpm` (256-frame blocks at 48 kHz).
fn loop_blocks(bars: usize, bpm: f32) -> usize {
    (bars as f32 * 4.0 * 60.0 / bpm * SR / FR as f32).round() as usize
}

const TRIG: usize = 0;
const ACCENT: usize = 1;
const GATE: usize = 2;
const BREATH: usize = 3;
const PHRASE: usize = 4;
const PEND: usize = 5;
const BAR_O: usize = 6;
const ENV: usize = 7;
const PITCH: usize = 8;
const ADLIB: usize = 9;

#[test]
fn it_registers_ten_outputs_and_four_inputs_with_the_names_the_manifest_lists() {
    let r = rig();
    for n in OUT_NAMES {
        assert!(r.modbus.source_index(n).is_some(), "{n} not declared");
    }
    for n in MOD_IN {
        assert!(r.modbus.index_of(n).is_some(), "{n} not registered");
    }
    assert_eq!(OUT_NAMES.len(), 10);
}

#[test]
fn the_flow_repeats_exactly_every_loop_and_is_locked_to_the_clock() {
    let mut r = rig();
    set_pick(&r, P_LENGTH, 0); // 2 bars
    set(&r, P_VARIATION, 0.0);
    r.a.sync_pattern();
    r.start();
    let n = loop_blocks(2, 120.0);
    assert_eq!(n * FR, 192_000);
    let run = r.run(n * 3, true);
    let t = rising(&run.outs, TRIG);
    let first: Vec<usize> = t.iter().copied().filter(|b| *b < n).collect();
    let second: Vec<usize> = t.iter().copied().filter(|b| *b >= n && *b < 2 * n).map(|b| b - n).collect();
    let third: Vec<usize> = t.iter().copied().filter(|b| *b >= 2 * n).map(|b| b - 2 * n).collect();
    assert!(first.len() > 8, "only {} triggers in two bars", first.len());
    assert!(same_within_one(&first, &second), "loop 2 differs from loop 1: {first:?} vs {second:?}");
    assert!(same_within_one(&second, &third), "loop 3 differs from loop 2");
    // each trigger lands in the block that holds its syllable's time
    let pat = r.a.pat.list().to_vec();
    let spb = 120.0 / 60.0 * 24.0 / SR; // ticks per sample
    let mut expect: Vec<usize> = pat.iter().map(|s| ((s.start() as f32 / spb) / FR as f32) as usize).collect();
    expect.dedup();
    for b in &first {
        assert!(expect.iter().any(|e| (*e as i64 - *b as i64).abs() <= 1), "trigger in block {b} matches no syllable (expected {expect:?})");
    }
}

#[test]
fn tempo_changes_stretch_the_flow_and_a_stopped_clock_is_followed() {
    let mut r = rig();
    set_pick(&r, P_LENGTH, 0);
    set(&r, P_VARIATION, 0.0);
    set_pick(&r, P_SYNC, 0); // CLOCK only
    r.clock.set_bpm(240.0);
    r.start();
    let n = loop_blocks(2, 240.0);
    let run = r.run(n * 2, true);
    let t = rising(&run.outs, TRIG);
    let a: Vec<usize> = t.iter().copied().filter(|b| *b < n).collect();
    let b: Vec<usize> = t.iter().copied().filter(|b| *b >= n).map(|b| b - n).collect();
    assert!(same_within_one(&a, &b), "at 240 bpm the loop is half as long and still repeats");
    assert!(a.last().unwrap() < &n);
    // stop the clock: with Sync = CLOCK nothing new fires; the voice finishes its tail and then it is silent
    r.clock.stop();
    r.clock.end_block(FR, SR);
    let quiet = r.run(40, true);
    assert!(rising(&quiet.outs, TRIG).is_empty(), "stopped clock must not trigger");
    assert!(rms(&quiet.audio[quiet.audio.len() - FR * 2 * 10..]) < 1e-3, "and the tail dies away");
    // AUTO free-runs at the clock's tempo
    set_pick(&r, P_SYNC, 1);
    let free = r.run(loop_blocks(2, 240.0), true);
    assert!(rising(&free.outs, TRIG).len() > 8, "AUTO free-runs while the clock is stopped");
    assert_eq!(r.a.sh.state.load(Ordering::Relaxed), 2);
}

#[test]
fn the_outputs_mean_what_they_say() {
    let mut r = rig();
    set_pick(&r, P_LENGTH, 1); // 4 bars
    set(&r, P_VARIATION, 0.0);
    set(&r, P_BREATH, 1.0);
    set(&r, P_ADLIB, 1.0);
    set_pick(&r, P_STYLE, 13); // freestyle: phrases, breaths, ad-libs
    for sd in 0..64 {
        set(&r, P_SEED, sd as f32 / 1023.0);
        r.a.sync_pattern();
        if r.a.pat.list().iter().any(|s| s.has(F_ADLIB)) && r.a.pat.list().iter().any(|s| s.has(F_BREATH)) {
            break;
        }
    }
    r.start();
    let n = loop_blocks(4, 120.0);
    let run = r.run(n * 2, true);
    let loop1 = &run.outs[..n];
    let pat = r.a.pat.list().to_vec();
    let count = |k: usize| rising(loop1, k).len();
    let verse = pat.iter().filter(|s| !s.has(F_ADLIB)).count();
    assert!(count(TRIG) as f32 > 0.8 * pat.len() as f32 && count(TRIG) <= pat.len() + 1, "trig {} for {} syllables", count(TRIG), pat.len());
    assert!(count(ACCENT) >= 1 && count(ACCENT) <= pat.iter().filter(|s| s.accent).count(), "accent pulses {}", count(ACCENT));
    let phrases = pat.iter().filter(|s| s.has(F_PHRASE)).count();
    assert!(count(PHRASE) >= phrases.saturating_sub(1) && count(PHRASE) <= phrases, "phrase {} vs {}", count(PHRASE), phrases);
    let ends = pat.iter().filter(|s| s.has(F_END)).count();
    assert!(count(PEND) >= ends.saturating_sub(2) && count(PEND) <= ends + 1, "phrase end {} vs {}", count(PEND), ends);
    assert_eq!(count(BAR_O), 4, "one bar pulse per bar (loop start may fall on block 0)") ;
    let adlibs = pat.iter().filter(|s| s.has(F_ADLIB)).count();
    assert!(adlibs >= 1 && count(ADLIB) == adlibs, "ad-lib pulses {} vs {}", count(ADLIB), adlibs);
    let breaths = pat.iter().filter(|s| s.has(F_BREATH)).count();
    assert!(breaths >= 1 && count(BREATH) >= breaths.saturating_sub(1) && count(BREATH) <= breaths + 1, "breath {} vs {}", count(BREATH), breaths);
    assert!(verse >= 8);
    // gate: high for a good part of the time, low for another; env and pitch are CVs in range
    let high = loop1.iter().filter(|o| o[GATE] > 0.5).count() as f32 / n as f32;
    assert!((0.15..0.95).contains(&high), "gate duty {high}");
    assert!(run.outs.iter().all(|o| (0.0..=1.0).contains(&o[ENV]) && (0.0..=1.0).contains(&o[PITCH])));
    assert!(loop1.iter().map(|o| o[ENV]).fold(0.0, f32::max) > 0.3, "env should rise with the syllables");
    let (lo, hi) = loop1.iter().map(|o| o[PITCH]).fold((1.0f32, 0.0f32), |(l, h), p| (l.min(p), h.max(p)));
    assert!(hi - lo > 0.04, "pitch CV should move: {lo}..{hi}");
}

#[test]
fn the_screens_pattern_is_the_audio_threads_pattern() {
    let mut r = rig();
    for (i, st) in [0usize, 5, 9, 13, 15].iter().enumerate() {
        set_pick(&r, P_STYLE, *st);
        set(&r, P_DENSITY, 0.3 + 0.1 * i as f32);
        set(&r, P_SEED, (i as f32 * 100.0 + 5.0) / 1023.0);
        r.start();
        r.run(2, true);
        r.a.sync_pattern();
        let (mut a, mut b) = (Pattern::new(), Pattern::new());
        generate(&r.a.sh.gen_params(), &mut a);
        // the processor's own copy, read through a second processor built from the same controls
        b.n = 0;
        generate(&r.a.gp, &mut b);
        assert_eq!(a.list(), b.list());
        assert_eq!(a.list(), r.a.pat.list());
    }
}

#[test]
fn audio_is_finite_in_a_usable_band_for_every_style_and_voice_and_silent_when_muted() {
    for st in 0..N_STYLES {
        let mut r = rig();
        set_pick(&r, P_STYLE, st);
        set_pick(&r, P_VOICE, st % 4);
        set(&r, P_GRIT, if st % 3 == 0 { 1.0 } else { 0.1 });
        set(&r, P_MELODY, if st % 2 == 0 { 0.8 } else { 0.0 });
        set_pick(&r, P_STACK, st % 3);
        r.start();
        let run = r.run(loop_blocks(4, 120.0), true);
        assert!(run.audio.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{}: bad sample", STYLES[st].name);
        let l = rms(&run.audio);
        assert!((0.008..0.4).contains(&l), "{}: rms {l}", STYLES[st].name);
        assert!(r.a.sh.out_peak.get() <= 1.0);
    }
    let mut r = rig();
    set_pick(&r, P_SPEAK, 0);
    r.start();
    let run = r.run(300, true);
    assert!(rms(&run.audio) < 1e-5, "Voice on = MUTE must be silent");
    assert!(rising(&run.outs, TRIG).len() > 3, "but the signals keep flowing");
}

#[test]
fn level_scales_the_voice_and_never_clips() {
    let mut r = rig();
    set(&r, P_LEVEL, 1.0);
    set_pick(&r, P_STACK, 2);
    set(&r, P_GRIT, 1.0);
    r.start();
    let loud = r.run(400, true);
    assert!(loud.audio.iter().all(|s| s.abs() <= 1.0));
    let mut q = rig();
    set(&q, P_LEVEL, 0.35);
    set_pick(&q, P_STACK, 2);
    set(&q, P_GRIT, 1.0);
    q.start();
    let soft = q.run(400, true);
    assert!(rms(&soft.audio) < rms(&loud.audio) * 0.5, "level 0.35 should be well below 1.0: {} vs {}", rms(&soft.audio), rms(&loud.audio));
}

#[test]
fn notes_reach_a_linked_instrument_as_pitches_or_as_a_drum_map() {
    let bus = Arc::new(NoteBus::new());
    let slot = bus.declare_instrument("plaits", "Plaits").unwrap();
    let mut r = rig_with(Some(Arc::clone(&bus)));
    r.a.route.set(slot);
    set_pick(&r, P_NOTES, 1);
    set(&r, P_MELODY, 1.0);
    set_pick(&r, P_SCALE, 1); // minor pentatonic
    set_pick(&r, P_KEY, 2); // D
    r.start();
    let inbox = bus.inbox(slot).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut view = crate::note_bus::NoteView::default();
    let before = inbox.strike_total();
    for _ in 0..loop_blocks(4, 120.0) {
        r.run(1, true);
        inbox.poll(&mut view);
        for (n, k) in view.keys.iter().enumerate() {
            if *k > 0 {
                seen.insert(n);
            }
        }
    }
    assert!(inbox.strike_total() != before, "the instrument was struck");
    assert!(seen.len() >= 3, "a contour, not one note: {seen:?}");
    for n in &seen {
        assert!([0, 3, 5, 7, 10].contains(&((*n as i32 - 2).rem_euclid(12))), "note {n} is outside D minor pentatonic");
    }
    // drums
    let mut r = rig_with(Some(Arc::clone(&bus)));
    r.a.route.set(slot);
    set_pick(&r, P_NOTES, 2);
    r.start();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..loop_blocks(4, 120.0) {
        r.run(1, true);
        inbox.poll(&mut view);
        for (n, k) in view.keys.iter().enumerate() {
            if *k > 0 {
                seen.insert(n);
            }
        }
    }
    assert!(seen.len() >= 2 && seen.iter().all(|n| [36, 37, 38, 39, 42, 46].contains(n)), "drum map notes: {seen:?}");
    // changing the route lets go of everything
    r.a.route.set(INTERNAL);
    r.run(3, true);
    assert!(!inbox.any_held());
}

#[test]
fn the_reseed_input_rolls_part_of_the_flow_and_mutate_changes_the_pattern() {
    let mut r = rig();
    r.start();
    r.run(2, true);
    let before = r.a.sh.mutate.load(Ordering::Relaxed);
    let reseed = r.modbus.index_of("Emcee: Reseed").unwrap();
    r.modbus.get(reseed).unwrap().set(1.0);
    r.run(2, true);
    r.modbus.get(reseed).unwrap().set(0.0);
    r.run(2, true);
    assert_eq!(r.a.sh.mutate.load(Ordering::Relaxed), before + 1, "one rising edge, one re-roll");
    let mut a = Pattern::new();
    let mut gp = r.a.sh.gen_params();
    gp.mutate = 0;
    generate(&gp, &mut a);
    gp.mutate = 3;
    let mut b = Pattern::new();
    generate(&gp, &mut b);
    let shared = a.list().iter().filter(|x| b.list().iter().any(|y| y.tick == x.tick && y.vowel == x.vowel)).count();
    assert!(a.list() != b.list() && shared > 0 && shared < a.n, "mutate keeps some, changes some (shared {shared} of {})", a.n);
}

#[test]
fn the_audio_path_never_allocates() {
    let mut r = rig();
    set_pick(&r, P_STACK, 2);
    set_pick(&r, P_NOTES, 1);
    r.start();
    r.run(50, true); // warm up
    let mut buf = vec![0.0f32; FR * 2];
    let mut total = 0;
    for k in 0..800 {
        if k == 200 {
            set_pick(&r, P_STYLE, 7); // a regeneration happens mid-run
            set(&r, P_DENSITY, 0.9);
        }
        if k == 400 {
            set_pick(&r, P_LENGTH, 2);
        }
        let ((), n) = alloc_guard::count(|| r.p.process(&mut buf, 2, SR));
        total += n;
        r.clock.end_block(FR, SR);
    }
    assert_eq!(total, 0, "process() made {total} allocator calls");
}

#[test]
fn the_audio_code_holds_no_locks_and_builds_no_collections() {
    let strip = |s: &str| -> String { s.split("#[cfg(test)]").next().unwrap().to_string() };
    let engine = include_str!("engine.rs");
    let from = engine.find("pub fn process").unwrap();
    let body = &engine[from..];
    let voice = strip(include_str!("voice.rs"));
    let flow = strip(include_str!("flow.rs"));
    for (name, text) in [("engine::process", body.to_string()), ("voice", voice), ("flow", flow)] {
        for bad in ["Mutex", ".lock()", "RwLock", "Vec::new", "vec![", "Vec::with_capacity", "String::new", "format!(", ".to_string()", ".collect", "Box::new", "HashMap", "BTreeMap", "thread::sleep", "println!"] {
            assert!(!text.contains(bad), "{name} uses `{bad}` where the audio thread can reach it");
        }
    }
}

#[test]
fn the_whole_thing_costs_a_fraction_of_the_budget() {
    // the worst case I can configure: chopper, triple stack, full grit and melody, notes out
    let mut r = rig();
    set_pick(&r, P_STYLE, 7);
    set(&r, P_DENSITY, 1.0);
    set_pick(&r, P_STACK, 2);
    set(&r, P_GRIT, 1.0);
    set(&r, P_MELODY, 1.0);
    set_pick(&r, P_NOTES, 1);
    set_pick(&r, P_LENGTH, 2);
    r.start();
    r.run(40, true);
    let blocks = 2000; // 2000 * 256 / 48000 = 10.7 s of audio
    let t0 = std::time::Instant::now();
    r.run(blocks, true);
    let load = t0.elapsed().as_secs_f32() / (blocks as f32 * FR as f32 / SR);
    eprintln!("emcee worst case: {:.1}% of one core (includes the per-block test bookkeeping)", load * 100.0);
    assert!(load < 0.30, "emcee used {:.1}% of real time", load * 100.0);
}

#[test]
fn every_control_round_trips_through_the_preset_params() {
    let a = rig().a;
    let labels: Vec<String> = a.instance_params().into_iter().map(|p| p.label).collect();
    let mut sorted = labels.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), labels.len(), "labels must be unique");
    let b = rig().a;
    for i in 0..N_PARAMS {
        b.sh.set(i, ((i * 37 % 100) as f32) / 100.0);
    }
    let saved = b.instance_params();
    let mut c = rig().a;
    c.restore_params(&saved);
    for i in 0..N_PARAMS {
        assert!((b.sh.n(i) - c.sh.n(i)).abs() < 1e-6, "{} did not restore", DEFS[i].label);
    }
}

#[test]
fn every_view_is_drawn_and_every_touch_zone_is_big_enough_and_does_something() {
    let mut a = rig().a;
    for v in View::ALL {
        a.ui.view = v;
        a.paint();
        assert!(!a.ui.zones.is_empty(), "{v:?} has no touch zones");
        for z in &a.ui.zones {
            assert!(z.r.w >= ui::MIN_TOUCH && z.r.h >= ui::MIN_TOUCH, "{v:?}: zone {:?} is smaller than a fingertip", z);
            assert!(z.r.x >= 0 && z.r.y >= 0 && z.r.x + z.r.w <= PW as i32 && z.r.y + z.r.h <= PH as i32, "{v:?}: zone {:?} leaves the screen", z);
        }
        assert!(!a.ui.items.is_empty());
        let lit = a.canvas.px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 120).count();
        assert!(lit > 8000, "{v:?} looks empty ({lit} lit pixels)");
    }
}

#[test]
fn touch_picks_styles_turns_dials_and_presses_buttons() {
    let mut a = rig().a;
    a.ui.view = View::Style;
    a.paint();
    // tap the ninth pill (row 2, column 0)
    a.slint_pointer_pick(30.0, 52.0 + 2.0 * 82.0 + 20.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(a.sh.style(), 8);
    a.ui.view = View::Flow;
    a.paint();
    let before = a.sh.n(P_DENSITY);
    let z = a.ui.zones.iter().find(|z| z.hit == Hit::Dial(P_DENSITY)).unwrap().r;
    let (cx, cy) = (z.x as f32 + 20.0, z.y as f32 + 40.0);
    a.slint_pointer_pick(cx, cy);
    a.slint_pointer_pick(cx, cy - 60.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert!(a.sh.n(P_DENSITY) > before + 0.2, "dragging up turns the dial up ({} -> {})", before, a.sh.n(P_DENSITY));
    let z = a.ui.zones.iter().find(|z| z.hit == Hit::Mutate).unwrap().r;
    a.slint_pointer_pick(z.x as f32 + 10.0, z.y as f32 + 10.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(a.sh.mutate.load(Ordering::Relaxed), 1);
    let z = a.ui.zones.iter().find(|z| z.hit == Hit::Regen).unwrap().r;
    let seed = a.sh.seed();
    a.slint_pointer_pick(z.x as f32 + 10.0, z.y as f32 + 10.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_ne!(a.sh.seed(), seed, "REGEN picks a new seed");
    assert_eq!(a.sh.mutate.load(Ordering::Relaxed), 0);
}

#[test]
fn the_buttons_pads_and_knobs_drive_it() {
    let mut a = rig().a;
    let mut inp = Input::default();
    inp.grid[11] = true;
    a.tick(&inp);
    assert_eq!(a.sh.style(), 11, "pad 12 picks style 12");
    a.tick(&Input::default());
    a.paint();
    let d0 = a.sh.n(P_DENSITY);
    let mut dn = Input::default();
    dn.navigation_steps = 1;
    for _ in 0..1 {
        a.paint();
        a.tick(&dn);
    }
    a.paint();
    assert_eq!(a.ui.items[a.ui.cursor], Act::Param(P_DENSITY), "down from the style banner lands on density");
    let mut up = Input::default();
    up.knob2 = 5;
    a.tick(&up);
    assert!(a.sh.n(P_DENSITY) > d0 + 0.05);
    let mut press = Input::default();
    press.knob2_press = true;
    a.tick(&press);
    assert!((a.sh.n(P_DENSITY) - DEFS[P_DENSITY].def).abs() < 1e-6, "K2 press resets");
    let mut next = Input::default();
    next.shoulder_press[1] = true;
    a.tick(&next);
    assert_eq!(a.ui.view, View::Style);
}

/// `EMCEE_SHOTS=/some/dir cargo test --release emcee::tests::render_emcee_pictures -- --ignored`: every view, playing, at 800x480
/// and a 2x copy (1600x960). Pictures `<prefix>-<view>-<style>-800x480.png`.
#[test]
#[ignore]
fn render_emcee_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("EMCEE_SHOTS").unwrap_or_else(|_| "/tmp/emcee-shots".into()));
    let prefix = std::env::var("EMCEE_PREFIX").unwrap_or_else(|_| "emcee".into());
    std::fs::create_dir_all(&dir).unwrap();
    let save = |c: &crate::apps::pedalboard::canvas::Canvas, name: &str, scale: usize| {
        let (w, h) = (c.w as usize * scale, c.h as usize * scale);
        let mut rgba = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / scale as f32, y as f32 / scale as f32);
                let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(c.w as usize - 1), (y0 + 1).min(c.h as usize - 1));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                for ch in 0..3 {
                    let g = |xx: usize, yy: usize| c.px[(yy * c.w as usize + xx) * 4 + ch] as f32;
                    let v = g(x0, y0) * (1.0 - tx) * (1.0 - ty) + g(x1, y0) * tx * (1.0 - ty) + g(x0, y1) * (1.0 - tx) * ty + g(x1, y1) * tx * ty;
                    rgba[(y * w + x) * 4 + ch] = v.round() as u8;
                }
            }
        }
        let f = std::fs::File::create(dir.join(name)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    };
    for (style, tag) in [(13usize, "freestyle"), (0, "boomhap"), (5, "trap"), (8, "singrap")] {
        let mut r = rig();
        set_pick(&r, P_STYLE, style);
        set(&r, P_MELODY, if style == 8 { 0.8 } else { 0.0 });
        r.a.sync_pattern();
        r.start();
        let _ = r.run(300, true);
        for v in View::ALL {
            if tag != "freestyle" && v != View::Flow {
                continue;
            }
            r.a.ui.view = v;
            for _ in 0..90 {
                let _ = r.run(4, true);
                r.a.read_outputs();
                r.a.paint();
            }
            let c = crate::apps::pedalboard::canvas::Canvas { px: r.a.canvas.px.clone(), w: r.a.canvas.w, h: r.a.canvas.h };
            save(&c, &format!("{prefix}-{}-{tag}-800x480.png", v.name().to_lowercase()), 1);
            save(&c, &format!("{prefix}-{}-{tag}-1600x960.png", v.name().to_lowercase()), 2);
        }
    }
}

#[test]
fn play_starts_the_clock_and_the_voice_speaks() {
    let mut r = rig();
    // Opened, the flow waits for the clock: silent, and it says it is not running.
    let idle = r.run(20, true);
    assert!(rms(&idle.audio) < 1e-6, "Emcee speaks by itself when opened");
    assert_eq!(r.a.running(), Some(false));
    // PLAY starts the project clock the flow follows.
    r.a.toggle_running();
    r.clock.end_block(FR, SR);
    let play = r.run(loop_blocks(2, 120.0), true);
    assert!(rms(&play.audio) > 0.003, "PLAY starts the clock and the voice speaks (rms {})", rms(&play.audio));
    assert!(play.audio.iter().all(|s| s.is_finite()));
    assert_eq!(r.a.running(), Some(true));
    // STOP: the clock stops, the tail dies away and nothing new is spoken.
    r.a.toggle_running();
    r.clock.end_block(FR, SR);
    let quiet = r.run(60, true);
    assert!(rms(&quiet.audio[quiet.audio.len() - FR * 2 * 10..]) < 1e-3, "the tail dies away after STOP");
    assert_eq!(r.a.running(), Some(false));
}
