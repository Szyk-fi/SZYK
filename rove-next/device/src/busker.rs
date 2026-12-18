//! Busker: the pedalboard with a four-track looper at its end, played
//! with one big button per loop.
//!
//! The looper is an ordinary app in the set (`looper` cartridge). It sits
//! after the last pedal, so it records the guitar as the pedals shape it;
//! with no pedals it hears the input itself. Pedals added later go in
//! front of it. Everything stays a normal set: "Look inside" shows the same
//! apps and cables in Patch or Chains.
use crate::{messages::LoopView, space::Space};
use rove_runtime::{
    app_host::{Host, Id},
    looper_app::{
        self,
        looper::{
            self, CLEAR, EMPTY, OVERDUB, OVERDUBBING, PLAY, PLAYING, RECORD, RECORDING, STOP,
            STOPPED, TRACKS, UNDO,
        },
    },
    registry::Registry,
};

pub const APP: &str = looper_app::ID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopAction {
    /// The loop's big button: record, then play, then overdub, then play.
    Press,
    Stop,
    Undo,
    Clear,
}

/// The looper in the set, if there is one.
pub fn looper(space: &Space) -> Option<Id> {
    space.modules().iter().find(|m| m.app == APP).map(|m| m.id)
}

/// What one press of a loop's button does, from what the loop is doing:
/// the order a loop pedal uses (record -> play -> overdub -> play ...).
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

/// Send one loop command, as the mode control's normalized value.
pub fn act(
    host: &mut Host,
    registry: &Registry,
    looper_id: Id,
    track: usize,
    action: LoopAction,
) -> Result<(), String> {
    let key = looper_app::MODES.get(track).ok_or("no such loop")?;
    let status = host
        .report(looper_id, track as u32 * 4 + looper::STATUS)
        .ok_or("the looper is not running")?;
    let mode = match action {
        LoopAction::Press => press(status),
        LoopAction::Stop => STOP,
        LoopAction::Undo => UNDO,
        LoopAction::Clear => CLEAR,
    };
    host.set(registry, looper_id, key, f32::from(mode) / 5.0)
        .map_err(|e| format!("loop: {e:?}"))
}

pub fn set_level(
    host: &mut Host,
    registry: &Registry,
    looper_id: Id,
    track: usize,
    level: f32,
) -> Result<(), String> {
    let key = looper_app::LEVELS.get(track).ok_or("no such loop")?;
    host.set(registry, looper_id, key, level.clamp(0.0, 1.0))
        .map_err(|e| format!("loop level: {e:?}"))
}

/// Every loop's state for the Busker screen.
pub fn view(host: &Host, looper_id: Id) -> Vec<LoopView> {
    let state = host.state(looper_id);
    (0..TRACKS)
        .map(|t| {
            let at = |n: u32| host.report(looper_id, t as u32 * 4 + n).unwrap_or(0.0);
            LoopView {
                status: match at(looper::STATUS) {
                    s if s == RECORDING => "recording",
                    s if s == PLAYING => "playing",
                    s if s == OVERDUBBING => "overdubbing",
                    s if s == STOPPED => "stopped",
                    _ => "empty",
                }
                .into(),
                position: at(looper::POSITION),
                seconds: at(looper::SECONDS),
                can_undo: at(looper::CAN_UNDO) > 0.5,
                level: state
                    .and_then(|s| s.get(looper_app::LEVELS[t]))
                    .unwrap_or(0.0),
            }
        })
        .collect()
}

/// The base loop's length in seconds, 0 while every loop is empty.
pub fn base_seconds(host: &Host, looper_id: Id) -> f32 {
    host.report(looper_id, looper::BASE_SECONDS).unwrap_or(0.0)
}
