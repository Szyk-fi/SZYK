//! The idea generators, the starter bank and the song builder. Pure functions of the project's settings and a counter:
//! the same inputs always give the same music (tests rely on it), and every melodic note is a scale degree, so nothing
//! here can produce a note that is out of key.

use super::model::*;

/// A small deterministic generator (xorshift32).
#[derive(Clone, Copy)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Rng {
        let mut r = Rng(seed.wrapping_mul(2_654_435_761) ^ 0x9E37_79B9);
        if r.0 == 0 {
            r.0 = 0x1234_5679;
        }
        r.next();
        r.next();
        r
    }
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..1
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    /// lo..=hi
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo + 1) as u32) as i32
    }
    pub fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.next() as usize % xs.len()]
    }
}

/// Chord roots per bar as degrees of a seven-note scale (the first `bars` are used). Other scale sizes map them proportionally.
pub const PROGRESSIONS: [[i32; 4]; PROGS] = [[0, 5, 3, 4], [0, 3, 4, 3], [0, 4, 5, 3], [5, 3, 0, 4], [0, 2, 3, 4], [0, 3, 0, 4], [5, 4, 3, 4]];

/// The chord root of each bar, as a degree of the project's scale.
pub fn roots(scale: u8, prog: u8, bars: u8) -> Vec<i32> {
    let n = scale_len(scale);
    let p = PROGRESSIONS[prog as usize % PROGS];
    (0..bars.clamp(1, 4) as usize).map(|b| p[b % 4] * n / 7).collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub scale: u8,
    pub style: u8,
    pub bars: u8,
    pub prog: u8,
    pub seed: u32,
}

impl Ctx {
    pub fn of(p: &Project) -> Ctx {
        Ctx { scale: p.scale, style: p.style, bars: p.bars, prog: p.prog, seed: p.seed }
    }
}

fn put_lane(c: &mut Clip, step: usize, lane: usize, vel: u8) {
    let cell = &mut c.cells[step];
    if cell.lanes() >> lane & 1 == 0 {
        cell.toggle_lane(lane, vel);
    }
    // one velocity per cell: the strongest wins
    cell.vel = cell.vel.max(vel);
}

fn put_note(c: &mut Clip, step: usize, deg: i32, len: u8, vel: u8) {
    if step >= MAX_STEPS {
        return;
    }
    let cell = &mut c.cells[step];
    cell.add_degree(deg, len);
    cell.len = cell.len.max(len);
    cell.vel = cell.vel.max(vel);
}

