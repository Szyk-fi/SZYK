//! Afterimage device control-plane: focused routing, bank workflow, MIDI and pads.
use crate::{
    afterimage_bank::{Bank, Preset, SLOTS},
    afterimage_midi::{self as midi, Message, Tempo},
    app_host::{Host, Id},
    registry::Registry,
};
use rove_sdk::{PhraseState, TARGET};
use std::path::Path;

#[derive(Clone, Debug)]
pub enum AfterimageCommand {
    Select(u8),
    Recall,
    Copy,
    Save,
    Transfer,
    Tap,
    Expression(u8),
    Channel(u8),
    Clock(bool),
    NextInput,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AfterimageView {
    pub scene: usize,
    pub variant: usize,
    pub phrase: String,
    pub seconds: f32,
    pub slot: u8,
    pub occupied: bool,
    pub copied: bool,
    pub expression: u8,
    pub channel: u8,
    pub clock: bool,
    pub input: String,
}

pub struct Session {
    bank: Bank,
    clipboard: Option<Preset>,
    occupied: [bool; SLOTS as usize],
    selected: u8,
    channel: u8,
    expression: u8,
    clock: bool,
    tempo: Tempo,
    tap_origin: std::time::Instant,
    burst_owner: Option<Id>,
}

fn err(e: impl std::fmt::Debug) -> String {
    format!("Afterimage: {e:?}")
}

impl Session {
    pub fn new(path: &Path) -> Result<Self, String> {
        let bank = Bank::open(path).map_err(err)?;
        let mut occupied = [false; SLOTS as usize];
        for (slot, item) in occupied.iter_mut().enumerate() {
            *item = bank.occupied(slot as u8).map_err(err)?;
        }
        Ok(Self {
            bank,
            occupied,
            clipboard: None,
            selected: 0,
            channel: 0,
            expression: 0,
            clock: false,
            tempo: Tempo::default(),
            tap_origin: std::time::Instant::now(),
            burst_owner: None,
        })
    }

    pub fn view(&self, host: &Host, id: Id) -> Option<AfterimageView> {
        if !host.is_afterimage(id) {
            return None;
        }
        let state = host.state(id)?;
        let (phrase, frames) = host.afterimage_status(id)?;
        Some(AfterimageView {
            scene: state.get("scene")?.round() as usize,
            variant: state.get("variant")?.round() as usize,
            phrase: match phrase {
                PhraseState::Empty => "Empty",
                PhraseState::Recording => "Recording",
                PhraseState::Playing => "Playing",
                PhraseState::Overdub => "Overdub",
                PhraseState::Stopped => "Stopped",
            }
            .into(),
            seconds: frames as f32 / TARGET.sample_rate as f32,
            slot: self.selected,
            occupied: self.occupied[usize::from(self.selected)],
            copied: self.clipboard.is_some(),
            expression: self.expression,
            channel: self.channel,
            clock: self.clock,
            input: self.input_label(host, id),
        })
    }

    fn input_source(&self, host: &Host, id: Id) -> Option<Id> {
        host.audio_patches()
            .find_map(|(source, target)| (target == id).then_some(source))
    }

    fn input_label(&self, host: &Host, id: Id) -> String {
        self.input_source(host, id)
            .and_then(|source| host.instances().find(|(i, ..)| *i == source))
            .map_or_else(|| "No send".into(), |(_, p, ..)| p.title().into())
    }

    pub fn note_target(&self, host: &Host) -> Option<Id> {
        let focused = host.focus()?;
        if !host.is_afterimage(focused) {
            return Some(focused);
        }
        let source = self.input_source(host, focused)?;
        host.state(source)?
            .descriptor()
            .note_input
            .then_some(source)
    }

    fn next_input(&self, host: &mut Host, id: Id) -> Result<(), String> {
        let sources: Vec<_> = host
            .audio_endpoints()
            .map(|(source, _)| source)
            .filter(|&source| source != id)
            .collect();
        let current = self.input_source(host, id);
        let next = if let Some(source) = current {
            sources
                .iter()
                .position(|&s| s == source)
                .and_then(|i| sources.get(i + 1))
                .copied()
        } else {
            sources.first().copied()
        };
        if let Some(next) = next {
            host.connect_audio(next, id).map_err(err)?;
        }
        if let Some(current) = current {
            host.disconnect_audio(current, id).map_err(err)?;
        }
        Ok(())
    }

    fn focused(host: &Host) -> Option<Id> {
        host.focus().filter(|&id| host.is_afterimage(id))
    }

