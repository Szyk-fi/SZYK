//! The studio: one clock for the whole session, clips recorded per
//! instrument on its bar grid, and control moves written into lanes that
//! loop with the clips.
//!
//! Timing. The worker renders the stream block by block and applies
//! commands between blocks, so when a command arrives the clock knows the
//! exact frame the next block starts on. A clip command is sent to the
//! recorder with the number of frames until the next bar line (the
//! looper's `QUEUE_IN`), and the looper starts on that frame, not on the
//! touch. A bar is a whole number of frames (the tempo is rounded to make it
//! so, a few millionths of a BPM), and every take lasts a whole number of
//! bars, so clips on different instruments started on bar lines stay locked
//! to the grid and to each other for as long as they play.
//!
//! Recording. An instrument's recorder is an ordinary `clips` app at the end
//! of its chain, so it records what you hear from that instrument, after its
//! effects; it passes the live sound through. Mute the instrument (not the
//! recorder) and its clips keep playing. Recorders are saved with the set
//! like any app; clip audio is not saved yet.
//!
//! Writing. With WRITE on for an app, every move of one of its controls is
//! stored in a lane as long as the clips (the record length), one value per
//! block; the lane plays back every loop, except while you are touching that
//! control, so you can play over what you wrote and write over it again.
use crate::{
    space::{self, Kind, Space},
    BLOCK, SAMPLE_RATE,
};
use rove_runtime::{
    app_host::{Host, Id},
    looper_app::{
        self,
        looper::{
            self, CLEAR, EMPTY, OVERDUB, OVERDUBBING, PLAY, PLAYING, RECORD, RECORDING, STOP,
            STOPPED, UNDO,
        },
    },
    registry::Registry,
};
use rove_sdk::app::Update;

pub const RECORDER: &str = looper_app::CLIPS_ID;
pub const CLIPS: usize = looper_app::CLIP_COUNT;
pub const BEATS_PER_BAR: u64 = 4;
/// Record lengths offered, in bars.
pub const LENGTHS: [u32; 4] = [1, 2, 4, 8];
/// A touched control stays yours for this long after its last move, so a
/// lane does not snap it back between two moves of a finger.
const TOUCH_BLOCKS: u64 = (SAMPLE_RATE as u64 / 4) / BLOCK as u64;

/// The session clock. It always runs; transport-style start and stop are
/// clip commands, so the grid never jumps under a playing clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    bpm: f64,
    /// Frames in one bar: whole, so loops and the grid never drift apart.
    bar: u64,
    /// Frame the next block starts on.
    frame: u64,
    pub bars: u32,
    pub click: bool,
    /// When clip commands land: 0 next bar, 1 next beat, 2 at once.
    pub launch: u8,
    click_phase: f32,
    click_left: u32,
    click_hz: f32,
}

impl Default for Clock {
    fn default() -> Self {
        let mut c = Self {
            bpm: 120.0,
            bar: 0,
            frame: 0,
            bars: 2,
            click: false,
            launch: 0,
            click_phase: 0.0,
            click_left: 0,
            click_hz: 0.0,
        };
        c.set_bpm(120.0);
        c
    }
}

impl Clock {
    pub fn bpm(&self) -> f64 {
        self.bpm
    }

    /// 40..=240 BPM. Returns false (and changes nothing) outside it.
    pub fn set_bpm(&mut self, bpm: f64) -> bool {
        if !bpm.is_finite() || !(40.0..=240.0).contains(&bpm) {
            return false;
        }
        // Keep the place in the bar while the bar changes length.
        let through = if self.bar > 0 {
            (self.frame % self.bar) as f64 / self.bar as f64
        } else {
            0.0
        };
        let bar = (BEATS_PER_BAR as f64 * 60.0 * f64::from(SAMPLE_RATE) / bpm).round() as u64;
        self.bar = bar.max(BEATS_PER_BAR);
        self.bpm = BEATS_PER_BAR as f64 * 60.0 * f64::from(SAMPLE_RATE) / self.bar as f64;
        let bar_start = self.frame - self.frame % self.bar;
        self.frame = bar_start + (through * self.bar as f64) as u64;
        true
    }

    pub fn bar_frames(&self) -> u64 {
        self.bar
    }

