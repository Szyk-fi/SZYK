//! Text form of a voice patch, parsed and validated on the control thread.
//!
//! A patch is an instrument assembled from shared DSP blocks instead of a
//! compiled engine. Every voice runs its own copy of the blocks; macros are
//! patch-wide controls. Example (ROVE Analog):
//!
//! ```text
//! ROVE-PATCH 1
//! voices 4
//! macro 0 gain Gain
//! macro 1 harmonics Harmonics
//! block osc plaits.va
//! block env adsr attack=5 decay=100 sustain=0.8 release=200
//! block level mul
//! wire voice.note osc.note
//! wire macro.harmonics osc.harmonics
//! wire 0.4 osc.timbre
//! wire env.env level.a
//! wire voice.velocity level.b
//! out osc.main osc.aux
//! end env
//! ```
//!
//! A `wire` source is `voice.note|gate|velocity`, `macro.<id>`, a number, or
//! `<block>.<output>`. Unwired inputs read 0. Wires may not form cycles
//! except through a `z1` block, which delays its input by one sample.
use super::blocks::{Kind, MAX_INPUTS, MAX_OUTPUTS};
use rove_graph::{compile, Edge};

pub const MAGIC: &str = "ROVE-PATCH 1";
pub const MAX_BYTES: usize = 8 * 1024;
pub const MAX_BLOCKS: usize = 32;
pub const MAX_VOICES: usize = 8;
pub const MAX_MACROS: usize = 8;
pub const VOICE_PORTS: [&str; 3] = ["note", "gate", "velocity"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Zero,
    Constant(f32),
    Voice(usize),
    Macro(usize),
    Block { block: usize, port: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub kind: Kind,
    /// Kind-specific settings in the kind's declared order.
    pub settings: Vec<f32>,
    pub inputs: [Source; MAX_INPUTS],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Macro {
    pub slot: usize,
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub voices: usize,
    pub macros: Vec<Macro>,
    pub blocks: Vec<Block>,
    /// Blocks in an order where every source runs before its readers.
    pub order: Vec<usize>,
    pub out: [Source; 2],
    /// The envelope whose end frees the voice.
    pub end: usize,
    /// One-sample delay blocks, run before and after the ordered blocks.
    pub delays: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Format(usize),
    TooLarge,
    UnknownKind(usize),
    UnknownSetting(usize),
    UnknownPort(usize),
    Duplicate(usize),
    Cycle,
    MissingOutput,
    MissingEnd,
}

fn number(text: &str) -> Option<f32> {
    text.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 24
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !matches!(name, "voice" | "macro")
}

impl Spec {
    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let mut lines = text.lines().enumerate();
        match lines.next() {
            Some((_, MAGIC)) => {}
            _ => return Err(Error::Format(1)),
        }
        let mut voices = 0;
        let mut macros: Vec<Macro> = Vec::new();
        let mut blocks: Vec<Block> = Vec::new();
        let mut wires: Vec<(usize, String, String)> = Vec::new();
        let mut out = None;
        let mut end = None;
        for (index, line) in lines {
            let n = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["voices", count] => {
                    voices = count
                        .parse()
                        .ok()
                        .filter(|v| (1..=MAX_VOICES).contains(v))
                        .ok_or(Error::Format(n))?;
                }
                ["macro", slot, id, label @ ..] => {
                    let slot: usize = slot
                        .parse()
                        .ok()
                        .filter(|s| *s < MAX_MACROS)
                        .ok_or(Error::Format(n))?;
                    if !valid_name(id) || label.is_empty() {
                        return Err(Error::Format(n));
                    }
                    if macros.iter().any(|m| m.slot == slot || m.id == *id) {
                        return Err(Error::Duplicate(n));
                    }
                    macros.push(Macro {
                        slot,
                        id: (*id).into(),
                        label: label.join(" "),
                    });
                }
                ["block", name, kind, settings @ ..] => {
                    if !valid_name(name) {
                        return Err(Error::Format(n));
                    }
                    if blocks.len() >= MAX_BLOCKS {
                        return Err(Error::TooLarge);
                    }
                    if blocks.iter().any(|b| b.name == *name) {
                        return Err(Error::Duplicate(n));
                    }
                    let kind = Kind::parse(kind).ok_or(Error::UnknownKind(n))?;
                    let mut values: Vec<f32> = kind.settings().iter().map(|s| s.default).collect();
                    for setting in settings {
                        let (key, value) = setting.split_once('=').ok_or(Error::Format(n))?;
                        let i = kind
                            .settings()
                            .iter()
                            .position(|s| s.id == key)
                            .ok_or(Error::UnknownSetting(n))?;
                        let spec = kind.settings()[i];
                        let value = number(value)
                            .filter(|v| (spec.min..=spec.max).contains(v))
                            .ok_or(Error::UnknownSetting(n))?;
                        values[i] = value;
                    }
                    blocks.push(Block {
                        name: (*name).into(),
                        kind,
                        settings: values,
                        inputs: [Source::Zero; MAX_INPUTS],
                    });
                }
                ["wire", from, to] => wires.push((n, (*from).into(), (*to).into())),
                ["out", left, right] => out = Some((n, (*left).to_string(), (*right).to_string())),
                ["end", name] => end = Some((n, (*name).to_string())),
                _ => return Err(Error::Format(n)),
            }
        }
        if voices == 0 {
            return Err(Error::Format(1));
        }
        let find = |name: &str| blocks.iter().position(|b| b.name == name);
        let source = |n: usize, text: &str| -> Result<Source, Error> {
            if let Some(v) = number(text) {
                return Ok(Source::Constant(v));
            }
            let (owner, port) = text.split_once('.').ok_or(Error::UnknownPort(n))?;
            match owner {
                "voice" => VOICE_PORTS
                    .iter()
                    .position(|p| *p == port)
                    .map(Source::Voice),
                "macro" => macros
                    .iter()
                    .find(|m| m.id == port)
                    .map(|m| Source::Macro(m.slot)),
                block => find(block).and_then(|b| {
                    blocks[b]
                        .kind
                        .outputs()
                        .iter()
                        .position(|p| *p == port)
                        .map(|port| Source::Block { block: b, port })
                }),
            }
            .ok_or(Error::UnknownPort(n))
        };
        let mut resolved = Vec::with_capacity(wires.len());
        for (n, from, to) in &wires {
            let from = source(*n, from)?;
            let (owner, port) = to.split_once('.').ok_or(Error::UnknownPort(*n))?;
            let block = find(owner).ok_or(Error::UnknownPort(*n))?;
            let port = blocks[block]
                .kind
                .inputs()
                .iter()
                .position(|p| *p == port)
                .ok_or(Error::UnknownPort(*n))?;
            resolved.push((*n, from, block, port));
        }
        let (n, left, right) = out.ok_or(Error::MissingOutput)?;
        let out = [source(n, &left)?, source(n, &right)?];
        let (_, end_name) = end.ok_or(Error::MissingEnd)?;
        let end = find(&end_name)
            .filter(|&b| blocks[b].kind == Kind::Adsr)
            .ok_or(Error::MissingEnd)?;
        let mut edges = Vec::new();
        for (n, from, block, port) in resolved {
            let slot = &mut blocks[block].inputs[port];
            if *slot != Source::Zero {
                return Err(Error::Duplicate(n));
            }
            *slot = from;
            // A one-sample delay's output is known before the sample starts
            // and its input is stored after, so neither side orders blocks.
            let delayed = |b: usize| blocks.get(b).is_some_and(|b| b.kind == Kind::Z1);
            if let Source::Block { block: from, .. } = from {
                if delayed(from) || delayed(block) {
                    continue;
                }
                edges.push(Edge {
                    from,
                    to: block,
                    delayed: false,
                });
            }
        }
        edges.sort();
        edges.dedup();
        let schedule = compile(blocks.len(), &edges).map_err(|_| Error::Cycle)?;
        if !schedule.feedback.is_empty() {
            return Err(Error::Cycle);
        }
        debug_assert!(blocks.iter().all(|b| b.kind.outputs().len() <= MAX_OUTPUTS));
        let delays = (0..blocks.len())
            .filter(|&b| blocks[b].kind == Kind::Z1)
            .collect();
        Ok(Self {
            delays,
            voices,
            macros,
            blocks,
            order: schedule.order,
            out,
            end,
        })
    }
}
