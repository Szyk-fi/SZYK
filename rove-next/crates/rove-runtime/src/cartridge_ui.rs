//! Bounded cartridge-defined UI pages and straight-line control actions.
//! The program has no filesystem, network, native code, loops or host calls.
use crate::{
    cartridge_art::{Shape, MAX_BITMAPS, MAX_SHAPES},
    registry::State,
};
use rove_sdk::app::{valid_id, Descriptor, Update};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

pub use crate::cartridge_art::{Theme, Widget};

pub const MAX_PAGES: usize = 16;
pub const MAX_ACTIONS: usize = 32;
pub const MAX_STEPS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub controls: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Set,
    Add,
    Scale,
}

impl Op {
    fn key(self) -> &'static str {
        match self {
            Self::Set => "set",
            Self::Add => "add",
            Self::Scale => "scale",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "set" => Some(Self::Set),
            "add" => Some(Self::Add),
            "scale" => Some(Self::Scale),
            _ => None,
        }
    }

    fn valid(self, value: f32) -> bool {
        match self {
            Self::Set => (0.0..=1.0).contains(&value),
            Self::Add => (-1.0..=1.0).contains(&value),
            Self::Scale => (0.0..=2.0).contains(&value),
        }
    }
}

#[derive(Clone, Debug)]
struct Step {
    op: Op,
    control: String,
    value: f32,
}

#[derive(Clone, Debug)]
pub struct Action {
    pub id: String,
    pub title: String,
    steps: Vec<Step>,
}

#[derive(Clone, Debug)]
pub struct Ui {
    descriptor: &'static Descriptor,
    pages: Vec<Page>,
    actions: Vec<Action>,
    theme: Option<Theme>,
    widgets: BTreeMap<String, Widget>,
    artwork: Vec<Shape>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Capacity,
    Duplicate,
    UnknownControl,
    MissingControl,
    PrepareControl,
    InvalidValue,
    UnknownAction,
    WrongEngine,
}

fn heading(line: &str, prefix: &str) -> Result<(String, String), Error> {
    let (id, title) = line
        .strip_prefix(prefix)
        .and_then(|s| s.split_once(' '))
        .ok_or(Error::Format)?;
    if !valid_id(id)
        || title.is_empty()
        || title.len() > 80
        || title.trim() != title
        || title.chars().any(char::is_control)
    {
        return Err(Error::Format);
    }
    Ok((id.to_owned(), title.to_owned()))
}

impl Ui {
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    pub fn actions(&self) -> &[Action] {
        &self.actions
    }

    pub fn theme(&self) -> Option<Theme> {
        self.theme
    }

    pub fn widgets(&self) -> impl Iterator<Item = (&str, Widget)> {
        self.widgets
            .iter()
            .map(|(key, &widget)| (key.as_str(), widget))
    }

    pub fn artwork(&self) -> &[Shape] {
        &self.artwork
    }

    /// Every engine control must be visible exactly once across all pages.
    /// Action instructions can affect only validated live controls.
    pub fn decode(descriptor: &'static Descriptor, text: &str) -> Result<Self, Error> {
        let all = descriptor
            .controls
            .iter()
            .map(|c| c.parameter.id.to_owned())
            .collect();
        Self::decode_showing(descriptor, &all, text)
    }

