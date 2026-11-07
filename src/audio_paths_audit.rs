//! Tests for docs/AUDIO_PATHS.md: what a processor hears of its source, and what the Mixer plays of both.
//!
//! The rules under test:
//! 1. A processor's tap of its source is PRE-FADER: the source's Mixer fader (and mute) never scales what the
//!    processor hears.
//! 2. A source that a processor reads (cable or Source row) leaves the Mixer by default (heard only through the
//!    processor); DIRECT brings it back; HEAR (Processed / Dry / Both) chooses what the processor itself lets you hear.
//! 3. The muted-direct source keeps running; STOP / PANIC and the un-latch logic still work.
use crate::app::Input;
use crate::audio::AudioProcessor;
use crate::audio_bus::Hear;
use crate::patch_stress::Rig;

type Procs = Vec<(String, Box<dyn AudioProcessor>)>;

fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}

fn name_of(rig: &Rig, id: &str) -> String {
    rig.roles.manifests.iter().find(|m| m.id == id).map(|m| m.name.clone()).unwrap()
}

/// What one run of blocks measured, per app name: the peak the app put in the Mixer (its processor's output) and the
/// peak of its published bus block (what a processor reads).
struct Run {
    mixer: Vec<(String, f32)>,
    tap: Vec<(String, f32)>,
}
impl Run {
    fn mixer(&self, n: &str) -> f32 {
        self.mixer.iter().find(|(k, _)| k == n).map_or(0.0, |x| x.1)
    }
    fn tap(&self, n: &str) -> f32 {
        self.tap.iter().find(|(k, _)| k == n).map_or(0.0, |x| x.1)
    }
}

/// Renders `blocks` blocks of 512 stereo frames, every processor in rig order as the mix does. `held` names the apps that
/// get a held MIDI key each block; the others get nothing. Peaks are taken over the last half of the run.
fn run(rig: &mut Rig, procs: &mut Procs, held: &[&str], blocks: usize) -> Run {
    run_with(rig, procs, held, blocks, false)
}

/// `run`, and with `pads` the held apps also get every pad pressed on every other block (drums, sequencers, samplers).
fn run_with(rig: &mut Rig, procs: &mut Procs, held: &[&str], blocks: usize, pads: bool) -> Run {
    let n = rig.apps.len();
    let (mut mixer, mut tap) = (vec![0.0f32; n], vec![0.0f32; n]);
    for b in 0..blocks {
        for (name, a) in rig.apps.iter_mut() {
            let mut input = Input::default();
            if held.contains(&name.as_str()) {
                input.midi_keys.0[60] = 100;
                if pads && b % 8 < 4 {
                    input.grid = [true; 16];
                }
            }
            a.tick(&input);
            a.background_tick();
        }
        for (name, p) in procs.iter_mut() {
            let mut out = vec![0.0f32; 1024];
            p.process(&mut out, 2, 48_000.0);
            if b >= blocks / 2 {
                if let Some(i) = rig.apps.iter().position(|(k, _)| k == name) {
                    mixer[i] = mixer[i].max(peak(&out));
                }
            }
        }
        if b >= blocks / 2 {
            for (i, (name, _)) in rig.apps.iter().enumerate() {
                if let Some(si) = rig.w.audio.index_of(name) {
                    tap[i] = tap[i].max(peak(&rig.w.audio.peek(si).unwrap().lock().unwrap()));
                }
            }
        }
    }
    Run { mixer: rig.apps.iter().zip(mixer).map(|((k, _), v)| (k.clone(), v)).collect(), tap: rig.apps.iter().zip(tap).map(|((k, _), v)| (k.clone(), v)).collect() }
}

/// Plaits playing a held key, read by the Vocoder as its Carrier through the Vocoder's own Source row path (not a Patch
/// cable): the case from the bug report.
fn plaits_into_vocoder() -> (Rig, Procs, String, String) {
    let mut rig = Rig::new(Some(&["plaits", "vocoder", "mixer"]));
    let (src, fx) = (name_of(&rig, "plaits"), name_of(&rig, "vocoder"));
    rig.apps.iter_mut().for_each(|(_, a)| a.on_enter());
    let si = rig.w.audio.index_of(&src).unwrap();
    for (n, a) in rig.apps.iter_mut() {
        if *n == fx {
            assert!(a.set_audio_input(1, Some(si)), "the Vocoder takes a carrier");
        }
    }
    let procs: Procs = rig.apps.iter_mut().filter_map(|(n, a)| a.audio_processor().map(|p| (n.clone(), p))).collect();
    (rig, procs, src, fx)
}

