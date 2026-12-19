//! Modulation lanes and per-clip effect switches saved with a set, as
//! `lanes.txt` in the set's media folder (beside its clip audio). Modules
//! are named by their place in the set file, like the set's own cables.
//!
//! ```text
//! ROVE-LANES 1
//! lane 0 - 0 timbre 2 - - 0.120 0.130*4 ...
//! lane 0 3 2 cutoff 1 ...
//! clipfx 0 3 4 0
//! ```
//! A lane line is `source clip-or-dash app key bars points`; a point is a
//! value, `-` where nothing is written, and `v*n` repeats one `n` times.
//! A clipfx line is `source clip effect on`.
use crate::{
    lanes::{Lanes, Owner},
    messages::ClipFx,
    space::Space,
};
use rove_runtime::app_host::{Host, Id};
use std::path::Path;

const MAGIC: &str = "ROVE-LANES 1";
const FILE: &str = "lanes.txt";
/// 16 bars of points per lane, a few dozen lanes: far below this.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Write the set's lanes and clip switches (nothing when there are none).
pub fn save(space: &Space, lanes: &Lanes, clip_fx: &[ClipFx], folder: &Path) -> Result<(), String> {
    let index = |id: Id| space.modules().iter().position(|m| m.id == id);
    let mut out = String::from(MAGIC);
    out.push('\n');
    let mut any = false;
    for (owner, app, key, bars, points) in lanes.all() {
        let (Some(src), Some(app)) = (index(owner.source()), index(app)) else {
            continue;
        };
        let clip = match owner {
            Owner::Track(_) => "-".to_string(),
            Owner::Clip { clip, .. } => clip.to_string(),
        };
        out += &format!("lane {src} {clip} {app} {key} {bars} {}\n", encode(points));
        any = true;
    }
    for c in clip_fx {
        if let (Some(src), Some(fx)) = (index(c.source), index(c.fx)) {
            out += &format!("clipfx {src} {} {fx} {}\n", c.clip, u8::from(c.on));
            any = true;
        }
    }
    if !any {
        return Ok(());
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("lanes folder: {e}"))?;
    std::fs::write(folder.join(FILE), out).map_err(|e| format!("save lanes: {e}"))
}

/// Read them back; `id` maps a module's place in the set file to the app it
/// became. Lines naming apps or controls that are gone are skipped and
/// counted.
pub fn load(
    host: &Host,
    folder: &Path,
    id: impl Fn(usize) -> Option<Id>,
    lanes: &mut Lanes,
    clip_fx: &mut Vec<ClipFx>,
) -> Result<usize, String> {
    let path = folder.join(FILE);
    let Ok(meta) = std::fs::metadata(&path) else {
        return Ok(0);
    };
    if meta.len() > MAX_BYTES {
        return Err("lanes file too big".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("read lanes: {e}"))?;
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err("not a lanes file".into());
    }
    let mut skipped = 0;
    for line in lines {
        let f: Vec<&str> = line.split_whitespace().collect();
        let ok = match f.first().copied() {
            Some("lane") if f.len() >= 6 => (|| {
                let source = id(f[1].parse().ok()?)?;
                let app = id(f[3].parse().ok()?)?;
                let key = host.state(app)?.descriptor().control(f[4])?.parameter.id;
                let bars: u32 = f[5].parse().ok()?;
                let owner = match f[2] {
                    "-" => Owner::Track(source),
                    c => Owner::Clip {
                        source,
                        clip: c.parse().ok().filter(|&c| c < crate::studio::CLIPS)?,
                    },
                };
                let points = decode(&f[6..], bars as usize * crate::lanes::STEPS_PER_BAR)?;
                lanes.restore(owner, app, key, bars, &points)
            })()
            .is_some(),
            Some("clipfx") if f.len() == 5 => (|| {
                let c = ClipFx {
                    source: id(f[1].parse().ok()?)?,
                    clip: f[2].parse().ok().filter(|&c| c < crate::studio::CLIPS)?,
                    fx: id(f[3].parse().ok()?)?,
                    on: f[4] == "1",
                };
                clip_fx.push(c);
                Some(())
            })()
            .is_some(),
            None => true,
            _ => false,
        };
        if !ok {
            skipped += 1;
        }
    }
    Ok(skipped)
}

fn token(p: Option<f32>) -> String {
    p.map_or_else(|| "-".to_string(), |v| format!("{v:.4}"))
}

fn encode(points: &[Option<f32>]) -> String {
    let mut out = Vec::new();
    let mut i = 0;
    while i < points.len() {
        let t = token(points[i]);
        let mut n = 1;
        while i + n < points.len() && token(points[i + n]) == t {
            n += 1;
        }
        out.push(if n > 1 { format!("{t}*{n}") } else { t });
        i += n;
    }
    out.join(" ")
}

/// Points from tokens; None when they are not points or run past `max`.
fn decode(tokens: &[&str], max: usize) -> Option<Vec<Option<f32>>> {
    let mut out = Vec::with_capacity(max);
    for t in tokens {
        let (v, n) = match t.split_once('*') {
            Some((v, n)) => (v, n.parse::<usize>().ok()?),
            None => (*t, 1),
        };
        let p = match v {
            "-" => None,
            v => Some(v.parse::<f32>().ok().filter(|v| v.is_finite())?),
        };
        if out.len() + n > max {
            return None;
        }
        out.extend(std::iter::repeat_n(p, n));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_round_trip_with_runs() {
        let points = vec![None, None, Some(0.5), Some(0.5), Some(0.25), None];
        let text = encode(&points);
        assert_eq!(text, "-*2 0.5000*2 0.2500 -");
        let tokens: Vec<&str> = text.split(' ').collect();
        assert_eq!(decode(&tokens, 6), Some(points));
        assert_eq!(decode(&tokens, 5), None, "too many for the lane");
        assert_eq!(decode(&["x"], 5), None);
    }
}
