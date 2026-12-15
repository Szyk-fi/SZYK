//! Bounded straight-line DSP interpreter. All parsing is control-side.
//! There is no native code, dynamic allocation, host call or control flow in
//! the executable instruction set. A program owns four scalar state cells.
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const MAX_BYTES: usize = 8192;
pub const MAX_INSTRUCTIONS: usize = 64;
const REGISTERS: usize = 8;
const CELLS: usize = 4;
pub const PARAMETERS: usize = 4;

#[derive(Clone, Copy, Debug)]
enum Binary {
    Add,
    Sub,
    Mul,
    Min,
    Max,
}
#[derive(Clone, Copy, Debug)]
enum Op {
    Constant(usize, f32),
    Parameter(usize, usize),
    Load(usize, usize),
    Store(usize, usize),
    Copy(usize, usize),
    Absolute(usize, usize),
    Negate(usize, usize),
    Binary(Binary, usize, usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Capacity,
    Operand,
    Value,
}

#[derive(Clone, Debug)]
pub struct Program {
    operations: Vec<Op>,
    output: [usize; 2],
}

fn index(text: &str, limit: usize) -> Result<usize, Error> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Operand);
    }
    text.parse::<usize>()
        .ok()
        .filter(|&n| n < limit)
        .ok_or(Error::Operand)
}
fn reg(text: &str) -> Result<usize, Error> {
    index(text, REGISTERS)
}

impl Program {
    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::Capacity);
        }
        let mut lines = text.lines();
        if lines.next() != Some("ROVE-DSP 1") {
            return Err(Error::Format);
        }
        let mut operations = Vec::new();
        while let Some(line) = lines.next() {
            let fields: Vec<_> = line.split(' ').collect();
            let operation = match fields.as_slice() {
                ["out", left, right] => {
                    let output = [reg(left)?, reg(right)?];
                    if lines.next().is_some() || operations.is_empty() {
                        return Err(Error::Format);
                    }
                    return Ok(Self { operations, output });
                }
                ["const", dst, value] => {
                    let value = value.parse::<f32>().map_err(|_| Error::Value)?;
                    if !(-16.0..=16.0).contains(&value) {
                        return Err(Error::Value);
                    }
                    Op::Constant(reg(dst)?, value)
                }
                ["param", dst, p] => Op::Parameter(reg(dst)?, index(p, PARAMETERS)?),
                ["load", dst, cell] => Op::Load(reg(dst)?, index(cell, CELLS)?),
                ["store", cell, src] => Op::Store(index(cell, CELLS)?, reg(src)?),
                ["copy", dst, src] => Op::Copy(reg(dst)?, reg(src)?),
                ["abs", dst, src] => Op::Absolute(reg(dst)?, reg(src)?),
                ["neg", dst, src] => Op::Negate(reg(dst)?, reg(src)?),
                [kind, dst, a, b] => {
                    let kind = match *kind {
                        "add" => Binary::Add,
                        "sub" => Binary::Sub,
                        "mul" => Binary::Mul,
                        "min" => Binary::Min,
                        "max" => Binary::Max,
                        _ => return Err(Error::Format),
                    };
                    Op::Binary(kind, reg(dst)?, reg(a)?, reg(b)?)
                }
                _ => return Err(Error::Format),
            };
            if operations.len() >= MAX_INSTRUCTIONS {
                return Err(Error::Capacity);
            }
            operations.push(operation);
        }
        Err(Error::Format)
    }

    pub fn instruction_count(&self) -> usize {
        self.operations.len()
    }

    /// Logical machine storage, including the owned instruction array.
    /// Excludes allocator metadata and spare vector capacity.
    pub fn machine_payload_bytes(&self) -> u64 {
        (std::mem::size_of::<Machine>()
            + self.operations.len() * std::mem::size_of::<Op>()) as u64
    }

    pub fn instantiate(&self) -> Machine {
        Machine {
            program: self.clone(),
            parameters: [0.5; PARAMETERS],
            state: [0.0; CELLS],
            max_frames: 0,
        }
    }
}

pub struct Machine {
    program: Program,
    parameters: [f32; PARAMETERS],
    state: [f32; CELLS],
    max_frames: usize,
}

fn bounded(value: f32) -> f32 {
    if value.is_finite() && !value.is_subnormal() {
        value.clamp(-16.0, 16.0)
    } else {
        0.0
    }
}

impl Machine {
    /// Registers reset for every stereo frame, except explicit state cells.
    /// Input appears in registers 0/1; all other registers start at zero.
    fn tick(&mut self, l: f32, r: f32) -> [f32; 2] {
        let mut registers = [0.0; REGISTERS];
        registers[0] = bounded(l);
        registers[1] = bounded(r);
        // All indices have been validated by Program::decode. The fields
        // are private and cannot be constructed by a cartridge or caller.
        for &op in &self.program.operations {
            match op {
                Op::Constant(dst, value) => registers[dst] = value,
                Op::Parameter(dst, p) => registers[dst] = self.parameters[p],
                Op::Load(dst, cell) => registers[dst] = self.state[cell],
                Op::Store(cell, src) => self.state[cell] = registers[src],
                Op::Copy(dst, src) => registers[dst] = registers[src],
                Op::Absolute(dst, src) => registers[dst] = registers[src].abs(),
                Op::Negate(dst, src) => registers[dst] = -registers[src],
                Op::Binary(kind, dst, a, b) => {
                    let (a, b) = (registers[a], registers[b]);
                    registers[dst] = bounded(match kind {
                        Binary::Add => a + b,
                        Binary::Sub => a - b,
                        Binary::Mul => a * b,
                        Binary::Min => a.min(b),
                        Binary::Max => a.max(b),
                    });
                }
            }
        }
        self.program
            .output
            .map(|index| registers[index].clamp(-1.0, 1.0))
    }
}

impl Processor for Machine {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate)
            || !(1..=4096).contains(&config.max_frames)
        {
            return Err(PrepareError::InvalidConfig);
        }
        self.max_frames = config.max_frames;
        self.state.fill(0.0);
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        let Some(slot) = self.parameters.get_mut(id as usize) else {
            return false;
        };
        *slot = value;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if left.len() != right.len() || left.len() > self.max_frames {
            left.fill(0.0);
            right.fill(0.0);
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            [*l, *r] = self.tick(*l, *r);
        }
    }
}