/// The beat: kick, snare, hat, clap. `n` is the variation counter (each tap on IDEA adds one).
pub fn beat(ctx: &Ctx, n: u32) -> Clip {
    let mut r = Rng::new(ctx.seed ^ n.wrapping_mul(0x85EB_CA6B) ^ 0xBEA7);
    let mut c = Clip::default();
    for bar in 0..ctx.bars as usize {
        let o = bar * 16;
        let last = bar + 1 == ctx.bars as usize && ctx.bars > 1;
        match ctx.style {
            0 => {
                for s in [0, 4, 8, 12] {
                    put_lane(&mut c, o + s, 0, 105);
                }
                for s in [4, 12] {
                    put_lane(&mut c, o + s, 1, 100);
                    if r.chance(0.5) {
                        put_lane(&mut c, o + s, 3, 90);
                    }
                }
                for s in (0..16).step_by(2) {
                    put_lane(&mut c, o + s, 2, if s % 4 == 2 { 100 } else { 70 });
                }
                for s in (1..16).step_by(2) {
                    if r.chance(0.18) {
                        put_lane(&mut c, o + s, 2, 55);
                    }
                }
            }
            1 => {
                put_lane(&mut c, o, 0, 105);
                for _ in 0..2 {
                    put_lane(&mut c, o + r.pick(&[3, 6, 7, 10, 11, 14]), 0, 95);
                }
                for s in [4, 12] {
                    put_lane(&mut c, o + s, 1, 100);
                }
                for s in 0..16 {
                    if r.chance(if s % 2 == 0 { 0.85 } else { 0.5 }) {
                        put_lane(&mut c, o + s, 2, if s % 4 == 2 { 95 } else { 62 });
                    }
                }
            }
            2 => {
                put_lane(&mut c, o, 0, 105);
                if r.chance(0.7) {
                    put_lane(&mut c, o + r.pick(&[10, 11, 7]), 0, 92);
                }
                put_lane(&mut c, o + 8, 1, 105);
                put_lane(&mut c, o + 8, 3, 90);
                for s in (0..16).step_by(2) {
                    put_lane(&mut c, o + s, 2, if s % 4 == 0 { 90 } else { 65 });
                }
            }
            3 => {
                for s in [0, 8] {
                    put_lane(&mut c, o + s, 0, 105);
                }
                for _ in 0..r.range(1, 3) {
                    put_lane(&mut c, o + r.pick(&[3, 6, 10, 11, 14, 15]), 0, 92);
                }
                for s in [4, 12] {
                    put_lane(&mut c, o + s, 1, 102);
                    put_lane(&mut c, o + s, 3, 85);
                }
                for s in [7, 15] {
                    if r.chance(0.4) {
                        put_lane(&mut c, o + s, 1, 55);
                    }
                }
                for s in 0..16 {
                    put_lane(&mut c, o + s, 2, if s % 4 == 2 { 98 } else if s % 2 == 0 { 72 } else { 52 });
                }
            }
            4 => {
                put_lane(&mut c, o, 0, 100);
                if r.chance(0.6) {
                    put_lane(&mut c, o + r.pick(&[10, 11]), 0, 85);
                }
                put_lane(&mut c, o + 12, 1, 95);
                for s in [2, 6, 10, 14] {
                    if r.chance(0.55) {
                        put_lane(&mut c, o + s, 2, 60);
                    }
                }
            }
            _ => {
                for s in [0, 6, 10] {
                    put_lane(&mut c, o + s, 0, 100);
                }
                for s in [4, 12] {
                    put_lane(&mut c, o + s, 1, 100);
                }
                for s in (0..16).step_by(2) {
                    put_lane(&mut c, o + s, 2, if s % 4 == 0 { 90 } else { 68 });
                }
            }
        }
        if last && r.chance(0.6) {
            put_lane(&mut c, o + r.pick(&[14, 15]), if r.chance(0.5) { 0 } else { 1 }, 88);
        }
    }
    c
}

/// Extra percussion: open hat, tom, rim, crash.
pub fn perc(ctx: &Ctx, n: u32) -> Clip {
    let mut r = Rng::new(ctx.seed ^ n.wrapping_mul(0xC2B2_AE35) ^ 0x7E8C);
    let mut c = Clip::default();
    for bar in 0..ctx.bars as usize {
        let o = bar * 16;
        if ctx.style != 4 {
            for s in [6, 14] {
                if r.chance(0.55) {
                    put_lane(&mut c, o + s, 0, 80);
                }
            }
        }
        for _ in 0..r.range(1, 3) {
            put_lane(&mut c, o + r.pick(&[3, 5, 7, 9, 11, 13, 15]), 2, 70);
        }
        if bar + 1 == ctx.bars as usize && r.chance(0.5) {
            put_lane(&mut c, o + r.pick(&[13, 14, 15]), 1, 85);
        }
    }
    c
}

/// Rhythm positions of the bass per style: where a note starts in the bar.
const BASS_RHYTHMS: [&[usize]; 6] = [&[0, 6, 8, 14], &[0, 3, 6, 10, 12], &[0, 10], &[0, 2, 3, 6, 8, 10, 11, 14], &[0], &[0, 6, 8, 12, 14]];

pub fn bass(ctx: &Ctx, n: u32) -> Clip {
    let mut r = Rng::new(ctx.seed ^ n.wrapping_mul(0x27D4_EB2F) ^ 0xBA55);
    let mut c = Clip::default();
    let roots = roots(ctx.scale, ctx.prog, ctx.bars);
    let len = scale_len(ctx.scale);
    for (bar, root) in roots.iter().enumerate() {
        let o = bar * 16;
        let pos = BASS_RHYTHMS[ctx.style as usize % 6];
        for (i, &s) in pos.iter().enumerate() {
            let next = pos.get(i + 1).copied().unwrap_or(16);
            let l = ((next - s) as u8).clamp(1, 8);
            // the first note of every bar is the chord's root; the others move around it
            let (fifth, third) = (4 * len / 7, 2 * len / 7);
            let deg = if i == 0 { *root } else { *root + r.pick(&[0, 0, 0, fifth, third, len]) };
            let deg = deg.clamp(-2, len + 6);
            put_note(&mut c, o + s, deg, l, if i == 0 { 105 } else { 88 });
        }
    }
    c
}

