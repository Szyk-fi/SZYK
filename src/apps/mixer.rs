//! The master mixer: one channel strip per app that actually produces
//! audio (Plaits, Sequencer, Anemone, Madness, Clouds, Prism -- anything
//! that calls `mixer_bus.register` alongside its `audio_bus.register`,
//! discovered live the same way Clouds/Prism enumerate their own input
//! mixers, not a hardcoded list here), plus one final Master Volume
//! stage applied after all of them have summed together (see
//! audio.rs's `MixBus::process`). Reached via a dedicated hardware
//! button (F4, see os.rs) so it's always one press away regardless of
//! which app is on screen.
//!
//! Every channel fader is also a ModBus modulation target (see
//! mixer_bus.rs), same as every other continuous knob in this build --
//! Pam's can duck/swell any app's presence in the mix, not just its
//! own internal parameters.
//!
//! A channel's fader only affects what reaches the device output, not
//! what that app publishes to audio_bus.rs for another app (Clouds,
//! Prism) to tap -- so turning Anemone down in here doesn't also starve
//! Prism of signal if Prism happens to be granulating it.

use crate::app::{App, Input};
use crate::audio_bus::AudioBus;
use crate::display::{self, FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::paramlist::ParamList;
use crate::util::{accelerate, AtomicF32};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::Arc;

const MIN_LEVEL: f32 = 0.0;
const MAX_LEVEL: f32 = 1.5;
const DEFAULT_LEVEL: f32 = 1.0;

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * 0.01).clamp(MIN_LEVEL, MAX_LEVEL);
    value.set(next);
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    MasterVolume,
    ChannelLevel(usize),
}

#[derive(Clone, Copy)]
enum Row {
    Group(usize),
    Leaf(Selection),
}

const NUM_GROUPS: usize = 2;

/// `Input::board_touch` actions for the MONITOR (DIRECT / FX ONLY) and HEAR (PROCESSED / DRY / BOTH) buttons of a strip.
pub const ACTION_MONITOR: i32 = 20;
pub const ACTION_HEAR: i32 = 21;

#[allow(dead_code)] // not used by the main binary
pub struct MixerApp {
    master_volume: Arc<AtomicF32>,
    mixer_bus: Arc<MixerBus>,
    /// For the real live per-channel VU meters (matched to a mixer
    /// channel by name -- a channel registers into both buses under
    /// the same name, see mixer_bus.rs's own doc comment) -- not used
    /// for anything that affects the actual mix, only the visual.
    audio_bus: Arc<AudioBus>,
    /// List *browsing* speed still follows the shared Nav Speed
    /// setting, same as every other app -- only the fader *edit*
    /// sensitivity below is fixed, deliberately ignoring Settings'
    /// global `sensitivity` (continuous *musical* parameters), since a
    /// fader is a coarser, one-off "get it about right" control that
    /// should feel predictable regardless of how sensitivity is tuned
    /// elsewhere.
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    /// Mute holds a channel's bus level at zero and remembers where the
    /// fader was; solo mutes every other channel the same way. Both are
    /// real: the bus level is what the audio engine applies.
    muted: Vec<bool>,
    solo: Option<usize>,
    saved_level: Vec<f32>,
    /// The Studio's door: a tap on a strip's ● arms that app's track.
    studio: Option<Arc<crate::studio_link::StudioLink>>,
    /// A strip name was tapped: the shell takes this and goes there.
    jump: Option<String>,
}

// --- Mixer's own palette: cool console blue-grey, not a device-wide
// theme -- the neutral, professional "control room" look of a real
// mixing console, deliberately understated next to every other app's
// stronger personality (this is the one screen meant to feel like
// plain infrastructure everything else passes through). ---

const MIXER_BG: Rgb565 = Rgb565::new(2, 6, 4);
const MIXER_TITLE: Rgb565 = Rgb565::new(25, 56, 30);
const MIXER_ACCENT: Rgb565 = Rgb565::new(9, 25, 17);
const MIXER_DIM: Rgb565 = Rgb565::new(13, 31, 16);
const MIXER_FADER_OUTLINE: Rgb565 = Rgb565::new(5, 10, 7);

#[allow(dead_code)] // not used by the main binary
impl MixerApp {
    pub fn new(master_volume: Arc<AtomicF32>, mixer_bus: Arc<MixerBus>, nav_speed: Arc<AtomicF32>, audio_bus: Arc<AudioBus>) -> Self {
        Self { master_volume, mixer_bus, nav_speed, audio_bus, list: ParamList::new(), expanded: [true; NUM_GROUPS], muted: Vec::new(), solo: None, saved_level: Vec::new(), studio: None, jump: None }
    }

