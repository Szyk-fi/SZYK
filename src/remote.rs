//! LAN remote play: the real app keeps running on this machine and a phone
//! browser shows its screen, plays its audio and sends touch input back.
//! Off unless asked for (`PORTAMAX_REMOTE=1` or `--remote`); see
//! docs/REMOTE_PLAY.md.
//!
//! One TCP port serves the touch page (`GET /`) and a WebSocket (`/ws`).
//! Server -> phone, binary messages whose first byte is the kind:
//!   1 = JPEG of the 1920x1080 panel, 2 = final mix as PCM
//!       (`u32` LE sample rate, `u8` channels = 2, then interleaved `i16` LE).
//! and one text message on connect, `hello <audio-rate>`.
//! Phone -> server, text messages parsed by [`parse_event`].
//!
//! Threading: the UI thread only copies the finished frame (`publish_frame`,
//! `try_lock`); a JPEG encoder thread, an audio sender thread, an accept loop
//! and two threads per phone do everything else. The audio thread only ever
//! writes into a lock-free ring (`Hub::tap`): no lock, no allocation, no I/O.
//! The WebSocket server is hand-written on `std` (SHA-1, base64 and framing are
//! about 100 lines) so remote play adds a JPEG encoder and nothing else.

use crate::audio::OutputTap;
use crate::controller::ControllerState;
use crate::display::{PANEL_HEIGHT, PANEL_WIDTH};
use std::io::{self, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 8480;
const PAGE: &str = include_str!("../assets/remote/index.html");
/// Phones allowed at once; more would only multiply the encode/send cost of
/// a frame nobody can look at twice.
const MAX_CLIENTS: usize = 4;
const VIDEO_FPS: u64 = 30;
const JPEG_QUALITY: u8 = 72;
/// Queue depth per phone. A full queue means the phone (or Wi-Fi) is behind,
/// so new media is dropped rather than letting latency grow.
const CLIENT_QUEUE: usize = 8;
/// The phone pings every 5 s; silence this long means it went away.
const CLIENT_IDLE_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_CLIENT_FRAME: u64 = 4096;
const KIND_VIDEO: u8 = 1;
const KIND_AUDIO: u8 = 2;

// ---------------------------------------------------------------- input ---

/// A control event from the phone, in the units `ControllerState` takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RemoteEvent {
    Pad { index: usize, down: bool },
    /// F1-F4, edge-triggered.
    Top(usize),
    /// Encoder 1 or 2 turned by a number of detents (positive = clockwise).
    Knob { knob: u8, delta: i32 },
    /// Encoder 1 or 2 pushed.
    KnobPress(u8),
    Nav(Nav),
    Home,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
}

