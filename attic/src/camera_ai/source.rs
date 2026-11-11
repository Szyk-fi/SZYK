//! Where frames come from. Three real sources and one that exists only for unit tests:
//!
//! * `Webcam`        the machine's camera through `nokhwa` (AVFoundation on macOS, V4L2 on Linux; Apache-2.0).
//! * `Y4mFile`       a video file in YUV4MPEG2 format (what `ffmpeg -pix_fmt yuv420p out.y4m` writes), read frame by
//!                   frame, looping; for headless runs and repeatable tests.
//! * `ImageSequence` a folder of PNG/JPEG pictures (or one picture), shown in name order, looping.
//! * `test_pattern`  (cfg(test) only) a synthetic moving pattern for tests that need a frame and nothing else.
//!
//! Frames carry the time they were captured, which is what the latency figure is measured from.

use super::frame::Frame;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub trait FrameSource {
    /// The next frame, blocking until one is ready (a camera) or immediately (a file; the caller paces it).
    fn next(&mut self) -> Result<Frame, String>;
    fn describe(&self) -> String;
    /// Frames per second the source plays at, if it has a rate of its own.
    fn nominal_fps(&self) -> Option<f32> {
        None
    }
}

/// Picks a file source for a path: a folder is an image sequence, `.y4m` a video, anything else one picture.
pub fn open_path(path: &Path) -> Result<Box<dyn FrameSource>, String> {
    if path.is_dir() {
        Ok(Box::new(ImageSequence::open(path)?))
    } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("y4m")) {
        Ok(Box::new(Y4mFile::open(path)?))
    } else {
        Ok(Box::new(ImageSequence::from_files(vec![path.to_path_buf()])?))
    }
}

pub struct ImageSequence {
    files: Vec<PathBuf>,
    next: usize,
    seq: u64,
    fps: f32,
}

impl ImageSequence {
    pub fn open(dir: &Path) -> Result<ImageSequence, String> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg")))
            .collect();
        files.sort();
        ImageSequence::from_files(files)
    }

    pub fn from_files(files: Vec<PathBuf>) -> Result<ImageSequence, String> {
        if files.is_empty() {
            return Err("no PNG or JPEG pictures there".into());
        }
        Ok(ImageSequence { files, next: 0, seq: 0, fps: 30.0 })
    }
}

impl FrameSource for ImageSequence {
    fn next(&mut self) -> Result<Frame, String> {
        let path = &self.files[self.next];
        self.next = (self.next + 1) % self.files.len();
        let img = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?.to_rgb8();
        let mut f = Frame::from_image(&img);
        f.seq = self.seq;
        self.seq += 1;
        Ok(f)
    }
    fn describe(&self) -> String {
        format!("{} picture{}", self.files.len(), if self.files.len() == 1 { "" } else { "s" })
    }
    fn nominal_fps(&self) -> Option<f32> {
        Some(self.fps)
    }
}

/// YUV4MPEG2: a text header, then `FRAME\n` and planar pixels for every frame. 4:2:0, 4:2:2, 4:4:4 and mono.
pub struct Y4mFile {
    path: PathBuf,
    rd: BufReader<File>,
    w: usize,
    h: usize,
    chroma: String,
    fps: f32,
    seq: u64,
    first_frame_at: u64,
}

fn read_header(rd: &mut BufReader<File>) -> Result<(usize, usize, String, f32), String> {
    let mut line = String::new();
    rd.read_line(&mut line).map_err(|e| e.to_string())?;
    if !line.starts_with("YUV4MPEG2") {
        return Err("not a YUV4MPEG2 file".into());
    }
    let (mut w, mut h, mut chroma, mut fps) = (0usize, 0usize, "420".to_string(), 30.0f32);
    for tok in line.split_whitespace().skip(1) {
        let (k, v) = tok.split_at(1);
        match k {
            "W" => w = v.parse().map_err(|_| "bad width")?,
            "H" => h = v.parse().map_err(|_| "bad height")?,
            "C" => chroma = v.trim_start_matches('C').to_string(),
            "F" => {
                if let Some((n, d)) = v.split_once(':') {
                    let (n, d): (f32, f32) = (n.parse().unwrap_or(30.0), d.parse().unwrap_or(1.0));
                    if d > 0.0 {
                        fps = n / d;
                    }
                }
            }
            _ => {}
        }
    }
    if w == 0 || h == 0 {
        return Err("the header has no size".into());
    }
    Ok((w, h, chroma, fps))
}

