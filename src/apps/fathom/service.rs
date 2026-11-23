//! The phrase worker: renders phrases off the audio thread and hands them over through the link in `shared`.
//! `pump` does one pass over the voices (the worker calls it every ~15 ms; the tests call it directly).

use super::model::*;
use super::render::{self, Sample, Spec};
use super::shared::*;
use std::sync::atomic::Ordering::*;
use std::sync::Arc;

/// The spec of the next phrase of voice `v` (reads the settings and the link; `others` are the pitch classes held by
/// the other voices).
pub fn spec_of(sh: &Shared, v: usize, others: &[u8; 12]) -> Spec {
    let mut degs = [0u8; NCELL];
    let mut probs = [0u8; NCELL];
    for k in 0..NCELL {
        degs[k] = sh.vget(v, V_DEG + k).clamp(0, 14) as u8;
        probs[k] = sh.vget(v, V_PROB + k).clamp(0, 100) as u8;
    }
    let reroll = sh.vget(v, V_PASS) == 1;
    let pass = if reroll { sh.link[v].pass.load(Relaxed) as u64 } else { 0 };
    Spec {
        voice: v,
        source: sh.vget(v, V_SOURCE).clamp(0, 4) as u8,
        key: sh.get(G_KEY),
        mode: sh.mode_now(),
        degs,
        probs,
        rest: sh.vget(v, V_REST).clamp(0, 100) as u8,
        harmony: sh.get(G_HARM).clamp(0, 100) as u8,
        others: *others,
        octave: sh.vget(v, V_OCT),
        shift: sh.vget(v, V_SHIFT),
        reroll,
        phrase_s: sh.phrase_s(v),
        density: sh.density.get().clamp(0.0, 1.0),
        seed: render::phrase_seed(sh.seed.load(Relaxed), v, pass),
        sample: sh.vget(v, V_SAMPLE).clamp(0, 15) as u8,
    }
}

fn others_of(sh: &Shared, v: usize) -> [u8; 12] {
    let mut o = [0u8; 12];
    for w in 0..NV {
        if w == v || !sh.active(w) {
            continue;
        }
        let m = sh.link[w].pcs_now.load(Relaxed);
        for pc in 0..12 {
            if m & (1 << pc) != 0 {
                o[pc] += 1;
            }
        }
    }
    o
}

/// One pass: every voice that has a request and whose last phrase was taken gets its phrase rendered into the bank
/// that is not playing. Returns how many were made.
pub fn pump(sh: &Shared, tape: &Tape, scratch: &mut [f32], samples: Option<&[Option<Sample>]>) -> usize {
    let mut made = 0;
    for v in 0..NV {
        let l = &sh.link[v];
        let req = l.req.load(Acquire);
        let done = l.done.load(Acquire);
        if req == done || done != l.consumed.load(Acquire) {
            continue;
        }
        if l.busy.compare_exchange(false, true, AcqRel, Relaxed).is_err() {
            continue;
        }
        let t0 = std::time::Instant::now();
        let spec = spec_of(sh, v, &others_of(sh, v));
        let serving = l.serving.load(Acquire);
        let b = if serving == 0 { 1 } else { 0 };
        let smp = samples.and_then(|s| s.get(spec.sample as usize)).and_then(|s| s.as_ref());
        let (used, notes) = render::render(&spec, smp, scratch);
        let used = used.min(MAX_PHRASE);
        for i in 0..used {
            tape.put(v, b, i, scratch[i]);
        }
        l.len[b].store(used as u32, Relaxed);
        l.nn[b].store(notes.n as u32, Relaxed);
        for k in 0..notes.n.min(render::MAX_NOTES) {
            let n = notes.note[k];
            let s = (n.start * 10.0).round().clamp(0.0, 255.0) as u32;
            let d = (n.dur * 10.0).round().clamp(1.0, 255.0) as u32;
            l.notes[b][k].store((n.midi.clamp(0, 127) as u32) << 16 | s << 8 | d, Relaxed);
        }
        l.pcs[b].store(notes.pcs(), Relaxed);
        l.pcs_now.store(notes.pcs(), Relaxed);
        l.ready_bank.store(b as u8, Relaxed);
        l.render_us.store(t0.elapsed().as_micros().min(u32::MAX as u128) as u32, Relaxed);
        l.renders.fetch_add(1, Relaxed);
        // a request that came in while this one was rendering is rendered next; this one is done
        l.done.store(req, Release);
        l.busy.store(false, Release);
        made += 1;
    }
    made
}

/// Starts the worker thread. It ends when `quit` is raised (the `Shared`'s drop does it).
pub fn spawn(sh: &Arc<Shared>, tape: &Arc<Tape>) -> Option<std::thread::JoinHandle<()>> {
    let sh = Arc::clone(sh);
    let tape = Arc::clone(tape);
    std::thread::Builder::new()
        .name("fathom-render".into())
        .spawn(move || {
            let files = render::sample_files();
            let mut samples: Vec<Option<Sample>> = Vec::new();
            let mut names = Vec::new();
            for p in files.iter() {
                names.push(p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
                samples.push(render::load_sample(p));
            }
            if let Ok(mut g) = sh.sample_names.lock() {
                *g = names;
            }
            let mut scratch = vec![0.0f32; MAX_PHRASE];
            while !sh.quit.load(Relaxed) {
                if pump(&sh, &tape, &mut scratch, Some(&samples)) == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
        })
        .ok()
}