/// `pad <0-15> <0|1>`, `top <0-3>`, `knob <1|2> <delta>`, `press <1|2>`,
/// `nav up|down|left|right`, `home`. Anything else (the keep-alive `ping`
/// included) is `None`.
pub fn parse_event(text: &str) -> Option<RemoteEvent> {
    let mut parts = text.split_whitespace();
    let ev = match parts.next()? {
        "pad" => {
            let index: usize = parts.next()?.parse().ok()?;
            let down = match parts.next()? {
                "1" => true,
                "0" => false,
                _ => return None,
            };
            if index >= 16 {
                return None;
            }
            RemoteEvent::Pad { index, down }
        }
        "top" => {
            let i: usize = parts.next()?.parse().ok()?;
            if i >= 4 {
                return None;
            }
            RemoteEvent::Top(i)
        }
        "knob" => {
            let knob: u8 = parts.next()?.parse().ok()?;
            let delta: i32 = parts.next()?.parse().ok()?;
            if !(1..=2).contains(&knob) {
                return None;
            }
            // A finger can't turn an encoder faster than this; it bounds a
            // malformed or hostile message.
            RemoteEvent::Knob { knob, delta: delta.clamp(-16, 16) }
        }
        "press" => {
            let knob: u8 = parts.next()?.parse().ok()?;
            if !(1..=2).contains(&knob) {
                return None;
            }
            RemoteEvent::KnobPress(knob)
        }
        "nav" => RemoteEvent::Nav(match parts.next()? {
            "up" => Nav::Up,
            "down" => Nav::Down,
            "left" => Nav::Left,
            "right" => Nav::Right,
            _ => return None,
        }),
        "home" => RemoteEvent::Home,
        _ => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(ev)
}

/// What one phone has pressed, so a dropped connection can't leave a pad
/// (and its note) stuck down.
#[derive(Default)]
pub struct Session {
    held: [bool; 16],
}

impl Session {
    /// Fills the same `ControllerState` slots the keyboard, MIDI and gamepad
    /// drivers do; `Input::poll` then reads them like any other source.
    pub fn apply(&mut self, ctl: &ControllerState, ev: RemoteEvent) {
        match ev {
            RemoteEvent::Pad { index, down } => {
                self.held[index] = down;
                ctl.remote_grid[index].store(down, Ordering::Relaxed);
            }
            RemoteEvent::Top(i) => ctl.set_top(i),
            RemoteEvent::Knob { knob: 1, delta } => ctl.add_knob1_delta(delta),
            RemoteEvent::Knob { delta, .. } => ctl.add_knob2_delta(delta),
            RemoteEvent::KnobPress(1) => ctl.set_knob1_press(),
            RemoteEvent::KnobPress(_) => ctl.set_knob2_press(),
            // Same sign convention as the gamepad D-pad: negative steps = up.
            RemoteEvent::Nav(Nav::Up) => ctl.add_nav_delta(-1),
            RemoteEvent::Nav(Nav::Down) => ctl.add_nav_delta(1),
            RemoteEvent::Nav(Nav::Left) => ctl.add_nav_x(-1),
            RemoteEvent::Nav(Nav::Right) => ctl.add_nav_x(1),
            RemoteEvent::Home => ctl.set_home(),
        }
    }

    pub fn release_all(&mut self, ctl: &ControllerState) {
        for (i, held) in self.held.iter_mut().enumerate() {
            if std::mem::take(held) {
                ctl.remote_grid[i].store(false, Ordering::Relaxed);
            }
        }
    }
}

// ----------------------------------------------------------- audio ring ---

/// Single-producer (audio thread) single-consumer (sender thread) ring of
/// interleaved stereo `f32`. Plain atomics, no `unsafe`, nothing to lock.
struct AudioRing {
    buf: Box<[AtomicU32]>,
    mask: usize,
    /// Monotonic sample counters; `head - tail` is the fill level.
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl AudioRing {
    fn new(capacity_pow2: usize) -> Self {
        assert!(capacity_pow2.is_power_of_two());
        Self {
            buf: (0..capacity_pow2).map(|_| AtomicU32::new(0)).collect(),
            mask: capacity_pow2 - 1,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Producer. Writes the whole block as stereo or none of it, so the
    /// consumer always sees whole frames. A consumer that fell behind loses
    /// audio here rather than slowing the audio thread.
    fn push_block(&self, block: &[f32], channels: usize) -> bool {
        let channels = channels.max(1);
        let frames = block.len() / channels;
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if self.buf.len() - (head - tail) < frames * 2 {
            return false;
        }
        let mut at = head;
        for frame in block.chunks_exact(channels) {
            let left = frame[0];
            let right = if channels > 1 { frame[1] } else { frame[0] };
            self.buf[at & self.mask].store(left.to_bits(), Ordering::Relaxed);
            self.buf[(at + 1) & self.mask].store(right.to_bits(), Ordering::Relaxed);
            at += 2;
        }
        self.head.store(at, Ordering::Release);
        true
    }

    /// Consumer: everything queued, appended to `out`.
    fn drain_into(&self, out: &mut Vec<f32>) {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        out.extend((tail..head).map(|i| f32::from_bits(self.buf[i & self.mask].load(Ordering::Relaxed))));
        self.tail.store(head, Ordering::Release);
    }
}

/// `[kind, rate u32 LE, channels u8, i16 LE interleaved...]`
fn audio_packet(rate: u32, stereo: &[f32]) -> Vec<u8> {
    let mut p = Vec::with_capacity(6 + stereo.len() * 2);
    p.push(KIND_AUDIO);
    p.extend_from_slice(&rate.to_le_bytes());
    p.push(2);
    for &s in stereo {
        let s = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        p.extend_from_slice(&((s * 32767.0).round() as i16).to_le_bytes());
    }
    p
}

// ------------------------------------------------------------------ hub ---

struct Client {
    id: u64,
    tx: SyncSender<Arc<Vec<u8>>>,
}

pub struct Hub {
    controller: Arc<ControllerState>,
    clients: Mutex<Vec<Client>>,
    /// `clients.len()`, readable without the lock from the UI and audio threads.
    count: AtomicUsize,
    next_id: AtomicU64,
    frame: Mutex<Vec<u32>>,
    frame_seq: AtomicU64,
    /// Encode and send the next frame even if it is unchanged (a phone just joined).
    force_frame: AtomicBool,
    ring: AudioRing,
    sample_rate: AtomicU32,
}

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

impl Hub {
    pub fn new(controller: Arc<ControllerState>) -> Arc<Self> {
        Arc::new(Self {
            controller,
            clients: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
            next_id: AtomicU64::new(1),
            frame: Mutex::new(Vec::new()),
            frame_seq: AtomicU64::new(0),
            force_frame: AtomicBool::new(false),
            // ~0.7 s of 48 kHz stereo.
            ring: AudioRing::new(1 << 17),
            sample_rate: AtomicU32::new(0),
        })
    }

    fn add_client(&self, tx: SyncSender<Arc<Vec<u8>>>) -> Option<u64> {
        let mut clients = self.clients.lock().unwrap();
        if clients.len() >= MAX_CLIENTS {
            return None;
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        clients.push(Client { id, tx });
        self.count.store(clients.len(), Ordering::Relaxed);
        self.force_frame.store(true, Ordering::Relaxed);
        Some(id)
    }

    fn remove_client(&self, id: u64) {
        let mut clients = self.clients.lock().unwrap();
        clients.retain(|c| c.id != id);
        self.count.store(clients.len(), Ordering::Relaxed);
    }

    fn broadcast(&self, msg: Arc<Vec<u8>>) {
        let mut clients = self.clients.lock().unwrap();
        // A full queue drops this message for that phone only; a closed one
        // is a phone that left (its connection thread removes it as well).
        clients.retain(|c| !matches!(c.tx.try_send(msg.clone()), Err(TrySendError::Disconnected(_))));
        self.count.store(clients.len(), Ordering::Relaxed);
    }

    /// UI thread, once per presented frame. Never blocks: a frame is skipped
    /// if the encoder happens to hold the slot.
    pub fn publish_frame(&self, panel: &[u32]) {
        if self.count.load(Ordering::Relaxed) == 0 {
            return;
        }
        if let Ok(mut slot) = self.frame.try_lock() {
            slot.clear();
            slot.extend_from_slice(panel);
            self.frame_seq.fetch_add(1, Ordering::Release);
        }
    }

    /// One encoder-thread step: JPEG-encode the newest frame and queue it for
    /// every phone. Returns whether anything was sent. `last` holds the
    /// previous frame's RGB so an unchanged screen costs no encode or bandwidth.
    fn encode_tick(&self, rgb: &mut Vec<u8>, last: &mut Vec<u8>, seen_seq: &mut u64) -> bool {
        let seq = self.frame_seq.load(Ordering::Acquire);
        let force = self.force_frame.swap(false, Ordering::Relaxed);
        if seq == *seen_seq && !force {
            return false;
        }
        {
            let slot = self.frame.lock().unwrap();
            if slot.len() != PANEL_WIDTH * PANEL_HEIGHT {
                return false;
            }
            rgb.clear();
            for &px in slot.iter() {
                rgb.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, px as u8]);
            }
        }
        *seen_seq = seq;
        if !force && rgb == last {
            return false;
        }
        let mut msg = vec![KIND_VIDEO];
        let encoder = jpeg_encoder::Encoder::new(&mut msg, JPEG_QUALITY);
        if encoder.encode(rgb, PANEL_WIDTH as u16, PANEL_HEIGHT as u16, jpeg_encoder::ColorType::Rgb).is_err() {
            return false;
        }
        std::mem::swap(rgb, last);
        self.broadcast(Arc::new(ws_frame(OP_BINARY, &msg)));
        true
    }

    /// One audio-sender step: forward what the ring holds.
    fn audio_tick(&self, scratch: &mut Vec<f32>) {
        scratch.clear();
        self.ring.drain_into(scratch);
        if scratch.is_empty() {
            return;
        }
        let rate = self.sample_rate.load(Ordering::Relaxed);
        self.broadcast(Arc::new(ws_frame(OP_BINARY, &audio_packet(rate, scratch))));
    }

    fn spawn_workers(self: &Arc<Self>) {
        let hub = self.clone();
        std::thread::Builder::new()
            .name("remote-video".into())
            .spawn(move || {
                let period = Duration::from_millis(1000 / VIDEO_FPS);
                let (mut rgb, mut last, mut seen) = (Vec::new(), Vec::new(), 0u64);
                loop {
                    let started = Instant::now();
                    if hub.count.load(Ordering::Relaxed) == 0 {
                        std::thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                    hub.encode_tick(&mut rgb, &mut last, &mut seen);
                    std::thread::sleep(period.saturating_sub(started.elapsed()));
                }
            })
            .ok();
        let hub = self.clone();
        std::thread::Builder::new()
            .name("remote-audio".into())
            .spawn(move || {
                let mut scratch = Vec::new();
                loop {
                    if hub.count.load(Ordering::Relaxed) == 0 {
                        // Nobody is listening, so the tap isn't writing either;
                        // whatever is left would be stale when a phone joins.
                        scratch.clear();
                        hub.ring.drain_into(&mut scratch);
                        std::thread::sleep(Duration::from_millis(100));
                    } else {
                        hub.audio_tick(&mut scratch);
                        std::thread::sleep(Duration::from_millis(15));
                    }
                }
            })
            .ok();
    }
}

impl OutputTap for Hub {
    fn tap(&self, mixed: &[f32], channels: usize, sample_rate: f32) {
        self.sample_rate.store(sample_rate as u32, Ordering::Relaxed);
        if self.count.load(Ordering::Relaxed) != 0 {
            self.ring.push_block(mixed, channels);
        }
    }
}

/// Called after each presented frame by `Os::run`; free when remote play is off.
pub fn publish_frame(panel: &[u32]) {
    if let Some(hub) = HUB.get() {
        hub.publish_frame(panel);
    }
}

// ----------------------------------------------------------- websocket ----

const OP_TEXT: u8 = 0x1;
const OP_BINARY: u8 = 0x2;
const OP_CLOSE: u8 = 0x8;
const OP_PING: u8 = 0x9;
const OP_PONG: u8 = 0xA;

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (hv, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *hv = hv.wrapping_add(v);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// RFC 6455 section 4.2.2: the proof the server read the client's key.
fn accept_key(client_key: &str) -> String {
    base64(&sha1(format!("{client_key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()))
}

/// A server -> client frame (never masked).
fn ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 10);
    f.push(0x80 | opcode);
    match payload.len() {
        n if n < 126 => f.push(n as u8),
        n if n <= 0xFFFF => {
            f.push(126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(payload);
    f
}

struct WsMessage {
    opcode: u8,
    payload: Vec<u8>,
}

/// A client -> server frame. Clients must mask; fragmented messages are not
/// something this page sends, so they are refused instead of reassembled.
fn read_frame<R: Read>(r: &mut R) -> io::Result<WsMessage> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let mut head = [0u8; 2];
    r.read_exact(&mut head)?;
    let (fin, opcode) = (head[0] & 0x80 != 0, head[0] & 0x0F);
    if !fin || opcode == 0 {
        return Err(bad("fragmented frames unsupported"));
    }
    if head[1] & 0x80 == 0 {
        return Err(bad("client frame not masked"));
    }
    let len = match head[1] & 0x7F {
        126 => {
            let mut b = [0u8; 2];
            r.read_exact(&mut b)?;
            u16::from_be_bytes(b) as u64
        }
        127 => {
            let mut b = [0u8; 8];
            r.read_exact(&mut b)?;
            u64::from_be_bytes(b)
        }
        n => n as u64,
    };
    if len > MAX_CLIENT_FRAME {
        return Err(bad("frame too large"));
    }
    let mut mask = [0u8; 4];
    r.read_exact(&mut mask)?;
    let mut payload = vec![0u8; len as usize];
    r.read_exact(&mut payload)?;
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Ok(WsMessage { opcode, payload })
}

// ------------------------------------------------------------ http server -

/// Reads up to the blank line that ends the request head.
fn read_head(stream: &mut TcpStream) -> io::Result<String> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 1024];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
        if data.len() > 8192 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "request head too large"));
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        data.extend_from_slice(&chunk[..n]);
    }
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body));
}

fn handle_connection(hub: Arc<Hub>, mut stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Ok(head) = read_head(&mut stream) else { return };
    let mut lines = head.lines();
    let request = lines.next().unwrap_or_default();
    let mut path = request.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/");
    if request.split_whitespace().next() != Some("GET") {
        return respond(&mut stream, "405 Method Not Allowed", "text/plain", b"GET only");
    }
    let header = |name: &str| {
        lines.clone().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    if path == "/ws" && header("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket")) {
        let Some(key) = header("sec-websocket-key") else {
            return respond(&mut stream, "400 Bad Request", "text/plain", b"missing key");
        };
        return serve_websocket(hub, stream, &key);
    }
    if path == "/index.html" {
        path = "/";
    }
    match path {
        "/" => respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        _ => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
    }
}

fn serve_websocket(hub: Arc<Hub>, mut stream: TcpStream, key: &str) {
    let (tx, rx) = sync_channel::<Arc<Vec<u8>>>(CLIENT_QUEUE);
    let Some(id) = hub.add_client(tx.clone()) else {
        return respond(&mut stream, "503 Service Unavailable", "text/plain", b"too many remote players");
    };
    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept_key(key)
    );
    let Ok(mut writer) = stream.try_clone() else { return hub.remove_client(id) };
    if stream.write_all(handshake.as_bytes()).is_err() {
        return hub.remove_client(id);
    }
    let _ = stream.set_read_timeout(Some(CLIENT_IDLE_TIMEOUT));
    let _ = writer.set_write_timeout(Some(Duration::from_secs(2)));
    let hello = format!("hello {}", hub.sample_rate.load(Ordering::Relaxed));
    let _ = tx.try_send(Arc::new(ws_frame(OP_TEXT, hello.as_bytes())));

    // Writer: the only thread that writes to this socket, so frames never interleave.
    let writer_thread = std::thread::spawn(move || {
        for msg in rx {
            if writer.write_all(&msg).is_err() {
                break;
            }
        }
        let _ = writer.shutdown(std::net::Shutdown::Both);
    });

    let mut session = Session::default();
    while let Ok(msg) = read_frame(&mut stream) {
        match msg.opcode {
            OP_TEXT => {
                if let Some(ev) = std::str::from_utf8(&msg.payload).ok().and_then(parse_event) {
                    session.apply(&hub.controller, ev);
                }
            }
            OP_PING => {
                let _ = tx.try_send(Arc::new(ws_frame(OP_PONG, &msg.payload)));
            }
            OP_CLOSE => break,
            _ => {}
        }
    }
    session.release_all(&hub.controller);
    hub.remove_client(id);
    drop(tx);
    let _ = stream.shutdown(std::net::Shutdown::Both);
    let _ = writer_thread.join();
}

