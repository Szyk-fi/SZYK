//! The simulator's screen recorder. A small window of its own picks what to record (the screen only, or the whole
//! console with its pads), the output size (as shown, 720p, 1080p, 1440p or 4K, scaled up with the picture kept in
//! proportion and black bars where it does not fill the frame) and starts and stops it. Pictures come from
//! `Window::take_snapshot` thirty times a second; the sound is the final mix, taken on the audio thread by
//! `audio::RecTap`. `ffmpeg` (which must be installed) encodes the pictures while recording and joins the sound on at
//! the end. Files go to `~/Movies/Rove`.
//!
//! Nothing here runs on the device, and nothing here touches the audio thread except the tap's lock-free ring.

use portamax_sim::audio::RecTap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

slint::slint! {
    component Choice inherits Rectangle {
        in property <string> label;
        in property <bool> on;
        in property <bool> enabled: true;
        callback picked();
        height: 40px;
        border-radius: 4px;
        border-width: 1px;
        border-color: root.on ? #FF5A1F : #3a3a3e;
        background: root.on ? #FF5A1F : #1b1b1e;
        opacity: root.enabled ? 1 : 0.4;
        Text { text: root.label; color: root.on ? #000000 : #e8e8ea; font-size: 15px; font-weight: 600; horizontal-alignment: center; vertical-alignment: center; }
        TouchArea { enabled: root.enabled; clicked => { root.picked(); } }
    }
    export component RecorderWindow inherits Window {
        title: "ROVE recorder";
        width: 460px;
        height: 250px;
        background: #111113;
        in-out property <int> what: 0;
        in-out property <int> size: 4;
        in property <bool> recording: false;
        in property <string> status: "Ready";
        callback toggle();
        property <[string]> whats: ["SCREEN ONLY", "WHOLE CONSOLE"];
        property <[string]> sizes: ["AS SHOWN", "720p", "1080p", "1440p", "4K"];
        VerticalLayout {
            padding: 14px;
            spacing: 10px;
            Text { text: "RECORD"; color: #8a8a90; font-size: 14px; letter-spacing: 2px; }
            HorizontalLayout {
                spacing: 8px;
                for name[i] in root.whats : Choice { label: name; on: root.what == i; enabled: !root.recording; picked => { root.what = i; } }
            }
            Text { text: "OUTPUT SIZE"; color: #8a8a90; font-size: 14px; letter-spacing: 2px; }
            HorizontalLayout {
                spacing: 8px;
                for name[i] in root.sizes : Choice { label: name; on: root.size == i; enabled: !root.recording; picked => { root.size = i; } }
            }
            Rectangle {
                height: 48px;
                border-radius: 4px;
                background: root.recording ? #d21f1f : #e8e8ea;
                Text { text: root.recording ? "■  STOP" : "●  RECORD, WITH SOUND"; color: root.recording ? #ffffff : #111113; font-size: 17px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
                TouchArea { clicked => { root.toggle(); } }
            }
            Text { text: root.status; color: #c8c8cc; font-size: 14px; wrap: word-wrap; }
        }
    }
}

/// Frames a second of the recording (the simulator's own timer runs at about this).
pub const FPS: u32 = 30;
/// The output frames: (label for the file name, width, height). The first is "as shown": no scaling.
pub const SIZES: [(&str, u32, u32); 5] = [("native", 0, 0), ("720p", 1280, 720), ("1080p", 1920, 1080), ("1440p", 2560, 1440), ("4k", 3840, 2160)];

/// The screen's rectangle inside the window, in logical pixels: the geometry of `device_frame.slint` (the panel alone
/// when the window is smaller than the console, else the 960 x 540 logical screen at its place in the body).
pub fn screen_rect(w: f32, h: f32) -> (f32, f32, f32, f32) {
    if w < 1660.0 || h < 820.0 {
        let dw = w.min(h * 16.0 / 9.0);
        let dh = dw * 9.0 / 16.0;
        ((w - dw) / 2.0, (h - dh) / 2.0, dw, dh)
    } else {
        let mm = 960.0 / 154.9056;
        let (body_w, body_h) = (260.0 * mm, 100.0 * mm);
        (((w - body_w) / 2.0).round() + 8.5472 * mm, ((h - body_h - 170.0) / 2.0).round() + 6.4328 * mm, 960.0, 540.0)
    }
}

/// The crop in whole physical pixels with even sides (the encoder needs even sizes), kept inside the picture.
pub fn crop_px(rect: (f32, f32, f32, f32), scale: f32, pic: (u32, u32)) -> (u32, u32, u32, u32) {
    let x = ((rect.0 * scale).round().max(0.0) as u32).min(pic.0.saturating_sub(2));
    let y = ((rect.1 * scale).round().max(0.0) as u32).min(pic.1.saturating_sub(2));
    let w = ((rect.2 * scale).round() as u32).min(pic.0 - x) & !1;
    let h = ((rect.3 * scale).round() as u32).min(pic.1 - y) & !1;
    (x, y, w.max(2), h.max(2))
}

/// The ffmpeg picture filter: the crop (if any), then the size.
pub fn filter(crop: Option<(u32, u32, u32, u32)>, size: usize) -> String {
    let mut f = String::new();
    if let Some((x, y, w, h)) = crop {
        f.push_str(&format!("crop={w}:{h}:{x}:{y},"));
    }
    let (_, w, h) = SIZES[size.min(SIZES.len() - 1)];
    if w == 0 {
        f.push_str("scale=trunc(iw/2)*2:trunc(ih/2)*2");
    } else {
        f.push_str(&format!("scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:black"));
    }
    f
}

fn ffmpeg() -> Option<String> {
    ["ffmpeg", "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"]
        .into_iter()
        .find(|p| Command::new(p).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false))
        .map(str::to_string)
}

fn stamp() -> String {
    Command::new("date").arg("+%Y%m%d-%H%M%S").output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "recording".into())
}

struct Active {
    frames: SyncSender<(u64, Vec<u8>)>,
    writer: std::thread::JoinHandle<()>,
    started: Instant,
    pic: (u32, u32),
    wav: hound::WavWriter<std::io::BufWriter<std::fs::File>>,
    read: usize,
    spare: Vec<f32>,
    video: PathBuf,
    sound: PathBuf,
    out: PathBuf,
    tool: String,
    dropped: u64,
}

pub struct Recorder {
    pub window: RecorderWindow,
    tap: Arc<RecTap>,
    want: std::rc::Rc<std::cell::Cell<bool>>,
    active: Option<Active>,
    /// What the finishing thread reports (the saved file, or what went wrong).
    done: Arc<Mutex<Option<String>>>,
    /// A check run: `PORTAMAX_RECORD_CHECK=what,size,seconds` records by itself, prints what happened and quits.
    check: Option<(Instant, f32)>,
    screen_viewport: Option<(f32,f32,f32,f32)>,
}

impl Recorder {
    pub fn new(tap: Arc<RecTap>) -> Self {
        let window = RecorderWindow::new().unwrap();
        let want = std::rc::Rc::new(std::cell::Cell::new(false));
        let w = want.clone();
        window.on_toggle(move || w.set(!w.get()));
        window.window().on_close_requested(|| slint::CloseRequestResponse::HideWindow);
        let _ = window.show();
        let mut check = None;
        if let Ok(v) = std::env::var("PORTAMAX_RECORD_CHECK") {
            let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if p.len() == 3 {
                window.set_what(p[0] as i32);
                window.set_size(p[1] as i32);
                check = Some((Instant::now(), p[2]));
            }
        }
        Self { window, tap, want, active: None, done: Arc::new(Mutex::new(None)), check, screen_viewport: None }
    }

    /// Actual logical bounds of the panel from the live Slint component.
    pub fn set_screen_viewport(&mut self, rect: (f32,f32,f32,f32)) {
        self.screen_viewport = Some(rect);
    }
    fn start(&mut self, main: &slint::Window) -> Result<(), String> {
        let tool = ffmpeg().ok_or("ffmpeg was not found. Install it (brew install ffmpeg) and press RECORD again.")?;
        let shot = main.take_snapshot().map_err(|e| format!("This window cannot be captured: {e}"))?;
        let pic = (shot.width(), shot.height());
        let scale = main.scale_factor();
        let screen_only = self.window.get_what() == 0;
        let crop = screen_only.then(|| crop_px(self.screen_viewport.unwrap_or_else(|| screen_rect(pic.0 as f32 / scale, pic.1 as f32 / scale)), scale, pic));
        let size = self.window.get_size().max(0) as usize;
        let dir = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("Movies").join("Rove");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
        let name = format!("rove-{}-{}-{}", stamp(), if screen_only { "screen" } else { "console" }, SIZES[size.min(SIZES.len() - 1)].0);
        let (video, sound, out) = (dir.join(format!(".{name}.video.mp4")), dir.join(format!(".{name}.wav")), dir.join(format!("{name}.mp4")));
        let mut child = Command::new(&tool)
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", pic.0, pic.1), "-r", &FPS.to_string(), "-i", "-", "-vf", &filter(crop, size), "-c:v", "libx264", "-preset", "veryfast", "-crf", "16", "-pix_fmt", "yuv420p"])
            .arg(&video)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        let mut pipe = child.stdin.take().ok_or("ffmpeg has no input")?;
        // The writer owns the pipe. A frame comes with its number; the last picture is written again for every
        // number that was skipped (the window was busy, or the encoder was behind), so picture and sound stay in step.
        let (tx, rx) = sync_channel::<(u64, Vec<u8>)>(6);
        let writer = std::thread::spawn(move || {
            let mut written = 0u64;
            let mut last: Option<Vec<u8>> = None;
            for (number, frame) in rx {
                if let Some(prev) = &last {
                    while written < number {
                        if pipe.write_all(prev).is_err() {
                            return;
                        }
                        written += 1;
                    }
                }
                if pipe.write_all(&frame).is_err() {
                    return;
                }
                written = number + 1;
                last = Some(frame);
            }
            drop(pipe);
            let _ = child.wait();
        });
        let (rate, channels) = self.tap.format();
        let wav = hound::WavWriter::create(&sound, hound::WavSpec { channels: channels as u16, sample_rate: rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float }).map_err(|e| format!("Could not write the sound: {e}"))?;
        self.tap.on.store(true, Ordering::Relaxed);
        let read = self.tap.position();
        self.active = Some(Active { frames: tx, writer, started: Instant::now(), pic, wav, read, spare: Vec::with_capacity(1 << 16), video, sound, out, tool, dropped: 0 });
        Ok(())
    }

    fn stop(&mut self) {
        let Some(mut a) = self.active.take() else { return };
        self.tap.on.store(false, Ordering::Relaxed);
        a.spare.clear();
        self.tap.drain(a.read, &mut a.spare);
        for s in &a.spare {
            let _ = a.wav.write_sample(*s);
        }
        let done = Arc::clone(&self.done);
        let Active { frames, writer, wav, video, sound, out, tool, dropped, .. } = a;
        drop(frames);
        // Finishing waits for the encoder, so it has a thread of its own and the simulator keeps running.
        std::thread::spawn(move || {
            let _ = writer.join();
            let _ = wav.finalize();
            let joined = Command::new(&tool).args(["-y", "-loglevel", "error", "-i"]).arg(&video).arg("-i").arg(&sound).args(["-c:v", "copy", "-c:a", "aac", "-b:a", "256k", "-shortest", "-movflags", "+faststart"]).arg(&out).stdout(Stdio::null()).stderr(Stdio::null()).status();
            let said = match joined {
                Ok(s) if s.success() => {
                    let _ = std::fs::remove_file(&video);
                    let _ = std::fs::remove_file(&sound);
                    format!("Saved {}{}", out.display(), if dropped > 0 { format!("  ({dropped} pictures repeated)") } else { String::new() })
                }
                _ => format!("The picture and the sound could not be joined. They are kept apart: {} and {}", video.display(), sound.display()),
            };
            *done.lock().unwrap() = Some(said);
        });
        self.window.set_status("Finishing the file...".into());
    }

    /// Once per simulator frame: start or stop if RECORD was pressed, take the picture and the sound.
    pub fn frame(&mut self, main: &slint::Window) {
        if let Some(said) = self.done.lock().unwrap().take() {
            if self.check.is_some() {
                println!("RECORD CHECK: {said}");
                std::process::exit(0);
            }
            self.window.set_status(said.into());
        }
        if let Some((since, secs)) = self.check {
            // Two seconds for the window to come up, then the recording, then stop.
            let t = since.elapsed().as_secs_f32();
            self.want.set(t > 2.0 && t < 2.0 + secs);
        }
        if self.want.get() != self.active.is_some() {
            if self.want.get() {
                if let Err(e) = self.start(main) {
                    if self.check.is_some() {
                        println!("RECORD CHECK: {e}");
                        std::process::exit(1);
                    }
                    self.want.set(false);
                    self.window.set_status(e.into());
                }
            } else {
                self.stop();
            }
            self.window.set_recording(self.active.is_some());
        }
        let Some(a) = self.active.as_mut() else { return };
        a.spare.clear();
        a.read = self.tap.drain(a.read, &mut a.spare);
        for s in &a.spare {
            let _ = a.wav.write_sample(*s);
        }
        let number = (a.started.elapsed().as_secs_f64() * FPS as f64) as u64;
        match main.take_snapshot() {
            Ok(shot) if (shot.width(), shot.height()) == a.pic => {
                if a.frames.try_send((number, shot.as_bytes().to_vec())).is_err() {
                    a.dropped += 1;
                }
            }
            Ok(_) => {
                self.want.set(false);
                self.stop();
                self.window.set_recording(false);
                self.window.set_status("Stopped: the window changed size. The file up to then is being saved.".into());
                return;
            }
            Err(_) => a.dropped += 1,
        }
        let secs = a.started.elapsed().as_secs();
        self.window.set_status(format!("Recording  {}:{:02}", secs / 60, secs % 60).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_is_found_in_the_console_and_fills_a_small_window() {
        let (x, y, w, h) = screen_rect(1660.0, 820.0);
        assert!((x - (24.0 + 52.97)).abs() < 0.05 && (y - (15.0 + 39.87)).abs() < 0.05 && (w, h) == (960.0, 540.0), "{x} {y}");
        assert_eq!(screen_rect(960.0, 540.0), (0.0, 0.0, 960.0, 540.0));
        assert_eq!(screen_rect(1200.0, 540.0), (120.0, 0.0, 960.0, 540.0));
    }

    #[test]
    fn the_crop_is_even_and_stays_inside_the_picture() {
        assert_eq!(crop_px((0.0,0.0,960.0,540.0),2.0,(1920,1080)),(0,0,1920,1080));
        assert_eq!(crop_px((265.0, 95.0, 800.0, 480.0), 2.0, (3060, 1328)), (530, 190, 1600, 960));
        let (x, y, w, h) = crop_px((0.0, 0.0, 801.0, 481.0), 1.0, (801, 481));
        assert!(x + w <= 801 && y + h <= 481 && w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn the_filter_scales_up_to_4k_keeping_the_proportion() {
        assert_eq!(filter(None, 0), "scale=trunc(iw/2)*2:trunc(ih/2)*2");
        let f = filter(Some((530, 190, 1600, 960)), 4);
        assert!(f.starts_with("crop=1600:960:530:190,scale=3840:2160:force_original_aspect_ratio=decrease:flags=lanczos,pad=3840:2160:"), "{f}");
    }
}
