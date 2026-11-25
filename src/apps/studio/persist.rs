//! Saving, loading and exporting. A project is a folder on the SD card:
//! `<name>.studio/project.json` plus `audio/<id>.wav` (32-bit float, mono) for
//! every recorded clip. Exports render offline through the same engine the
//! audio callback runs, so what you hear is what is written.

use super::engine::*;
use super::model::*;
use crate::clock::Clock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where projects live on the card.
pub fn projects_root() -> PathBuf {
    crate::apps::sd_browser::sd_root().join("projects")
}

/// Keeps a project name usable as a folder name.
pub fn clean_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '-' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "Untitled".into() } else { n }
}

pub fn project_dir(name: &str) -> PathBuf {
    projects_root().join(format!("{}.studio", clean_name(name)))
}

/// The autosave folder (beside the other apps' saves).
pub fn autosave_dir() -> PathBuf {
    crate::util::saves_dir().join("studio").join("autosave.studio")
}

/// The FILE list's last row when an autosave exists: loading it restores what the Studio saved by itself.
pub const AUTOSAVE_ENTRY: &str = "(autosave)";

/// `name` if no project of that name is in `root` yet, else "name 2", "name 3", ... the first that is free.
/// A fresh project is called "Untitled": saving it must not write over another "Untitled" (and prune its sound).
pub fn unused_name(root: &Path, name: &str) -> String {
    let free = |n: &str| !root.join(format!("{}.studio", clean_name(n))).join("project.json").exists();
    if free(name) {
        return name.to_string();
    }
    (2..).map(|k| format!("{name} {k}")).find(|n| free(n)).unwrap_or_else(|| name.to_string())
}

/// Names of the Studio projects on the card, newest first.
pub fn list_projects() -> Vec<String> {
    let mut v: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(projects_root())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let stem = name.strip_suffix(".studio")?.to_string();
                    e.path().join("project.json").exists().then(|| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), stem))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, n)| n).collect()
}

/// What a project list shows about a project folder, read from its `project.json` without loading any sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub name: String,
    pub bpm: f64,
    /// Tracks that hold at least one clip.
    pub tracks: usize,
    pub clips: usize,
}

pub fn summary(dir: &Path) -> Option<Summary> {
    let text = std::fs::read_to_string(dir.join("project.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let name = v.get("name")?.as_str()?.to_string();
    let bpm = v.get("bpm").and_then(|b| b.as_f64()).unwrap_or(120.0);
    let (mut tracks, mut clips) = (0, 0);
    for t in v.get("tracks").and_then(|t| t.as_array()).into_iter().flatten() {
        let n = t.get("slots").and_then(|s| s.as_array()).map_or(0, |s| s.iter().filter(|c| !c.is_null()).count());
        clips += n;
        tracks += usize::from(n > 0);
    }
    Some(Summary { name, bpm, tracks, clips })
}

/// Writes `name` into the project file of `dir`, so the project is called what its folder is called.
pub fn set_name(dir: &Path, name: &str) -> Result<(), String> {
    let file = dir.join("project.json");
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let mut v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v.as_object_mut().ok_or("project.json is not an object")?.insert("name".into(), serde_json::Value::String(name.to_string()));
    let tmp = dir.join("project.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())
}

/// Writes an empty project called `name` (or the first free "name 2", ...) into `root`; returns the name it got.
pub fn create_empty(root: &Path, name: &str) -> Result<String, String> {
    let name = unused_name(root, name);
    let mut p = Project::default();
    p.name = name.clone();
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    save(&p, &root.join(format!("{}.studio", clean_name(&name))))?;
    Ok(name)
}

pub fn write_wav_mono(path: &Path, samples: &[f32], rate: u32) -> Result<(), String> {
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for s in samples {
        w.write_sample(*s).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}

fn read_wav_mono(path: &Path) -> Result<AudioData, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = r.spec();
    let ch = spec.channels.max(1) as usize;
    let all: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>().map_err(|e| e.to_string())?,
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|v| v as f32 * scale)).collect::<Result<_, _>>().map_err(|e| e.to_string())?
        }
    };
    let samples = if ch == 1 { all } else { all.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect() };
    Ok(AudioData { samples, rate: spec.sample_rate })
}