/// Where a chord is struck in the bar, and how long it rings (steps), per style.
const CHORD_RHYTHMS: [&[(usize, u8)]; 6] = [&[(0, 16)], &[(0, 5), (6, 3), (10, 6)], &[(0, 8), (8, 8)], &[(0, 3), (3, 3), (6, 4), (10, 3), (12, 4)], &[(0, 16)], &[(0, 6), (6, 4), (8, 8)]];

pub fn chords(ctx: &Ctx, n: u32) -> Clip {
    let mut r = Rng::new(ctx.seed ^ n.wrapping_mul(0x1656_67B1) ^ 0xC0DE);
    let mut c = Clip::default();
    let seventh = r.chance(0.35);
    for (bar, root) in roots(ctx.scale, ctx.prog, ctx.bars).iter().enumerate() {
        let o = bar * 16;
        for &(s, l) in CHORD_RHYTHMS[ctx.style as usize % 6] {
            // a triad built by stacking every other degree of the scale: three notes of the key, always
            for (k, step) in [0, 2, 4].iter().enumerate() {
                put_note(&mut c, o + s, *root + step, l.min(16 - s as u8), if k == 0 { 92 } else { 80 });
            }
            if seventh && s == 0 {
                put_note(&mut c, o + s, *root + 6, l.min(16), 70);
            }
        }
    }
    c
}

pub fn lead(ctx: &Ctx, n: u32) -> Clip {
    let mut r = Rng::new(ctx.seed ^ n.wrapping_mul(0x9E37_79B1) ^ 0x1EAD);
    let mut c = Clip::default();
    let density = [0.4, 0.5, 0.3, 0.6, 0.2, 0.45][ctx.style as usize % 6];
    let roots = roots(ctx.scale, ctx.prog, ctx.bars);
    // The motif is made once, as steps and degrees relative to the chord root, then followed over the chords.
    let mut motif: Vec<(usize, i32, u8)> = Vec::new();
    let mut at = r.pick(&[0i32, 2, 4]);
    let mut s = 0usize;
    while s < 16 {
        let on = if s == 0 { true } else if s % 2 == 0 { r.chance(density) } else { r.chance(density * 0.3) };
        if on {
            let l = r.pick(&[1u8, 2, 2, 3, 4]).min((16 - s) as u8);
            motif.push((s, at, l));
            let step = r.pick(&[-2, -1, -1, 0, 1, 1, 1, 2]);
            at = (at + step).clamp(-2, 9);
            s += l as usize;
        } else {
            s += 1;
        }
    }
    for (bar, root) in roots.iter().enumerate() {
        let o = bar * 16;
        for (i, &(s, d, l)) in motif.iter().enumerate() {
            // the second and fourth bars answer: some notes move
            let moved = if bar % 2 == 1 && i % 3 == 2 { r.pick(&[-1, 1, 2]) } else { 0 };
            let deg = (root + d + moved).clamp(-4, 14);
            put_note(&mut c, o + s, deg, l, if s % 4 == 0 { 100 } else { 84 });
        }
        // the last bar ends on a chord tone
        if bar + 1 == roots.len() {
            let last = c.cells[o..o + 16].iter().rposition(|x| !x.is_empty());
            if let Some(i) = last {
                let l = c.cells[o + i].len;
                c.cells[o + i] = Cell::default();
                put_note(&mut c, o + i, *root + 4, l.max(2), 96);
            }
        }
    }
    c
}

pub fn pluck(ctx: &Ctx, n: u32) -> Clip {
    let mut r = Rng::new(ctx.seed ^ n.wrapping_mul(0x85EB_CA77) ^ 0x91C4);
    let mut c = Clip::default();
    let stride = [2, 2, 4, 1, 4, 2][ctx.style as usize % 6];
    let up_down = r.chance(0.5);
    let len = scale_len(ctx.scale);
    for (bar, root) in roots(ctx.scale, ctx.prog, ctx.bars).iter().enumerate() {
        let o = bar * 16;
        let tones = [*root, *root + 2, *root + 4, *root + len];
        let mut i = 0usize;
        let mut s = 0;
        while s < 16 {
            if r.chance(0.88) {
                let k = if up_down { [0, 1, 2, 3, 2, 1][i % 6] } else { [0, 1, 2, 3][i % 4] };
                put_note(&mut c, o + s, tones[k], 1, if s % 4 == 0 { 100 } else { 78 });
            }
            i += 1;
            s += stride;
        }
    }
    c
}

