//! Bounded signed PCM wave and height-map assets, embedded without file paths.
use rove_audio::plaits_va::Instrument;
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wavetable,
    Terrain,
}

impl Kind {
    pub fn for_engine(id: &str) -> Option<Self> {
        match id {
            crate::plaits_va_app::WT_ID => Some(Self::Wavetable),
            crate::plaits_va_app::TERRAIN_ID => Some(Self::Terrain),
            _ => None,
        }
    }

    fn magic(self) -> &'static str {
        match self {
            Self::Wavetable => "ROVE-WAVETABLE 1",
            Self::Terrain => "ROVE-TERRAIN 1",
        }
    }

    pub fn bytes(self) -> usize {
        match self {
            Self::Wavetable => 8192,
            Self::Terrain => 4096,
        }
    }

    fn valid(self, packet: &[u8]) -> bool {
        match self {
            Self::Wavetable => Instrument::valid_wavetable(packet),
            Self::Terrain => Instrument::valid_terrain(packet),
        }
    }

    pub fn encode(self, packet: &[u8]) -> Option<String> {
        if !self.valid(packet) {
            return None;
        }
        let mut text = String::with_capacity(self.magic().len() + 2 + self.bytes() * 2);
        text.push_str(self.magic());
        text.push('\n');
        for byte in packet {
            write!(&mut text, "{byte:02x}").ok()?;
        }
        text.push('\n');
        Some(text)
    }

    pub fn decode(self, text: &str) -> Option<Vec<u8>> {
        if text.len() > self.magic().len() + 2 + self.bytes() * 2 {
            return None;
        }
        let mut lines = text.lines();
        if lines.next()? != self.magic() {
            return None;
        }
        let hex = lines.next()?;
        if lines.next().is_some()
            || hex.len() != self.bytes() * 2
            || !hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        let mut packet = Vec::with_capacity(self.bytes());
        for pair in hex.as_bytes().as_chunks::<2>().0 {
            packet.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
        }
        self.valid(&packet).then_some(packet)
    }

    pub(crate) fn apply(self, synth: &mut Instrument, text: &str) -> Option<()> {
        let packet = self.decode(text)?;
        let accepted = match self {
            Self::Wavetable => synth.set_wavetable(&packet),
            Self::Terrain => synth.set_terrain(&packet),
        };
        accepted.then_some(())
    }
}