/// Writes the project into `dir` (created if needed).
pub fn save(p: &Project, dir: &Path) -> Result<(), String> {
    let audio = dir.join("audio");
    std::fs::create_dir_all(&audio).map_err(|e| format!("{}: {e}", audio.display()))?;
    let mut seen: HashMap<u32, Arc<AudioData>> = HashMap::new();
    let mut q = p.clone();
    q.for_each_audio(|a| {
        if let Some(d) = &a.data {
            seen.entry(a.data_id).or_insert_with(|| Arc::clone(d));
        }
    });
    for (id, d) in &seen {
        let path = audio.join(format!("{id}.wav"));
        let same = hound::WavReader::open(&path).map(|r| r.duration() as usize == d.samples.len() && r.spec().sample_rate == d.rate).unwrap_or(false);
        if !same {
            write_wav_mono(&path, &d.samples, d.rate)?;
        }
    }
    // Sound no clip refers to any more does not stay on the card.
    if let Ok(rd) = std::fs::read_dir(&audio) {
        for e in rd.flatten() {
            let stem = e.path().file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u32>().ok());
            if stem.is_some_and(|id| !seen.contains_key(&id)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // Written beside, then renamed in: a crash never leaves half a project file.
    let tmp = dir.join("project.json.tmp");
    std::fs::write(&tmp, p.to_json()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("project.json")).map_err(|e| e.to_string())
}

/// Loads a project; the second value counts clips whose sound file is missing (they stay, silent).
pub fn load(dir: &Path) -> Result<(Project, usize), String> {
    let text = std::fs::read_to_string(dir.join("project.json")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut p = Project::from_json(&text)?;
    let mut cache: HashMap<u32, Option<Arc<AudioData>>> = HashMap::new();
    let mut missing = 0;
    p.for_each_audio(|a| {
        let d = cache.entry(a.data_id).or_insert_with(|| read_wav_mono(&dir.join("audio").join(format!("{}.wav", a.data_id))).ok().map(Arc::new)).clone();
        if d.is_none() {
            missing += 1;
        }
        a.data = d;
    });
    p.next_audio_id = p.next_audio_id.max(p.audio_ids().into_iter().max().map_or(1, |m| m + 1));
    Ok((p, missing))
}

// -------------------------------------------------------------------- export

pub enum Render {
    /// The whole arrangement through the master.
    Mixdown,
    /// One audio track alone.
    Stem(usize),
    /// One clip, a single pass.
    Clip(usize, usize),
}

/// The note tracks whose clips are on the arrangement and that an offline render leaves out. Their
/// notes drive instruments of OTHER apps (Plaits, Rings, ...) over the note bus; those apps live in the
/// running device, not in this project, so the offline engine has nothing to play them with. Rendering
/// them would mean running the whole app graph (every instrument, its state, its randomness) offline in
/// lock step with the arrangement, which is not deterministic for the many instruments that seed their
/// own noise or follow wall-clock. The live way is BOUNCE (records the instrument into an audio clip);
/// the export then contains that clip.
pub fn note_tracks_left_out(p: &Project, what: &Render) -> Vec<usize> {
    match what {
        Render::Mixdown => (0..TRACKS).filter(|t| p.tracks[*t].kind == TrackKind::Midi && p.audible(*t) && !p.tracks[*t].arr.is_empty()).collect(),
        _ => Vec::new(),
    }
}

/// Renders offline through the real engine. Returns stereo frames.
pub fn render(p: &Project, what: Render, sr: u32) -> Result<Vec<[f32; 2]>, String> {
    let link = Link::new();
    let mut eng = Engine::new(Arc::clone(&link), Vec::new());
    let clock = Clock::new();
    clock.set_bpm(p.bpm as f32);
    clock.beats_per_bar.store(p.clock_beats(), std::sync::atomic::Ordering::Relaxed);
    let send = |c: Cmd| {
        let _ = link.send(c);
    };
    let (beats, tail_secs) = match &what {
        Render::Mixdown => {
            let b = p.song_beats();
            if b <= 0.0 {
                return Err("the arrangement is empty (record a performance or place clips first)".into());
            }
            (b, 2.0)
        }
        Render::Stem(t) => {
            if p.tracks[*t].kind != TrackKind::Audio {
                return Err("note tracks make no sound here; record their instrument onto an audio track to export it".into());
            }
            let b = p.tracks[*t].arr.iter().map(|c| c.start + c.len).fold(0.0, f64::max);
            if b <= 0.0 {
                return Err("that track has nothing on the arrangement".into());
            }
            (b, 2.0)
        }
        Render::Clip(t, s) => {
            let c = p.clip(*t, *s).ok_or("no clip there")?;
            if c.is_midi() {
                return Err("a note clip exports as a MIDI file".into());
            }
            (c.len_beats(), 0.0)
        }
    };
    let mut g = Globals { bar: p.bar(), metronome: false, count_in: false, master: p.master, rev_size: p.reverb_size, rev_level: p.reverb_level, del_beats: p.delay_beats, del_fb: p.delay_fb, del_level: p.delay_level, loop_on: false, loop_a: 0.0, loop_b: 0.0, swing: p.swing_beats() };
    if let Render::Clip(..) = what {
        g.master = 1.0;
    }
    send(Cmd::Globals(g));
    for t in 0..TRACKS {
        let tr = &p.tracks[t];
        let audible = match &what {
            Render::Mixdown => p.audible(t),
            Render::Stem(x) | Render::Clip(x, _) => t == *x,
        };
        send(Cmd::Track(t as u8, TrackRt { midi: tr.kind == TrackKind::Midi, vol: tr.vol, pan: tr.pan, sa: tr.send_a, sb: tr.send_b, audible, monitor: false, arm: false, fx: std::array::from_fn(|i| tr.fx.get(i).map_or(super::insert::InsertRt::default(), super::insert::Insert::rt)) }));
        match &what {
            Render::Clip(ct, cs) => {
                if t == *ct {
                    if let Some(rt) = p.clip(t, *cs).and_then(ClipRt::from_clip) {
                        let one = ClipRt { body: match &rt.body {
                            Body::Audio { data, start_f, end_f, gain, reverse, warp } => Body::Audio { data: Arc::clone(data), start_f: *start_f, end_f: *end_f, gain: *gain, reverse: *reverse, warp: *warp },
                            Body::Midi { notes, loop_start } => Body::Midi { notes: notes.clone(), loop_start: *loop_start },
                        }, len: rt.len, looping: false, auto: Box::new([]), route: std::sync::atomic::AtomicUsize::new(NO_ROUTE), serial: 0 };
                        send(Cmd::Arr(t as u8, vec![ArrRt { start: 0.0, len: rt.len, offset: 0.0, clip: Arc::new(one) }].into()));
                        send(Cmd::ArrMode(t as u8, true));
                    }
                }
            }
            _ => {
                let arr: Vec<ArrRt> = tr.arr.iter().filter_map(|a| Some(ArrRt { start: a.start, len: a.len, offset: a.offset, clip: ClipRt::from_clip(&a.clip)? })).collect();
                send(Cmd::Arr(t as u8, arr.into()));
                send(Cmd::ArrMode(t as u8, true));
            }
        }
    }
    let secs = beats * 60.0 / p.bpm.max(1.0) + tail_secs;
    let total = (secs * sr as f64) as usize;
    if total > sr as usize * 60 * 30 {
        return Err("too long to render".into());
    }
    send(Cmd::Mods(p.modm.cfg));
    send(Cmd::Routes(std::sync::Arc::from(p.modm.runtime_routes(&[]))));
    clock.start();
    const B: usize = 1024;
    let mut out = Vec::with_capacity(total);
    // The first block applies the start request; it renders silence at beat 0.
    let mut first = true;
    while out.len() < total {
        let snap = clock.snap();
        let n = B.min(total - out.len());
        eng.block(&snap, sr as f32, n);
        clock.end_block(n, sr as f32);
        if first {
            first = false;
            continue;
        }
        for i in 0..n {
            out.push([eng.out_l[i], eng.out_r[i]]);
        }
        // Drain what the engine hands back so its ring never fills.
        while link.evt.pop().is_some() {}
    }
    Ok(out)
}

pub fn write_wav_stereo(path: &Path, frames: &[[f32; 2]], rate: u32) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let spec = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for f in frames {
        for c in f {
            w.write_sample((c.clamp(-1.0, 1.0) * 8_388_607.0) as i32).map_err(|e| e.to_string())?;
        }
    }
    w.finalize().map_err(|e| e.to_string())
}

/// A Standard MIDI File (format 0, 480 PPQ) of a note clip.
pub fn smf_bytes(m: &MidiClip, bpm: f64) -> Vec<u8> {
    const PPQ: f64 = 480.0;
    let mut ev: Vec<(u64, u8, u8, u8)> = Vec::new(); // (tick, order, key, vel)
    for n in &m.notes {
        let on = (n.start * PPQ).round() as u64;
        let off = ((n.start + n.len) * PPQ).round() as u64;
        ev.push((on, 1, n.key, n.vel));
        ev.push((off.max(on + 1), 0, n.key, 0));
    }
    ev.sort();
    let mut track: Vec<u8> = Vec::new();
    let vlq = |mut v: u64, out: &mut Vec<u8>| {
        let mut bytes = vec![(v & 0x7f) as u8];
        v >>= 7;
        while v > 0 {
            bytes.push((v & 0x7f) as u8 | 0x80);
            v >>= 7;
        }
        bytes.reverse();
        out.extend(bytes);
    };
    let us = (60_000_000.0 / bpm.max(1.0)) as u32;
    track.extend([0x00, 0xFF, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
    let mut last = 0u64;
    for (tick, order, key, vel) in ev {
        vlq(tick - last, &mut track);
        last = tick;
        track.extend([if order == 1 { 0x90 } else { 0x80 }, key & 0x7f, vel & 0x7f]);
    }
    let end = ((m.len * PPQ).round() as u64).max(last);
    vlq(end - last, &mut track);
    track.extend([0xFF, 0x2F, 0x00]);
    let mut out = b"MThd".to_vec();
    out.extend([0, 0, 0, 6, 0, 0, 0, 1, (480u16 >> 8) as u8, (480u16 & 0xff) as u8]);
    out.extend(b"MTrk");
    out.extend((track.len() as u32).to_be_bytes());
    out.extend(track);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("studio-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn project_with_audio() -> Project {
        let mut p = Project::default();
        let data = Arc::new(AudioData { samples: (0..48_000).map(|i| (i as f32 * 0.01).sin() * 0.5).collect(), rate: 48_000 });
        let clip = Clip::audio("loop", AudioClip::from_take(data, 1, 120.0));
        p.put(4, 0, Some(clip));
        p.next_audio_id = 2;
        p.new_midi_clip(0, 1, 1);
        p
    }

    #[test]
    fn a_project_saves_to_a_folder_and_loads_back_with_its_sound() {
        let dir = tmp("roundtrip");
        let p = project_with_audio();
        save(&p, &dir).unwrap();
        assert!(dir.join("project.json").exists() && dir.join("audio/1.wav").exists());
        let (back, missing) = load(&dir).unwrap();
        assert_eq!(missing, 0);
        let a = back.clip(4, 0).unwrap().as_audio().unwrap();
        let d = a.data.as_ref().unwrap();
        assert_eq!(d.samples.len(), 48_000);
        assert!((d.samples[100] - (1.0f32).sin() * 0.5).abs() < 1e-6, "float samples survive exactly");
        assert!(back.clip(0, 1).unwrap().is_midi());
        assert_eq!(back.next_audio_id, 2);
        // Dropping the clip and saving again removes its sound file.
        let mut p2 = back;
        p2.put(4, 0, None);
        save(&p2, &dir).unwrap();
        assert!(!dir.join("audio/1.wav").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_sound_file_loads_silent_and_is_counted() {
        let dir = tmp("missing");
        save(&project_with_audio(), &dir).unwrap();
        std::fs::remove_file(dir.join("audio/1.wav")).unwrap();
        let (p, missing) = load(&dir).unwrap();
        assert_eq!(missing, 1);
        assert!(ClipRt::from_clip(p.clip(4, 0).unwrap()).is_none(), "the engine gets nothing to play");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loading_a_folder_that_is_not_a_project_says_so() {
        assert!(load(&tmp("nothing")).is_err());
        let dir = tmp("garbage");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("project.json"), "{ nope").unwrap();
        assert!(load(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_become_safe_folder_names() {
        assert_eq!(clean_name("My/Song:1"), "My-Song-1");
        assert_eq!(clean_name("   "), "Untitled");
    }

    #[test]
    fn the_mixdown_is_the_arrangement_through_the_master_with_a_tail() {
        let mut p = project_with_audio();
        let clip = p.clip(4, 0).unwrap().clone();
        assert!(render(&p, Render::Mixdown, 48_000).is_err(), "an empty arrangement says so");
        p.arr_add(4, 0.0, 4.0, 0.0, clip);
        let out = render(&p, Render::Mixdown, 48_000).unwrap();
        // 4 beats at 120 BPM is 2 s, plus the 2 s tail.
        assert_eq!(out.len(), 4 * 48_000);
        let body = out[..96_000].iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
        assert!(body > 0.1, "sound in the body: {body}");
        assert!(out[3 * 48_000..].iter().all(|f| f[0].abs() < 1e-6), "silent once the tail has run out");
        // A muted track is left out.
        p.tracks[4].mute = true;
        let out = render(&p, Render::Mixdown, 48_000).unwrap();
        assert!(out.iter().all(|f| f[0] == 0.0 && f[1] == 0.0));
    }

    #[test]
    fn a_mixdown_names_the_note_tracks_it_cannot_play_and_the_other_exports_have_none() {
        let mut p = project_with_audio();
        let audio = p.clip(4, 0).unwrap().clone();
        p.arr_add(4, 0.0, 4.0, 0.0, audio);
        assert!(note_tracks_left_out(&p, &Render::Mixdown).is_empty(), "no note track on the arrangement yet");
        let notes = p.clip(0, 1).unwrap().clone();
        p.arr_add(0, 0.0, 4.0, 0.0, notes);
        assert_eq!(note_tracks_left_out(&p, &Render::Mixdown), vec![0]);
        assert!(note_tracks_left_out(&p, &Render::Stem(4)).is_empty());
        p.tracks[0].mute = true;
        assert!(note_tracks_left_out(&p, &Render::Mixdown).is_empty(), "a muted note track is not expected in it");
    }

    #[test]
    fn a_stem_has_only_its_track_and_a_clip_export_is_one_dry_pass() {
        let mut p = project_with_audio();
        let clip = p.clip(4, 0).unwrap().clone();
        p.arr_add(4, 0.0, 4.0, 0.0, clip.clone());
        p.arr_add(5, 0.0, 4.0, 0.0, clip);
        let stem = render(&p, Render::Stem(4), 48_000).unwrap();
        let both = render(&p, Render::Mixdown, 48_000).unwrap();
        let (s, b) = (stem[1000][0], both[1000][0]);
        assert!(b.abs() > s.abs() * 1.5, "the mixdown holds both tracks, the stem one: {s} vs {b}");
        assert!(render(&p, Render::Stem(0), 48_000).is_err(), "a note track has no audio of its own");
        let one = render(&p, Render::Clip(4, 0), 48_000).unwrap();
        assert_eq!(one.len(), 48_000, "the clip is a second long");
        assert!(one.iter().any(|f| f[0].abs() > 0.1));
        assert!(render(&p, Render::Clip(0, 1), 48_000).is_err());
    }

    #[test]
    fn a_wav_writes_and_reads_back_at_24_bit() {
        let dir = tmp("wav");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.wav");
        let frames: Vec<[f32; 2]> = (0..100).map(|i| [i as f32 / 100.0, -(i as f32) / 100.0]).collect();
        write_wav_stereo(&path, &frames, 48_000).unwrap();
        let r = hound::WavReader::open(&path).unwrap();
        assert_eq!((r.spec().channels, r.spec().bits_per_sample, r.duration()), (2, 24, 100));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_clip_becomes_a_valid_midi_file() {
        let mut m = MidiClip::empty(4.0);
        m.add(Note { start: 0.0, len: 1.0, key: 60, vel: 100 });
        m.add(Note { start: 1.0, len: 0.5, key: 64, vel: 80 });
        let b = smf_bytes(&m, 120.0);
        assert_eq!(&b[..4], b"MThd");
        assert_eq!(&b[14..18], b"MTrk");
        let len = u32::from_be_bytes([b[18], b[19], b[20], b[21]]) as usize;
        assert_eq!(b.len(), 22 + len, "the track length is right");
        assert_eq!(&b[b.len() - 3..], &[0xFF, 0x2F, 0x00], "ends with end-of-track");
        // 120 BPM is 500 000 microseconds per quarter.
        assert_eq!(&b[22..30], &[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, 0x00]);
        assert!(b.windows(3).any(|w| w == [0x90, 60, 100]) && b.windows(3).any(|w| w == [0x80, 64, 0]));
    }
}
