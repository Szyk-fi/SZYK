//! Path-free bounded LPC word and phrase assets. No bundled ROM data.
use rove_audio::plaits_va::Instrument;
use std::fmt::Write as _;

const MAGIC: &str = "ROVE-LPC-WORD 1";
const PHRASE: &str = "ROVE-LPC-PHRASE 1";
const MAX_BYTES: usize = 2048;

pub(crate) fn supports(id: &str) -> bool {
    id == crate::plaits_va_app::SPEECH_ID
}

pub(crate) fn is_phrase(text: &str) -> bool {
    text.lines().next() == Some(PHRASE)
}

fn encode_packet(magic: &str, packet: &[u8], valid: fn(&[u8]) -> bool) -> Option<String> {
    if packet.len() > MAX_BYTES || !valid(packet) {
        return None;
    }
    let mut text = String::with_capacity(magic.len() + 2 + packet.len() * 2);
    text.push_str(magic);
    text.push('\n');
    for byte in packet {
        write!(&mut text, "{byte:02x}").ok()?;
    }
    text.push('\n');
    Some(text)
}

fn decode_packet(magic: &str, text: &str, valid: fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    if text.len() > magic.len() + 2 + MAX_BYTES * 2 {
        return None;
    }
    let mut lines = text.lines();
    if lines.next()? != magic {
        return None;
    }
    let hex = lines.next()?;
    if lines.next().is_some()
        || hex.is_empty()
        || !hex.len().is_multiple_of(2)
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut packet = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        packet.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
    }
    valid(&packet).then_some(packet)
}

pub fn encode(packet: &[u8]) -> Option<String> {
    encode_packet(MAGIC, packet, Instrument::valid_speech_word)
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    decode_packet(MAGIC, text, Instrument::valid_speech_word)
}

/// Up to 16 ordered words; each entry supplies raw LPC bytes and the
/// number of 25-ms silent frames following it. The final gap must be zero.
pub fn encode_phrase(words: &[(&[u8], u8)]) -> Option<String> {
    if !(1..=16).contains(&words.len()) {
        return None;
    }
    let mut packet = vec![u8::try_from(words.len()).ok()?];
    for &(word, gap) in words {
        let size = u16::try_from(word.len()).ok()?;
        if packet.len().checked_add(3 + word.len())? > MAX_BYTES {
            return None;
        }
        packet.push(gap);
        packet.extend_from_slice(&size.to_le_bytes());
        packet.extend_from_slice(word);
    }
    encode_packet(PHRASE, &packet, Instrument::valid_speech_phrase)
}

pub fn decode_phrase(text: &str) -> Option<Vec<u8>> {
    decode_packet(PHRASE, text, Instrument::valid_speech_phrase)
}

pub(crate) fn canonical(text: &str) -> Option<String> {
    if is_phrase(text) {
        encode_packet(
            PHRASE,
            &decode_phrase(text)?,
            Instrument::valid_speech_phrase,
        )
    } else {
        encode(&decode(text)?)
    }
}

pub(crate) fn apply(synth: &mut Instrument, text: &str) -> Option<()> {
    let accepted = if is_phrase(text) {
        synth.set_speech_phrase(&decode_phrase(text)?)
    } else {
        synth.set_speech_word(&decode(text)?)
    };
    accepted.then_some(())
}