fn strip(rig: &Rig, n: &str) -> std::sync::Arc<crate::util::AtomicF32> {
    rig.w.mixer.level(crate::rig::mixer_index(&rig.w.mixer, n).unwrap()).unwrap()
}

#[test]
fn a_source_a_processor_reads_is_heard_only_through_it_by_default() {
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    let r = run(&mut rig, &mut procs, &[&src, &fx], 120);
    assert!(r.tap(&src) > 0.05, "Plaits publishes its sound: {}", r.tap(&src));
    assert!(r.mixer(&fx) > 0.01, "the Vocoder is heard: {}", r.mixer(&fx));
    assert_eq!(r.mixer(&src), 0.0, "Plaits' direct sound is out of the Mixer while the Vocoder reads it (default FX ONLY)");
    let g = crate::rig::source_gate(&rig.w.audio, &src).unwrap();
    assert!(g.consumed() && !g.direct_audible(), "the Mixer says so");
}

#[test]
fn the_processors_tap_is_independent_of_the_sources_fader_and_the_vocoder_keeps_its_level() {
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    let loud = run(&mut rig, &mut procs, &[&src, &fx], 400);
    assert!(loud.mixer(&fx) > 0.01);
    for f in [0.5f32, 0.0] {
        strip(&rig, &src).set(f);
        let r = run(&mut rig, &mut procs, &[&src, &fx], 400);
        assert!((r.tap(&src) - loud.tap(&src)).abs() < 0.02 * loud.tap(&src), "fader {f}: the tap is {} vs {}", r.tap(&src), loud.tap(&src));
        assert!(r.mixer(&fx) > loud.mixer(&fx) * 0.6, "fader {f}: the Vocoder still gets the full signal: {} vs {}", r.mixer(&fx), loud.mixer(&fx));
    }
}

#[test]
fn direct_brings_the_source_back_beside_the_processor_and_off_again() {
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    run(&mut rig, &mut procs, &[&src, &fx], 60);
    let si = rig.w.audio.index_of(&src).unwrap();
    rig.w.audio.set_keep_direct(si, true);
    let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
    assert!(r.mixer(&src) > 0.05, "DIRECT: Plaits is in the Mixer again: {}", r.mixer(&src));
    assert!(r.mixer(&fx) > 0.01, "and the Vocoder still plays");
    rig.w.audio.set_keep_direct(si, false);
    let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
    assert_eq!(r.mixer(&src), 0.0, "FX ONLY again");
}

#[test]
fn hear_picks_processed_dry_or_both_and_the_processor_keeps_running() {
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    let fi = rig.w.audio.index_of(&fx).unwrap();
    for (hear, want_src, want_fx) in [(Hear::Processed, false, true), (Hear::Dry, true, false), (Hear::Both, true, true)] {
        rig.w.audio.set_hear(fi, hear);
        run(&mut rig, &mut procs, &[&src, &fx], 40);
        let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
        assert_eq!(r.mixer(&src) > 0.05, want_src, "{hear:?}: source in the Mixer: {}", r.mixer(&src));
        assert_eq!(r.mixer(&fx) > 0.005, want_fx, "{hear:?}: processor in the Mixer: {}", r.mixer(&fx));
    }
    // Dry: the processor still reads and runs (its own tap is alive), so flipping back is instant.
    rig.w.audio.set_hear(fi, Hear::Dry);
    let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
    assert!(r.tap(&fx) > 0.005, "the Vocoder still renders while you hear the dry source: {}", r.tap(&fx));
}

#[test]
fn letting_go_of_the_source_gives_the_direct_sound_back() {
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
    assert_eq!(r.mixer(&src), 0.0);
    for (n, a) in rig.apps.iter_mut() {
        if *n == fx {
            a.set_audio_input(1, None);
        }
    }
    let r = run(&mut rig, &mut procs, &[&src, &fx], 80);
    assert!(r.mixer(&src) > 0.05, "no processor reads Plaits any more, so it plays: {}", r.mixer(&src));
}

