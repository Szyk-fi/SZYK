//! The modulation timeline: control moves stored in lanes that play back
//! on the clock, the way automation and clip envelopes do in Ableton Live
//! and Bitwig.
//!
//! A lane belongs to a track (it loops on the session's bar grid, like
//! session automation) or to one clip of a track (a clip envelope: it plays
//! only while that clip plays, from the clip's start, and loops over its
//! own length, which may differ from the clip's, as Ableton's unlinked
//! envelopes do). A lane sets the control's value (absolute, like
//! automation). While a clip lane plays it wins over a track lane on the
//! same control. A control you are touching is yours: the lane does not
//! move it back until you let go (`TOUCH_BLOCKS`).
//!
//! Lanes are written with WRITE on (every move of a control is stored in
//! the lane of the clip playing on its track, or the track's own lane when
//! none plays) or drawn on the timeline, segment by segment.
//!
//! A lane is `bars * STEPS_PER_BAR` points; between two written points the
//! value moves in a straight line, so a drawn ramp is smooth, not stepped.
//! Points stay unwritten (`None`) until a move or a stroke reaches them; an
//! unwritten stretch leaves the control alone.
use crate::{studio::Clock, BLOCK, SAMPLE_RATE};
use rove_runtime::app_host::Id;

/// 24 points a beat: one every 20.8 ms at 120 BPM.
pub const STEPS_PER_BAR: usize = 96;
/// Lane lengths offered, in bars.
pub const BARS: [u32; 5] = [1, 2, 4, 8, 16];
const TOUCH_BLOCKS: u64 = (SAMPLE_RATE as u64 / 4) / BLOCK as u64;

/// A control move to send: (app, key, value).
pub type Move = (Id, &'static str, f32);

/// What a lane plays with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The track (named by its instrument): always playing, on the grid.
    Track(Id),
    /// One clip of a track: playing while the clip plays.
    Clip { source: Id, clip: usize },
}

impl Owner {
    pub fn source(self) -> Id {
        match self {
            Self::Track(s) | Self::Clip { source: s, .. } => s,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Lane {
    id: u32,
    owner: Owner,
    app: Id,
    key: &'static str,
    bars: u32,
    points: Vec<Option<f32>>,
    touched: Option<u64>,
    held: f32,
    sent: Option<f32>,
}

/// A lane as the screens draw it.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneView {
    pub id: u32,
    pub owner: Owner,
    pub app: Id,
    pub key: String,
    pub bars: u32,
    pub points: Vec<Option<f32>>,
    /// Where it is playing, 0..1 of its length; None while it is not.
    pub position: Option<f32>,
}

/// Every lane, which apps are writing, and which clips are playing since
/// when (the frame they started on).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lanes {
    lanes: Vec<Lane>,
    next: u32,
    writing: Vec<Id>,
    running: Vec<(Id, usize, u64)>,
}

impl Lanes {
    /// WRITE is on for `source`'s track: moves of any app on it are stored.
    pub fn writing(&self, source: Id) -> bool {
        self.writing.contains(&source)
    }

    pub fn set_writing(&mut self, source: Id, on: bool) {
        self.writing.retain(|&a| a != source);
        if on {
            self.writing.push(source);
        }
    }

    /// Lanes holding moves on `source`'s track (any app on it, any clip).
    pub fn count(&self, source: Id) -> usize {
        self.lanes
            .iter()
            .filter(|l| l.owner.source() == source)
            .count()
    }

    /// Drop every lane of `source`'s track.
    pub fn clear(&mut self, source: Id) {
        self.lanes.retain(|l| l.owner.source() != source);
    }

    /// Forget apps that are gone.
    pub fn keep(&mut self, alive: impl Fn(Id) -> bool) {
        self.lanes
            .retain(|l| alive(l.app) && alive(l.owner.source()));
        self.writing.retain(|&a| alive(a));
    }

    /// A new, empty lane for `key` of `app`, or the one that exists.
    pub fn add(&mut self, owner: Owner, app: Id, key: &'static str, bars: u32) -> u32 {
        if let Some(l) = self
            .lanes
            .iter()
            .find(|l| l.owner == owner && l.app == app && l.key == key)
        {
            return l.id;
        }
        let bars = bars.clamp(1, 16);
        self.next += 1;
        self.lanes.push(Lane {
            id: self.next,
            owner,
            app,
            key,
            bars,
            points: vec![None; bars as usize * STEPS_PER_BAR],
            touched: None,
            held: 0.0,
            sent: None,
        });
        self.next
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.lanes.len();
        self.lanes.retain(|l| l.id != id);
        self.lanes.len() != before
    }

