//! Bounded, path-free cartridge payload for a caller-supplied DX7 bulk bank.
use rove_audio::plaits_va::Instrument;
use std::fmt::Write as _;

const MAGIC: &str = "ROVE-FM-BANK 1";
const BANK_BYTES: usize = 4104;
const MAX_TEXT: usize = MAGIC.len() + 2 + BANK_BYTES * 2;

pub(crate) fn supports(id: &str) -> bool {
    crate::plaits_va_app::model_for_id(id).is_some_and(Instrument::accepts_fm_bank)
}

/// Canonical lowercase hex; checks Yamaha framing, checksum and patch fields.
pub fn encode(packet: &[u8]) -> Option<String> {
    if packet.len() != BANK_BYTES || !Instrument::valid_fm_bank(packet) {
        return None;
    }
    let mut text = String::with_capacity(MAX_TEXT);
    text.push_str(MAGIC);
    text.push('\n');
    for byte in packet {
        write!(&mut text, "{byte:02x}").ok()?;
    }
    text.push('\n');
    Some(text)
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    if text.len() > MAX_TEXT {
        return None;
    }
    let mut lines = text.lines();
    if lines.next()? != MAGIC {
        return None;
    }
    let hex = lines.next()?;
    if lines.next().is_some()
        || hex.len() != BANK_BYTES * 2
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut packet = Vec::with_capacity(BANK_BYTES);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        packet.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
    }
    Instrument::valid_fm_bank(&packet).then_some(packet)
}