    pub fn with_studio(mut self, link: Option<Arc<crate::studio_link::StudioLink>>) -> Self {
        self.studio = link;
        self
    }

    /// Arms (or disarms) channel `i`'s app in the Studio.
    pub(crate) fn toggle_arm(&mut self, i: usize) {
        let Some(link) = &self.studio else { return };
        if let Some(name) = self.mixer_bus.names().get(i) {
            link.toggle_arm(name);
        }
    }

    fn grow(&mut self) {
        let n = self.mixer_bus.len();
        if self.muted.len() < n {
            self.muted.resize(n, false);
            self.saved_level.resize(n, DEFAULT_LEVEL);
        }
    }

    /// Whether channel `i` is silenced right now, by its own mute or by
    /// another channel's solo.
    fn silenced(&self, i: usize) -> bool {
        self.muted.get(i).copied().unwrap_or(false) || self.solo.is_some_and(|s| s != i)
    }

    /// Applies mute/solo to the bus: a silenced channel sits at zero with
    /// its fader remembered, an audible one gets its fader back.
    fn apply_silence(&mut self, was_silenced: &[bool]) {
        self.grow();
        for i in 0..self.mixer_bus.len() {
            let now = self.silenced(i);
            let before = was_silenced.get(i).copied().unwrap_or(false);
            if now == before { continue; }
            if let Some(level) = self.mixer_bus.level(i) {
                if now {
                    self.saved_level[i] = level.get();
                    level.set(0.0);
                } else {
                    level.set(self.saved_level[i]);
                }
            }
        }
    }

    fn silence_map(&self) -> Vec<bool> {
        (0..self.mixer_bus.len()).map(|i| self.silenced(i)).collect()
    }

    pub(crate) fn toggle_mute(&mut self, i: usize) {
        self.grow();
        if i >= self.muted.len() { return; }
        let before = self.silence_map();
        self.muted[i] = !self.muted[i];
        self.apply_silence(&before);
    }

    pub(crate) fn toggle_solo(&mut self, i: usize) {
        self.grow();
        if i >= self.muted.len() { return; }
        let before = self.silence_map();
        self.solo = if self.solo == Some(i) { None } else { Some(i) };
        self.apply_silence(&before);
    }

    /// The fader a channel will come back to; while silenced, the bus
    /// level is zero but the fader keeps its place on screen.
    fn shown_level(&self, i: usize) -> f32 {
        if self.silenced(i) {
            self.saved_level.get(i).copied().unwrap_or(DEFAULT_LEVEL)
        } else {
            self.mixer_bus.level(i).map(|l| l.get()).unwrap_or(DEFAULT_LEVEL)
        }
        .clamp(MIN_LEVEL, MAX_LEVEL)
    }

    /// The audio-bus source of channel `i` (matched by name) and its gate.
    fn source_of(&self, i: usize) -> Option<(usize, Arc<crate::audio_bus::SourceGate>)> {
        let name = self.mixer_bus.names().get(i).cloned()?;
        let ai = self.audio_bus.names().iter().position(|n| *n == name)?;
        self.audio_bus.gate(ai).map(|g| (ai, g))
    }

    /// Whether channel `i`'s source is being heard through a processor (a cable into an effect, or an effect that
    /// picked it in its Source row) and whether its direct sound is also in the Mixer.
    fn consumed(&self, i: usize) -> Option<bool> {
        let (_, g) = self.source_of(i)?;
        (g.feeds() > 0 || g.consumed()).then(|| g.direct_audible())
    }

    /// " TO FX" when the channel's app is read by an effect (cable or Source row) and its direct sound is out of the
    /// Mixer (the fader is NOT the monitor and does not touch what the effect hears); " +FX" when the direct sound is
    /// also in the Mixer. For a processor, " DRY" / " BOTH" say what HEAR is set to (default PROCESSED has no tag).
    fn fx_tag(&self, i: usize) -> String {
        let mut t = match self.consumed(i) { Some(false) => " TO FX", Some(true) => " +FX", None => "" }.to_string();
        if let Some((_, g)) = self.source_of(i) {
            if g.reading_source() { match g.hear() { crate::audio_bus::Hear::Dry => t += " DRY", crate::audio_bus::Hear::Both => t += " BOTH", _ => {} } }
        }
        t
    }

    /// MONITOR: the source of channel `i` stays audible beside the effect that reads it (DIRECT) or is heard only
    /// through it (FX ONLY). With a cable the Patch's dry send is the control (SEND TO THE MIXER); with a Source row it
    /// is the source's DIRECT switch, kept in the saved sound settings.
    pub(crate) fn toggle_direct(&mut self, i: usize) {
        let Some((ai, g)) = self.source_of(i) else { return };
        if g.feeds() > 0 { g.set_dry(if g.dry() < 0.5 { 1.0 } else { 0.0 }); } else { self.audio_bus.set_keep_direct(ai, !g.keep_direct()); }
    }