    /// A new length: points past it go, new bars start unwritten.
    pub fn set_bars(&mut self, id: u32, bars: u32) -> bool {
        let Some(lane) = self.lanes.iter_mut().find(|l| l.id == id) else {
            return false;
        };
        if !BARS.contains(&bars) {
            return false;
        }
        lane.bars = bars;
        lane.points.resize(bars as usize * STEPS_PER_BAR, None);
        true
    }

    /// Draw a straight stroke from (x0, v0) to (x1, v1): x is 0..1 along
    /// the lane, v the control's normalized value. Every point the stroke
    /// passes over is written.
    pub fn draw(&mut self, id: u32, (x0, v0): (f32, f32), (x1, v1): (f32, f32)) -> bool {
        let Some(lane) = self.lanes.iter_mut().find(|l| l.id == id) else {
            return false;
        };
        if ![x0, v0, x1, v1].iter().all(|v| v.is_finite()) {
            return false;
        }
        let n = lane.points.len();
        let at = |x: f32| ((x.clamp(0.0, 1.0) * n as f32) as usize).min(n - 1);
        let ((a, va), (b, vb)) = if at(x0) <= at(x1) {
            ((at(x0), v0), (at(x1), v1))
        } else {
            ((at(x1), v1), (at(x0), v0))
        };
        for i in a..=b {
            let t = if b > a {
                (i - a) as f32 / (b - a) as f32
            } else {
                1.0
            };
            lane.points[i] = Some((va + (vb - va) * t).clamp(0.0, 1.0));
        }
        true
    }

    /// Erase points from x0 to x1 (0..1 along the lane).
    pub fn erase(&mut self, id: u32, x0: f32, x1: f32) -> bool {
        let Some(lane) = self.lanes.iter_mut().find(|l| l.id == id) else {
            return false;
        };
        let n = lane.points.len();
        let at = |x: f32| ((x.clamp(0.0, 1.0) * n as f32) as usize).min(n - 1);
        let (a, b) = (at(x0.min(x1)), at(x0.max(x1)));
        lane.points[a..=b].fill(None);
        true
    }

    /// A player moved `key` of `app` (on the track and clip `owner` says)
    /// to `value`. While the track is writing, the move is stored in that
    /// owner's lane (made when missing, as long as `bars`); either way the
    /// control is the player's for a moment.
    pub fn touch(
        &mut self,
        clock: &Clock,
        owner: Owner,
        bars: u32,
        app: Id,
        key: &'static str,
        value: f32,
    ) {
        let block = clock.frame() / BLOCK as u64;
        let writing = self.writing(owner.source());
        if writing {
            self.add(owner, app, key, bars);
        }
        for i in 0..self.lanes.len() {
            if self.lanes[i].app != app || self.lanes[i].key != key {
                continue;
            }
            let at = self.at(i, clock);
            let lane = &mut self.lanes[i];
            lane.touched = Some(block);
            lane.held = value;
            lane.sent = Some(value);
            if lane.owner == owner && writing {
                if let Some(p) = at {
                    lane.points[p] = Some(value);
                }
            }
        }
    }

    /// The point lane `i` is on now; None while its clip is not playing.
    fn at(&self, i: usize, clock: &Clock) -> Option<usize> {
        let n = self.lanes[i].points.len();
        self.place(i, clock)
            .map(|p| (p as usize).min(n.saturating_sub(1)))
    }

    /// Where lane `i` is now, in points (fractional); None while its clip
    /// is not playing. A clip lane counts from the frame its clip started.
    fn place(&self, i: usize, clock: &Clock) -> Option<f64> {
        let lane = &self.lanes[i];
        let frames = (clock.bar_frames() * u64::from(lane.bars)).max(1);
        let elapsed = match lane.owner {
            Owner::Track(_) => clock.frame(),
            Owner::Clip { source, clip } => {
                let start = self
                    .running
                    .iter()
                    .find(|r| r.0 == source && r.1 == clip)?
                    .2;
                clock.frame().saturating_sub(start)
            }
        };
        Some((elapsed % frames) as f64 * lane.points.len() as f64 / frames as f64)
    }

