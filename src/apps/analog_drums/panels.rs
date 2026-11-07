//! The two panels added to the drum machine: PANEL (every knob of the kit's classic machine on one
//! screen) and ACID (the bass-line synth: 21 knobs and selectors, sixteen steps, a keyboard).
//! Both are drawn as rectangles (`ui::Frame::knob`) and answer the pointer and the D-pad like the
//! rest of the app. The code lives beside `DrumApp` (a child module sees its private fields).

use super::bass::{self, *};
use super::*;

/// The knobs of the 808-style machine's panel: (voice, dial). Dial 0 tune, 1 decay, 2 tone, 3 snap/attack, 4 level.
/// The original has level on every voice, tone/decay/snappy on BD/SD/CY/OH, tuning on the toms and congas;
/// the extra tune / decay knobs are kept so every voice can still be shaped as before.
pub const PANEL_808: &[(u8, u8)] = &[
    (0, 4), (0, 2), (0, 1), (0, 0), (1, 4), (1, 2), (1, 3), (1, 0), (2, 4), (2, 0), (2, 1), (3, 4), (3, 0), (3, 1), (4, 4), (4, 0), (4, 1), (5, 4), (6, 4), (7, 4), (7, 1), (8, 4), (8, 1), (9, 4), (9, 2), (9, 1), (11, 4), (12, 4), (13, 4), (14, 4), (14, 0),
];
/// The 909-style machine: BD level/tune/attack/decay, SD level/tune/tone/snappy, toms level/tune/decay,
/// hats level/decay, crash and ride level/tune.
pub const PANEL_909: &[(u8, u8)] = &[
    (0, 4), (0, 0), (0, 3), (0, 1), (1, 4), (1, 0), (1, 2), (1, 3), (2, 4), (2, 0), (2, 1), (3, 4), (3, 0), (3, 1), (4, 4), (4, 0), (4, 1), (5, 4), (6, 4), (7, 4), (7, 1), (8, 4), (8, 1), (9, 4), (9, 0), (10, 4), (10, 0),
];
/// The globals shown after the voice knobs: accent, shuffle (swing), drive, compressor.
pub const PANEL_GLOBALS: [u8; 4] = [0, 1, 3, 5];

pub fn panel_table(kit: Kit) -> Vec<(u8, u8)> {
    match kit {
        Kit::Boom8 => PANEL_808.to_vec(),
        Kit::Punch9 => PANEL_909.to_vec(),
        Kit::Compact6 => {
            // seven voices, every knob each: level, tune, decay, tone, and the voice's fourth dial
            [0u8, 1, 2, 4, 7, 8, 9].iter().flat_map(|&v| [4u8, 0, 1, 2, 3].map(|d| (v, d))).collect()
        }
        Kit::Digital7 => {
            let mut t: Vec<(u8, u8)> = Vec::new();
            for v in [0u8, 1] { t.extend([4u8, 0, 1, 2, 3].map(|d| (v, d))); }
            for v in [2u8, 3, 4] { t.extend([4u8, 0, 1].map(|d| (v, d))); }
            t.extend([(5, 4), (6, 4)]);
            for v in [7u8, 8, 9, 10] { t.extend([(v, 4), (v, 1)]); }
            for v in [11u8, 15] { t.extend([(v, 4), (v, 0)]); }
            t
        }
        Kit::Rhythm78 | Kit::Rhythm8k => {
            let mut t: Vec<(u8, u8)> = Vec::new();
            for v in [0u8, 1] { t.extend([4u8, 0, 1, 2, 3].map(|d| (v, d))); }
            for v in [2u8, 3, 4] { t.extend([4u8, 0, 1].map(|d| (v, d))); }
            t.push((5, 4));
            for v in [7u8, 8, 9, 10] { t.extend([(v, 4), (v, 1)]); }
            for v in [11u8, 12, 13, 15] { t.extend([(v, 4), (v, 0)]); }
            t
        }
    }
}