    /// Frames a take lasts at the chosen record length.
    pub fn take_frames(&self) -> u64 {
        self.bar * u64::from(self.bars)
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// Frames from the next block's start to the next bar line (0 when the
    /// block starts on one).
    pub fn to_next_bar(&self) -> u64 {
        (self.bar - self.frame % self.bar) % self.bar
    }

    /// Frames to where a clip command lands, by the launch setting.
    pub fn to_launch(&self) -> u64 {
        let grid = match self.launch {
            0 => self.bar,
            1 => self.bar / BEATS_PER_BAR,
            _ => return 0,
        }
        .max(1);
        (grid - self.frame % grid) % grid
    }

    /// (bar counted from 1, beat in the bar from 0).
    pub fn position(&self) -> (u64, u64) {
        let beat = self.frame * BEATS_PER_BAR / self.bar;
        (beat / BEATS_PER_BAR + 1, beat % BEATS_PER_BAR)
    }

    /// Step one block on. With the click on, a short sine blip on every
    /// beat (higher on the bar line) is added to the output. It is added
    /// after the apps render, so it is never recorded into a clip.
    pub fn advance(&mut self, left: &mut [f32; BLOCK], right: &mut [f32; BLOCK]) {
        let beat = self.bar / BEATS_PER_BAR;
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            let f = self.frame + i as u64;
            if self.click && beat > 0 && f.is_multiple_of(beat) {
                self.click_hz = if f.is_multiple_of(self.bar) {
                    1760.0
                } else {
                    1320.0
                };
                self.click_left = SAMPLE_RATE / 50;
                self.click_phase = 0.0;
            }
            if self.click_left > 0 {
                let env = self.click_left as f32 / (SAMPLE_RATE / 50) as f32;
                let s = (self.click_phase * std::f32::consts::TAU).sin() * 0.25 * env;
                self.click_phase = (self.click_phase + self.click_hz / SAMPLE_RATE as f32).fract();
                self.click_left -= 1;
                *l += s;
                *r += s;
            }
        }
        self.frame += BLOCK as u64;
    }
}

/// What a clip cell does when pressed: record an empty clip, then play,
/// overdub, play... (a loop pedal's order), all from the next bar line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipAction {
    Press,
    Stop,
    Undo,
    Clear,
}

pub fn press(status: f32) -> u8 {
    match status {
        s if s == EMPTY => RECORD,
        s if s == RECORDING => PLAY,
        s if s == PLAYING => OVERDUB,
        s if s == OVERDUBBING => PLAY,
        s if s == STOPPED => PLAY,
        _ => PLAY,
    }
}

/// The recorder at the end of `source`'s chain, if it has one.
pub fn recorder(host: &Host, space: &Space, source: Id) -> Option<Id> {
    chain_from(host, source)
        .into_iter()
        .skip(1)
        .find(|id| space.module(*id).is_ok_and(|m| m.app == RECORDER))
}

/// `source` and everything its audio goes through, in order.
fn chain_from(host: &Host, source: Id) -> Vec<Id> {
    let patches: Vec<(Id, Id)> = host.audio_patches().collect();
    let mut chain = vec![source];
    while let Some(&(_, next)) = patches
        .iter()
        .find(|&&(from, _)| Some(from) == chain.last().copied())
    {
        if chain.contains(&next) {
            break;
        }
        chain.push(next);
    }
    chain
}

/// The instrument's recorder, put at the end of its chain (in its rig) the
/// first time it is needed. The selection stays where it was.
pub fn ensure_recorder(
    host: &mut Host,
    registry: &Registry,
    store: &rove_runtime::cartridge_store::Store,
    space: &mut Space,
    source: Id,
) -> Result<Id, String> {
    if let Some(id) = recorder(host, space, source) {
        return Ok(id);
    }
    if space::kind(host, source) != Some(Kind::Sound) {
        return Err("only an instrument records clips".into());
    }
    let tail = *chain_from(host, source).last().ok_or("no chain")?;
    let rig = space.module(source)?.rig;
    let (selected, current) = (space.selected(), space.current_rig());
    space.enter_rig(Some(rig))?;
    let added = space.add(host, registry, store, RECORDER, 1);
    space.enter_rig(current)?;
    let id = added?;
    space.link(host, tail, id, None, None)?;
    if let Some(s) = selected {
        space.select(s)?;
    }
    Ok(id)
}