/// A new idea for one track.
pub fn idea(track: usize, ctx: &Ctx, n: u32) -> Clip {
    match track {
        0 => beat(ctx, n),
        1 => perc(ctx, n),
        2 => bass(ctx, n),
        3 => chords(ctx, n),
        4 => lead(ctx, n),
        _ => pluck(ctx, n),
    }
}

/// A starting point: a feel, a key, a tempo and which tracks are filled in.
pub struct Starter {
    pub name: &'static str,
    pub blurb: &'static str,
    pub root: u8,
    pub scale: u8,
    pub style: u8,
    pub bpm: f32,
    pub bars: u8,
    pub prog: u8,
    pub seed: u32,
    pub kit: u8,
    pub tracks: [bool; TRACKS],
    pub sounds: [u8; TRACKS],
    pub macros: [f32; 4],
}

pub const STARTERS: [Starter; 8] = [
    Starter { name: "Sunrise Walk", blurb: "Bright and steady. Press play.", root: 0, scale: 0, style: 0, bpm: 108.0, bars: 2, prog: 0, seed: 11, kit: 3, tracks: [true, false, true, true, true, false], sounds: [0, 0, 0, 0, 0, 0], macros: [0.25, 0.0, 0.5, 0.8] },
    Starter { name: "Night Shift", blurb: "Dark and broken, a low bass.", root: 9, scale: 1, style: 1, bpm: 92.0, bars: 2, prog: 1, seed: 23, kit: 4, tracks: [true, true, true, true, false, true], sounds: [0, 0, 1, 1, 0, 1], macros: [0.3, 0.1, 0.5, 0.8] },
    Starter { name: "Paper Boats", blurb: "Slow half-time, soft chords.", root: 2, scale: 2, style: 2, bpm: 84.0, bars: 2, prog: 2, seed: 37, kit: 0, tracks: [true, false, true, true, true, false], sounds: [0, 0, 2, 0, 3, 0], macros: [0.4, 0.0, 0.5, 0.8] },
    Starter { name: "Slow Orbit", blurb: "Open and floaty. Four bars.", root: 5, scale: 3, style: 4, bpm: 76.0, bars: 4, prog: 3, seed: 41, kit: 1, tracks: [true, false, true, true, true, true], sounds: [0, 0, 0, 3, 3, 1], macros: [0.55, 0.0, 0.5, 0.8] },
    Starter { name: "Copper Street", blurb: "Busy and a little gritty.", root: 7, scale: 5, style: 3, bpm: 118.0, bars: 2, prog: 4, seed: 53, kit: 4, tracks: [true, true, true, true, true, false], sounds: [0, 0, 3, 1, 2, 0], macros: [0.2, 0.3, 0.5, 0.8] },
    Starter { name: "Glass Rain", blurb: "Easy and bright, with a shuffle.", root: 4, scale: 4, style: 5, bpm: 98.0, bars: 2, prog: 5, seed: 67, kit: 2, tracks: [true, false, true, true, true, true], sounds: [0, 0, 0, 2, 1, 1], macros: [0.35, 0.0, 0.5, 0.8] },
    Starter { name: "Rooftop", blurb: "Quick and bright.", root: 10, scale: 0, style: 1, bpm: 124.0, bars: 2, prog: 6, seed: 79, kit: 5, tracks: [true, true, true, true, true, true], sounds: [0, 0, 1, 2, 0, 0], macros: [0.25, 0.0, 0.5, 0.8] },
    Starter { name: "Tidepool", blurb: "Mellow and rolling.", root: 1, scale: 1, style: 0, bpm: 112.0, bars: 2, prog: 0, seed: 83, kit: 3, tracks: [true, false, true, true, false, true], sounds: [0, 0, 2, 1, 0, 3], macros: [0.45, 0.0, 0.5, 0.8] },
];

