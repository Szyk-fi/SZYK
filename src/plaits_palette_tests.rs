//! Tests of the Plaits Palette firmware at the voice level (plaits_ffi.rs, vendor/bridge/plaits_palette_bridge.cc): the bridge
//! against the independent C++ reference, the engine table against the compiled recipe, and the cross-fade of a firmware switch.
//! The app-level tests (menu rows, labels, saved state, the audio processor) are in apps/plaits.rs.

use crate::apps::plaits::{engine_table, ENGINE_NAMES, FIRMWARES, PALETTE_ENGINE_NAMES};
use crate::apps::studio::tests::alloc_guard;
use crate::plaits_ffi::{fade_gains, palette_engine_count, seed_palette, PlaitsParams, PlaitsVoice, FADE_FRAMES, FIRMWARE_PALETTE, FIRMWARE_STOCK};
use std::ffi::c_void;
use std::os::raw::c_int;

unsafe extern "C" {
    fn pplaits_voice_create() -> *mut c_void;
    fn pplaits_voice_destroy(handle: *mut c_void);
    #[allow(clippy::too_many_arguments)]
    fn pplaits_voice_render(
        handle: *mut c_void,
        engine: c_int,
        note: f32,
        harmonics: f32,
        timbre: f32,
        morph: f32,
        decay: f32,
        lpg_colour: f32,
        trigger: f32,
        level: f32,
        level_patched: c_int,
        out: *mut f32,
        size: c_int,
    );
}

/// tools/golden/plaits_palette_ref.cc drives pplaits::Voice the way the firmware does, with no bridge; the bridge, fed the same
/// patch and gate in blocks of 24, must agree on every output sample (min, max and a hash of all of them) for 54 cases: all
/// 24 engines plucked, all 24 held, and extremes of the knobs on six engines.
#[test]
fn the_bridge_matches_the_cpp_reference_sample_for_sample() {
    let text = include_str!("../tests/golden/plaits_palette.out");
    let mut n = 0;
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let (a, b) = l.split_once('|').unwrap();
        let a: Vec<i64> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
        let mut b = b.split_whitespace();
        let (mn_w, mx_w) = (b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap());
        let hash_w = u64::from_str_radix(b.next().unwrap(), 16).unwrap();
        let (engine, note, harm, timb, morph, decay, colour, held, period, width, blocks) =
            (a[0] as c_int, a[1] as f32 / 100.0, a[2] as f32 / 1000.0, a[3] as f32 / 1000.0, a[4] as f32 / 1000.0, a[5] as f32 / 1000.0, a[6] as f32 / 1000.0, a[7] != 0, a[8], a[9], a[10]);
        seed_palette(1);
        let h = unsafe { pplaits_voice_create() };
        let (mut hash, mut mn, mut mx) = (1469598103934665603u64, i32::MAX, i32::MIN);
        let (mut t, mut alive_until) = (0i64, -1i64);
        for _ in 0..blocks {
            let gate = (t % period) < width;
            if gate {
                alive_until = t + 4800;
            }
            let trigger = if gate { 8.0 } else { 0.0 };
            let level = if held { if gate || t < alive_until { 0.48 } else { 0.0 } } else { 1.0 };
            let mut out = [0.0f32; 24];
            unsafe { pplaits_voice_render(h, engine, note, harm, timb, morph, decay, colour, trigger, level, held as c_int, out.as_mut_ptr(), 24) };
            for y in out {
                let s = (y * 32768.0).round() as i32 as i16;
                hash ^= s as u16 as u64;
                hash = hash.wrapping_mul(1099511628211);
                mn = mn.min(s as i32);
                mx = mx.max(s as i32);
            }
            t += 24;
        }
        unsafe { pplaits_voice_destroy(h) };
        assert_eq!((mn, mx, hash), (mn_w, mx_w, hash_w), "case {a:?}");
        n += 1;
    }
    assert_eq!(n, 54);
}

#[test]
fn the_app_table_is_the_compiled_recipe() {
    assert_eq!(palette_engine_count(), PALETTE_ENGINE_NAMES.len(), "the recipe's engine count and the app's list");
    assert_eq!(engine_table(FIRMWARE_PALETTE).len(), palette_engine_count());
    assert_eq!(engine_table(FIRMWARE_STOCK).len(), 24);
    assert_eq!(engine_table(FIRMWARE_PALETTE).params.len(), palette_engine_count(), "labels for every engine");
    assert_eq!(FIRMWARES, ["Stock", "Palette"]);
    // The sixteen original engines keep their places (8-23), so a switch keeps the engine; 0, 1, 6 and 7 are the same models.
    for i in (8..24).chain([0, 1, 6, 7]) {
        assert_eq!(ENGINE_NAMES[i], PALETTE_ENGINE_NAMES[i], "engine {i} has the same name on both firmwares");
    }
    for i in 2..6 {
        assert_ne!(ENGINE_NAMES[i], PALETTE_ENGINE_NAMES[i], "engine {i} is a different model");
    }
    let mut names: Vec<&str> = PALETTE_ENGINE_NAMES.to_vec();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), PALETTE_ENGINE_NAMES.len(), "no two engines share a name");
    for (i, labels) in engine_table(FIRMWARE_PALETTE).params.iter().enumerate() {
        for l in labels {
            assert!(!l.is_empty() && l.len() <= 14, "engine {i}: label {l:?} must fit a row");
        }
    }
}

fn params(engine: i32, trigger: bool) -> PlaitsParams {
    PlaitsParams { engine, note: 48.0, harmonics: 0.5, timbre: 0.5, morph: 0.5, decay: 0.5, lpg_colour: 0.5, trigger }
}

