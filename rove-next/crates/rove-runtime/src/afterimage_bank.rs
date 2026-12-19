//! Sixteen user-owned, versioned phrase/preset files. Explicit control-plane
//! operations only, never from Processor::process or a device callback.
use rove_sdk::{PhraseAudio, TARGET};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const SLOTS: u8 = 16;
const MAGIC: &[u8; 8] = b"ROVEAI01";
const MAX_SETTINGS: usize = 65_536;
const MAX_FRAMES: usize = TARGET.sample_rate as usize * 60;
static TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum Error {
    Slot,
    Format,
    Io(io::Error),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub settings: String,
    pub audio: PhraseAudio,
}

impl Preset {
    fn valid(&self) -> bool {
        !self.settings.is_empty()
            && self.settings.len() <= MAX_SETTINGS
            && self.audio.sample_rate == TARGET.sample_rate
            && self.audio.frames.len() <= MAX_FRAMES
            && self
                .audio
                .frames
                .iter()
                .flatten()
                .all(|v| (-1.0..=1.0).contains(v))
    }

    fn write(&self, out: &mut impl Write) -> Result<(), Error> {
        if !self.valid() {
            return Err(Error::Format);
        }
        out.write_all(MAGIC)?;
        out.write_all(&(self.settings.len() as u32).to_le_bytes())?;
        out.write_all(&self.audio.sample_rate.to_le_bytes())?;
        out.write_all(&(self.audio.frames.len() as u32).to_le_bytes())?;
        out.write_all(self.settings.as_bytes())?;
        for frame in &self.audio.frames {
            out.write_all(&frame[0].to_le_bytes())?;
            out.write_all(&frame[1].to_le_bytes())?;
        }
        Ok(())
    }

    fn read(input: &mut impl Read) -> Result<Self, Error> {
        let mut magic = [0; 8];
        input.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(Error::Format);
        }
        let settings_len = read_u32(input)? as usize;
        let sample_rate = read_u32(input)?;
        let frames_len = read_u32(input)? as usize;
        if !(1..=MAX_SETTINGS).contains(&settings_len)
            || sample_rate != TARGET.sample_rate
            || frames_len > MAX_FRAMES
        {
            return Err(Error::Format);
        }
        let mut settings = vec![0; settings_len];
        input.read_exact(&mut settings)?;
        let settings = String::from_utf8(settings).map_err(|_| Error::Format)?;
        let mut frames = Vec::with_capacity(frames_len);
        for _ in 0..frames_len {
            let frame = [
                f32::from_bits(read_u32(input)?),
                f32::from_bits(read_u32(input)?),
            ];
            if frame.iter().any(|v| !(-1.0..=1.0).contains(v)) {
                return Err(Error::Format);
            }
            frames.push(frame);
        }
        if input.read(&mut [0])? != 0 {
            return Err(Error::Format);
        }
        Ok(Self {
            settings,
            audio: PhraseAudio {
                sample_rate,
                frames,
            },
        })
    }
}

fn read_u32(input: &mut impl Read) -> Result<u32, Error> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

pub struct Bank {
    root: PathBuf,
}

impl Bank {
    /// Caller supplies a trusted directory; package data never supplies paths.
    pub fn open(root: &Path) -> Result<Self, Error> {
        fs::create_dir_all(root)?;
        if !fs::symlink_metadata(root)?.file_type().is_dir() {
            return Err(Error::Format);
        }
        Ok(Self {
            root: root.canonicalize()?,
        })
    }

    fn path(&self, slot: u8) -> Result<PathBuf, Error> {
        if slot >= SLOTS {
            return Err(Error::Slot);
        }
        Ok(self.root.join(format!("slot-{:02}.rovephrase", slot + 1)))
    }

    pub fn occupied(&self, slot: u8) -> Result<bool, Error> {
        match fs::symlink_metadata(self.path(slot)?) {
            Ok(m) if m.file_type().is_file() => Ok(true),
            Ok(_) => Err(Error::Format),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub fn load(&self, slot: u8) -> Result<Option<Preset>, Error> {
        if !self.occupied(slot)? {
            return Ok(None);
        }
        Ok(Some(Preset::read(&mut BufReader::new(File::open(
            self.path(slot)?,
        )?))?))
    }

    /// Explicit overwrite. A synchronized temporary file is atomically renamed
    /// into place only after complete validation/writing.
    pub fn save(&self, slot: u8, preset: &Preset) -> Result<(), Error> {
        let path = self.path(slot)?;
        self.occupied(slot)?;
        if !preset.valid() {
            return Err(Error::Format);
        }
        let id = TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .root
            .join(format!(".phrase-{}-{id}.tmp", std::process::id()));
        let mut out = BufWriter::new(
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?,
        );
        let result = (|| {
            preset.write(&mut out)?;
            out.flush()?;
            out.get_ref().sync_all()?;
            fs::rename(&temp, path)?;
            Ok(())
        })();
        let _ = fs::remove_file(temp);
        result
    }
}
