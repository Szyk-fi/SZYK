//! Trusted six-operator FM cartridge schema and portable patch authoring.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::fm_instrument::{
    factory,
    patch_controls::{self, Instrument, Settings, FACTORY_ID, FIELDS},
    FmPatch, GAIN_ID,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};
use std::fmt::Write as _;

pub const ID: &str = "fm_six";

pub mod envelope;
pub mod topology;

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: if local_id == GAIN_ID {
                "linear"
            } else {
                "index"
            },
            min,
            max,
            default,
            scale: Scale::Linear,
            smoothing_ms: if local_id == GAIN_ID { 5.0 } else { 0.0 },
        },
        update: Update::Live,
    }
}

const fn field(local_id: u32, id: &'static str, name: &'static str, max: f32) -> Control {
    control(local_id, id, name, -1.0, max, -1.0)
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE FM Six",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN_ID, "gain", "Gain", 0.0, 1.0, 0.8),
        control(
            FACTORY_ID,
            "factory",
            "Factory Voice (0-7)",
            0.0,
            (factory::COUNT - 1) as f32,
            0.0,
        ),
        field(2, "op6_rate1", "Rate 1", 99.0),
        field(3, "op6_rate2", "Rate 2", 99.0),
        field(4, "op6_rate3", "Rate 3", 99.0),
        field(5, "op6_rate4", "Rate 4", 99.0),
        field(6, "op6_level1", "Level 1", 99.0),
        field(7, "op6_level2", "Level 2", 99.0),
        field(8, "op6_level3", "Level 3", 99.0),
        field(9, "op6_level4", "Level 4", 99.0),
        field(10, "op6_breakpoint", "Breakpoint", 99.0),
        field(11, "op6_left_depth", "Left Depth", 99.0),
        field(12, "op6_right_depth", "Right Depth", 99.0),
        field(13, "op6_left_curve", "Left Curve", 3.0),
        field(14, "op6_right_curve", "Right Curve", 3.0),
        field(15, "op6_rate_scaling", "Rate Scaling", 7.0),
        field(16, "op6_ams", "AM Sensitivity", 3.0),
        field(17, "op6_velocity", "Velocity", 7.0),
        field(18, "op6_output", "Output", 99.0),
        field(19, "op6_mode", "Frequency Mode", 1.0),
        field(20, "op6_coarse", "Coarse", 31.0),
        field(21, "op6_fine", "Fine", 99.0),
        field(22, "op6_detune", "Detune", 14.0),
        field(23, "op5_rate1", "Rate 1", 99.0),
        field(24, "op5_rate2", "Rate 2", 99.0),
        field(25, "op5_rate3", "Rate 3", 99.0),
        field(26, "op5_rate4", "Rate 4", 99.0),
        field(27, "op5_level1", "Level 1", 99.0),
        field(28, "op5_level2", "Level 2", 99.0),
        field(29, "op5_level3", "Level 3", 99.0),
        field(30, "op5_level4", "Level 4", 99.0),
        field(31, "op5_breakpoint", "Breakpoint", 99.0),
        field(32, "op5_left_depth", "Left Depth", 99.0),
        field(33, "op5_right_depth", "Right Depth", 99.0),
        field(34, "op5_left_curve", "Left Curve", 3.0),
        field(35, "op5_right_curve", "Right Curve", 3.0),
        field(36, "op5_rate_scaling", "Rate Scaling", 7.0),
        field(37, "op5_ams", "AM Sensitivity", 3.0),
        field(38, "op5_velocity", "Velocity", 7.0),
        field(39, "op5_output", "Output", 99.0),
        field(40, "op5_mode", "Frequency Mode", 1.0),
        field(41, "op5_coarse", "Coarse", 31.0),
        field(42, "op5_fine", "Fine", 99.0),
        field(43, "op5_detune", "Detune", 14.0),
        field(44, "op4_rate1", "Rate 1", 99.0),
        field(45, "op4_rate2", "Rate 2", 99.0),
        field(46, "op4_rate3", "Rate 3", 99.0),
        field(47, "op4_rate4", "Rate 4", 99.0),
        field(48, "op4_level1", "Level 1", 99.0),
        field(49, "op4_level2", "Level 2", 99.0),
        field(50, "op4_level3", "Level 3", 99.0),
        field(51, "op4_level4", "Level 4", 99.0),
        field(52, "op4_breakpoint", "Breakpoint", 99.0),
        field(53, "op4_left_depth", "Left Depth", 99.0),
        field(54, "op4_right_depth", "Right Depth", 99.0),
        field(55, "op4_left_curve", "Left Curve", 3.0),
        field(56, "op4_right_curve", "Right Curve", 3.0),
        field(57, "op4_rate_scaling", "Rate Scaling", 7.0),
        field(58, "op4_ams", "AM Sensitivity", 3.0),
        field(59, "op4_velocity", "Velocity", 7.0),
        field(60, "op4_output", "Output", 99.0),
        field(61, "op4_mode", "Frequency Mode", 1.0),
        field(62, "op4_coarse", "Coarse", 31.0),
        field(63, "op4_fine", "Fine", 99.0),
        field(64, "op4_detune", "Detune", 14.0),
        field(65, "op3_rate1", "Rate 1", 99.0),
        field(66, "op3_rate2", "Rate 2", 99.0),
        field(67, "op3_rate3", "Rate 3", 99.0),
        field(68, "op3_rate4", "Rate 4", 99.0),
        field(69, "op3_level1", "Level 1", 99.0),
        field(70, "op3_level2", "Level 2", 99.0),
        field(71, "op3_level3", "Level 3", 99.0),
        field(72, "op3_level4", "Level 4", 99.0),
        field(73, "op3_breakpoint", "Breakpoint", 99.0),
        field(74, "op3_left_depth", "Left Depth", 99.0),
        field(75, "op3_right_depth", "Right Depth", 99.0),
        field(76, "op3_left_curve", "Left Curve", 3.0),
        field(77, "op3_right_curve", "Right Curve", 3.0),
        field(78, "op3_rate_scaling", "Rate Scaling", 7.0),
        field(79, "op3_ams", "AM Sensitivity", 3.0),
        field(80, "op3_velocity", "Velocity", 7.0),
        field(81, "op3_output", "Output", 99.0),
        field(82, "op3_mode", "Frequency Mode", 1.0),
        field(83, "op3_coarse", "Coarse", 31.0),
        field(84, "op3_fine", "Fine", 99.0),
        field(85, "op3_detune", "Detune", 14.0),
        field(86, "op2_rate1", "Rate 1", 99.0),
        field(87, "op2_rate2", "Rate 2", 99.0),
        field(88, "op2_rate3", "Rate 3", 99.0),
        field(89, "op2_rate4", "Rate 4", 99.0),
        field(90, "op2_level1", "Level 1", 99.0),
        field(91, "op2_level2", "Level 2", 99.0),
        field(92, "op2_level3", "Level 3", 99.0),
        field(93, "op2_level4", "Level 4", 99.0),
        field(94, "op2_breakpoint", "Breakpoint", 99.0),
        field(95, "op2_left_depth", "Left Depth", 99.0),
        field(96, "op2_right_depth", "Right Depth", 99.0),
        field(97, "op2_left_curve", "Left Curve", 3.0),
        field(98, "op2_right_curve", "Right Curve", 3.0),
        field(99, "op2_rate_scaling", "Rate Scaling", 7.0),
        field(100, "op2_ams", "AM Sensitivity", 3.0),
        field(101, "op2_velocity", "Velocity", 7.0),
        field(102, "op2_output", "Output", 99.0),
        field(103, "op2_mode", "Frequency Mode", 1.0),
        field(104, "op2_coarse", "Coarse", 31.0),
        field(105, "op2_fine", "Fine", 99.0),
        field(106, "op2_detune", "Detune", 14.0),
        field(107, "op1_rate1", "Rate 1", 99.0),
        field(108, "op1_rate2", "Rate 2", 99.0),
        field(109, "op1_rate3", "Rate 3", 99.0),
        field(110, "op1_rate4", "Rate 4", 99.0),
        field(111, "op1_level1", "Level 1", 99.0),
        field(112, "op1_level2", "Level 2", 99.0),
        field(113, "op1_level3", "Level 3", 99.0),
        field(114, "op1_level4", "Level 4", 99.0),
        field(115, "op1_breakpoint", "Breakpoint", 99.0),
        field(116, "op1_left_depth", "Left Depth", 99.0),
        field(117, "op1_right_depth", "Right Depth", 99.0),
        field(118, "op1_left_curve", "Left Curve", 3.0),
        field(119, "op1_right_curve", "Right Curve", 3.0),
        field(120, "op1_rate_scaling", "Rate Scaling", 7.0),
        field(121, "op1_ams", "AM Sensitivity", 3.0),
        field(122, "op1_velocity", "Velocity", 7.0),
        field(123, "op1_output", "Output", 99.0),
        field(124, "op1_mode", "Frequency Mode", 1.0),
        field(125, "op1_coarse", "Coarse", 31.0),
        field(126, "op1_fine", "Fine", 99.0),
        field(127, "op1_detune", "Detune", 14.0),
        field(128, "pitch_rate1", "Pitch Rate 1", 99.0),
        field(129, "pitch_rate2", "Pitch Rate 2", 99.0),
        field(130, "pitch_rate3", "Pitch Rate 3", 99.0),
        field(131, "pitch_rate4", "Pitch Rate 4", 99.0),
        field(132, "pitch_level1", "Pitch Level 1", 99.0),
        field(133, "pitch_level2", "Pitch Level 2", 99.0),
        field(134, "pitch_level3", "Pitch Level 3", 99.0),
        field(135, "pitch_level4", "Pitch Level 4", 99.0),
        field(136, "algorithm", "Algorithm (0-31)", 31.0),
        field(137, "feedback", "Feedback", 7.0),
        field(138, "osc_sync", "Oscillator Sync", 1.0),
        field(139, "lfo_speed", "LFO Speed", 99.0),
        field(140, "lfo_delay", "LFO Delay", 99.0),
        field(141, "pitch_depth", "Pitch Depth", 99.0),
        field(142, "amplitude_depth", "Amplitude Depth", 99.0),
        field(143, "lfo_sync", "LFO Sync", 1.0),
        field(144, "lfo_wave", "LFO Wave", 5.0),
        field(145, "pitch_sensitivity", "Pitch Sensitivity", 7.0),
        field(146, "transpose", "Transpose (0-48)", 48.0),
    ],
};