impl Y4mFile {
    pub fn open(path: &Path) -> Result<Y4mFile, String> {
        let mut rd = BufReader::new(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?);
        let (w, h, chroma, fps) = read_header(&mut rd)?;
        let first_frame_at = rd.stream_position_hint();
        Ok(Y4mFile { path: path.to_path_buf(), rd, w, h, chroma, fps, seq: 0, first_frame_at })
    }
}

trait Pos {
    fn stream_position_hint(&mut self) -> u64;
}
impl Pos for BufReader<File> {
    fn stream_position_hint(&mut self) -> u64 {
        use std::io::Seek;
        self.stream_position().unwrap_or(0)
    }
}

fn yuv_to_rgb(y: f32, u: f32, v: f32) -> [u8; 3] {
    // BT.601 limited range, what ffmpeg writes for SD/webcam material.
    let c = 1.164 * (y - 16.0);
    let (d, e) = (u - 128.0, v - 128.0);
    let cl = |x: f32| x.round().clamp(0.0, 255.0) as u8;
    [cl(c + 1.596 * e), cl(c - 0.392 * d - 0.813 * e), cl(c + 2.017 * d)]
}

impl FrameSource for Y4mFile {
    fn next(&mut self) -> Result<Frame, String> {
        use std::io::{Seek, SeekFrom};
        let mut tag = String::new();
        let n = self.rd.read_line(&mut tag).map_err(|e| e.to_string())?;
        if n == 0 {
            // End of file: loop.
            self.rd.seek(SeekFrom::Start(self.first_frame_at)).map_err(|e| e.to_string())?;
            tag.clear();
            self.rd.read_line(&mut tag).map_err(|e| e.to_string())?;
        }
        if !tag.starts_with("FRAME") {
            return Err(format!("{}: expected FRAME, found {:?}", self.path.display(), tag.trim()));
        }
        let (w, h) = (self.w, self.h);
        let (cw, ch) = match self.chroma.as_str() {
            "444" => (w, h),
            "422" => (w.div_ceil(2), h),
            "mono" => (0, 0),
            _ => (w.div_ceil(2), h.div_ceil(2)),
        };
        let mut yb = vec![0u8; w * h];
        self.rd.read_exact(&mut yb).map_err(|e| e.to_string())?;
        let (mut ub, mut vb) = (vec![128u8; cw * ch], vec![128u8; cw * ch]);
        if cw > 0 {
            self.rd.read_exact(&mut ub).map_err(|e| e.to_string())?;
            self.rd.read_exact(&mut vb).map_err(|e| e.to_string())?;
        }
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let (cx, cy) = if cw == 0 { (0, 0) } else { (x * cw / w, y * ch / h) };
                let ci = cy * cw.max(1) + cx;
                let p = if cw == 0 { [yb[y * w + x]; 3] } else { yuv_to_rgb(yb[y * w + x] as f32, ub[ci] as f32, vb[ci] as f32) };
                rgb.extend_from_slice(&p);
            }
        }
        let mut f = Frame::new(w, h, rgb);
        f.seq = self.seq;
        self.seq += 1;
        f.captured = Instant::now();
        Ok(f)
    }
    fn describe(&self) -> String {
        format!("{} {}x{} {:.0} fps", self.path.file_name().and_then(|n| n.to_str()).unwrap_or("video"), self.w, self.h, self.fps)
    }
    fn nominal_fps(&self) -> Option<f32> {
        Some(self.fps)
    }
}

