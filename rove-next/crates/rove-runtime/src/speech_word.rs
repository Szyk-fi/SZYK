//! Path-free, bounded LPC word assets. No bundled ROM data.
use rove_audio::plaits_va::Instrument;
use std::fmt::Write as _;

const MAGIC: &str = "ROVE-LPC-WORD 1";
const MAX_BYTES: usize = 2048;
const MAX_TEXT: usize = MAGIC.len() + 2 + MAX_BYTES * 2;

pub(crate) fn supports(id: &str) -> bool {
    id == crate::plaits_va_app::SPEECH_ID
}

pub fn encode(packet: &[u8]) -> Option<String> {
    if packet.len() > MAX_BYTES || !Instrument::valid_speech_word(packet) {
        return None;
    }
    let mut text = String::with_capacity(MAGIC.len() + 2 + packet.len() * 2);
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
        || hex.is_empty()
        || hex.len() % 2 != 0
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut packet = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks_exact(2) {
        packet.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
    }
    Instrument::valid_speech_word(&packet).then_some(packet)
}