fn settings(state: &State) -> Option<Settings> {
    if state.descriptor().id != ID {
        return None;
    }
    let mut values = [-1.0; FIELDS];
    for (slot, control) in values.iter_mut().zip(DESCRIPTOR.controls.get(2..)?) {
        *slot = state.get(control.parameter.id)?;
    }
    Settings::from_values(state.get("factory")?, values)
}

pub fn resolved_patch(state: &State) -> Option<FmPatch> {
    settings(state)?.patch()
}

fn instantiate(state: &State) -> Option<Box<dyn Processor>> {
    Some(Box::new(Instrument::new(
        settings(state)?,
        state.get("gain")?,
    )?))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory: instantiate,
    })
}

/// Produce a self-contained source from a validated SysEx voice. Numeric
/// patch data is exact; the display name lives in the cartridge title.
pub fn source_for_patch(id: &str, patch: &FmPatch) -> Option<String> {
    if !rove_sdk::app::valid_id(id) {
        return None;
    }
    let name = crate::fm_store::name(patch);
    let name = name.trim();
    let title = if name.is_empty() { "Imported FM" } else { name };
    let mut source =
        format!("ROVE-AUTHOR 1\nid {id}\nrelease 1\ntitle {title}\nicon synth\nengine {ID}\n");
    for (index, control) in DESCRIPTOR.controls.iter().skip(2).enumerate() {
        let value = f32::from(patch_controls::address(index)?.read(patch)?);
        let normalized = control.parameter.normalized(value).ok()?;
        writeln!(source, "default {}={normalized}", control.parameter.id).ok()?;
    }
    // Same exact UI contract as the bundled editable instrument.
    let (_, ui) =
        include_str!("../../../app-maker/examples/fm_six.rovesrc").split_once("\nui\n")?;
    source.push_str("ui\n");
    source.push_str(ui);
    Some(source)
}

/// A factory-only action can use the live selector rather than rebuilding
/// the processor. Any action that changes another parameter keeps the
/// host's existing transactional rebuild behavior.
pub(crate) fn factory_action_value(before: &State, after: &State) -> Option<f32> {
    if before.descriptor().id != ID || after.descriptor().id != ID {
        return None;
    }
    if before
        .values()
        .zip(after.values())
        .any(|((key, old), (_, new))| key != "factory" && old != new)
    {
        return None;
    }
    after.get("factory")
}
