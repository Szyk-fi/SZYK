//! Shared application schema. UI and storage consume the same descriptors.
use rove_core::Parameter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Instrument,
    Effect,
    Utility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    /// The prepared processor accepts the stable local parameter ID.
    Live,
    /// Rebuild the processor on the control side before committing the change.
    Prepare,
}

#[derive(Clone, Copy, Debug)]
pub struct Control {
    pub local_id: u32,
    pub name: &'static str,
    pub parameter: Parameter,
    pub update: Update,
}

#[derive(Clone, Copy, Debug)]
pub struct Descriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub version: u32,
    pub category: Category,
    pub note_input: bool,
    pub audio_input: bool,
    pub controls: &'static [Control],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaError {
    InvalidDescriptor,
    InvalidControl,
    DuplicateControl,
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl Descriptor {
    pub fn validate(&self) -> Result<(), SchemaError> {
        if !valid_id(self.id)
            || self.name.trim().is_empty()
            || self.version == 0
            || self.controls.len() > 256
        {
            return Err(SchemaError::InvalidDescriptor);
        }
        for (i, control) in self.controls.iter().enumerate() {
            if !valid_id(control.parameter.id)
                || control.name.trim().is_empty()
                || control.parameter.validate().is_err()
            {
                return Err(SchemaError::InvalidControl);
            }
            if self.controls[..i].iter().any(|other| {
                other.local_id == control.local_id || other.parameter.id == control.parameter.id
            }) {
                return Err(SchemaError::DuplicateControl);
            }
        }
        Ok(())
    }

    pub fn control(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.parameter.id == id)
    }
}