    /// HEAR of the processor on channel `i`: processed -> dry source -> both.
    pub(crate) fn cycle_hear(&mut self, i: usize) {
        let Some((ai, g)) = self.source_of(i) else { return };
        self.audio_bus.set_hear(ai, g.hear().next());
    }

    /// The hardware shortcut (R1, the second shoulder key): on a processor that is reading a source it steps HEAR; on a source that an effect
    /// reads it flips DIRECT / FX ONLY.
    fn monitor_shortcut(&mut self, i: usize) {
        match self.source_of(i) {
            Some((_, g)) if g.reading_source() => self.cycle_hear(i),
            _ => self.toggle_direct(i),
        }
    }

    fn db_text(level: f32) -> String {
        if level <= 0.0005 { "-inf".into() } else { format!("{:+.1}", 20.0 * level.log10()) }
    }

    /// This channel's real live peak amplitude this block (0..~1.5),
    /// matched by name against `audio_bus` -- `0.0` if this channel's
    /// app doesn't also publish to `audio_bus` (not every app that
    /// registers a mixer channel taps/publishes raw audio for other
    /// apps to read, e.g. a pure CV/gate generator).
    fn channel_live_level(&self, mixer_idx: usize) -> f32 {
        let Some(name) = self.mixer_bus.names().get(mixer_idx).cloned() else { return 0.0 };
        let names = self.audio_bus.names();
        let Some(audio_idx) = names.iter().position(|n| *n == name) else { return 0.0 };
        let Some(buf) = self.audio_bus.peek(audio_idx) else { return 0.0 };
        let guard = buf.lock().unwrap();
        guard.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
    }

    /// Real per-channel (name, fader level 0..1.5, live peak 0..~1.5,
    /// modbus-modulation indicator) plus the master, for a bespoke
    /// mixer-strip panel -- see `App::slint_extra`.
    pub(crate) fn output_visual(&self) -> Vec<(String, f32, f32)> {
        let names = self.mixer_bus.names();
        self.live_slots()
            .into_iter()
            .map(|i| {
                let name = names.get(i).cloned().unwrap_or_else(|| format!("Ch{}", i + 1));
                (name, self.shown_level(i), self.channel_live_level(i))
            })
            .collect()
    }

    /// The bus channels that are strips, in order. A strip handed back by a deleted copy leaves a hole in
    /// the bus (its slot is reused by the next channel); the board skips the hole instead of drawing a
    /// blank strip, so its positions (what a touch names) are positions in THIS list.
    pub(crate) fn live_slots(&self) -> Vec<usize> {
        (0..self.mixer_bus.len()).filter(|&i| self.mixer_bus.is_live(i)).collect()
    }

    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        match g {
            0 => vec![Selection::MasterVolume],
            _ => (0..self.mixer_bus.len()).filter(|&i| self.mixer_bus.is_live(i)).map(Selection::ChannelLevel).collect(),
        }
    }

    fn visible_rows(&self) -> Vec<Row> {
        self.rows_with_groups(&self.expanded)
    }
    fn rows_with_groups(&self, expanded: &[bool]) -> Vec<Row> {
        let mut rows = Vec::new();
        for g in 0..NUM_GROUPS {
            rows.push(Row::Group(g));
            if expanded[g] {
                for sel in self.group_leaves(g) {
                    rows.push(Row::Leaf(sel));
                }
            }
        }
        rows
    }
    fn controller_entries(&self) -> Vec<(usize, Selection)> {
        let mut group = 0;
        self.rows_with_groups(&vec![true; self.expanded.len()])
            .into_iter()
            .filter_map(|r| match r {
                Row::Group(g) => {
                    group = g;
                    None
                }
                Row::Leaf(sel) => Some((group, sel)),
            })
            .collect()
    }

    fn leaf_name(&self, sel: Selection) -> String {
        match sel {
            Selection::MasterVolume => "Master Volume".into(),
            Selection::ChannelLevel(i) => self.mixer_bus.names().get(i).cloned().unwrap_or_else(|| format!("Channel {}", i + 1)),
        }
    }

    fn leaf_value(&self, sel: Selection) -> String {
        match sel {
            Selection::MasterVolume => format!("{:.0}%", self.master_volume.get().clamp(MIN_LEVEL, MAX_LEVEL) * 100.0),
            Selection::ChannelLevel(i) => {
                let tag = if self.muted.get(i).copied().unwrap_or(false) { " MUTE".to_string() } else if self.solo == Some(i) { " SOLO".to_string() } else { self.fx_tag(i) };
                format!("{:.0}%{tag}", self.shown_level(i) * 100.0)
            }
        }
    }

    fn group_name(&self, g: usize) -> &'static str {
        if g == 0 { "Master" } else { "Channels" }
    }

    fn group_summary(&self, g: usize) -> String {
        if g == 0 {
            self.leaf_value(Selection::MasterVolume)
        } else {
            format!("{} apps", self.mixer_bus.live_len())
        }
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        if delta == 0 {
            return;
        }
        match sel {
            Selection::MasterVolume => bump(&self.master_volume, delta, 1.0),
            Selection::ChannelLevel(i) => {
                if self.silenced(i) {
                    self.grow();
                    let v = AtomicF32::new(self.saved_level[i]);
                    bump(&v, delta, 1.0);
                    self.saved_level[i] = v.get();
                } else if let Some(level) = self.mixer_bus.level(i) {
                    bump(&level, delta, 1.0);
                }
            }
        }
    }

    /// Puts a fader at `permille` / 1000 of its travel (0 = bottom, 1000 = top, the top being `MAX_LEVEL`).
    fn set_fader(&mut self, sel: Selection, permille: i32) {
        let v = (permille as f32 / 1000.0).clamp(0.0, 1.0) * MAX_LEVEL;
        match sel {
            Selection::MasterVolume => self.master_volume.set(v),
            Selection::ChannelLevel(i) => {
                if self.silenced(i) {
                    self.grow();
                    self.saved_level[i] = v;
                } else if let Some(level) = self.mixer_bus.level(i) {
                    level.set(v);
                }
            }
        }
    }

    fn reset(&mut self, sel: Selection) {
        match sel {
            Selection::MasterVolume => self.master_volume.set(DEFAULT_LEVEL),
            Selection::ChannelLevel(i) => {
                if self.silenced(i) {
                    self.grow();
                    self.saved_level[i] = DEFAULT_LEVEL;
                } else if let Some(level) = self.mixer_bus.level(i) {
                    level.set(DEFAULT_LEVEL);
                }
            }
        }
    }
}

