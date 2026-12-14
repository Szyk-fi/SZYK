//! Bounded patch selection and editing; new settings affect future notes only.
use super::{editor, factory, FmInstrument, FmPatch, GAIN_ID};
use editor::Address;
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const FACTORY_ID: u32 = 1;
pub const FIRST_FIELD: u32 = 2;
pub const FIELDS: usize = 145;

pub fn address(index: usize) -> Option<Address> {
    match index {
        0..=125 => Some(Address::Operator {
            index: index / 21,
            field: index % 21,
        }),
        126..=144 => Some(Address::Global { field: index - 126 }),
        _ => None,
    }
}

fn factory_index(value: f32) -> Option<usize> {
    (0.0..=(factory::COUNT - 1) as f32)
        .contains(&value)
        .then(|| value.round() as usize)
}

fn override_value(index: usize, value: f32) -> Option<Option<u8>> {
    let max = f32::from(address(index)?.maximum()?);
    if !(-1.0..=max).contains(&value) {
        return None;
    }
    let value = value.round();
    Some((value >= 0.0).then_some(value as u8))
}

/// -1 means inherit the selected factory voice. All other values round
/// to the nearest original integer parameter. No hidden shared state.
#[derive(Clone, Copy)]
pub struct Settings {
    factory: usize,
    overrides: [Option<u8>; FIELDS],
}

impl Settings {
    pub fn from_values(factory: f32, values: [f32; FIELDS]) -> Option<Self> {
        let mut overrides = [None; FIELDS];
        for (index, (slot, value)) in overrides.iter_mut().zip(values).enumerate() {
            *slot = override_value(index, value)?;
        }
        Some(Self {
            factory: factory_index(factory)?,
            overrides,
        })
    }

    pub fn patch(&self) -> Option<FmPatch> {
        let base = factory::patch(self.factory).ok()?;
        let mut changes = [(Address::Global { field: 0 }, 0); FIELDS];
        let mut count = 0;
        for (index, value) in self.overrides.iter().enumerate() {
            if let Some(value) = value {
                *changes.get_mut(count)? = (address(index)?, *value);
                count += 1;
            }
        }
        editor::edit(&base, changes.get(..count)?).ok()
    }

    fn change(&mut self, id: u32, value: f32) -> Option<()> {
        if id == FACTORY_ID {
            self.factory = factory_index(value)?;
        } else {
            let index = id.checked_sub(FIRST_FIELD)? as usize;
            *self.overrides.get_mut(index)? = override_value(index, value)?;
        }
        Some(())
    }
}

/// Fixed-size editing adapter. Patch changes do not replace the voice pool,
/// allocate memory, or alter the patch of a note already sounding.
pub struct Instrument {
    settings: Settings,
    inner: FmInstrument,
}

impl Instrument {
    pub fn new(settings: Settings, gain: f32) -> Option<Self> {
        Some(Self {
            inner: FmInstrument::new(settings.patch()?, gain)?,
            settings,
        })
    }
}

impl Processor for Instrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        self.inner.prepare(config)
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.inner.process(left, right);
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        self.inner.note(event)
    }

    fn supports_modulation(&self, id: u32) -> bool {
        self.inner.supports_modulation(id)
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        self.inner.set_modulation(id, offset)
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id == GAIN_ID {
            return self.inner.set_parameter(id, value);
        }
        let mut next = self.settings;
        if next.change(id, value).is_none() {
            return false;
        }
        let Some(patch) = next.patch() else {
            return false;
        };
        self.inner.select_patch(patch);
        self.settings = next;
        true
    }
}