    /// The clip playing on `source`'s track since when, if any.
    pub fn running(&self, source: Id) -> Option<usize> {
        self.running.iter().find(|r| r.0 == source).map(|r| r.1)
    }

    /// Once a block, before it renders. `playing` is every (track, clip)
    /// playing now. A held control keeps being written (so a finger that
    /// rests still records), the rest play back; a clip lane is applied
    /// after the track's, so it wins. Returns the moves to send, and the
    /// clips that started since the last block.
    pub fn tick(
        &mut self,
        clock: &Clock,
        playing: &[(Id, usize)],
    ) -> (Vec<Move>, Vec<(Id, usize)>) {
        self.running
            .retain(|r| playing.iter().any(|p| p.0 == r.0 && p.1 == r.1));
        let mut started = Vec::new();
        for &(source, clip) in playing {
            if !self.running.iter().any(|r| r.0 == source && r.1 == clip) {
                self.running.push((source, clip, clock.frame()));
                started.push((source, clip));
            }
        }
        let block = clock.frame() / BLOCK as u64;
        let mut out = Vec::new();
        for pass in [false, true] {
            for i in 0..self.lanes.len() {
                if matches!(self.lanes[i].owner, Owner::Clip { .. }) != pass {
                    continue;
                }
                let Some(place) = self.place(i, clock) else {
                    continue;
                };
                let at = (place as usize).min(self.lanes[i].points.len() - 1);
                let writing = self.writing.contains(&self.lanes[i].owner.source());
                let lane = &mut self.lanes[i];
                let touching = lane
                    .touched
                    .is_some_and(|t| block.saturating_sub(t) < TOUCH_BLOCKS);
                if touching {
                    if writing {
                        lane.points[at] = Some(lane.held);
                    }
                    continue;
                }
                if let Some(v) = value_at(&lane.points, place) {
                    if lane.sent != Some(v) {
                        lane.sent = Some(v);
                        out.push((lane.app, lane.key, v));
                    }
                }
            }
        }
        (out, started)
    }

    /// A saved lane back: its points as saved (cut or padded to its length).
    pub fn restore(
        &mut self,
        owner: Owner,
        app: Id,
        key: &'static str,
        bars: u32,
        points: &[Option<f32>],
    ) -> Option<u32> {
        if !BARS.contains(&bars) {
            return None;
        }
        let id = self.add(owner, app, key, bars);
        let lane = self.lanes.iter_mut().find(|l| l.id == id)?;
        lane.bars = bars;
        lane.points = vec![None; bars as usize * STEPS_PER_BAR];
        for (to, from) in lane.points.iter_mut().zip(points) {
            *to = from.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
        }
        Some(id)
    }

    /// Every lane with its key, for saving.
    pub fn all(&self) -> impl Iterator<Item = (Owner, Id, &'static str, u32, &[Option<f32>])> {
        self.lanes
            .iter()
            .map(|l| (l.owner, l.app, l.key, l.bars, l.points.as_slice()))
    }

    pub fn view(&self, clock: &Clock) -> Vec<LaneView> {
        (0..self.lanes.len())
            .map(|i| {
                let lane = &self.lanes[i];
                LaneView {
                    id: lane.id,
                    owner: lane.owner,
                    app: lane.app,
                    key: lane.key.to_string(),
                    bars: lane.bars,
                    points: lane.points.clone(),
                    position: self
                        .at(i, clock)
                        .map(|p| p as f32 / lane.points.len().max(1) as f32),
                }
            })
            .collect()
    }
}

/// The value at `place` (in points): a written point moves in a straight
/// line toward the next written one; an unwritten point leaves the control.
fn value_at(points: &[Option<f32>], place: f64) -> Option<f32> {
    let at = (place as usize).min(points.len().checked_sub(1)?);
    let here = points[at]?;
    let Some(next) = points.get(at + 1).copied().flatten() else {
        return Some(here);
    };
    let into = (place - at as f64).clamp(0.0, 1.0) as f32;
    Some(here + (next - here) * into)
}