/// Accept loop; one thread per connection.
fn serve(hub: Arc<Hub>, listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        let hub = hub.clone();
        std::thread::spawn(move || handle_connection(hub, stream));
    }
}

/// The address a phone on this machine's LAN would use. Connecting a UDP
/// socket sends nothing; it only makes the OS pick the outgoing interface.
fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// `1`/`true`/`on` mean the default port; a number is the port itself.
fn port_from(v: &str) -> Option<u16> {
    match v {
        "" | "1" | "true" | "on" => Some(DEFAULT_PORT),
        other => other.parse().ok().filter(|p| *p > 1),
    }
}

/// `PORTAMAX_REMOTE` (`1`, or a port number) or `--remote[=port]` turns it on.
fn requested_port() -> Option<u16> {
    if let Ok(v) = std::env::var("PORTAMAX_REMOTE") {
        if matches!(v.as_str(), "0" | "false" | "off") {
            return None;
        }
        return port_from(&v);
    }
    std::env::args().find_map(|a| {
        if a == "--remote" {
            Some(DEFAULT_PORT)
        } else {
            a.strip_prefix("--remote=").and_then(port_from)
        }
    })
}

/// Starts remote play if it was asked for, installs the audio tap and prints
/// the phone URL. Does nothing otherwise.
pub fn start_if_requested(controller: Arc<ControllerState>, engine: &crate::audio::ActiveProcessor) {
    let Some(port) = requested_port() else { return };
    let listener = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("remote play: couldn't listen on port {port}: {e}");
            return;
        }
    };
    let hub = Hub::new(controller);
    if HUB.set(hub.clone()).is_err() {
        return;
    }
    engine.set_tap(hub.clone());
    hub.spawn_workers();
    let host = lan_ip().map_or_else(|| "localhost".to_string(), |ip| ip.to_string());
    println!("Remote play: open http://{host}:{port}/ on a phone on the same Wi-Fi (no password: LAN only).");
    std::thread::spawn(move || serve(hub, listener));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Shutdown;

    fn masked(opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mask = [0x12, 0x34, 0x56, 0x78];
        let mut f = vec![0x80 | opcode, 0x80 | payload.len() as u8];
        f.extend_from_slice(&mask);
        f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        f
    }

    #[test]
    fn handshake_matches_the_rfc_6455_example() {
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn sha1_and_base64_known_vectors() {
        let hex = |d: [u8; 20]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        let long = vec![b'a'; 1000]; // several blocks
        assert_eq!(hex(sha1(&long)), "291e9a6c66994949b57ba5e650361e98fc36b1ba");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }

    #[test]
    fn server_frames_use_the_right_length_encoding() {
        assert_eq!(ws_frame(OP_TEXT, b"hi"), [0x81, 2, b'h', b'i']);
        let mid = ws_frame(OP_BINARY, &vec![0; 300]);
        assert_eq!(&mid[..4], &[0x82, 126, 1, 44]);
        let big = ws_frame(OP_BINARY, &vec![0; 70_000]);
        assert_eq!(&big[..10], &[0x82, 127, 0, 0, 0, 0, 0, 1, 17, 112]);
    }

    #[test]
    fn client_frames_are_unmasked_and_validated() {
        let m = read_frame(&mut masked(OP_TEXT, b"pad 3 1").as_slice()).unwrap();
        assert_eq!((m.opcode, m.payload.as_slice()), (OP_TEXT, &b"pad 3 1"[..]));
        // unmasked, fragmented, oversized
        assert!(read_frame(&mut [0x81, 2, b'h', b'i'].as_slice()).is_err());
        assert!(read_frame(&mut [0x01, 0x82, 0, 0, 0, 0, 1, 2].as_slice()).is_err());
        assert!(read_frame(&mut [0x81, 0xFE, 0xFF, 0xFF].as_slice()).is_err());
    }

    #[test]
    fn events_parse_and_reject_garbage() {
        use RemoteEvent::*;
        assert_eq!(parse_event("pad 15 1"), Some(Pad { index: 15, down: true }));
        assert_eq!(parse_event("pad 0 0"), Some(Pad { index: 0, down: false }));
        assert_eq!(parse_event("top 3"), Some(Top(3)));
        assert_eq!(parse_event("knob 2 -3"), Some(Knob { knob: 2, delta: -3 }));
        assert_eq!(parse_event("knob 1 9999"), Some(Knob { knob: 1, delta: 16 }));
        assert_eq!(parse_event("press 1"), Some(KnobPress(1)));
        assert_eq!(parse_event("nav left"), Some(Nav(self::Nav::Left)));
        assert_eq!(parse_event("home"), Some(Home));
        for bad in ["", "ping", "pad 16 1", "pad 1 2", "pad x 1", "top 4", "knob 3 1", "press 0", "nav", "nav sideways", "home now", "pad 1"] {
            assert_eq!(parse_event(bad), None, "{bad:?}");
        }
    }

    /// Remote events must land where `Input::poll` reads the other drivers'.
    #[test]
    fn events_fill_the_controller_state_like_the_other_drivers() {
        let ctl = ControllerState::new();
        let mut s = Session::default();
        s.apply(&ctl, RemoteEvent::Pad { index: 5, down: true });
        assert!(ctl.pad_down(5) && !ctl.pad_down(4));
        s.apply(&ctl, RemoteEvent::Top(2));
        assert!(ctl.take_top(2) && !ctl.take_top(2));
        s.apply(&ctl, RemoteEvent::Knob { knob: 1, delta: 2 });
        s.apply(&ctl, RemoteEvent::Knob { knob: 2, delta: -1 });
        assert_eq!((ctl.take_knob1_delta(), ctl.take_knob2_delta()), (2, -1));
        s.apply(&ctl, RemoteEvent::KnobPress(2));
        assert!(ctl.take_knob2_press() && !ctl.take_knob1_press());
        s.apply(&ctl, RemoteEvent::Nav(Nav::Up));
        s.apply(&ctl, RemoteEvent::Nav(Nav::Up));
        s.apply(&ctl, RemoteEvent::Nav(Nav::Down));
        assert_eq!(ctl.take_nav_delta(), -1);
        s.apply(&ctl, RemoteEvent::Nav(Nav::Right));
        // D-pad left/right also edits as knob 2, as the gamepad's does.
        assert_eq!((ctl.take_nav_x(), ctl.take_knob2_delta()), (1, 1));
        s.apply(&ctl, RemoteEvent::Home);
        assert!(ctl.take_home() && !ctl.take_home());
        // A phone that vanishes mid-press must not leave the pad stuck.
        s.release_all(&ctl);
        assert!(!ctl.pad_down(5));
    }

    #[test]
    fn audio_ring_keeps_whole_stereo_frames_and_drops_instead_of_blocking() {
        let ring = AudioRing::new(16);
        assert!(ring.push_block(&[0.1, 0.2, 0.3, 0.4], 2));
        // mono is duplicated to both channels
        assert!(ring.push_block(&[0.5], 1));
        // 4 frames = 8 samples, but only 16 - 6 = 10 free: fits; then it doesn't
        assert!(ring.push_block(&[0.0; 4], 1));
        assert!(!ring.push_block(&[0.0; 4], 1), "full ring drops the block");
        let mut out = Vec::new();
        ring.drain_into(&mut out);
        assert_eq!(&out[..6], &[0.1, 0.2, 0.3, 0.4, 0.5, 0.5]);
        assert_eq!(out.len(), 14);
        // more than two channels: first two only
        assert!(ring.push_block(&[1.0, -1.0, 9.0, 9.0], 4));
        out.clear();
        ring.drain_into(&mut out);
        assert_eq!(out, [1.0, -1.0]);
    }

    #[test]
    fn audio_packets_are_clamped_16_bit_pcm_with_a_header() {
        let p = audio_packet(48000, &[0.0, 1.0, -1.0, 2.0, f32::NAN, -0.5]);
        assert_eq!(p[0], KIND_AUDIO);
        assert_eq!(u32::from_le_bytes(p[1..5].try_into().unwrap()), 48000);
        assert_eq!(p[5], 2);
        let s: Vec<i16> = p[6..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(s, [0, 32767, -32767, 32767, 0, -16384]);
    }

    #[test]
    fn the_tap_is_silent_without_phones_and_forwards_the_mix_with_one() {
        let hub = Hub::new(Arc::new(ControllerState::new()));
        hub.tap(&[0.5; 8], 2, 44100.0);
        let mut got = Vec::new();
        hub.ring.drain_into(&mut got);
        assert!(got.is_empty(), "no phone connected: nothing buffered");
        let (tx, rx) = sync_channel(CLIENT_QUEUE);
        hub.add_client(tx).unwrap();
        hub.tap(&[0.25; 8], 2, 44100.0);
        hub.audio_tick(&mut got);
        let msg = rx.try_recv().unwrap();
        // 2-byte WebSocket header + kind + rate + channels, then 8 samples.
        assert_eq!(msg[2], KIND_AUDIO);
        assert_eq!(u32::from_le_bytes(msg[3..7].try_into().unwrap()), 44100);
        assert_eq!(msg.len(), 2 + 6 + 16);
    }

    #[test]
    fn frames_are_jpeg_encoded_once_per_change() {
        let hub = Hub::new(Arc::new(ControllerState::new()));
        let (tx, rx) = sync_channel(CLIENT_QUEUE);
        hub.add_client(tx).unwrap();
        let mut frame = vec![0u32; PANEL_WIDTH * PANEL_HEIGHT];
        for (i, px) in frame.iter_mut().enumerate() {
            *px = if (i % PANEL_WIDTH) < PANEL_WIDTH / 2 { 0xFF2010 } else { 0x1040FF };
        }
        hub.publish_frame(&frame);
        let (mut rgb, mut last, mut seen) = (Vec::new(), Vec::new(), 0);
        assert!(hub.encode_tick(&mut rgb, &mut last, &mut seen));
        let msg = rx.try_recv().unwrap();
        assert_eq!(msg[0], 0x82, "one final binary frame");
        let payload = &msg[if msg[1] == 126 { 4 } else { 10 }..];
        assert_eq!(&payload[..3], &[KIND_VIDEO, 0xFF, 0xD8]);
        assert!(!hub.encode_tick(&mut rgb, &mut last, &mut seen), "same pixels: nothing to send");
        frame[0] = 0x00FF00;
        hub.publish_frame(&frame);
        assert!(hub.encode_tick(&mut rgb, &mut last, &mut seen), "a changed pixel is sent");
    }

    #[test]
    fn port_selection_rules() {
        assert_eq!(port_from("1"), Some(8480));
        assert_eq!(port_from("9000"), Some(9000));
        assert_eq!(port_from("nope"), None);
        assert_eq!(port_from("0"), None);
    }

    /// The real thing over a socket: page, handshake, input in, media out.
    #[test]
    fn page_websocket_input_and_media_round_trip() {
        let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
            eprintln!("skipped: sandbox forbids sockets");
            return;
        };
        let addr = listener.local_addr().unwrap();
        let ctl = Arc::new(ControllerState::new());
        let hub = Hub::new(ctl.clone());
        let server_hub = hub.clone();
        std::thread::spawn(move || serve(server_hub, listener));

        let mut page = TcpStream::connect(addr).unwrap();
        page.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut body = String::new();
        page.read_to_string(&mut body).unwrap();
        assert!(body.starts_with("HTTP/1.1 200") && body.contains("<canvas"));

        let mut ws = TcpStream::connect(addr).unwrap();
        ws.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        ws.write_all(
            b"GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        )
        .unwrap();
        let mut seen = Vec::new();
        let mut b = [0u8; 1];
        while !seen.ends_with(b"\r\n\r\n") {
            ws.read_exact(&mut b).unwrap();
            seen.push(b[0]);
        }
        let head = String::from_utf8(seen).unwrap();
        assert!(head.starts_with("HTTP/1.1 101") && head.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        let hello = server_frame(&mut ws);
        assert_eq!(hello, (OP_TEXT, b"hello 0".to_vec()));

        ws.write_all(&masked(OP_TEXT, b"pad 7 1")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ctl.pad_down(7) {
            assert!(Instant::now() < deadline, "pad press never arrived");
            std::thread::sleep(Duration::from_millis(5));
        }

        // Media: a frame and an audio block published now reach the phone.
        let frame = vec![0x336699u32; PANEL_WIDTH * PANEL_HEIGHT];
        hub.publish_frame(&frame);
        let (mut rgb, mut last, mut seq) = (Vec::new(), Vec::new(), 0);
        assert!(hub.encode_tick(&mut rgb, &mut last, &mut seq));
        let (op, video) = server_frame(&mut ws);
        assert_eq!((op, video[0], &video[1..3]), (OP_BINARY, KIND_VIDEO, &[0xFF, 0xD8][..]), "JPEG SOI");
        assert_eq!(&video[video.len() - 2..], &[0xFF, 0xD9], "JPEG EOI");
        assert!(!hub.encode_tick(&mut rgb, &mut last, &mut seq), "unchanged screen isn't re-sent");
        hub.tap(&[0.5; 64], 2, 48000.0);
        hub.audio_tick(&mut Vec::new());
        let (op, audio) = server_frame(&mut ws);
        assert_eq!((op, audio[0], audio.len()), (OP_BINARY, KIND_AUDIO, 6 + 128));

        // Dropping the connection releases the pad.
        ws.shutdown(Shutdown::Both).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while ctl.pad_down(7) {
            assert!(Instant::now() < deadline, "pad stayed stuck after disconnect");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn server_frame(s: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).unwrap();
        let len = match h[1] {
            126 => {
                let mut b = [0u8; 2];
                s.read_exact(&mut b).unwrap();
                u16::from_be_bytes(b) as usize
            }
            127 => {
                let mut b = [0u8; 8];
                s.read_exact(&mut b).unwrap();
                u64::from_be_bytes(b) as usize
            }
            n => n as usize,
        };
        let mut p = vec![0u8; len];
        s.read_exact(&mut p).unwrap();
        (h[0] & 0x0F, p)
    }
}