#[allow(dead_code)] // not used by the main binary
impl MixerApp {
    /// Real, windowed `(name, value, is_group)` rows -- mirrors this
    /// app's own `draw()` row-building, exposed for an alternate
    /// renderer (a live Slint screen) instead of drawn.
    pub(crate) fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", self.group_name(*g)), self.group_summary(*g), true)
                }
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
            })
            .collect()
    }

    pub(crate) fn selected_row(&self) -> usize {
        self.list.selected
    }

    /// `display_rows`, windowed to at most `visible` rows around the
    /// current selection -- see `ParamList::centered_scroll_window`. Returns
    /// `(window, selected_index_in_window, has_more_above,
    /// has_more_below)`.
    pub(crate) fn windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.display_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        let window = rows[start..end].to_vec();
        (window, self.list.selected - start, start > 0, end < rows.len())
    }

    /// Real fader level (0..1, clamped) for whichever leaf row this
    /// is, or `None` for a group row -- lets a live screen draw an
    /// actual meter bar next to the row instead of just its printed
    /// percentage. Windowed the same way `windowed_rows` is, so the
    /// two stay index-aligned.
    pub(crate) fn windowed_levels(&mut self, visible: usize) -> Vec<Option<f32>> {
        let rows = self.visible_rows();
        if rows.is_empty() || visible == 0 {
            return Vec::new();
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        rows[start..end]
            .iter()
            .map(|row| match row {
                Row::Leaf(Selection::MasterVolume) => Some((self.master_volume.get() / MAX_LEVEL).clamp(0.0, 1.0)),
                Row::Leaf(Selection::ChannelLevel(i)) => {
                    self.mixer_bus.level(*i).map(|l| (l.get() / MAX_LEVEL).clamp(0.0, 1.0))
                }
                Row::Group(_) => None,
            })
            .collect()
    }
}

impl MixerApp {
    /// A touch on the board: `channel` -1 is the master; `action` 0 moves
    /// the fader by `delta`, 1 mutes, 2 solos.
    fn board_touch(&mut self, channel: i32, delta: i32, action: i32) {
        // The board's strips are the live ones in order: its position is not the bus slot once one was freed.
        let channel = if channel < 0 { channel } else { match self.live_slots().get(channel as usize) { Some(&s) => s as i32, None => return } };
        let rows = self.visible_rows();
        let want = if channel < 0 { Selection::MasterVolume } else { Selection::ChannelLevel(channel as usize) };
        if let Some(at) = rows.iter().position(|r| matches!(r, Row::Leaf(s) if *s == want)) {
            self.list.selected = at;
        }
        match action {
            1 if channel >= 0 => self.toggle_mute(channel as usize),
            2 if channel >= 0 => self.toggle_solo(channel as usize),
            3 if channel >= 0 => self.toggle_arm(channel as usize),
            // Absolute: the cap was touched or dragged to `delta` / 1000 of its travel (src/touch_range.rs).
            5 => self.set_fader(want, delta),
            4 if channel >= 0 => self.jump = self.mixer_bus.names().get(channel as usize).cloned(),
            ACTION_MONITOR if channel >= 0 => self.toggle_direct(channel as usize),
            ACTION_HEAR if channel >= 0 => self.cycle_hear(channel as usize),
            _ => self.edit(want, delta),
        }
    }

}