/// Send one clip command. Record, play, overdub and stop wait for the next
/// bar line; undo and clear happen at once.
pub fn act(
    host: &mut Host,
    registry: &Registry,
    clock: &Clock,
    recorder: Id,
    clip: usize,
    action: ClipAction,
) -> Result<(), String> {
    let key = looper_app::MODES.get(clip).ok_or("no such clip")?;
    let status = host
        .report(recorder, clip as u32 * 4 + looper::STATUS)
        .ok_or("the recorder is not running")?;
    let mode = match action {
        ClipAction::Press => press(status),
        ClipAction::Stop => STOP,
        ClipAction::Undo => UNDO,
        ClipAction::Clear => CLEAR,
    };
    let raw = |host: &mut Host, local: u32, value: u64| {
        host.command(recorder, local, value as f32)
            .map_err(|e| format!("clip: {e:?}"))
    };
    raw(host, looper::RECORD_FRAMES, clock.take_frames())?;
    if matches!(mode, RECORD | PLAY | OVERDUB | STOP) {
        raw(host, looper::QUEUE_IN, clock.to_launch())?;
    }
    host.set(registry, recorder, key, f32::from(mode) / 5.0)
        .map_err(|e| format!("clip: {e:?}"))
}

/// One clip as the screen shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipView {
    pub status: f32,
    pub position: f32,
    pub queued: bool,
}

pub fn clips(host: &Host, recorder: Id) -> [ClipView; CLIPS] {
    std::array::from_fn(|t| {
        let report = |what: u32| host.report(recorder, t as u32 * 4 + what).unwrap_or(0.0);
        ClipView {
            status: report(looper::STATUS),
            position: report(looper::POSITION),
            queued: host
                .report(recorder, looper::QUEUED + t as u32)
                .unwrap_or(0.0)
                > 0.5,
        }
    })
}

/// The clip a launch pad (grid order, top-left first) starts: the pad
/// grid is a window on the studio's rows (instruments) and clips.
pub fn launch_target(
    rows: &[crate::messages::StudioRow],
    pads: crate::messages::LaunchPads,
    index: usize,
) -> Option<(Id, usize)> {
    let row = rows.get(pads.row + index / 4)?;
    let clip = pads.clip + index % 4;
    (clip < CLIPS).then_some((row.source, clip))
}

/// Launch pad lights: dark where there is no instrument, dim where a clip
/// is empty, white when it holds audio, the instrument playing it lit in
/// acid, red while it records, half-lit while it waits for its line.
pub fn launch_lights(
    rows: &[crate::messages::StudioRow],
    pads: crate::messages::LaunchPads,
) -> [[u8; 3]; 16] {
    std::array::from_fn(|i| {
        let Some(row) = rows.get(pads.row + i / 4) else {
            return crate::pads::DARK;
        };
        let Some(c) = row.clips.get(pads.clip + i % 4) else {
            return crate::pads::DARK;
        };
        let rgb: [u8; 3] = match c.status {
            s if s == RECORDING || s == OVERDUBBING => [255, 59, 48],
            s if s == PLAYING => [198, 255, 26],
            s if s == STOPPED => [150, 150, 150],
            _ => [44, 44, 44],
        };
        if c.queued {
            rgb.map(|v| v / 2 + 40)
        } else {
            rgb
        }
    })
}

/// A control's written moves: one value per block over one loop.
#[derive(Clone, Debug, PartialEq)]
struct Lane {
    app: Id,
    key: &'static str,
    /// Loop length in frames, fixed when the lane was started.
    frames: u64,
    values: Vec<Option<f32>>,
    /// Block number of the last touch.
    touched: u64,
    held: f32,
    sent: Option<f32>,
}

/// Every written lane, and which apps are writing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Writer {
    lanes: Vec<Lane>,
    writing: Vec<Id>,
}

impl Writer {
    pub fn writing(&self, app: Id) -> bool {
        self.writing.contains(&app)
    }

    pub fn set_writing(&mut self, app: Id, on: bool) {
        self.writing.retain(|&a| a != app);
        if on {
            self.writing.push(app);
        }
    }

    /// Lanes holding moves for `app`.
    pub fn lanes(&self, app: Id) -> usize {
        self.lanes.iter().filter(|l| l.app == app).count()
    }