#[derive(Clone, Copy)]
enum Slot {
    K(usize),
    S(usize),
    Mute,
}
const ACID_SLOTS: [Slot; 24] = [
    Slot::K(P_TUNE), Slot::K(P_CUTOFF), Slot::K(P_RESO), Slot::K(P_ENVMOD), Slot::K(P_DECAY), Slot::K(P_ACCENT), Slot::S(P_WAVE), Slot::S(P_SWEEP),
    Slot::K(P_ACCDECAY), Slot::K(P_SOFT), Slot::K(P_VCADECAY), Slot::K(P_SLIDE), Slot::K(P_MUFFLER), Slot::K(P_FM), Slot::K(P_TRACK), Slot::K(P_OVERDRIVE),
    Slot::K(P_DIST), Slot::K(P_SUB), Slot::K(P_DLYSEND), Slot::S(P_DLYTIME), Slot::K(P_DLYFB), Slot::K(P_LEVEL), Slot::K(P_PAN), Slot::Mute,
];
const SHORT: [&str; NP] = ["TUNING", "CUTOFF", "RESO", "ENV MOD", "DECAY", "ACCENT", "WAVE", "ACC DCY", "SOFT", "VCA DCY", "SLIDE", "SWEEP", "MUFFLER", "FLT FM", "TRACK", "OVERDRV", "DISTORT", "SUB OSC", "DLY SND", "DLY TIME", "DLY FB", "LEVEL", "PAN"];
const OPS: [&str; 13] = ["RAND", "SHIFT<", "SHIFT>", "LINE-", "LINE+", "CLEAR", "LEN-", "LEN+", "PRESET", "HIT", "TRNS-", "TRNS+", "TAP"];

impl DrumApp {
    // ---- values of the new widgets -----------------------------------------------------------

    pub fn extra_norm(&self, id: Id) -> Option<f32> {
        Some(match id {
            Id::MKnob(i) => {
                let t = panel_table(self.sh.kit());
                match t.get(i as usize) {
                    Some(&(v, d)) => self.sh.dial(v as usize, d as usize),
                    None => self.global_get(PANEL_GLOBALS[(i as usize - t.len()).min(3)] as usize),
                }
            }
            Id::AKnob(p) | Id::ASel(p) => self.sh.bass.param(p as usize),
            _ => return None,
        })
    }
    pub fn extra_set(&mut self, id: Id, x: f32) -> bool {
        let x = x.clamp(0.0, 1.0);
        match id {
            Id::MKnob(i) => {
                let t = panel_table(self.sh.kit());
                match t.get(i as usize) {
                    Some(&(v, d)) => self.sh.set_dial(v as usize, d as usize, x),
                    None => self.global_set(PANEL_GLOBALS[(i as usize - t.len()).min(3)] as usize, x),
                }
                true
            }
            Id::AKnob(p) | Id::ASel(p) => {
                self.sh.bass.set_param(p as usize, x);
                true
            }
            _ => false,
        }
    }
    pub fn extra_reset(&mut self, id: Id) -> bool {
        match id {
            Id::MKnob(i) => {
                let t = panel_table(self.sh.kit());
                match t.get(i as usize) {
                    Some(&(v, d)) => self.sh.set_dial(v as usize, d as usize, kits::defaults(self.sh.kit(), v as usize)[d as usize]),
                    None => {
                        let g = PANEL_GLOBALS[(i as usize - t.len()).min(3)] as usize;
                        self.global_set(g, GLOBAL_DEFAULT[g]);
                    }
                }
                true
            }
            Id::AKnob(p) | Id::ASel(p) => {
                self.sh.bass.set_param(p as usize, DEFAULTS[p as usize]);
                true
            }
            _ => false,
        }
    }
    /// What a knob does after a touch ends or an arrow moved it: a short hit so the change is heard.
    pub fn extra_audition(&mut self, id: Id) {
        match id {
            Id::MKnob(i) => {
                let t = panel_table(self.sh.kit());
                if let Some(&(v, _)) = t.get(i as usize) {
                    self.sh.hit(v as usize, 0.9, false, false);
                }
            }
            Id::AKnob(_) | Id::ASel(_) => self.acid_hit(),
            _ => {}
        }
    }
    fn dtext(&self, v: usize, i: usize) -> String {
        let x = self.sh.dial(v, i);
        match i {
            0 => format!("{:+.1} st", (x - 0.5) * 24.0 * if v < 5 { 0.6 } else { 0.5 }),
            1 => format!("x{:.2}", 3f32.powf((x - 0.5) * 2.0)),
            _ => format!("{:.0}%", x * 100.0),
        }
    }

    // ---- the bass line's editing ---------------------------------------------------------------