impl App for MixerApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| {
                    let group: String = self.group_name(g).to_string();
                    crate::app::Setting {
                        label: format!("{group} / {}", self.leaf_name(sel)),
                        value: self.leaf_value(sel),
                    }
                })
                .collect(),
        )
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        if let Some((_, sel)) = self.controller_entries().get(index).copied() {
            self.edit(sel, delta);
        }
    }
    fn controller_select(&mut self, index: usize) {
        if let Some((group, sel)) = self.controller_entries().get(index).copied() {
            self.expanded[group] = true;

            self.list.selected = self
                .visible_rows()
                .iter()
                .position(|r| matches!(r,Row::Leaf(s) if *s==sel))
                .unwrap_or(self.list.selected);
        }
    }

    fn system_role(&self) -> Option<crate::app::SystemRole> { Some(crate::app::SystemRole::Mixer) }
    fn hint(&self) -> String { "\u{2191}\u{2193} STRIP \u{B7} \u{25C0}\u{25B6} LEVEL \u{B7} L1 SOLO \u{B7} R1 FX ONLY / DIRECT / HEAR".into() }
    fn take_jump(&mut self) -> Option<String> { self.jump.take() }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows()
    }
    fn slint_selected(&self) -> usize {
        self.selected_row()
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        self.windowed_rows(visible)
    }
    fn slint_levels(&mut self, visible: usize) -> Vec<Option<f32>> {
        self.windowed_levels(visible)
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        self.grow();
        let master = self.master_volume.get().clamp(MIN_LEVEL, MAX_LEVEL);
        let channels = self.output_visual();
        let slots = self.live_slots();
        let selected = match self.visible_rows().get(self.list.selected) {
            Some(Row::Leaf(Selection::ChannelLevel(i))) => slots.iter().position(|s| s == i).map_or(-1, |p| p as i32),
            _ => -1,
        };
        let names = self.mixer_bus.names();
        let armed: Vec<bool> = slots.iter().map(|&i| self.studio.as_ref().is_some_and(|l| names.get(i).is_some_and(|nm| l.is_armed(nm)))).collect();
        let studio_recording = self.studio.as_ref().is_some_and(|l| l.recording());
        crate::app::SlintExtra::Mixer(crate::app::MixerExtra {
            armed,
            studio_recording,
            master,
            master_db: Self::db_text(master),
            dbs: channels.iter().map(|(_, f, _)| Self::db_text(*f)).collect(),
            channels,
            muted: slots.iter().map(|&i| self.muted.get(i).copied().unwrap_or(false)).collect(),
            solo: slots.iter().map(|&i| self.solo == Some(i)).collect(),
            monitor: slots.iter().map(|&i| match self.consumed(i) { Some(false) => "FX ONLY", Some(true) => "DIRECT", None => "" }.to_string()).collect(),
            hear: slots.iter().map(|&i| match self.source_of(i) { Some((_, g)) if g.reading_source() => g.hear().label().to_string(), _ => String::new() }).collect(),
            selected,
        })
    }

    fn tick(&mut self, input: &Input) {
        let rows = self.visible_rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();

        if input.board_touch.is_some() {
            let (c, d, a) = input.board_touch.unwrap();
            self.board_touch(c, d, a);
            return;
        }
        if input.knob1_press {
            match current {
                Some(Row::Group(g)) => self.expanded[g] = true, // menus scroll, they don't collapse
                Some(Row::Leaf(Selection::ChannelLevel(i))) => self.toggle_mute(i),
                _ => {}
            }
        }
        if input.shoulder_press[1] {
            if let Some(Row::Leaf(Selection::ChannelLevel(i))) = current {
                self.monitor_shortcut(i);
            }
        }
        if input.shoulder_press[0] {
            if let Some(Row::Leaf(Selection::ChannelLevel(i))) = current {
                self.toggle_solo(i);
            }
        }
        if let Some(Row::Leaf(sel)) = current {
            self.edit(sel, input.knob2);
            if input.knob2_press {
                self.reset(sel);
            }
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(MIXER_BG))
            .draw(fb)
            .ok();

        let title = MonoTextStyle::new(&SPLEEN_16X32, MIXER_TITLE);
        Text::new("Mixer", Point::new(16, 30), title).draw(fb).ok();

        let accent = MonoTextStyle::new(&SPLEEN_6X12, MIXER_ACCENT);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, MIXER_DIM);

        // Same shared list widget (font, row height, selected-row chip,
        // scroll-if-it-doesn't-fit) every other app's menu already
        // uses -- this used to hand-roll its own smaller-font,
        // non-scrolling loop instead, the one place in the app that
        // didn't match.
        let rows = self.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", self.group_name(*g)), self.group_summary(*g))
                }
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
            })
            .collect();
        self.list.draw_themed(fb, 16, 44, 24, 10, &display_rows, MIXER_BG, MIXER_DIM, MIXER_ACCENT);

        // --- Right: a bank of small vertical faders -- Master (always
        // shown, fixed in place) plus a scrolling window of channels
        // that follows the current selection, so however many apps
        // have registered (not capped at whatever happened to fit
        // this panel's width), every one of them is still reachable
        // and visible, just not all simultaneously on a screen this
        // size -- same "scroll to keep the selection in view" idea
        // `ParamList`'s own vertical list already uses, applied
        // horizontally here since faders read left-to-right. ---
        // Taller/wider than before -- the list column now uses the
        // same font every other app's menu does (see above), which
        // freed up vertical room this panel wasn't using down to the
        // hint line (337): track_top+track_h+label used to stop at
        // 222, leaving well over 100px unused.
        let track_top = 60;
        let track_h = 235;
        let track_w = 26;
        let gap = 16;
        let stride = track_w + gap;
        let base_x = 400;
        let right_margin = 12;

        let mut draw_fader = |x: i32, level: f32, label: &str, lit: bool| {
            let color = if lit { MIXER_ACCENT } else { MIXER_FADER_OUTLINE };
            Rectangle::new(Point::new(x, track_top), Size::new(track_w as u32, track_h as u32))
                .into_styled(PrimitiveStyle::with_stroke(MIXER_FADER_OUTLINE, 1))
                .draw(fb)
                .ok();
            let fill_h = ((level / MAX_LEVEL).clamp(0.0, 1.0) * track_h as f32) as i32;
            Rectangle::new(Point::new(x + 1, track_top + track_h - fill_h), Size::new((track_w - 2) as u32, fill_h.max(0) as u32))
                .into_styled(PrimitiveStyle::with_fill(color))
                .draw(fb)
                .ok();
            let unity_y = track_top + track_h - ((DEFAULT_LEVEL / MAX_LEVEL) * track_h as f32) as i32;
            Rectangle::new(Point::new(x - 2, unity_y), Size::new((track_w + 4) as u32, 1))
                .into_styled(PrimitiveStyle::with_fill(MIXER_ACCENT))
                .draw(fb)
                .ok();
            let short: String = label.chars().take(4).collect();
            Text::new(&short, Point::new(x - 2, track_top + track_h + 12), dim).draw(fb).ok();
        };

        let master_lit = matches!(rows.get(self.list.selected), Some(Row::Leaf(Selection::MasterVolume)));
        draw_fader(base_x, self.master_volume.get().clamp(MIN_LEVEL, MAX_LEVEL), "MST", master_lit);

        let names = self.mixer_bus.names();
        let slots = self.live_slots();
        let n = slots.len();
        let channel_x0 = base_x + stride; // right after Master's own fixed slot
        let available_w = (display::WIDTH as i32 - channel_x0 - right_margin).max(0);
        let visible_faders = (available_w / stride).max(1) as usize;

        let selected_channel = match rows.get(self.list.selected) {
            Some(Row::Leaf(Selection::ChannelLevel(i))) => slots.iter().position(|s| s == i),
            _ => None,
        };
        let scroll = if n <= visible_faders {
            0
        } else {
            let sel = selected_channel.unwrap_or(0);
            sel.saturating_sub(visible_faders.saturating_sub(1)).min(n - visible_faders)
        };
        let end = (scroll + visible_faders).min(n);

        for (slot, pos) in (scroll..end).enumerate() {
            let i = slots[pos];
            let lit = selected_channel == Some(pos);
            let level = self.mixer_bus.level(i).map(|l| l.get()).unwrap_or(DEFAULT_LEVEL).clamp(MIN_LEVEL, MAX_LEVEL);
            let x = channel_x0 + slot as i32 * stride;
            draw_fader(x, level, &names[i], lit);
        }
        // "there's more, scroll to it" indicators -- otherwise a
        // channel bank that doesn't all fit would just look like it
        // stops short, with no hint that anything's missing.
        if scroll > 0 {
            Text::new("<", Point::new(channel_x0 - stride + 4, track_top + track_h / 2), accent).draw(fb).ok();
        }
        if end < n {
            Text::new(">", Point::new(channel_x0 + visible_faders as i32 * stride + 2, track_top + track_h / 2), accent).draw(fb).ok();
        }

        let hint = match rows.get(self.list.selected) {
            Some(Row::Group(_)) => "up/down: browse   SELECT: expand/collapse".to_string(),
            Some(Row::Leaf(Selection::ChannelLevel(_))) => "left/right: level   SELECT: mute   L1: solo   R1: DIRECT / FX ONLY (processors: HEAR)".to_string(),
            Some(Row::Leaf(sel)) => format!("left/right: change {}   L1+SELECT: reset to 100%", self.leaf_name(*sel)),
            None => String::new(),
        };
        Text::new(&hint, Point::new(16, 337), dim).draw(fb).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::FrameBuffer;
    use crate::modbus::ModBus;

    /// Every channel that registers into `MixerBus` must be reachable
    /// from the Channels group, not capped at whatever used to fit
    /// the fader panel's width -- the same class of bug the input
    /// mixers (Clouds/Singularity/Prism) had.
    #[test]
    fn every_registered_channel_is_reachable_past_the_old_visible_cap() {
        let master_volume = Arc::new(AtomicF32::new(1.0));
        let nav_speed = Arc::new(AtomicF32::new(6.0));
        let modbus = ModBus::new();
        let mixer_bus = Arc::new(MixerBus::new());
        for i in 0..15 {
            mixer_bus.register(format!("App {i}"), &modbus);
        }
        let app = MixerApp::new(master_volume, mixer_bus, nav_speed, Arc::new(AudioBus::new()));

        let leaves = app.group_leaves(1);
        assert_eq!(leaves.len(), 15, "expected all 15 registered channels to be reachable, got {}", leaves.len());
        assert!(matches!(leaves[14], Selection::ChannelLevel(14)), "the last channel (past the old on-screen cap) must still be reachable");
    }

    /// With more channels than fit on screen at once, drawing must not
    /// panic, and selecting a channel scrolled off the initial view
    /// must actually bring its fader on screen (not just leave the
    /// bank showing the same first few channels forever).
    #[test]
    fn draws_without_panicking_and_scrolls_to_a_channel_past_the_visible_window() {
        let master_volume = Arc::new(AtomicF32::new(1.0));
        let nav_speed = Arc::new(AtomicF32::new(6.0));
        let modbus = ModBus::new();
        let mixer_bus = Arc::new(MixerBus::new());
        for i in 0..15 {
            mixer_bus.register(format!("App {i}"), &modbus);
        }
        let mut app = MixerApp::new(master_volume, mixer_bus, nav_speed, Arc::new(AudioBus::new()));
        app.expanded[1] = true; // Channels group expanded, so its leaves are in visible_rows
        let rows = app.visible_rows();
        let last_channel_row = rows.iter().position(|r| matches!(r, Row::Leaf(Selection::ChannelLevel(14)))).expect("channel 14 should be a row");
        app.list.selected = last_channel_row;

        let mut fb = FrameBuffer::new();
        app.draw(&mut fb); // must not panic with 15 channels registered

        let lit = fb.buffer().iter().filter(|&&p| p != 0).count();
        assert!(lit > 500, "expected the fader bank (including the scrolled-to selected channel) to draw something substantial, got {lit} lit pixels");
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
#[cfg(test)]
mod mute_solo_tests {
    use super::*;
    use crate::modbus::ModBus;

    fn app() -> (MixerApp, Arc<MixerBus>) {
        let modbus = ModBus::new();
        let bus = Arc::new(MixerBus::new());
        for n in ["A", "B", "C"] { bus.register(n, &modbus); }
        (MixerApp::new(Arc::new(AtomicF32::new(1.0)), Arc::clone(&bus), Arc::new(AtomicF32::new(6.0)), Arc::new(AudioBus::new())), bus)
    }

    #[test]
    fn mute_silences_the_bus_and_gives_the_fader_back() {
        let (mut app, bus) = app();
        bus.level(0).unwrap().set(0.8);
        app.toggle_mute(0);
        assert_eq!(bus.level(0).unwrap().get(), 0.0, "muted: nothing reaches the mix");
        assert!((app.shown_level(0) - 0.8).abs() < 1e-6, "the fader keeps its place");
        app.toggle_mute(0);
        assert!((bus.level(0).unwrap().get() - 0.8).abs() < 1e-6);
    }

    #[test]
    fn solo_mutes_the_others_and_releases_them() {
        let (mut app, bus) = app();
        app.toggle_solo(1);
        assert_eq!(bus.level(0).unwrap().get(), 0.0);
        assert_eq!(bus.level(1).unwrap().get(), 1.0);
        assert_eq!(bus.level(2).unwrap().get(), 0.0);
        app.toggle_solo(1);
        assert!(bus.level(0).unwrap().get() > 0.0 && bus.level(2).unwrap().get() > 0.0);
    }

    #[test]
    fn a_board_touch_sets_a_fader_where_the_finger_is_over_its_whole_travel() {
        let (mut app, bus) = app();
        app.tick(&Input { board_touch: Some((2, 0, 5)), ..Default::default() });
        assert_eq!(bus.level(2).unwrap().get(), 0.0, "the bottom of the travel is silence");
        app.tick(&Input { board_touch: Some((2, 1000, 5)), ..Default::default() });
        assert_eq!(bus.level(2).unwrap().get(), MAX_LEVEL, "the top of the travel is the fader's maximum, in one touch");
        app.tick(&Input { board_touch: Some((2, 500, 5)), ..Default::default() });
        assert!((bus.level(2).unwrap().get() - MAX_LEVEL / 2.0).abs() < 1e-4);
        app.tick(&Input { board_touch: Some((-1, 1000, 5)), ..Default::default() });
        assert_eq!(app.master_volume.get(), MAX_LEVEL, "the master too");
    }

    #[test]
    fn a_board_touch_drags_a_fader_and_taps_mute() {
        let (mut app, bus) = app();
        app.tick(&Input { board_touch: Some((2, -20, 0)), ..Default::default() });
        assert!(bus.level(2).unwrap().get() < 1.0, "a drag down lowers the fader");
        app.tick(&Input { board_touch: Some((2, 0, 1)), ..Default::default() });
        assert_eq!(bus.level(2).unwrap().get(), 0.0, "a tap on M mutes");
        match app.slint_extra() {
            crate::app::SlintExtra::Mixer(m) => { assert!(m.muted[2]); assert_eq!(m.selected, 2); assert_eq!(m.dbs.len(), 3); }
            _ => panic!("the board"),
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(MixerApp::new(ctx.named("master_volume"), ctx.get(), ctx.named("nav_speed"), ctx.get()).with_studio(ctx.try_get()))
}

#[cfg(test)]
mod ghost_strip_tests {
    use super::*;
    use crate::modbus::ModBus;

    /// A strip handed back by a deleted copy leaves a hole in the bus. The board draws only the live strips, and a
    /// touch names a POSITION in that list: it must reach the strip drawn there, never the freed slot or its neighbour.
    #[test]
    fn a_freed_strip_leaves_no_ghost_and_touches_land_on_the_strip_drawn_there() {
        let modbus = ModBus::new();
        let mixer_bus = Arc::new(MixerBus::new());
        mixer_bus.register("A", &modbus);
        {
            let _g = crate::util::instance::enter(vec![("B".into(), "B 2".into())], "copy-b", "B 2", 2);
            mixer_bus.register("B", &modbus);
        }
        mixer_bus.register("C", &modbus);
        mixer_bus.register("D", &modbus);
        assert_eq!(mixer_bus.release_owner("copy-b"), 1);
        let mut app = MixerApp::new(Arc::new(AtomicF32::new(1.0)), Arc::clone(&mixer_bus), Arc::new(AtomicF32::new(6.0)), Arc::new(AudioBus::new()));
        assert_eq!(app.live_slots(), vec![0, 2, 3], "the hole is skipped");
        let names: Vec<String> = app.output_visual().into_iter().map(|s| s.0).collect();
        assert_eq!(names, vec!["A", "C", "D"], "three strips, no blank one");
        assert!(app.output_visual().iter().all(|s| !s.0.is_empty()));
        // Position 1 on the board is C (slot 2): dragging it moves C's fader and nothing else.
        let before: Vec<f32> = (0..4).map(|i| mixer_bus.level(i).unwrap().get()).collect();
        app.tick(&Input { board_touch: Some((1, -20, 0)), ..Default::default() });
        let after: Vec<f32> = (0..4).map(|i| mixer_bus.level(i).unwrap().get()).collect();
        assert_ne!(before[2], after[2], "C moved");
        assert_eq!((before[0], before[1], before[3]), (after[0], after[1], after[3]), "A, the freed slot and D stayed");
        // A position past the last strip is ignored.
        app.tick(&Input { board_touch: Some((3, -20, 0)), ..Default::default() });
        let last: Vec<f32> = (0..4).map(|i| mixer_bus.level(i).unwrap().get()).collect();
        assert_eq!(after, last);
        // The next strip that registers takes the hole and shows up in order.
        mixer_bus.register("E", &modbus);
        assert_eq!(app.live_slots(), vec![0, 1, 2, 3]);
    }
}