    /// The control keys `app` has lanes for.
    pub fn keys(&self, app: Id) -> Vec<&'static str> {
        self.lanes
            .iter()
            .filter(|l| l.app == app)
            .map(|l| l.key)
            .collect()
    }

    pub fn clear(&mut self, app: Id) {
        self.lanes.retain(|l| l.app != app);
    }

    /// Forget apps that are gone.
    pub fn keep(&mut self, alive: impl Fn(Id) -> bool) {
        self.lanes.retain(|l| alive(l.app));
        self.writing.retain(|&a| alive(a));
    }

    /// A player moved `key` of `app` to `value`. While writing, the move is
    /// stored; either way the control is the player's for a moment.
    pub fn touch(&mut self, clock: &Clock, app: Id, key: &'static str, value: f32) {
        let block = clock.frame() / BLOCK as u64;
        let writing = self.writing(app);
        let at = match self.lanes.iter().position(|l| l.app == app && l.key == key) {
            Some(i) => Some(i),
            None if writing => {
                let frames = clock.take_frames();
                let steps = frames.div_ceil(BLOCK as u64) as usize;
                self.lanes.push(Lane {
                    app,
                    key,
                    frames,
                    values: vec![None; steps],
                    touched: block,
                    held: value,
                    sent: None,
                });
                Some(self.lanes.len() - 1)
            }
            None => None,
        };
        if let Some(lane) = at.and_then(|i| self.lanes.get_mut(i)) {
            lane.touched = block;
            lane.held = value;
            lane.sent = Some(value);
            if writing {
                let step = lane.step(clock.frame());
                if let Some(v) = lane.values.get_mut(step) {
                    *v = Some(value);
                }
            }
        }
    }

    /// Once a block, before it renders: a held control keeps being written
    /// (so a finger that rests still records its value), the rest play back.
    /// Returns the (app, key, value) moves to send.
    pub fn tick(&mut self, clock: &Clock) -> Vec<(Id, &'static str, f32)> {
        let block = clock.frame() / BLOCK as u64;
        let mut out = Vec::new();
        for lane in &mut self.lanes {
            let step = lane.step(clock.frame());
            let touching = block.saturating_sub(lane.touched) < TOUCH_BLOCKS;
            if touching {
                if self.writing.contains(&lane.app) {
                    if let Some(v) = lane.values.get_mut(step) {
                        *v = Some(lane.held);
                    }
                }
                continue;
            }
            if let Some(Some(v)) = lane.values.get(step).copied() {
                if lane.sent != Some(v) {
                    lane.sent = Some(v);
                    out.push((lane.app, lane.key, v));
                }
            }
        }
        out
    }
}

impl Lane {
    fn step(&self, frame: u64) -> usize {
        ((frame % self.frames.max(1)) / BLOCK as u64) as usize
    }
}

/// The key a macro index names, if it is a control that can move live.
pub fn live_key(host: &Host, app: Id, index: usize) -> Option<&'static str> {
    let key = crate::view::macros(host, app).get(index)?.id;
    let state = host.state(app)?;
    let control = state.descriptor().control(key)?;
    matches!(control.update, Update::Live).then_some(control.parameter.id)
}

/// Every recorder in the set.
fn recorders(space: &Space) -> impl Iterator<Item = Id> + '_ {
    space
        .modules()
        .iter()
        .filter(|m| m.app == RECORDER)
        .map(|m| m.id)
}

/// Any clip holds audio or waits to record (so the tempo must stay put).
pub fn holds_audio(host: &Host, space: &Space) -> bool {
    recorders(space).any(|rec| {
        clips(host, rec)
            .iter()
            .any(|c| c.status != EMPTY || c.queued)
    })
}

/// Play clip `n` on every recorder that holds one and stop the clips
/// playing beside it, all on the next bar line; `None` stops everything.
pub fn scene(
    host: &mut Host,
    registry: &Registry,
    space: &Space,
    clock: &Clock,
    n: Option<usize>,
) -> Result<(), String> {
    let all: Vec<Id> = recorders(space).collect();
    for rec in all {
        let now = clips(host, rec);
        for (t, c) in now.iter().enumerate() {
            let want = match n {
                Some(n) if n == t && c.status != EMPTY && c.status != PLAYING => Some(PLAY),
                Some(n) if n != t && matches!(c.status, s if s == PLAYING || s == OVERDUBBING) => {
                    Some(STOP)
                }
                None if c.status == PLAYING || c.status == OVERDUBBING => Some(STOP),
                _ => None,
            };
            if let Some(mode) = want {
                host.command(rec, looper::QUEUE_IN, clock.to_launch() as f32)
                    .map_err(|e| format!("scene: {e:?}"))?;
                let key = looper_app::MODES.get(t).ok_or("no such clip")?;
                host.set(registry, rec, key, f32::from(mode) / 5.0)
                    .map_err(|e| format!("scene: {e:?}"))?;
            }
        }
    }
    Ok(())
}