#[test]
fn choices_are_saved_by_name_and_come_back_with_the_source() {
    let dir = std::env::temp_dir().join(format!("portamax-monitor-{}", std::process::id()));
    let file = dir.join("sound.json");
    let bus = crate::audio_bus::AudioBus::new();
    bus.sound().persist_to(file.clone());
    bus.register("Plaits");
    bus.register("Vocoder");
    bus.set_keep_direct(0, true);
    bus.set_hear(1, Hear::Both);
    let again = crate::audio_bus::AudioBus::new();
    again.sound().persist_to(file.clone());
    again.register("Plaits");
    again.register("Vocoder");
    assert!(again.gate(0).unwrap().keep_direct(), "DIRECT came back");
    assert_eq!(again.gate(1).unwrap().hear(), Hear::Both, "HEAR came back");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_muted_source_keeps_running_when_left_and_stop_still_stops_it() {
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    run(&mut rig, &mut procs, &[&src, &fx], 60);
    // Leave Plaits (stop on leave is on by default) with the Vocoder reading it: it must keep playing into the Vocoder.
    for (n, a) in rig.apps.iter_mut() {
        if *n == src {
            a.on_exit();
        }
    }
    let r = run(&mut rig, &mut procs, &[&src, &fx], 120);
    assert!(r.tap(&src) > 0.0, "a source that only the processor hears still runs after you leave it");
    assert!(r.mixer(&fx) > 0.005, "the Vocoder is still playing: {}", r.mixer(&fx));
    // STOP on Plaits is hard: it goes quiet and stays quiet.
    for (n, a) in rig.apps.iter_mut() {
        if *n == src {
            a.stop_sound();
        }
    }
    let r = run(&mut rig, &mut procs, &[&fx], 120);
    assert_eq!(r.tap(&src), 0.0, "STOP silences the source for the processor too");
}

/// One fresh rig of every app (except O&C), each held on a MIDI key and hit on every pad, with every Mixer strip at `fader`.
fn audit_run(fader: f32) -> (Vec<String>, Run) {
    let mut rig = Rig::new(None);
    rig.apps.iter_mut().for_each(|(_, a)| a.on_enter());
    let mut procs: Procs = rig.apps.iter_mut().filter_map(|(n, a)| a.audio_processor().map(|p| (n.clone(), p))).collect();
    let names: Vec<String> = rig.apps.iter().map(|(n, _)| n.clone()).collect();
    for n in &names {
        if let Some(i) = crate::rig::mixer_index(&rig.w.mixer, n) {
            rig.w.mixer.level(i).unwrap().set(fader);
        }
    }
    let held: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let r = run_with(&mut rig, &mut procs, &held, 240, true);
    (names, r)
}

/// Every app that publishes a bus block and has a Mixer strip: pulling its strip to 0 must not change what it publishes.
/// Two identical fresh runs, one with every strip at unity and one with every strip at 0. Apps are driven with a held MIDI
/// key and pads; apps that stay silent without other input are skipped (they cannot show it).
#[test]
fn every_taps_level_is_independent_of_its_mixer_fader() {
    let (names, loud) = audit_run(1.0);
    let (_, quiet) = audit_run(0.0);
    let mut bad = Vec::new();
    let mut checked = 0;
    for n in &names {
        let (a, b) = (loud.tap(n), quiet.tap(n));
        if a > 0.01 {
            checked += 1;
            if b < 0.85 * a {
                bad.push(format!("{n}: {a:.3} -> {b:.3}"));
            }
        }
    }
    eprintln!("fader independence: {checked} apps sounded, offenders: {bad:?}");
    assert!(checked >= 5, "the audit drove some apps: {checked}");
    assert!(bad.is_empty(), "these apps publish AFTER their Mixer fader (a processor reading them follows it): {bad:?}");
}

/// Per-hop delay (docs/AUDIO_PATHS.md): app A publishes a block to the bus, app B reads it. Both run in one callback in
/// registration order, so B sees A's block of the SAME callback when A is registered first (0 blocks) and the previous one
/// otherwise (1 block). Never more.
#[test]
fn the_bus_adds_at_most_one_block_between_two_apps() {
    use std::sync::{Arc, Mutex};
    struct A { buf: Arc<Mutex<Vec<f32>>>, block: usize, n: usize }
    impl AudioProcessor for A {
        fn process(&mut self, out: &mut [f32], channels: usize, _r: f32) {
            out.fill(0.0);
            let frames = out.len() / channels;
            let mut b = self.buf.lock().unwrap();
            b.clear();
            b.extend((0..frames).map(|i| if self.n == 3 && i == 5 { 0.5 } else { 0.0 })); // one impulse, in block 3
            self.n += 1;
            let _ = self.block;
        }
    }
    struct B { bus: Arc<crate::audio_bus::AudioBus> }
    impl AudioProcessor for B {
        fn process(&mut self, out: &mut [f32], channels: usize, _r: f32) {
            out.fill(0.0);
            if let Some(src) = self.bus.get(0) {
                let b = src.lock().unwrap();
                for (i, frame) in out.chunks_mut(channels).enumerate() {
                    frame.iter_mut().for_each(|o| *o = b.get(i).copied().unwrap_or(0.0));
                }
            }
        }
    }
    for block in [128usize, 256] {
        let mut seen = Vec::new();
        for a_first in [true, false] {
            let bus = Arc::new(crate::audio_bus::AudioBus::new());
            let buf = bus.register("A");
            let engine = crate::audio::MixBus::new(Arc::new(crate::util::AtomicF32::new(1.0)));
            let (a, b) = (Box::new(A { buf, block, n: 0 }), Box::new(B { bus: Arc::clone(&bus) }));
            if a_first { engine.add(a); engine.add(b); } else { engine.add(b); engine.add(a); }
            let mut out = vec![0.0f32; block * 2];
            let mut at = None;
            for n in 0..8 {
                engine.process(&mut out, 2, 48_000.0);
                if let Some(i) = (0..block).find(|i| out[i * 2] > 0.2) {
                    at = Some(n * block + i);
                }
            }
            seen.push(at.expect("the impulse arrives"));
        }
        let (same, next) = (seen[0], seen[1]);
        assert_eq!(same, 3 * block + 5, "block {block}: producer first, the consumer hears it in the same callback (0 blocks)");
        assert_eq!(next, same + block, "block {block}: consumer first, one block late and no more");
    }
}

/// The Mixer page's controls drive the same state: labels, the touch buttons (actions 20 and 21) and the R1 shortcut.
#[test]
fn the_mixer_shows_monitor_and_hear_and_its_buttons_and_r1_change_them() {
    use crate::app::SlintExtra;
    let (mut rig, mut procs, src, fx) = plaits_into_vocoder();
    run(&mut rig, &mut procs, &[&src, &fx], 60);
    let mixer = rig.apps.iter().position(|(n, _)| n == "Mixer").expect("the Mixer app is in the rig");
    let extra = |rig: &mut Rig| match rig.apps[mixer].1.slint_extra() { SlintExtra::Mixer(m) => m, _ => panic!("not the mixer panel") };
    let pos = |rig: &mut Rig, n: &str| extra(rig).channels.iter().position(|c| c.0 == n).unwrap() as i32;
    let (ps, vs) = (pos(&mut rig, &src), pos(&mut rig, &fx));
    let m = extra(&mut rig);
    assert_eq!((m.monitor[ps as usize].as_str(), m.hear[vs as usize].as_str()), ("FX ONLY", "PROCESSED"), "labels: {:?} {:?}", m.monitor, m.hear);
    assert_eq!(m.hear[ps as usize], "", "Plaits reads nothing, so no HEAR button");
    // Touch: MONITOR on the source strip.
    rig.apps[mixer].1.tick(&Input { board_touch: Some((ps, 0, crate::apps::mixer::ACTION_MONITOR)), ..Default::default() });
    let r = run(&mut rig, &mut procs, &[&src, &fx], 40);
    assert!(r.mixer(&src) > 0.05, "the DIRECT button put Plaits back in the Mixer: {}", r.mixer(&src));
    assert_eq!(extra(&mut rig).monitor[ps as usize], "DIRECT");
    let rows = rig.apps[mixer].1.slint_rows().into_iter().map(|(a, b, _)| format!("{a} {b}")).collect::<Vec<_>>().join("|");
    assert!(rows.contains("+FX"), "list rows say +FX: {rows}");
    // Touch: HEAR on the processor strip steps processed -> dry.
    rig.apps[mixer].1.tick(&Input { board_touch: Some((vs, 0, crate::apps::mixer::ACTION_HEAR)), ..Default::default() });
    let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
    assert_eq!(extra(&mut rig).hear[vs as usize], "DRY");
    assert!(r.mixer(&fx) < 0.005 && r.mixer(&src) > 0.05, "DRY: only the original is heard ({} / {})", r.mixer(&fx), r.mixer(&src));
    // R1 on the selected processor strip steps HEAR on to BOTH; R1 on the source flips DIRECT back off.
    rig.apps[mixer].1.tick(&Input { board_touch: Some((vs, 0, 0)), ..Default::default() });
    rig.apps[mixer].1.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(extra(&mut rig).hear[vs as usize], "BOTH");
    rig.apps[mixer].1.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(extra(&mut rig).hear[vs as usize], "PROCESSED");
    rig.apps[mixer].1.tick(&Input { board_touch: Some((ps, 0, 0)), ..Default::default() });
    rig.apps[mixer].1.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    let r = run(&mut rig, &mut procs, &[&src, &fx], 60);
    assert_eq!(r.mixer(&src), 0.0, "R1 flipped the source back to FX ONLY");
    assert!(rig.apps[mixer].1.hint().contains("R1"), "the hint names the shortcut: {}", rig.apps[mixer].1.hint());
    assert!(crate::contract::hint_problems(&rig.apps[mixer].1.hint()).is_empty(), "the hint fits the line");
}