/// Replaces the whole project with a starter: a fresh set of scenes with the first scene filled in.
pub fn apply_starter(p: &mut Project, i: usize) {
    let s = &STARTERS[i % STARTERS.len()];
    *p = Project::default();
    p.name = s.name.to_string();
    p.root = s.root;
    p.scale = s.scale;
    p.style = s.style;
    p.bpm = s.bpm;
    p.bars = s.bars;
    p.prog = s.prog;
    p.seed = s.seed;
    p.kit = s.kit;
    p.sounds = s.sounds;
    p.macros = s.macros;
    let ctx = Ctx::of(p);
    for t in 0..TRACKS {
        if s.tracks[t] {
            *p.clip_mut(0, t) = idea(t, &ctx, 0);
        }
    }
}

/// Fills every empty track of the current scene with an idea, keeping what is there.
pub fn fill_empty(p: &mut Project) {
    let ctx = Ctx::of(p);
    let scene = p.scene as usize;
    for t in 0..TRACKS {
        if p.clip(scene, t).is_empty() {
            *p.clip_mut(scene, t) = idea(t, &ctx, p.seed);
        }
    }
}

/// Whether a scene would make any sound with these mutes (some track with notes that is not muted).
fn scene_sounds(p: &Project, scene: usize, mutes: u8) -> bool {
    (0..TRACKS).any(|t| mutes >> t & 1 == 0 && !p.clip(scene, t).is_empty())
}