fn render(v: &mut PlaitsVoice, frames: usize, p: &PlaitsParams) -> Vec<f32> {
    let mut out = vec![0.0f32; frames];
    v.render(&mut out, 48_000.0, p);
    out
}

#[test]
fn every_palette_engine_sounds_and_stays_finite_plucked_and_held() {
    for held in [false, true] {
        for engine in 0..palette_engine_count() as i32 {
            let mut v = PlaitsVoice::with_palette();
            v.set_firmware(FIRMWARE_PALETTE);
            v.held_level = held.then_some(0.48);
            let mut peak = 0.0f32;
            for block in 0..60 {
                let out = render(&mut v, 512, &params(engine, block < 8));
                assert!(out.iter().all(|s| s.is_finite()), "engine {engine} held={held}: finite");
                peak = peak.max(out.iter().fold(0.0f32, |m, s| m.max(s.abs())));
            }
            assert!(peak > 0.01, "engine {engine} held={held} is silent (peak {peak})");
            assert!(peak <= 1.5, "engine {engine} held={held} is far too loud (peak {peak})");
        }
    }
}

#[test]
fn the_new_engines_are_not_the_stock_ones() {
    for engine in 2..6 {
        let mut stock = PlaitsVoice::with_palette();
        let mut pal = PlaitsVoice::with_palette();
        pal.set_firmware(FIRMWARE_PALETTE);
        let mut diff = 0.0f32;
        for block in 0..30 {
            let a = render(&mut stock, 512, &params(engine, block < 6));
            let b = render(&mut pal, 512, &params(engine, block < 6));
            diff += a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32;
        }
        assert!(diff / 30.0 > 0.005, "engine {engine}: Palette sounds like the stock engine (mean difference {})", diff / 30.0);
    }
}

#[test]
fn the_fade_gains_are_equal_power_from_all_outgoing_to_all_incoming() {
    assert_eq!(fade_gains(0), (0.0, 1.0));
    let (i, o) = fade_gains(FADE_FRAMES);
    assert!((i - 1.0).abs() < 1e-6 && o.abs() < 1e-6);
    assert_eq!(fade_gains(FADE_FRAMES * 4), fade_gains(FADE_FRAMES), "past the end it stays on the incoming one");
    let mut last = 0.0;
    for pos in 0..=FADE_FRAMES {
        let (i, o) = fade_gains(pos);
        assert!((i * i + o * o - 1.0).abs() < 1e-5, "power at {pos}");
        assert!(i >= last, "the incoming gain only rises");
        last = i;
    }
    let (i, o) = fade_gains(FADE_FRAMES / 2);
    assert!((i - o).abs() < 1e-5 && (i - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5, "-3 dB each at the middle");
}

/// The first frames of a switch are the outgoing firmware (a twin voice that never switches renders the same samples), the last
/// are the incoming one; between them the output never steps more than the two firmwares' own signals do.
#[test]
fn a_switch_crossfades_from_the_stock_voice_to_palette_without_a_jump() {
    let mut a = PlaitsVoice::with_palette();
    let mut twin = PlaitsVoice::with_palette(); // stays stock
    let p = |trigger| params(8, trigger);
    for k in 0..40 {
        let x = render(&mut a, 512, &p(k < 8));
        let y = render(&mut twin, 512, &p(k < 8));
        assert_eq!(x, y, "two stock voices render alike");
    }
    assert_eq!(a.firmware(), FIRMWARE_STOCK);
    assert!(!a.fading());
    a.set_firmware(FIRMWARE_PALETTE);
    assert!(a.fading(), "the switch starts a fade");
    assert_eq!(a.firmware(), FIRMWARE_PALETTE);
    let faded = render(&mut a, 2048, &p(false));
    let stock = render(&mut twin, 2048, &p(false));
    for i in 0..16 {
        assert!((faded[i] - stock[i]).abs() < 0.05, "frame {i}: the fade starts from the stock sound ({} vs {})", faded[i], stock[i]);
    }
    assert!(!a.fading(), "{} frames later the fade is over", faded.len());
    // No step bigger than the biggest step of the sounds being mixed.
    let step = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let steps_a = step(&faded[..FADE_FRAMES]);
    assert!(steps_a < 2.0 * step(&stock).max(0.05) + 0.1, "the fade steps by {steps_a}");
    // A request made during a fade waits for it, and then switches back.
    a.set_firmware(FIRMWARE_STOCK);
    assert!(a.fading());
    a.set_firmware(FIRMWARE_PALETTE);
    assert_eq!(a.firmware(), FIRMWARE_STOCK, "asking again mid-fade changes nothing");
    let _ = render(&mut a, 2048, &p(false));
    assert!(!a.fading());
    a.set_firmware(FIRMWARE_PALETTE);
    assert_eq!(a.firmware(), FIRMWARE_PALETTE);
}

#[test]
fn a_voice_made_without_palette_stays_stock() {
    let mut v = PlaitsVoice::new();
    v.set_firmware(FIRMWARE_PALETTE);
    assert_eq!(v.firmware(), FIRMWARE_STOCK);
    assert!(!v.fading());
    assert!(render(&mut v, 1024, &params(8, true)).iter().all(|s| s.is_finite()));
}

#[test]
fn switching_firmware_in_a_voice_allocates_nothing() {
    let mut v = PlaitsVoice::with_palette();
    v.held_level = Some(0.48);
    let _ = render(&mut v, 1024, &params(8, true)); // first block: buffers settle
    let mut buf = vec![0.0f32; 512];
    let mut calls = 0;
    for round in 0..6 {
        v.set_firmware(round % 2);
        for _ in 0..8 {
            calls += alloc_guard::count(|| v.render(&mut buf, 44_100.0, &params(8 + (round as i32 % 3), true))).1;
        }
    }
    assert_eq!(calls, 0, "allocator calls while switching and rendering");
}
