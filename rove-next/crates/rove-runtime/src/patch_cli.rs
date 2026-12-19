//! Voice patch tools for authors and the App Maker: describe the block
//! library, check and audition a patch offline, and wrap it in a validated
//! cartridge. Nothing here touches an installed store.
use rove_audio::{
    output::OutputProtection,
    reference_render::StereoRender,
    voice_patch::{blocks::Kind, spec, Spec, VoicePatch},
};
use rove_runtime::{cartridge::Cartridge, registry::Registry};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};
use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const USAGE: &str = "patch <blocks | check PATCH | audition PATCH OUTPUT.wav | cartridge PATCH ID TITLE [THEME] [SLOT=VALUE...]>";

const THEMES: [&str; 3] = ["magenta", "ice", "amber"];

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    match args {
        [cmd] if cmd == "blocks" => {
            print!("{}", blocks_json());
            Ok(())
        }
        [cmd, source] if cmd == "check" => audition(&read(source)?, None),
        [cmd, source, output] if cmd == "audition" => audition(&read(source)?, Some(output)),
        [cmd, source, id, title, rest @ ..] if cmd == "cartridge" => {
            print!("{}", cartridge(registry, &read(source)?, id, title, rest)?);
            Ok(())
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn read(source: &str) -> Result<String, String> {
    if !fs::symlink_metadata(source)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_file()
    {
        return Err("not a regular patch file".into());
    }
    let mut bytes = Vec::new();
    File::open(source)
        .map_err(|e| e.to_string())?
        .take(spec::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > spec::MAX_BYTES {
        return Err("patch too large".into());
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn quoted(items: &[&str]) -> String {
    items
        .iter()
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The block library as JSON, for prompts and for checking generated text.
pub fn blocks_json() -> String {
    let mut out = String::from("{\n  \"format\": \"ROVE-PATCH 1\",\n");
    let _ = writeln!(
        out,
        "  \"limits\": {{\"voices\": {}, \"blocks\": {}, \"macros\": {}, \"bytes\": {}}},",
        spec::MAX_VOICES,
        spec::MAX_BLOCKS,
        spec::MAX_MACROS,
        spec::MAX_BYTES
    );
    let _ = writeln!(out, "  \"voice\": [{}],", quoted(&spec::VOICE_PORTS));
    out.push_str("  \"blocks\": [\n");
    let kinds: Vec<String> = Kind::ALL
        .iter()
        .map(|k| {
            let settings: Vec<String> = k
                .settings()
                .iter()
                .map(|s| {
                    format!(
                        "{{\"id\": \"{}\", \"min\": {}, \"max\": {}, \"default\": {}}}",
                        s.id, s.min, s.max, s.default
                    )
                })
                .collect();
            format!(
                "    {{\"kind\": \"{}\", \"inputs\": [{}], \"outputs\": [{}], \"settings\": [{}]}}",
                k.key(),
                quoted(k.inputs()),
                quoted(k.outputs()),
                settings.join(", ")
            )
        })
        .collect();
    out.push_str(&kinds.join(",\n"));
    out.push_str("\n  ]\n}\n");
    out
}

/// A three-note chord held for one second, then released and rendered until
/// every voice ends (at most the longest release a setting allows, plus a
/// second). Fails on a patch that is silent, unstable or never frees voices.
fn audition(text: &str, output: Option<&String>) -> Result<(), String> {
    let spec = Spec::decode(text).map_err(|e| format!("{e:?}"))?;
    let mut patch = VoicePatch::new(spec);
    patch.prepare(TARGET).map_err(|e| format!("{e:?}"))?;
    let mut protection = OutputProtection::new(0.95).ok_or("protection")?;
    protection.prepare(TARGET).map_err(|e| format!("{e:?}"))?;
    for key in [48, 55, 64] {
        patch.note(NoteEvent::On {
            channel: 0,
            key,
            velocity: 100,
        });
    }
    let rate = TARGET.sample_rate as usize;
    let block = TARGET.max_frames;
    let (held, limit) = (rate / block, 32 * rate / block);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for n in 0..limit {
        if n == held {
            patch.note(NoteEvent::AllNotesOff { channel: 0 });
        }
        if n > held && patch.active_voices() == 0 {
            break;
        }
        let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
        patch.process(&mut l, &mut r);
        if l.iter().chain(r.iter()).any(|s| !s.is_finite()) {
            return Err("patch produced a non-finite sample".into());
        }
        protection.process(&mut l, &mut r);
        left.extend(l);
        right.extend(r);
    }
    let voices = patch.active_voices();
    let seconds = left.len() as f32 / rate as f32;
    let rendered = StereoRender::from_channels(TARGET.sample_rate, left, right)
        .map_err(|e| format!("{e:?}"))?;
    let metrics = rendered.metrics();
    if metrics.peak < 1e-3 {
        return Err("patch is silent".into());
    }
    if voices > 0 {
        return Err("voices did not end after release".into());
    }
    if let Some(output) = output {
        if Path::new(output).extension().and_then(|s| s.to_str()) != Some("wav") {
            return Err("expected .wav destination".into());
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)
            .map_err(|e| e.to_string())?;
        rendered
            .write_wav(&mut file)
            .and_then(|()| file.flush())
            .map_err(|e| e.to_string())?;
    }
    println!(
        "patch ok: peak {} rms {} length {seconds:.2} s",
        metrics.peak, metrics.rms
    );
    Ok(())
}

/// A cartridge whose UI shows the patch's macros in slot order. Validated
/// by decoding it exactly as an install would.
fn cartridge(
    registry: &Registry,
    text: &str,
    id: &str,
    title: &str,
    rest: &[String],
) -> Result<String, String> {
    let spec = Spec::decode(text).map_err(|e| format!("{e:?}"))?;
    let (theme, values) = match rest.split_first() {
        Some((t, values)) if THEMES.contains(&t.as_str()) => (t.as_str(), values),
        _ => ("magenta", rest),
    };
    let mut macros = [0.5f32; spec::MAX_MACROS];
    for item in values {
        let (slot, value) = item.split_once('=').ok_or(USAGE)?;
        let slot: usize = slot.parse().map_err(|_| "bad slot")?;
        let value: f32 = value.parse().map_err(|_| "bad value")?;
        let cell = macros.get_mut(slot).ok_or("slot out of range")?;
        if !(0.0..=1.0).contains(&value) {
            return Err("macro values are 0..1".into());
        }
        *cell = value;
    }
    let mut slots: Vec<usize> = spec.macros.iter().map(|m| m.slot).collect();
    slots.sort_unstable();
    let mut out = format!(
        "ROVE-CARTRIDGE 3\nid {id}\nrelease 1\nhost 1\ntitle {title}\nicon synth\nlayout both\nmode program\nROVE-PRESET 2\nvoice_patch 1\n"
    );
    for (i, v) in macros.iter().enumerate() {
        let _ = writeln!(out, "m{i}={v}");
    }
    out.push_str("dsp\n");
    for line in text.lines() {
        out.push_str(line);
        out.push('\n');
    }
    let _ = writeln!(out, "ui\nROVE-UI 2\ntheme {theme}\npage main Main");
    for slot in slots {
        let _ = writeln!(out, "control m{slot}");
    }
    out.push_str("end\nend-ui\n");
    let package = Cartridge::decode(registry, &out).map_err(|e| format!("{e:?}"))?;
    Ok(package.encode())
}