/// The studio as the screen shows it: one row per instrument (a sound app,
/// drum machines included), in the set's order.
pub fn view(
    host: &Host,
    space: &Space,
    clock: &Clock,
    writer: &Writer,
) -> crate::messages::StudioView {
    let (bar, beat) = clock.position();
    let rows = space
        .modules()
        .iter()
        .filter(|m| space::kind(host, m.id) == Some(Kind::Sound))
        .map(|m| {
            let recorder = recorder(host, space, m.id);
            crate::messages::StudioRow {
                source: m.id,
                recorder,
                clips: recorder.map(|r| clips(host, r)).unwrap_or_default(),
                writing: writer.writing(m.id),
                lanes: writer.lanes(m.id),
            }
        })
        .collect();
    crate::messages::StudioView {
        bpm: clock.bpm(),
        bar,
        beat,
        bars: clock.bars,
        click: clock.click,
        launch: clock.launch,
        tempo_locked: holds_audio(host, space),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(clock: &mut Clock, blocks: usize) {
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        for _ in 0..blocks {
            clock.advance(&mut l, &mut r);
        }
    }

    #[test]
    fn a_bar_is_whole_frames_and_the_tempo_follows_it() {
        let mut c = Clock::default();
        assert_eq!(c.bar_frames(), 96_000);
        assert!(c.set_bpm(130.0));
        assert_eq!(c.bar_frames(), 88_615);
        assert!((c.bpm() - 130.0).abs() < 0.01);
        assert!(!c.set_bpm(500.0));
        assert!(!c.set_bpm(f64::NAN));
    }

    #[test]
    fn the_next_bar_line_is_counted_from_the_next_block() {
        let mut c = Clock::default();
        assert_eq!(c.to_next_bar(), 0, "frame 0 is a bar line");
        run(&mut c, 1);
        assert_eq!(c.to_next_bar(), 96_000 - BLOCK as u64);
        assert_eq!(c.position(), (1, 0));
        run(&mut c, 24_000 / BLOCK);
        assert_eq!(c.position().1, 1, "a quarter bar on is the second beat");
    }

    #[test]
    fn the_click_sounds_on_the_beat_only_when_on() {
        let mut c = Clock::default();
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        c.advance(&mut l, &mut r);
        assert!(l.iter().all(|s| *s == 0.0));
        c = Clock::default();
        c.click = true;
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        c.advance(&mut l, &mut r);
        assert!(l.iter().any(|s| s.abs() > 0.01));
    }

    #[test]
    fn written_moves_play_back_each_loop_but_never_over_a_finger() {
        let mut c = Clock {
            bars: 1,
            ..Clock::default()
        };
        let mut w = Writer::default();
        w.set_writing(7, true);
        w.touch(&c, 7, "cutoff", 0.9);
        assert_eq!(w.lanes(7), 1);
        // While held, the lane keeps the finger's value and sends nothing.
        assert!(w.tick(&c).is_empty());
        let start = c.frame();
        // Let go, and come round to the same place in the next loop.
        let loop_blocks = (c.take_frames() / BLOCK as u64) as usize;
        run(&mut c, loop_blocks);
        // Steps land on block boundaries; this loop length is whole blocks.
        assert_eq!(c.frame() - start, c.take_frames());
        w.set_writing(7, false);
        assert!(
            w.tick(&c).is_empty(),
            "the control is still at 0.9: nothing to send"
        );
        // A touch when not writing takes the control without writing.
        w.touch(&c, 7, "cutoff", 0.1);
        run(&mut c, loop_blocks);
        let sent = w.tick(&c);
        assert_eq!(sent, vec![(7, "cutoff", 0.9)], "the lane still holds 0.9");
        w.clear(7);
        assert_eq!(w.lanes(7), 0);
    }

    #[test]
    fn a_press_walks_a_clip_through_record_play_overdub() {
        assert_eq!(press(EMPTY), RECORD);
        assert_eq!(press(RECORDING), PLAY);
        assert_eq!(press(PLAYING), OVERDUB);
        assert_eq!(press(OVERDUBBING), PLAY);
        assert_eq!(press(STOPPED), PLAY);
    }
}