/// Writes frames as a YUV4MPEG2 4:4:4 file. Used by the tests to make a real video out of real pictures, and by
/// `tools/` scripts; `ffmpeg -i clip.mp4 -pix_fmt yuv420p clip.y4m` makes one from any video.
pub fn write_y4m(path: &Path, frames: &[Frame], fps: u32) -> Result<(), String> {
    use std::io::Write;
    let first = frames.first().ok_or("no frames")?;
    let mut out = std::io::BufWriter::new(File::create(path).map_err(|e| e.to_string())?);
    writeln!(out, "YUV4MPEG2 W{} H{} F{}:1 Ip A1:1 C444", first.w, first.h, fps).map_err(|e| e.to_string())?;
    for f in frames {
        writeln!(out, "FRAME").map_err(|e| e.to_string())?;
        let (mut yp, mut up, mut vp) = (Vec::new(), Vec::new(), Vec::new());
        for p in f.rgb.chunks_exact(3) {
            let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
            yp.push((16.0 + 0.257 * r + 0.504 * g + 0.098 * b).round().clamp(0.0, 255.0) as u8);
            up.push((128.0 - 0.148 * r - 0.291 * g + 0.439 * b).round().clamp(0.0, 255.0) as u8);
            vp.push((128.0 + 0.439 * r - 0.368 * g - 0.071 * b).round().clamp(0.0, 255.0) as u8);
        }
        out.write_all(&yp).and_then(|_| out.write_all(&up)).and_then(|_| out.write_all(&vp)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The machine's camera. Must be created and used on one thread (AVFoundation objects are not `Send`).
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub struct Webcam {
    cam: nokhwa::Camera,
    name: String,
    seq: u64,
    pub w: usize,
    pub h: usize,
}

/// macOS asks the person once; this asks and waits (on the vision thread) up to `secs` for the answer.
#[cfg(target_os = "macos")]
pub fn camera_permission(secs: u64) -> bool {
    if nokhwa::nokhwa_check() {
        return true;
    }
    nokhwa::nokhwa_initialize(|_| {});
    for _ in 0..secs * 10 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if nokhwa::nokhwa_check() {
            return true;
        }
    }
    false
}

#[cfg(not(target_os = "macos"))]
pub fn camera_permission(_secs: u64) -> bool {
    true
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Webcam {
    /// Opens camera `index` asking for about `w` x `h` at `fps` (the camera picks the nearest it has).
    pub fn open(index: u32, w: u32, h: u32, fps: u32) -> Result<Webcam, String> {
        use nokhwa::pixel_format::RgbFormat;
        use nokhwa::utils::{CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType, Resolution};
        // AVFoundation (macOS) lists UVC cameras as YUYV or NV12, never MJPEG, and "closest MJPEG" is then refused with
        // "Cannot fulfill request". Try each pixel format a camera may offer, then fall back to the fastest it has.
        let mut kinds: Vec<RequestedFormatType> = [FrameFormat::YUYV, FrameFormat::NV12, FrameFormat::MJPEG]
            .into_iter()
            .map(|f| RequestedFormatType::Closest(CameraFormat::new(Resolution::new(w, h), f, fps)))
            .collect();
        kinds.push(RequestedFormatType::AbsoluteHighestFrameRate);
        let mut last = String::from("no camera format worked");
        let mut opened = None;
        for kind in kinds {
            let req = RequestedFormat::new::<RgbFormat>(kind);
            match nokhwa::Camera::new(CameraIndex::Index(index), req) {
                Ok(mut c) => match c.open_stream() {
                    Ok(()) => {
                        opened = Some(c);
                        break;
                    }
                    Err(e) => last = e.to_string(),
                },
                Err(e) => last = e.to_string(),
            }
        }
        let mut cam = opened.ok_or(last)?;
        let fmt = cam.camera_format();
        Ok(Webcam { name: cam.info().human_name(), w: fmt.width() as usize, h: fmt.height() as usize, cam, seq: 0 })
    }

    pub fn names() -> Vec<String> {
        nokhwa::query(nokhwa::utils::ApiBackend::Auto).map(|v| v.iter().map(|i| i.human_name()).collect()).unwrap_or_default()
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl FrameSource for Webcam {
    fn next(&mut self) -> Result<Frame, String> {
        use nokhwa::pixel_format::RgbFormat;
        let buf = self.cam.frame().map_err(|e| e.to_string())?;
        let captured = Instant::now();
        let img = buf.decode_image::<RgbFormat>().map_err(|e| e.to_string())?;
        let mut f = Frame::new(img.width() as usize, img.height() as usize, img.into_raw());
        f.seq = self.seq;
        f.captured = captured;
        self.seq += 1;
        Ok(f)
    }
    fn describe(&self) -> String {
        format!("{} {}x{}", self.name, self.w, self.h)
    }
}

/// Synthetic pictures. Only compiled for tests, and only used by tests that need "a frame" and nothing about
/// what is in it; every accuracy test uses real photographs.
#[cfg(test)]
pub mod test_pattern {
    use super::*;

    pub struct TestPattern {
        pub w: usize,
        pub h: usize,
        seq: u64,
    }

    impl TestPattern {
        pub fn new(w: usize, h: usize) -> TestPattern {
            TestPattern { w, h, seq: 0 }
        }
    }

    impl FrameSource for TestPattern {
        fn next(&mut self) -> Result<Frame, String> {
            let mut rgb = Vec::with_capacity(self.w * self.h * 3);
            for y in 0..self.h {
                for x in 0..self.w {
                    let on = ((x + self.seq as usize * 3) / 16 + y / 16) % 2 == 0;
                    rgb.extend_from_slice(&if on { [220, 220, 220] } else { [30, 30, 90] });
                }
            }
            let mut f = Frame::new(self.w, self.h, rgb);
            f.seq = self.seq;
            self.seq += 1;
            Ok(f)
        }
        fn describe(&self) -> String {
            "test pattern".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_y4m_file_written_from_frames_reads_back_the_same_pictures_and_loops() {
        let dir = std::env::temp_dir().join(format!("pmx_y4m_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut tp = test_pattern::TestPattern::new(64, 48);
        let frames: Vec<Frame> = (0..3).map(|_| tp.next().unwrap()).collect();
        let path = dir.join("t.y4m");
        write_y4m(&path, &frames, 15).unwrap();
        let mut src = open_path(&path).unwrap();
        assert_eq!(src.nominal_fps(), Some(15.0));
        for round in 0..2 {
            for (i, want) in frames.iter().enumerate() {
                let got = src.next().unwrap();
                assert_eq!((got.w, got.h), (64, 48));
                let worst = got.rgb.iter().zip(&want.rgb).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                assert!(worst <= 3, "round {round} frame {i}: colour round trip off by {worst}");
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_folder_of_pictures_plays_in_name_order_and_loops() {
        let dir = std::env::temp_dir().join(format!("pmx_seq_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (i, v) in [10u8, 120, 240].iter().enumerate() {
            image::RgbImage::from_pixel(8, 8, image::Rgb([*v, *v, *v])).save(dir.join(format!("f{i}.png"))).unwrap();
        }
        let mut s = open_path(&dir).unwrap();
        let got: Vec<u8> = (0..4).map(|_| s.next().unwrap().rgb[0]).collect();
        assert_eq!(got, vec![10, 120, 240, 10]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_or_empty_source_is_an_error_not_a_panic() {
        assert!(open_path(Path::new("/nonexistent/clip.y4m")).is_err());
        let dir = std::env::temp_dir().join(format!("pmx_empty_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(open_path(&dir).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