    /// As `decode`, for an engine whose package uses only some controls (a
    /// voice patch names the macro slots it wires): exactly those must be
    /// visible, once each.
    pub fn decode_showing(
        descriptor: &'static Descriptor,
        required: &BTreeSet<String>,
        text: &str,
    ) -> Result<Self, Error> {
        if text.len() > crate::cartridge::MAX_BYTES {
            return Err(Error::Capacity);
        }
        let mut lines = text.lines();
        let version = match lines.next() {
            Some("ROVE-UI 1") => 1,
            Some("ROVE-UI 2") => 2,
            Some("ROVE-UI 3") => 3,
            Some("ROVE-UI 4") => 4,
            Some("ROVE-UI 5") => 5,
            Some("ROVE-UI 6") => 6,
            _ => return Err(Error::Format),
        };
        let visual = version >= 2;
        let mut artwork = Vec::new();
        let mut theme = None;
        let mut widgets = BTreeMap::new();
        let mut pages = Vec::new();
        let mut actions = Vec::new();
        let mut controls = BTreeSet::new();
        let mut page_ids = BTreeSet::new();
        let mut action_ids = BTreeSet::new();
        while let Some(line) = lines.next() {
            if line == "end-ui" {
                if lines.next().is_some()
                    || (version >= 3 && artwork.is_empty())
                    || (version == 4 && !artwork.iter().any(Shape::reactive))
                    || (version == 5 && !artwork.iter().any(Shape::animated))
                    || (version == 6 && !artwork.iter().any(Shape::bitmap))
                    || pages.is_empty()
                    || controls != *required
                {
                    return Err(Error::MissingControl);
                }
                return Ok(Self {
                    descriptor,
                    pages,
                    actions,
                    theme,
                    widgets,
                    artwork,
                });
            }
            if let Some(value) = line.strip_prefix("art ").filter(|_| version >= 3) {
                if artwork.len() >= MAX_SHAPES {
                    return Err(Error::Capacity);
                }
                let shape = Shape::parse(descriptor, value).ok_or(Error::Format)?;
                if (shape.reactive() && version < 4) || (shape.animated() && version < 5) {
                    return Err(Error::Format);
                }
                if shape.bitmap() {
                    if version < 6 {
                        return Err(Error::Format);
                    }
                    if artwork.iter().filter(|s| s.bitmap()).count() >= MAX_BITMAPS {
                        return Err(Error::Capacity);
                    }
                }
                artwork.push(shape);
            } else if let Some(value) = line.strip_prefix("theme ").filter(|_| visual) {
                if theme.is_some() {
                    return Err(Error::Duplicate);
                }
                theme = Some(Theme::parse(value).ok_or(Error::Format)?);
            } else if let Some(value) = line.strip_prefix("widget ").filter(|_| visual) {
                let (key, widget) = value.split_once(' ').ok_or(Error::Format)?;
                if descriptor.control(key).is_none() {
                    return Err(Error::UnknownControl);
                }
                let widget = Widget::parse(widget).ok_or(Error::Format)?;
                if widgets.insert(key.to_owned(), widget).is_some() {
                    return Err(Error::Duplicate);
                }
            } else if line.starts_with("page ") {
                if pages.len() >= MAX_PAGES {
                    return Err(Error::Capacity);
                }
                let (id, title) = heading(line, "page ")?;
                if !page_ids.insert(id.clone()) {
                    return Err(Error::Duplicate);
                }
                let mut keys = Vec::new();
                loop {
                    let line = lines.next().ok_or(Error::Format)?;
                    if line == "end" {
                        break;
                    }
                    let key = line.strip_prefix("control ").ok_or(Error::Format)?;
                    if descriptor.control(key).is_none() {
                        return Err(Error::UnknownControl);
                    }
                    if !controls.insert(key.to_owned()) {
                        return Err(Error::Duplicate);
                    }
                    keys.push(key.to_owned());
                }
                if keys.is_empty() {
                    return Err(Error::MissingControl);
                }
                pages.push(Page {
                    id,
                    title,
                    controls: keys,
                });
            } else if line.starts_with("action ") {
                if actions.len() >= MAX_ACTIONS {
                    return Err(Error::Capacity);
                }
                let (id, title) = heading(line, "action ")?;
                if !action_ids.insert(id.clone()) {
                    return Err(Error::Duplicate);
                }
                let mut steps = Vec::new();
                loop {
                    let line = lines.next().ok_or(Error::Format)?;
                    if line == "end" {
                        break;
                    }
                    if steps.len() >= MAX_STEPS {
                        return Err(Error::Capacity);
                    }
                    let fields: Vec<_> = line.split(' ').collect();
                    let [op, key, value] = fields.as_slice() else {
                        return Err(Error::Format);
                    };
                    let op = Op::parse(op).ok_or(Error::Format)?;
                    let control = descriptor.control(key).ok_or(Error::UnknownControl)?;
                    if control.update != Update::Live {
                        return Err(Error::PrepareControl);
                    }
                    let value = value.parse::<f32>().map_err(|_| Error::InvalidValue)?;
                    if !op.valid(value) {
                        return Err(Error::InvalidValue);
                    }
                    steps.push(Step {
                        op,
                        control: (*key).to_owned(),
                        value,
                    });
                }
                if steps.is_empty() {
                    return Err(Error::Format);
                }
                actions.push(Action { id, title, steps });
            } else {
                return Err(Error::Format);
            }
        }
        Err(Error::Format)
    }

    pub fn encode(&self) -> String {
        let visual = self.theme.is_some() || !self.widgets.is_empty();
        let mut text = String::from(if self.artwork.iter().any(Shape::bitmap) {
            "ROVE-UI 6\n"
        } else if self.artwork.iter().any(Shape::animated) {
            "ROVE-UI 5\n"
        } else if self.artwork.iter().any(Shape::reactive) {
            "ROVE-UI 4\n"
        } else if !self.artwork.is_empty() {
            "ROVE-UI 3\n"
        } else if visual {
            "ROVE-UI 2\n"
        } else {
            "ROVE-UI 1\n"
        });
        for shape in &self.artwork {
            let _ = writeln!(text, "art {}", shape.encode());
        }
        if let Some(theme) = self.theme {
            let _ = writeln!(text, "theme {}", theme.key());
        }
        for (key, widget) in self.widgets() {
            let _ = writeln!(text, "widget {key} {}", widget.key());
        }
        for page in &self.pages {
            let _ = writeln!(text, "page {} {}", page.id, page.title);
            for key in &page.controls {
                let _ = writeln!(text, "control {key}");
            }
            text.push_str("end\n");
        }
        for action in &self.actions {
            let _ = writeln!(text, "action {} {}", action.id, action.title);
            for step in &action.steps {
                let _ = writeln!(text, "{} {} {}", step.op.key(), step.control, step.value);
            }
            text.push_str("end\n");
        }
        text.push_str("end-ui\n");
        text
    }

    /// Compute an independent candidate. No DSP or caller state is mutated.
    /// Each step reads the previous step's normalized value, saturating to [0,1].
    pub fn execute(&self, id: &str, state: &State) -> Result<State, Error> {
        if !std::ptr::eq(self.descriptor, state.descriptor()) {
            return Err(Error::WrongEngine);
        }
        let action = self
            .actions
            .iter()
            .find(|action| action.id == id)
            .ok_or(Error::UnknownAction)?;
        let mut candidate = state.clone();
        for step in &action.steps {
            let p = self
                .descriptor
                .control(&step.control)
                .ok_or(Error::UnknownControl)?
                .parameter;
            let value = candidate.get(&step.control).ok_or(Error::UnknownControl)?;
            let n = p.normalized(value).map_err(|_| Error::InvalidValue)?;
            let next = match step.op {
                Op::Set => step.value,
                Op::Add => n + step.value,
                Op::Scale => n * step.value,
            }
            .clamp(0.0, 1.0);
            let value = p.from_normalized(next).map_err(|_| Error::InvalidValue)?;
            candidate
                .set(&step.control, value)
                .map_err(|_| Error::InvalidValue)?;
        }
        Ok(candidate)
    }
}
