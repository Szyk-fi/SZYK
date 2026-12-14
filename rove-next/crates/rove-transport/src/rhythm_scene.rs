//! Fixed-size portable Foundry rhythm scene. No filesystem or heap dependency.
//! Playing state and destination IDs are deliberately not serialized.
use crate::{
    rhythm::{Cond, Context, Gen, Rhythm},
    rhythm_clock::Pattern,
    sequencer::LANES,
};

const MAGIC: [u8; 8] = *b"ROVE-R01";
const GEN_BYTES: usize = 3 + 5 * 4;
const LANE_BYTES: usize = 2 * GEN_BYTES + 1 + 8;
pub const SCENE_BYTES: usize = 8 + 8 + 2 + 4 + 16 + LANES * LANE_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    InvalidScene,
}

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub bpm: f64,
    pub pattern: Pattern,
}

impl Scene {
    pub fn valid(self) -> bool {
        (20.0..=300.0).contains(&self.bpm) && self.pattern.valid()
    }

    pub fn encode(self) -> Result<[u8; SCENE_BYTES], Error> {
        if !self.valid() {
            return Err(Error::InvalidScene);
        }
        let mut bytes = [0; SCENE_BYTES];
        let mut out = Writer { rest: &mut bytes };
        out.put(MAGIC)?;
        out.put(self.bpm.to_le_bytes())?;
        out.put(self.pattern.swing.to_le_bytes())?;
        let ctx = self.pattern.context;
        out.put(ctx.seed.to_le_bytes())?;
        for value in [
            ctx.morph,
            ctx.conductor.density,
            ctx.conductor.chaos,
            ctx.conductor.tension,
        ] {
            out.put(value.to_le_bytes())?;
        }
        for lane in self.pattern.lanes {
            out.gen(lane.a)?;
            out.gen(lane.b)?;
            out.put([lane.mode])?;
            out.put(lane.recorded.to_le_bytes())?;
            out.put(lane.recorded_accents.to_le_bytes())?;
        }
        if !out.rest.is_empty() {
            return Err(Error::Format);
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != SCENE_BYTES {
            return Err(Error::Format);
        }
        let mut input = Reader { rest: bytes };
        if input.take::<8>()? != MAGIC {
            return Err(Error::Format);
        }
        let bpm = f64::from_le_bytes(input.take()?);
        let swing = u16::from_le_bytes(input.take()?);
        let seed = u32::from_le_bytes(input.take()?);
        let context = Context {
            seed,
            morph: input.float()?,
            conductor: Cond {
                density: input.float()?,
                chaos: input.float()?,
                tension: input.float()?,
            },
        };
        let mut lanes = [Rhythm::default(); LANES];
        for lane in &mut lanes {
            *lane = Rhythm {
                a: input.gen()?,
                b: input.gen()?,
                mode: u8::from_le_bytes(input.take()?),
                recorded: u32::from_le_bytes(input.take()?),
                recorded_accents: u32::from_le_bytes(input.take()?),
            };
        }
        let scene = Self {
            bpm,
            pattern: Pattern {
                lanes,
                context,
                swing,
            },
        };
        if !input.rest.is_empty() {
            return Err(Error::Format);
        }
        if !scene.valid() {
            return Err(Error::InvalidScene);
        }
        Ok(scene)
    }
}

struct Writer<'a> {
    rest: &'a mut [u8],
}

impl Writer<'_> {
    fn put<const N: usize>(&mut self, data: [u8; N]) -> Result<(), Error> {
        let rest = core::mem::take(&mut self.rest);
        if rest.len() < N {
            return Err(Error::Format);
        }
        let (head, tail) = rest.split_at_mut(N);
        head.copy_from_slice(&data);
        self.rest = tail;
        Ok(())
    }

    fn gen(&mut self, gen: Gen) -> Result<(), Error> {
        self.put([gen.steps, gen.hits, gen.rot])?;
        for value in [gen.chance, gen.accent, gen.ratchet, gen.nudge, gen.human] {
            self.put(value.to_le_bytes())?;
        }
        Ok(())
    }
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        if self.rest.len() < N {
            return Err(Error::Format);
        }
        let (head, tail) = self.rest.split_at(N);
        self.rest = tail;
        head.try_into().map_err(|_| Error::Format)
    }

    fn float(&mut self) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.take()?))
    }

    fn gen(&mut self) -> Result<Gen, Error> {
        let [steps, hits, rot] = self.take()?;
        Ok(Gen {
            steps,
            hits,
            rot,
            chance: self.float()?,
            accent: self.float()?,
            ratchet: self.float()?,
            nudge: self.float()?,
            human: self.float()?,
        })
    }
}