    pub fn acid_len(&self) -> usize {
        self.sh.bass.plen(self.edit_pat)
    }
    fn acid_step(&self) -> u16 {
        self.sh.bass.step(self.edit_pat, self.acid_cur.min(self.acid_len() - 1))
    }
    fn acid_set(&mut self, w: u16) {
        let i = self.acid_cur.min(self.acid_len() - 1);
        self.sh.bass.set_step(self.edit_pat, i, w);
    }
    /// Plays the cursor step's note (or C2) through the bass voice.
    pub fn acid_hit(&mut self) {
        let w = self.acid_step();
        let m = if w & S_ON != 0 { step_midi(w) } else { BASE_NOTE };
        self.sh.bass.play(m + self.sh.bass.transpose(), w & S_ACC != 0, false);
    }

    pub fn press_extra(&mut self, id: Id) -> bool {
        let b = &self.sh.bass;
        let len = self.acid_len();
        match id {
            Id::Fill => {
                let on = !self.sh.fill.load(Relaxed);
                self.sh.fill.store(on, Relaxed);
                self.say(if on { "FILL ON: THE LAST FOUR STEPS OF EACH LOOP ROLL" } else { "FILL OFF" });
            }
            Id::MKnob(_) | Id::AKnob(_) => self.extra_audition(id),
            Id::ASel(p) => {
                let p = p as usize;
                let x = b.param(p);
                let n = match p {
                    P_WAVE => 2,
                    P_SWEEP => 3,
                    _ => 5,
                };
                let k = ((x * (n as f32 - 0.001)) as usize + 1) % n;
                b.set_param(p, if p == P_WAVE { k as f32 } else { (k as f32 + 0.5) / n as f32 });
                self.acid_hit();
            }
            Id::AMute => {
                let m = !b.mute.load(Relaxed);
                b.mute.store(m, Relaxed);
            }
            Id::AStep(i) => {
                let i = i as usize;
                if i >= len {
                    return true;
                }
                if self.acid_cur == i {
                    return self.press_extra(Id::AGate);
                }
                self.acid_cur = i;
                self.acid_hit();
            }
            Id::AKey(n) => {
                let old = self.acid_step();
                let oct = if old & (S_ON | S_TIE) != 0 { step_oct(old) } else { 1 };
                self.acid_set(make_step(n as u16, oct, S_ON | (old & (S_ACC | S_SLIDE))));
                self.acid_hit();
                self.acid_cur = (self.acid_cur + 1) % len;
            }
            Id::AOct(d) => {
                let w = self.acid_step();
                let o = step_oct(w);
                let o = if d == 0 { if o == 0 { 1 } else { 0 } } else if o == 2 { 1 } else { 2 };
                self.acid_set((w & !0x30) | (o << 4));
                self.acid_hit();
            }
            Id::AAcc => {
                let w = self.acid_step() ^ S_ACC;
                self.acid_set(w);
                self.acid_hit();
            }
            Id::ASlide => {
                let w = self.acid_step() ^ S_SLIDE;
                self.acid_set(w);
            }
            Id::ATie => {
                let w = self.acid_step();
                self.acid_set(if w & S_TIE != 0 { w & !S_TIE } else { (w & !(S_ON | S_ACC)) | S_TIE });
            }
            Id::AGate => {
                let w = self.acid_step();
                if w & S_ON != 0 {
                    self.acid_set(w & !(S_ON | S_ACC | S_SLIDE));
                } else {
                    let nw = (w & 0x3F) | S_ON;
                    self.acid_set(if w & 0x3F == 0 { make_step(0, 1, S_ON) } else { nw });
                    self.acid_hit();
                }
            }
            Id::AOp(k) => self.acid_op(k as usize),
            _ => return false,
        }
        true
    }

    /// Tap tempo: the last five taps (a pause of over two seconds starts again) set the tempo, to a tenth of a BPM.
    pub fn tap_tempo(&mut self, now: std::time::Instant) {
        if self.taps.last().is_some_and(|l| now.duration_since(*l).as_secs_f32() > 2.0) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() >= 2 {
            let span = self.taps.last().unwrap().duration_since(self.taps[0]).as_secs_f32();
            let bpm = 60.0 * (self.taps.len() - 1) as f32 / span.max(1e-3);
            let bpm = ((bpm * 10.0).round() / 10.0).clamp(crate::clock::MIN_BPM, crate::clock::MAX_BPM);
            self.clock.set_bpm(bpm);
            self.say(format!("TAP TEMPO {bpm:.1} BPM"));
        } else {
            self.say("TAP AGAIN IN TIME");
        }
    }