/// "Build me a song from this loop": the current scene becomes the verse, and an intro, a chorus, a break and an outro
/// are made from it in the other scenes, chained with fills, a riser and a drop. Returns the number of blocks.
pub fn build_song(p: &mut Project) -> usize {
    let src = p.scene as usize % SCENES;
    let others: Vec<usize> = (0..SCENES).filter(|s| *s != src).collect();
    let (intro, chorus, brk, outro) = (others[0], others[1], others[2], others[3]);
    let ctx = Ctx::of(p);
    // the other scenes start as copies of the loop
    let copy: Vec<Clip> = (0..TRACKS).map(|t| p.clip(src, t).clone()).collect();
    for &d in &[intro, chorus, brk, outro] {
        for t in 0..TRACKS {
            *p.clip_mut(d, t) = copy[t].clone();
        }
        p.scene_mutes[d] = 0;
    }
    // the chorus is the loop with a new lead hook, a pluck and fuller percussion
    let n = p.seed.wrapping_add(7);
    *p.clip_mut(chorus, 4) = lead(&ctx, n);
    *p.clip_mut(chorus, 5) = pluck(&ctx, n);
    *p.clip_mut(chorus, 1) = perc(&ctx, n);
    // who plays in each section
    let bit = |ts: &[usize]| ts.iter().fold(0u8, |m, t| m | 1 << t);
    for (d, mutes) in [(intro, bit(&[0, 1, 4])), (brk, bit(&[0, 1, 2])), (outro, bit(&[1, 4]))] {
        // never mute a section into silence
        p.scene_mutes[d] = if scene_sounds(p, d, mutes) { mutes } else { 0 };
    }
    p.scene_mutes[src] = 0;
    let blk = |scene: usize, label: u8, repeats: u8, fill: bool, riser: bool| Block { scene: scene as u8, repeats, fill, riser, label };
    p.blocks = vec![blk(intro, 1, 1, false, false), blk(src, 2, 2, false, true), blk(chorus, 3, 2, true, false), blk(brk, 4, 1, false, true), blk(chorus, 3, 2, true, false), blk(outro, 7, 1, false, false)];
    p.song_mode = true;
    p.blocks.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(scale: u8, style: u8, bars: u8, prog: u8, seed: u32) -> Ctx {
        Ctx { scale, style, bars, prog, seed }
    }

    #[test]
    fn no_idea_is_ever_out_of_key_in_any_key_scale_style_or_seed() {
        let mut checked = 0;
        for scale in 0..6u8 {
            for style in 0..6u8 {
                for bars in [1u8, 2, 4] {
                    for prog in 0..PROGS as u8 {
                        for seed in [1u32, 2, 99, 12345] {
                            let c = ctx(scale, style, bars, prog, seed);
                            for track in 2..TRACKS {
                                for n in 0..3 {
                                    let clip = idea(track, &c, n);
                                    for (i, cell) in clip.cells.iter().enumerate() {
                                        if i >= bars as usize * 16 {
                                            assert!(cell.is_empty(), "a note past the end of the loop");
                                        }
                                        for d in cell.degrees() {
                                            for root in 0..12u8 {
                                                let m = midi_of(track, root, scale, d);
                                                assert!(in_key(root, scale, m), "track {track} scale {scale} root {root} degree {d}: {m}");
                                                assert!((24..=108).contains(&m), "pitch {m} is out of a sensible range");
                                                checked += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 100_000);
    }

    #[test]
    fn ideas_are_deterministic_and_each_tap_gives_a_different_one() {
        let c = ctx(1, 1, 2, 0, 5);
        for t in 0..TRACKS {
            assert_eq!(idea(t, &c, 3), idea(t, &c, 3));
        }
        let distinct: std::collections::HashSet<String> = (0..8).map(|n| format!("{:?}", idea(4, &c, n))).collect();
        assert!(distinct.len() >= 6, "the lead differs from tap to tap: {} different of 8", distinct.len());
        let beats: Vec<Clip> = (0..8).map(|n| beat(&c, n)).collect();
        assert!(beats.iter().any(|b| *b != beats[0]), "the beat varies");
    }

    #[test]
    fn every_idea_has_notes_and_the_beat_has_a_kick_and_a_snare() {
        for style in 0..6u8 {
            let c = ctx(0, style, 2, 0, 3);
            for t in 0..TRACKS {
                if t == 1 {
                    continue;
                }
                assert!(idea(t, &c, 0).count() > 0, "track {t} style {style} is empty");
            }
            let b = beat(&c, 0);
            assert!(b.cells.iter().any(|x| x.lanes() & 1 == 1) && b.cells.iter().any(|x| x.lanes() & 2 == 2), "style {style} needs a kick and a snare");
        }
    }

    #[test]
    fn drum_cells_stay_inside_four_lanes() {
        let c = ctx(0, 3, 4, 0, 8);
        for t in 0..2 {
            for cell in &idea(t, &c, 1).cells {
                assert_eq!(cell.notes[0] & 0xF0, 0);
                assert_eq!(&cell.notes[1..], &[0, 0, 0]);
            }
        }
    }

    #[test]
    fn chords_are_three_notes_stacked_in_thirds_of_the_scale() {
        let c = ctx(1, 0, 2, 0, 4);
        let clip = chords(&c, 0);
        let first = &clip.cells[0];
        let ds: Vec<i32> = first.degrees().collect();
        assert!(ds.len() >= 3);
        assert_eq!(ds[1] - ds[0], 2);
        assert_eq!(ds[2] - ds[0], 4);
    }

    #[test]
    fn starters_make_a_loop_that_has_sound_in_every_track_they_name() {
        for (i, s) in STARTERS.iter().enumerate() {
            let mut p = Project::default();
            apply_starter(&mut p, i);
            for t in 0..TRACKS {
                assert_eq!(!p.clip(0, t).is_empty(), s.tracks[t], "starter {} track {t}", s.name);
            }
            assert!(p.bpm >= 60.0 && p.bpm <= 140.0);
            assert!(p.all_pitches().iter().all(|(_, _, _, m)| in_key(p.root, p.scale, *m)));
        }
        let names: std::collections::HashSet<_> = STARTERS.iter().map(|s| s.name).collect();
        assert_eq!(names.len(), STARTERS.len());
    }

    #[test]
    fn building_a_song_chains_sections_with_fills_and_a_riser_and_never_goes_silent() {
        for i in 0..STARTERS.len() {
            let mut p = Project::default();
            apply_starter(&mut p, i);
            let loop_before = (0..TRACKS).map(|t| p.clip(0, t).clone()).collect::<Vec<_>>();
            let n = build_song(&mut p);
            assert_eq!(n, 6);
            assert!(p.song_mode);
            assert!(p.blocks.iter().any(|b| b.fill) && p.blocks.iter().any(|b| b.riser));
            assert_eq!(p.blocks.iter().map(|b| b.label).collect::<Vec<_>>(), vec![1, 2, 3, 4, 3, 7]);
            for t in 0..TRACKS {
                assert_eq!(*p.clip(0, t), loop_before[t], "the loop itself is untouched");
            }
            for b in &p.blocks {
                assert!(scene_sounds(&p, b.scene as usize, p.scene_mutes[b.scene as usize]), "block {:?} is silent", b);
            }
            assert!(p.song_seconds() > 20.0 && p.blocks.len() <= MAX_BLOCKS);
        }
    }
}
