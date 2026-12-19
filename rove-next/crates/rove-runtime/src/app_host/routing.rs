//! Bounded preview stereo routing. Topology changes are control-plane only.
use super::{Error, Hear, Host, Id, MAX_INSTANCES, TARGET};
use rove_sdk::{midi::NoteEvent, percussion::Strike, Processor};
use std::collections::BTreeSet;

pub const MAX_AUDIO_PATCHES: usize = 256;
pub const MAX_PERCUSSION_STRIKES: usize = 64;
pub const MAX_TIMED_NOTES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedStrike {
    pub offset: usize,
    pub strike: Strike,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedNote {
    pub offset: usize,
    pub target: Id,
    pub note: NoteEvent,
}

fn order(ids: impl Iterator<Item = Id>, patches: &BTreeSet<(Id, Id)>) -> Result<Vec<Id>, Error> {
    let mut pending: BTreeSet<_> = ids.collect();
    let mut result = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let next = pending
            .iter()
            .copied()
            .find(|&id| {
                !patches
                    .iter()
                    .any(|&(from, to)| to == id && pending.contains(&from))
            })
            .ok_or(Error::PatchCycle)?;
        pending.remove(&next);
        result.push(next);
    }
    Ok(result)
}

impl Host {
    pub fn audio_endpoints(&self) -> impl Iterator<Item = (Id, bool)> + '_ {
        self.instances
            .iter()
            .filter(|(_, i)| i.state.signal_ports().is_none())
            .map(|(&id, i)| (id, i.state.descriptor().audio_input))
    }

    pub fn audio_patches(&self) -> impl Iterator<Item = (Id, Id)> + '_ {
        self.audio_patches.iter().copied()
    }

    pub fn connect_audio(&mut self, from: Id, to: Id) -> Result<(), Error> {
        let source = self.state(from).ok_or(Error::UnknownInstance)?;
        let target = self.state(to).ok_or(Error::UnknownInstance)?;
        if from == to
            || source.signal_ports().is_some()
            || target.signal_ports().is_some()
            || !target.descriptor().audio_input
            || self.audio_patches.contains(&(from, to))
        {
            return Err(Error::InvalidPatch);
        }
        if self.audio_patches.len() >= MAX_AUDIO_PATCHES {
            return Err(Error::Capacity);
        }
        let mut candidate = self.audio_patches.clone();
        candidate.insert((from, to));
        let next = order(self.instances.keys().copied(), &candidate)?;
        self.audio_patches = candidate;
        self.render_order = next;
        Ok(())
    }

    pub fn disconnect_audio(&mut self, from: Id, to: Id) -> Result<(), Error> {
        if !self.audio_patches.contains(&(from, to)) {
            return Err(Error::InvalidPatch);
        }
        let mut candidate = self.audio_patches.clone();
        candidate.remove(&(from, to));
        let next = order(self.instances.keys().copied(), &candidate)?;
        self.audio_patches = candidate;
        self.render_order = next;
        Ok(())
    }

    pub(super) fn rebuild_render_order(&mut self) -> Result<(), Error> {
        self.render_order = order(self.instances.keys().copied(), &self.audio_patches)?;
        Ok(())
    }

    /// Each active engine ticks once per block in validated topological order.
    /// Patch sends are protected pre-fader signals; mixer strips affect direct
    /// master contributions only. Suspended sources send silence.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), Error> {
        self.render_rhythm(left, right)
    }

    pub fn accepts_percussion(&self, id: Id) -> bool {
        self.instances
            .get(&id)
            .and_then(|i| i.engine.as_ref())
            .is_some_and(|engine| engine.supports_percussion())
    }

    /// One explicitly selected destination; all events are checked before
    /// any engine or output buffer is touched. Only this engine's processing
    /// is split, so CV evaluation and other engines keep their block cadence.
    pub fn render_with_percussion(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        id: Id,
        events: &[TimedStrike],
    ) -> Result<(), Error> {
        if self.rhythm_status().is_some_and(|s| s.running) {
            return Err(Error::InvalidPerformance);
        }
        if left.len() != right.len()
            || left.len() > TARGET.max_frames
            || events.len() > MAX_PERCUSSION_STRIKES
            || events
                .iter()
                .any(|e| e.offset >= left.len() || !e.strike.valid())
            || events.windows(2).any(|p| p[0].offset > p[1].offset)
        {
            return Err(Error::InvalidBlock);
        }
        let instance = self.instances.get(&id).ok_or(Error::UnknownInstance)?;
        let engine = instance.engine.as_ref().ok_or(Error::Suspended)?;
        if !engine.supports_percussion() {
            return Err(Error::InvalidPerformance);
        }
        self.render_inner(left, right, Some((id, events)))
    }

    /// Sample-offset note routing to explicitly selected running instruments.
    /// The complete event list is validated before any audio state changes.
    /// Internal rhythm transport is deliberately mutually exclusive for now.
    pub fn render_with_notes(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        notes: &[TimedNote],
    ) -> Result<(), Error> {
        if self.rhythm_status().is_some_and(|s| s.running) {
            return Err(Error::InvalidPerformance);
        }
        if left.len() != right.len()
            || left.len() > TARGET.max_frames
            || notes.len() > MAX_TIMED_NOTES
            || notes
                .iter()
                .any(|e| e.offset >= left.len() || !e.note.valid())
            || notes.windows(2).any(|p| p[0].offset > p[1].offset)
        {
            return Err(Error::InvalidBlock);
        }
        for event in notes {
            let target = self
                .instances
                .get(&event.target)
                .ok_or(Error::UnknownInstance)?;
            if target.engine.is_none() {
                return Err(Error::Suspended);
            }
            if !target.state.descriptor().note_input {
                return Err(Error::InvalidPerformance);
            }
        }
        self.render_scheduled(left, right, None, notes)
    }

    pub(super) fn render_inner(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        scheduled: Option<(Id, &[TimedStrike])>,
    ) -> Result<(), Error> {
        self.render_scheduled(left, right, scheduled, &[])
    }

    fn render_scheduled(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        scheduled: Option<(Id, &[TimedStrike])>,
        notes: &[TimedNote],
    ) -> Result<(), Error> {
        left.fill(0.0);
        right.fill(0.0);
        if left.len() != right.len() || left.len() > TARGET.max_frames {
            return Err(Error::InvalidBlock);
        }
        if !left.is_empty() {
            self.apply_modulations()?;
        }
        let solo = self
            .instances
            .values()
            .any(|i| i.engine.is_some() && i.solo && !i.mute);
        // Owned by the host so a session of many apps neither grows the audio
        // thread's stack nor clears blocks it does not use this time.
        let blocks = &mut self.blocks[..self.render_order.len().min(MAX_INSTANCES)];
        for [l, r] in blocks.iter_mut() {
            l[..left.len()].fill(0.0);
            r[..right.len()].fill(0.0);
        }
        for (index, &id) in self.render_order.iter().enumerate() {
            let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
            i.peak = 0.0;
            let Some(engine) = &mut i.engine else {
                continue;
            };
            let (previous, current) = blocks.split_at_mut(index);
            let [l, r] = &mut current[0];
            let (l, r) = (&mut l[..left.len()], &mut r[..right.len()]);
            for (&source, [source_l, source_r]) in self.render_order[..index].iter().zip(previous) {
                if self.audio_patches.contains(&(source, id)) {
                    for ((a, b), (&x, &y)) in l
                        .iter_mut()
                        .zip(r.iter_mut())
                        .zip(source_l.iter().zip(source_r.iter()))
                    {
                        *a += x;
                        *b += y;
                    }
                }
            }
            // The processor always runs and its output is always the cable
            // signal. Only the master contribution uses the monitor choice.
            if i.live_input && self.input_frames == l.len() {
                let [in_l, in_r] = &*self.input;
                for ((a, b), (&x, &y)) in l
                    .iter_mut()
                    .zip(r.iter_mut())
                    .zip(in_l.iter().zip(in_r.iter()))
                {
                    *a += x;
                    *b += y;
                }
            }
            i.view.input(l, r);
            let mut dry_l = [0.0; TARGET.max_frames];
            let mut dry_r = [0.0; TARGET.max_frames];
            if i.hear != Hear::Processed {
                dry_l[..l.len()].copy_from_slice(l);
                dry_r[..r.len()].copy_from_slice(r);
            }
            if i.bypass {
                // True bypass for the signal; the engine still runs on
                // silence so its tail drains instead of waiting, frozen, to
                // come back when the switch is pressed again.
                let mut idle_l = [0.0; TARGET.max_frames];
                let mut idle_r = [0.0; TARGET.max_frames];
                engine.process(&mut idle_l[..l.len()], &mut idle_r[..r.len()]);
            } else if let Some((_, events)) = scheduled.filter(|(target, _)| *target == id) {
                let mut start = 0;
                for e in events {
                    if e.offset > start {
                        engine.process(&mut l[start..e.offset], &mut r[start..e.offset]);
                    }
                    engine.percussion(e.strike).map_err(Error::Engine)?;
                    start = e.offset;
                }
                if start < l.len() {
                    engine.process(&mut l[start..], &mut r[start..]);
                }
            } else {
                let mut start = 0;
                for event in notes.iter().filter(|event| event.target == id) {
                    if event.offset > start {
                        engine.process(&mut l[start..event.offset], &mut r[start..event.offset]);
                    }
                    engine.note(event.note).map_err(Error::Engine)?;
                    start = event.offset;
                }
                if start < l.len() {
                    engine.process(&mut l[start..], &mut r[start..]);
                }
            }
            let gain = if !i.direct || i.mute || (solo && !i.solo) {
                0.0
            } else {
                i.level
            };
            for (frame, ((out_l, out_r), (&wet_l, &wet_r))) in left
                .iter_mut()
                .zip(right.iter_mut())
                .zip(l.iter().zip(r.iter()))
                .enumerate()
            {
                let sample_l = i.hear.mix(wet_l, dry_l[frame]);
                let sample_r = i.hear.mix(wet_r, dry_r[frame]);
                i.peak = i.peak.max(sample_l.abs()).max(sample_r.abs());
                i.view.output(sample_l, sample_r);
                *out_l += sample_l * gain;
                *out_r += sample_r * gain;
            }
        }
        for sample in left.iter_mut().chain(right.iter_mut()) {
            *sample *= self.master;
        }
        self.protection.process(left, right);
        Ok(())
    }
}