    fn acid_op(&mut self, k: usize) {
        let (b, pat) = (&self.sh.bass, self.edit_pat);
        match k {
            0 => {
                self.acid_seed = self.acid_seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223 ^ self.frames);
                let scale = (self.acid_seed >> 28) as usize % 4;
                bass::randomise(b, pat, self.acid_seed, scale, 0.62);
                self.say(format!("NEW RANDOM LINE ({} SCALE)", ["MINOR PENTATONIC", "PHRYGIAN", "MINOR", "MINOR 7TH"][scale]));
            }
            1 => bass::rotate_line(b, pat, -1),
            2 => bass::rotate_line(b, pat, 1),
            3 => bass::transpose_line(b, pat, -1),
            4 => bass::transpose_line(b, pat, 1),
            5 => {
                for s in 0..BASS_STEPS {
                    b.set_step(pat, s, 0);
                }
                self.say("BASS LINE CLEARED");
            }
            6 => b.set_plen(pat, b.plen(pat).saturating_sub(1).max(1)),
            7 => b.set_plen(pat, (b.plen(pat) + 1).min(BASS_STEPS)),
            8 => self.apply_preset(),
            9 => self.acid_hit(),
            10 => b.set_transpose(b.transpose() - 1),
            11 => b.set_transpose(b.transpose() + 1),
            _ => self.tap_tempo(std::time::Instant::now()),
        }
        self.acid_cur = self.acid_cur.min(self.acid_len() - 1);
    }

    /// Loads the next ready-made acid pattern into the pattern being edited: the bass line, its knobs, the
    /// matching kick / hat / clap steps, the kit and the tempo.
    pub fn apply_preset(&mut self) {
        let pr = &PRESETS[self.preset % PRESETS.len()];
        self.preset = (self.preset + 1) % PRESETS.len();
        let (sh, pat) = (&self.sh, self.edit_pat);
        sh.bass.reset_params();
        for (p, x) in pr.params {
            sh.bass.set_param(*p, *x);
        }
        sh.bass.mute.store(false, Relaxed);
        bass::write_line(&sh.bass, pat, &parse_line(pr.line));
        sh.kit.store(pr.kit, Relaxed);
        for lane in 0..LANES {
            for s in 0..MAXSTEPS {
                sh.set_step(pat, lane, s, 0);
            }
        }
        sh.set_plen(pat, 16);
        for (v, line) in pr.drums {
            for (s, c) in line.chars().take(16).enumerate() {
                sh.set_step(pat, *v, s, match c {
                    'x' => ST_ON,
                    'X' => ST_ON | ST_ACC,
                    _ => 0,
                });
            }
        }
        sh.set_step(pat, ACCENT_LANE, 0, ST_ON);
        self.clock.set_bpm(pr.bpm);
        self.cur_step = 0;
        self.acid_cur = 0;
        self.say(format!("PRESET {} \u{B7} {:.0} BPM \u{B7} {} KIT", pr.name, pr.bpm, Kit::from_index(pr.kit as usize).name()));
    }

    pub fn acid_pad(&mut self, i: usize) {
        self.press_extra(Id::AStep(i as u8));
    }

    // ---- drawing -------------------------------------------------------------------------------

    pub fn build_machine(&self, f: &mut Frame) {
        let kit = self.sh.kit();
        let t = panel_table(kit);
        let rows = (t.len() + 4 + 7) / 8;
        let rh = ((290.0 - 34.0) / rows as f32).min(64.0);
        for (i, &(v, d)) in t.iter().enumerate() {
            let (c, r) = (i % 8, i / 8);
            let (v, d) = (v as usize, d as usize);
            let name = if d == 4 { "LEVEL" } else { kits::labels(kit, v)[d] };
            let rr = (c as f32 * 98.0, 34.0 + r as f32 * rh, 96.0, rh - 2.0);
            f.knob(Id::MKnob(i as u8), rr, kits::short(kit, v), name, &self.dtext(v, d), self.sh.dial(v, d), self.focused(Id::MKnob(i as u8)), VOICE_RGB[v]);
        }
        for (k, g) in PANEL_GLOBALS.iter().enumerate() {
            let i = t.len() + k;
            let (c, r) = (i % 8, i / 8);
            let rr = (c as f32 * 98.0, 34.0 + r as f32 * rh, 96.0, rh - 2.0);
            let name = ["ACCENT", "SHUFFLE", "", "DRIVE", "", "COMP"][*g as usize];
            f.knob(Id::MKnob(i as u8), rr, "MASTER", name, &self.global_text(*g as usize), self.global_get(*g as usize), self.focused(Id::MKnob(i as u8)), 0xF2B33D);
        }
        let y = 34.0 + rows as f32 * rh + 4.0;
        let fill = self.sh.fill.load(Relaxed);
        f.button_c(Id::Fill, (0.0, y, 96.0, 26.0), if fill { "FILL ON" } else { "FILL" }, fill, self.focused(Id::Fill), Some(0xE8574A));
        f.text((104.0, y, 680.0, 26.0), &format!("{}: {}", kit.name(), kit.blurb()), 10.0, ink(0.8), 0);
        let line = if self.status.is_empty() { "DRAG A KNOB UP/DOWN \u{B7} SELECT HITS THE VOICE \u{B7} L1+SELECT RESETS".to_string() } else { self.status.clone() };
        f.text((0.0, 336.0, 784.0, 20.0), &line, 11.0, ink(0.7), 0);
    }

    pub fn build_acid(&self, f: &mut Frame) {
        let b = &self.sh.bass;
        let pat = self.edit_pat;
        let len = b.plen(pat);
        let cols = [0xF0A03C, 0xE8574A, 0x6FD18A];
        for (i, slot) in ACID_SLOTS.iter().enumerate() {
            let (c, r) = (i % 8, i / 8);
            let rr = (c as f32 * 98.0, 34.0 + r as f32 * 50.0, 96.0, 48.0);
            match *slot {
                Slot::K(p) => f.knob(Id::AKnob(p as u8), rr, "", SHORT[p], &param_text(p, b.param(p)), b.param(p), self.focused(Id::AKnob(p as u8)), cols[r]),
                Slot::S(p) => {
                    let label = format!("{} {}", if p == P_DLYTIME { "DLY" } else { SHORT[p] }, param_text(p, b.param(p)));
                    f.button_c(Id::ASel(p as u8), rr, &label, p == P_WAVE && b.param(p) >= 0.5, self.focused(Id::ASel(p as u8)), Some(cols[r]));
                }
                Slot::Mute => {
                    let m = b.mute.load(Relaxed);
                    f.button_c(Id::AMute, rr, if m { "BASS MUTED" } else { "BASS ON" }, m, self.focused(Id::AMute), Some(0xE8574A));
                }
            }
        }
        // sixteen steps
        let head = b.step_now.load(Relaxed) as usize;
        let here = self.clock.running() && self.sh.playhead.load(Relaxed) != NONE && self.sh.play_pat.load(Relaxed) as usize == pat;
        for i in 0..16 {
            let rr = (4.0 + i as f32 * 48.0, 188.0, 44.0, 38.0);
            if i >= len {
                f.rect(rr, ink(0.02), ink(0.1), 3.0);
                continue;
            }
            let w = b.step(pat, i);
            if w & S_ON != 0 {
                let c = if w & S_ACC != 0 { 0xE8574A } else { 0xF0A03C };
                f.cells.push(crate::app::DawCell { x: rr.0, y: rr.1, w: rr.2, h: rr.3, fill: rgb(c, 0.9), line: if w & S_ACC != 0 { ink(1.0) } else { rgb(c, 1.0) }, text: step_label(w), ink: paper(1.0), size: 13.0, align: 1, radius: 3.0 });
            } else if w & S_TIE != 0 {
                f.cells.push(crate::app::DawCell { x: rr.0, y: rr.1, w: rr.2, h: rr.3, fill: rgb(0x4DB8E0, 0.55), line: rgb(0x4DB8E0, 1.0), text: "TIE".into(), ink: paper(1.0), size: 11.0, align: 1, radius: 3.0 });
            } else {
                f.rect(rr, ink(0.05), ink(0.25), 3.0);
            }
            if w & S_SLIDE != 0 {
                f.rect((rr.0 + 6.0, rr.1 + rr.3 - 8.0, rr.2 - 12.0, 4.0), ink(0.95), NOPAINT, 2.0);
            }
            f.text((rr.0 + 2.0, rr.1 + 1.0, 16.0, 10.0), &(i + 1).to_string(), 8.0, if w & S_ON != 0 { paper(0.9) } else { ink(0.6) }, 0);
            if here && head == i {
                f.rect(rr, accent(0.25), accent(1.0), 3.0);
            }
            if self.focused(Id::AStep(i as u8)) || (i == self.acid_cur && self.focus.is_none()) {
                f.rect((rr.0 - 2.0, rr.1 - 2.0, rr.2 + 4.0, rr.3 + 4.0), NOPAINT, accent(1.0), 5.0);
            } else if i == self.acid_cur {
                f.rect((rr.0 - 1.0, rr.1 - 1.0, rr.2 + 2.0, rr.3 + 2.0), NOPAINT, ink(0.9), 4.0);
            }
            f.widgets.push(Wid { r: rr, id: Id::AStep(i as u8) });
        }
        // the keyboard and the step's switches
        let cur = self.acid_step();
        for n in 0..12usize {
            let black = matches!(n, 1 | 3 | 6 | 8 | 10);
            let sel = cur & S_ON != 0 && step_note(cur) as usize == n;
            let rr = (4.0 + n as f32 * 40.0, 232.0, 38.0, 36.0);
            let (fill, tint) = if sel { (accent(1.0), paper(1.0)) } else if black { (rgb(0x2A2622, 1.0), rgb(0xF1EADF, 1.0)) } else { (rgb(0xE9E1D2, 1.0), rgb(0x1B1815, 1.0)) };
            f.cells.push(crate::app::DawCell { x: rr.0, y: rr.1, w: rr.2, h: rr.3, fill, line: ink(0.5), text: NOTE_NAMES[n].into(), ink: tint, size: 11.0, align: 1, radius: 3.0 });
            if self.focused(Id::AKey(n as u8)) {
                f.rect((rr.0 - 2.0, rr.1 - 2.0, rr.2 + 4.0, rr.3 + 4.0), NOPAINT, accent(1.0), 5.0);
            }
            f.widgets.push(Wid { r: rr, id: Id::AKey(n as u8) });
        }
        let oct = step_oct(cur);
        let sw = [
            (Id::AOct(0), "OCT-", oct == 0 && cur & (S_ON | S_TIE) != 0),
            (Id::AOct(1), "OCT+", oct == 2 && cur & (S_ON | S_TIE) != 0),
            (Id::AAcc, "ACC", cur & S_ACC != 0),
            (Id::ASlide, "SLIDE", cur & S_SLIDE != 0),
            (Id::ATie, "TIE", cur & S_TIE != 0),
            (Id::AGate, "ON", cur & S_ON != 0),
        ];
        for (k, (id, name, on)) in sw.iter().enumerate() {
            f.button_c(*id, (490.0 + k as f32 * 49.0, 232.0, 47.0, 36.0), name, *on, self.focused(*id), Some(0xF0A03C));
        }
        for (k, name) in OPS.iter().enumerate() {
            let label: String = match k {
                10 | 11 => format!("{}{:+}", &name[..4], b.transpose()),
                _ => (*name).into(),
            };
            let label = if k == 10 || k == 11 { if k == 10 { "TRNS-".to_string() } else { "TRNS+".to_string() } } else { label };
            f.button(Id::AOp(k as u8), (4.0 + k as f32 * 60.0, 274.0, 57.0, 26.0), &label, false, self.focused(Id::AOp(k as u8)));
        }
        let on = self.sh.fill.load(Relaxed);
        let _ = on;
        let info = format!("PATTERN {} \u{B7} LINE {} STEPS \u{B7} TRANSPOSE {:+} \u{B7} STEP {} {}", pattern_name(pat), len, b.transpose(), self.acid_cur + 1, if cur & S_ON != 0 { format!("{}{}{}{}", step_label(cur), if cur & S_ACC != 0 { " ACCENT" } else { "" }, if cur & S_SLIDE != 0 { " SLIDE" } else { "" }, "") } else if cur & S_TIE != 0 { "TIE".into() } else { "REST".into() });
        f.text((0.0, 304.0, 784.0, 18.0), &info, 11.0, ink(0.85), 0);
        let line = if self.status.is_empty() { format!("NEXT PRESET: {} \u{B7} - = OCTAVE DOWN, + = UP \u{B7} KEYS WRITE A NOTE AND MOVE ON \u{B7} BAR = SLIDE", PRESETS[self.preset % PRESETS.len()].name) } else { self.status.clone() };
        f.text((0.0, 324.0, 784.0, 18.0), &line, 10.0, ink(0.7), 0);
    }
}
