//! Bounded preview stereo routing. Topology changes are control-plane only.
use super::{Error, Hear, Host, Id, MAX_INSTANCES, TARGET};
use rove_sdk::Processor;
use std::collections::BTreeSet;

pub const MAX_AUDIO_PATCHES: usize = 64;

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
        let mut blocks = [[[0.0; TARGET.max_frames]; 2]; MAX_INSTANCES];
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
            let mut dry_l = [0.0; TARGET.max_frames];
            let mut dry_r = [0.0; TARGET.max_frames];
            if i.hear != Hear::Processed {
                dry_l[..l.len()].copy_from_slice(l);
                dry_r[..r.len()].copy_from_slice(r);
            }
            engine.process(l, r);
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