    pub fn command(
        &mut self,
        host: &mut Host,
        r: &Registry,
        command: AfterimageCommand,
    ) -> Result<(), String> {
        let Some(id) = Self::focused(host) else {
            return Ok(());
        };
        match command {
            AfterimageCommand::Select(slot) if slot < SLOTS => self.selected = slot,
            AfterimageCommand::Recall => {
                if let Some(preset) = self.bank.load(self.selected).map_err(err)? {
                    host.afterimage_recall(r, id, &preset).map_err(err)?;
                }
            }
            AfterimageCommand::Copy => {
                self.clipboard = Some(host.afterimage_capture(id).map_err(err)?)
            }
            AfterimageCommand::Save => {
                // Copy is optional: directly save the current state if the
                // clipboard is empty. A copied preset stays independent.
                let current;
                let data = if let Some(data) = self.clipboard.as_ref() {
                    data
                } else {
                    current = host.afterimage_capture(id).map_err(err)?;
                    &current
                };
                self.bank.save(self.selected, data).map_err(err)?;
                self.occupied[usize::from(self.selected)] = true;
                self.clipboard = None;
            }
            AfterimageCommand::Transfer => {
                let preset = self.clipboard.as_ref().ok_or("Copy a phrase first")?;
                host.afterimage_transfer(id, &preset.audio).map_err(err)?;
            }
            AfterimageCommand::Tap => {
                let stamp =
                    u64::try_from(self.tap_origin.elapsed().as_micros()).unwrap_or(u64::MAX);
                self.tap(host, id, stamp)?;
            }
            AfterimageCommand::Expression(target)
                if usize::from(target) < midi::EXPRESSION_NAMES.len() =>
            {
                self.expression = target
            }
            AfterimageCommand::Channel(channel) if channel < 16 => self.channel = channel,
            AfterimageCommand::NextInput => self.next_input(host, id)?,
            AfterimageCommand::Clock(enabled) => {
                self.clock = enabled;
                self.tempo.reset_clock();
            }
            _ => return Err("Invalid Afterimage setting".into()),
        }
        Ok(())
    }

    fn tap(&mut self, host: &mut Host, id: Id, stamp: u64) -> Result<(), String> {
        if !self.clock {
            if let Some(bpm) = self.tempo.tap(stamp) {
                host.afterimage_parameter(id, midi::TEMPO_ID, bpm)
                    .map_err(err)?;
            }
        }
        Ok(())
    }

    fn dispatch(
        &mut self,
        host: &mut Host,
        r: &Registry,
        id: Id,
        message: Message,
        stamp: u64,
    ) -> Result<(), String> {
        match message {
            Message::Parameter {
                id: parameter,
                value,
            } => host.afterimage_parameter(id, parameter, value).map_err(err),
            Message::PhraseCommand(command) => host.afterimage_command(id, command).map_err(err),
            Message::Scene { scene, variant } => {
                host.afterimage_scene(id, scene, variant).map_err(err)
            }
            Message::UserSlot(slot) => {
                self.selected = slot;
                self.command(host, r, AfterimageCommand::Recall)
            }
            Message::CopyPreset => self.command(host, r, AfterimageCommand::Copy),
            Message::SavePreset => self.command(host, r, AfterimageCommand::Save),
            Message::Tap => self.tap(host, id, stamp),
        }
    }

    pub fn cc(
        &mut self,
        host: &mut Host,
        r: &Registry,
        event: (u8, u8, u8, u64),
    ) -> Result<(), String> {
        let (channel, number, value, stamp) = event;
        if channel != self.channel {
            return Ok(());
        }
        if let Some(id) = Self::focused(host) {
            let message = if number == 4 {
                midi::expression(usize::from(self.expression), value)
            } else {
                midi::cc(number, value)
            };
            if let Some(message) = message {
                self.dispatch(host, r, id, message, stamp)?;
            }
        }
        Ok(())
    }

    pub fn program(
        &mut self,
        host: &mut Host,
        r: &Registry,
        channel: u8,
        program: u8,
    ) -> Result<(), String> {
        if channel == self.channel {
            if let (Some(id), Some(message)) = (
                Self::focused(host),
                program.checked_add(1).and_then(midi::program),
            ) {
                self.dispatch(host, r, id, message, 0)?;
            }
        }
        Ok(())
    }

    pub fn realtime(&mut self, host: &mut Host, status: u8, stamp: u64) -> Result<(), String> {
        if self.clock {
            if status == 0xF8 {
                if let (Some(id), Some(bpm)) = (Self::focused(host), self.tempo.pulse(stamp)) {
                    host.afterimage_parameter(id, midi::TEMPO_ID, bpm)
                        .map_err(err)?;
                }
            } else {
                self.tempo.reset_clock();
            }
        }
        Ok(())
    }

    /// The 4x4 pad surface is an actual effect launcher with momentary burst.
    pub fn pad(&mut self, host: &mut Host, index: u8, pressed: bool) -> Result<(), String> {
        if !pressed {
            if index == 12 {
                return self.release_burst(host);
            }
            return Ok(());
        }
        let Some(id) = Self::focused(host) else {
            return Ok(());
        };
        let state = host.state(id).ok_or("No Afterimage state")?;
        let variant = state.get("variant").unwrap_or(0.0).round() as u8;
        let scene = state.get("scene").unwrap_or(0.0).round() as u8;
        let burst = midi::loop_burst(state);
        match index {
            0..=10 => host.afterimage_scene(id, index, variant).map_err(err),
            11 => host
                .afterimage_scene(id, scene, (variant + 1) % 4)
                .map_err(err),
            12 => {
                host.afterimage_command(id, 1).map_err(err)?;
                if burst {
                    self.burst_owner = Some(id);
                }
                Ok(())
            }
            13 => host.afterimage_command(id, 2).map_err(err),
            14 => host.afterimage_command(id, 3).map_err(err),
            15 => host.afterimage_command(id, 4).map_err(err),
            _ => Ok(()),
        }
    }

    pub fn release_burst(&mut self, host: &mut Host) -> Result<(), String> {
        if let Some(id) = self.burst_owner.take() {
            if host.is_afterimage(id) {
                host.afterimage_command(id, 2).map_err(err)?;
            }
        }
        Ok(())
    }
}
