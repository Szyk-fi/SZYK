//! PSYCHE's desktop companion launcher. The bundled self-contained browser
//! renderers are the tested prototype, not a native GPU port. This utility
//! exposes a selected ROVE audio bus as read-only, local analysis features;
//! no raw audio leaves the process and no processor is added to the mix.
use crate::app::{App, Input, RowShape};
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}};
use std::time::{Duration, Instant};

const LAB: &str = include_str!("../../apps/psyche/ROVE_PSYCHE_SYNESTHESIA.html");
const WORKSTATION: &str = include_str!("../../apps/psyche/ROVE_PSYCHE_SYNESTHESIA_WORKSTATION.html");
const PERFORMANCE: &str = include_str!("../../apps/psyche/performance.js");
const HARMONY: &str = include_str!("../../apps/psyche/harmony.js");
const QUICK_AUDIO: &str = include_str!("../../apps/psyche/quick_audio.js");
const N: usize = 1024;
const HARM_N: usize = 4096;
const HARM_BINS: usize = 342;
// The bus itself does not carry a sample-rate tag. These bands assume the
// simulator's nominal 48 kHz rate; they are estimates at other rates.
const NOMINAL_RATE: f32 = 48_000.0;

#[derive(Default, Debug, Clone, Copy, serde::Serialize)]
struct Features {
    rms: f32,
    bass: f32,
    mid: f32,
    high: f32,
    onset: f32,
    centroid_hz: f32,
}

struct Analysis {
    fft: Arc<dyn Fft<f32>>,
    bins: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    previous_rms: f32,
    onset_hold: f32,
}
impl Analysis {
    fn new() -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        Self { fft, bins: vec![Complex::new(0.0, 0.0); N], scratch, previous_rms: 0.0, onset_hold: 0.0 }
    }
    fn reset(&mut self) { self.previous_rms = 0.0; self.onset_hold = 0.0; }
    fn analyze(&mut self, data: &[f32]) -> Features {
        let tail = &data[data.len().saturating_sub(N)..];
        if tail.is_empty() { self.reset(); return Features::default(); }
        let mut sum = 0.0;
        for (i, bin) in self.bins.iter_mut().enumerate() {
            let v = tail.get(i).copied().unwrap_or(0.0);
            let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
            sum += v*v;
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (N-1) as f32).cos();
            *bin = Complex::new(v*w, 0.0);
        }
        let rms = (sum / tail.len() as f32).sqrt();
        let onset = ((rms - self.previous_rms).max(0.0) * 5.0).clamp(0.0, 1.0);
        self.previous_rms = rms;
        self.onset_hold = onset.max(self.onset_hold * 0.72);
        self.fft.process_with_scratch(&mut self.bins, &mut self.scratch);
        let mut bands = [0.0f32; 3];
        let (mut weighted, mut power) = (0.0, 0.0);
        for (i, bin) in self.bins.iter().enumerate().take(N/2).skip(1) {
            let hz = i as f32 * NOMINAL_RATE / N as f32;
            let p = bin.norm_sqr() * 8.0 / (N*N) as f32;
            let band = if hz < 250.0 { 0 } else if hz < 2500.0 { 1 } else { 2 };
            bands[band] += p;
            weighted += hz*p;
            power += p;
        }
        let levels = bands.map(|p| (p.sqrt()*2.0).clamp(0.0, 1.0));
        Features { rms, bass: levels[0], mid: levels[1], high: levels[2], onset: self.onset_hold,
            centroid_hz: if power > 1e-12 { weighted / power } else { 0.0 } }
    }
}

// An independent, longer transform of a single contiguous published block.
// Never concatenate snapshots: the AudioBus has no sequence number and
// the gaps between polls would invent spurious pitch information.
// Zero padding improves peak interpolation, not frequency resolution.
struct HarmonicSpectrum {
    fft: Arc<dyn Fft<f32>>,
    bins: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    power: [f32; HARM_BINS],
}
impl HarmonicSpectrum {
    fn new() -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(HARM_N);
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        Self { fft, bins: vec![Complex::new(0.0, 0.0); HARM_N], scratch, power: [0.0; HARM_BINS] }
    }
    fn analyze(&mut self, data: &[f32]) -> usize {
        let tail = &data[data.len().saturating_sub(HARM_N)..];
        self.power.fill(0.0);
        if tail.len() < 1024 { return tail.len(); }
        self.bins.fill(Complex::new(0.0, 0.0));
        let len = tail.len();
        for (i, &v) in tail.iter().enumerate() {
            let v = if v.is_finite() { v.clamp(-1.0,1.0) } else { 0.0 };
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (len-1) as f32).cos();
            self.bins[i] = Complex::new(v*w, 0.0);
        }
        self.fft.process_with_scratch(&mut self.bins, &mut self.scratch);
        for (p,b) in self.power.iter_mut().zip(self.bins.iter()) {
            *p = b.norm_sqr() / (len*len) as f32;
        }
        len
    }
}

// Insert an opt-in-by-launch, same-origin client. Local imported audio still
// takes precedence. Closing the bridge causes the live features to expire.
const CLIENT: &str = r#"<script>
(function(){
 let last=null;
 const zero={rms:0,bass:0,mid:0,high:0,onset:0,centroid_hz:0,source:'none',connected:false};
 window.ROVE_PSY_FEATURES=zero;
 function display(){
   let el=document.getElementById('rove-live-source');
   if(!el&&document.body){el=document.createElement('div');el.id='rove-live-source';el.style.cssText='position:fixed;bottom:0;right:0;z-index:9999;background:#080808;border:1px solid #444;color:#d4fc59;padding:5px 8px;font:10px monospace;pointer-events:none';document.body.appendChild(el)}
   if(el)el.textContent=last&&last.connected?'ROVE LIVE / '+last.source+' / RMS '+Math.round(last.rms*100)+'% / TRANSIENT '+Math.round(last.onset*100)+'%':'ROVE LIVE / NO SIGNAL';
 }
 async function poll(){
   try{const r=await fetch('/features',{cache:'no-store',signal:AbortSignal.timeout(600)});if(!r.ok)throw Error('offline');last=await r.json();window.ROVE_PSY_FEATURES=last;window.ROVE_PSY_FEATURES_RECEIVED=performance.now();}
   catch(e){const q=window.ROVE_PSY_FEATURES;last=null;window.ROVE_PSY_FEATURES={...zero,clock_beat:window.PsychePerformance?window.PsychePerformance.position(0,true,q,window.ROVE_PSY_FEATURES_RECEIVED,performance.now()):0,clock_running:false};}
   const input=PsycheHarmony.input(window.ROVE_PSY_FEATURES);window.ROVE_PSY_HARMONY=PsycheHarmony.update(input);PsycheHarmony.display(input,window.ROVE_PSY_HARMONY);
   display();setTimeout(poll,75);
 }
 poll();
})();
</script>"#;
fn companion_page(lab: bool) -> String {
    let source = if lab { LAB } else { WORKSTATION };
    let page = if lab {
        source.replacen("else energy=0;if(ticks%3===0)", "else energy=window.ROVE_PSY_FEATURES?window.ROVE_PSY_FEATURES.bass:0;if(ticks%3===0)", 1)
    } else {
        source.replacen("else{let b=phase*128/60;bands=", "else if(window.ROVE_PSY_FEATURES){let q=window.ROVE_PSY_FEATURES;bands=[q.bass,q.mid,q.high];for(let i=0;i<128;i++)bins[i]=Math.round(255*bands[Math.min(2,Math.floor(i/43))]);}else{let b=phase*128/60;bands=", 1)
    };
    let page = if lab { page } else {
        page.replacen("const sources=[\'Off\',\'Bass\',\'Mid\',\'Treble\',\'Beat\'", "const sources=[\'Off\',\'Bass\',\'Mid\',\'Treble\',\'Live RMS\',\'Live Onset\',\'Live Centroid\',...PsycheHarmony.sources,...PsycheQuick.sources,\'Beat\'", 1)
            .replacen("function gSignal(n){let b=", "function gSignal(n){if(PsycheQuick.sources.includes(n.mod))return PsycheQuick.signal(n.mod,graphAudio,window.ROVE_PSY_FEATURES,!!(analyser&&audio&&!audio.paused));if(PsycheHarmony.sources.includes(n.mod))return PsycheHarmony.signal(n.mod,window.ROVE_PSY_HARMONY);let q=window.ROVE_PSY_FEATURES;if(n.mod===\'Live RMS\')return q?q.rms:0;if(n.mod===\'Live Onset\')return q?q.onset:0;if(n.mod===\'Live Centroid\')return q?Math.min(1,q.centroid_hz/10000):0;let b=", 1)
    };
    let page = if lab { page } else {
        page.replacen("function gStep(){return Math.floor(phase*(graph.bpm||128)/60*4)%16}", "function gStep(){return PsychePerformance.step(PsychePerformance.beat(phase*(graph.bpm||128)/60),16)}", 1)
            .replacen("let b=phase*(graph.bpm||128)/60;return n.mod", "let b=PsychePerformance.beat(phase*(graph.bpm||128)/60);return n.mod", 1)
            .replacen("function gMod(n,v,target=0){let routes=", "function gMod(n,v,target=0){v=PsychePerformance.locked(graph.performance,n,target,PsychePerformance.beat(phase*(graph.bpm||128)/60),v);let routes=", 1)
            .replacen("schedule(g);return clone(g);", "PsychePerformance.validate(g.performance);schedule(g);return clone(g);", 1)
            .replacen("gWires();gInspector();gSequenceUi()}", "gWires();gInspector();gSequenceUi();PsychePerformance.mount(graph,gName,PsyMatter.defs,labels,()=>phase*(graph.bpm||128)/60);PsycheQuick.mount(graph,graphSelected,gName,PsyMatter.defs,labels,gEdit,()=>({bands:graphAudio,live:window.ROVE_PSY_FEATURES,local:!!(analyser&&audio&&!audio.paused),paused}),id=>PsyGraph.schedule(graph).order.some(n=>n.id===id))}", 1)
            .replacen("(gSignal(r)*2-1)*r.depth", "PsycheQuick.delta(r,gSignal(r))", 1)
            .replacen("Manual tempo, not audio beat detection.", "Follows the ROVE transport by default; switch to local tempo in Performance.", 1)
    };
    let page = page.replacen("s.connect(analyser);analyser.connect(ac.destination)", "s.connect(analyser);analyser.connect(ac.destination);PsycheHarmony.attach(s,ac,audio)", 1);
    page.replacen("</head>", &format!("<script>{PERFORMANCE}</script><script>{HARMONY}</script><script>{QUICK_AUDIO}</script>{CLIENT}</head>"), 1)
}

struct Bridge { port: u16, stop: Arc<AtomicBool> }
impl Drop for Bridge {
    fn drop(&mut self) { self.stop.store(true, Ordering::Release); }
}
fn response(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\n\r\n", body.len())?;
    stream.write_all(body)
}
fn request_path(request: &str, port: u16) -> Option<&str> {
    let mut lines = request.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    if first.next()? != "GET" { return None; }
    let path = first.next()?;
    if !matches!(first.next()?, "HTTP/1.0" | "HTTP/1.1") { return None; }
    let expected = format!("127.0.0.1:{port}");
    let mut host_ok = false;
    for line in lines {
        if line.is_empty() { break; }
        let (key, value) = line.split_once(':')?;
        let value = value.trim();
        if key.eq_ignore_ascii_case("host") { host_ok = value == expected; }
        if key.eq_ignore_ascii_case("origin") && value != format!("http://{expected}") { return None; }
        if key.eq_ignore_ascii_case("sec-fetch-site") && value == "cross-site" { return None; }
    }
    host_ok.then_some(path)
}
fn handle(mut stream: TcpStream, port: u16, lab: &str, workstation: &str, json: &str) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut request = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while request.len() < 8192 {
        let n = stream.read(&mut chunk)?;
        if n == 0 { return Ok(()); }
        request.extend_from_slice(&chunk[..n]);
        if request.windows(4).any(|w| w == b"\r\n\r\n") { break; }
    }
    if !request.windows(4).any(|w| w == b"\r\n\r\n") { return Ok(()); }
    let path = std::str::from_utf8(&request).ok().and_then(|r| request_path(r,port));
    match path {
        Some("/lab") => response(&mut stream,"200 OK","text/html; charset=utf-8",lab.as_bytes()),
        Some("/workstation") => response(&mut stream,"200 OK","text/html; charset=utf-8",workstation.as_bytes()),
        Some("/features") => response(&mut stream,"200 OK","application/json",json.as_bytes()),
        Some(_) => response(&mut stream,"404 Not Found","text/plain",b"Not found"),
        None => response(&mut stream,"403 Forbidden","text/plain",b"Local same-origin access only"),
    }
}
impl Bridge {
    fn start(bus: Arc<AudioBus>, source: Arc<AtomicUsize>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1",0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let lab = companion_page(true);
        let workstation = companion_page(false);
        std::thread::Builder::new().name("psyche-companion".into()).spawn(move || {
            let clock = crate::clock::Clock::shared();
            let mut analyzer = Analysis::new();
            let mut harmony = HarmonicSpectrum::new();
            let mut harmonic_serial = 0u32;
            let mut previous_source = NO_SOURCE;
            let mut samples = Vec::with_capacity(HARM_N);
            let mut last_analysis = Instant::now() - Duration::from_secs(1);
            let mut json = String::new();
            while !running.load(Ordering::Acquire) {
                let idx = source.load(Ordering::Relaxed);
                if idx != previous_source || last_analysis.elapsed() >= Duration::from_millis(50) {
                    if idx != previous_source { analyzer.reset(); previous_source = idx; }
                    last_analysis = Instant::now();
                    samples.clear();
                    // peek is a non-consuming monitor; it neither changes
                    // the dry-send gate nor requests that an app wake up.
                    if let Some(buf) = bus.peek(idx) {
                        if let Ok(data) = buf.try_lock() {
                            samples.extend_from_slice(&data[data.len().saturating_sub(HARM_N)..]);
                        }
                    }
                    let features = analyzer.analyze(&samples);
                    let harmonic_samples = harmony.analyze(&samples);
                    harmonic_serial = harmonic_serial.wrapping_add(1);
                    let transport = clock.snap();
                    json = serde_json::json!({
                        "source":bus.source_name(idx),
                        "connected":idx != NO_SOURCE && !samples.is_empty(),
                        "rms":features.rms,"bass":features.bass,"mid":features.mid,
                        "high":features.high,"onset":features.onset,"centroid_hz":features.centroid_hz,
                        "nominal_sample_rate":NOMINAL_RATE,
                        "harmonic_fft":HARM_N,"harmonic_samples":harmonic_samples,
                        "harmonic_power":&harmony.power[..],"harmonic_serial":harmonic_serial,
                        "clock_beat":transport.beat,"clock_bpm":transport.bpm,
                        "clock_running":transport.running,"clock_epoch":transport.epoch,
                        "clock_bar_beats":clock.bar_beats()
                    }).to_string();
                }
                match listener.accept() {
                    Ok((stream,_)) => { let _ = handle(stream,port,&lab,&workstation,&json); }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
                    Err(_) => break,
                }
            }
        })?;
        Ok(Self {port,stop})
    }
}

fn open_browser(url: &str) -> io::Result<()> {
    #[cfg(target_os="macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os="windows")]
    let mut cmd = { let mut c = std::process::Command::new("rundll32"); c.arg("url.dll,FileProtocolHandler"); c };
    #[cfg(not(any(target_os="macos",target_os="windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    let mut child = cmd.arg(url).spawn()?;
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

pub struct PsycheApp {
    bus: Arc<AudioBus>,
    source: Arc<AtomicUsize>,
    list: ParamList,
    bridge: Option<Bridge>,
    status: String,
}
impl PsycheApp {
    fn new(bus: Arc<AudioBus>) -> Self {
        Self {bus,source:Arc::new(AtomicUsize::new(NO_SOURCE)),list:ParamList::new(),bridge:None,status:"Stopped".into()}
    }
    fn cycle(&self, delta: i32) {
        let current = self.source.load(Ordering::Relaxed);
        self.source.store(self.bus.cycle(current,delta),Ordering::Relaxed);
    }
    fn open(&mut self, lab: bool) {
        // Registry/input audits may exercise every control. Never open external
        // windows or sockets from those tests.
        if cfg!(test) { self.status = "Test: launch suppressed".into(); return; }
        if self.bridge.is_none() {
            match Bridge::start(self.bus.clone(),self.source.clone()) {
                Ok(b) => self.bridge = Some(b),
                Err(e) => { self.status = format!("Bridge: {e}"); return; }
            }
        }
        if let Some(b) = self.bridge.as_ref() {
            let url = format!("http://127.0.0.1:{}/{}",b.port,if lab {"lab"} else {"workstation"});
            self.status = match open_browser(&url) {
                Ok(()) => url,
                Err(_) => format!("Open manually: {url}"),
            };
        }
    }
    fn stop(&mut self) { self.bridge = None; self.status = "Stopped".into(); }
}
impl App for PsycheApp {
    fn tick(&mut self,input:&Input) {
        self.list.navigate_input(input,5,1);
        if self.list.selected == 0 && input.knob2 != 0 { self.cycle(input.knob2); }
        if input.knob1_press || input.knob2_press || input.nav_select {
            match self.list.selected { 1 => self.open(false), 2 => self.open(true), 3 => self.stop(), _ => {} }
        }
    }
    fn slint_rows(&self) -> Vec<(String,String,bool)> {
        vec![
            ("Audio source".into(),self.bus.source_name(self.source.load(Ordering::Relaxed)),false),
            ("Workstation".into(),"Open browser".into(),false),
            ("Laboratory".into(),"Open browser".into(),false),
            ("Stop bridge".into(),"Select".into(),false),
            ("Status".into(),self.status.clone(),false),
        ]
    }
    fn slint_selected(&self) -> usize { self.list.selected }
    fn slint_row_shapes(&self) -> Vec<RowShape> { vec![RowShape::Plain;5] }
    fn adjust_setting(&mut self,index:usize,delta:i32) { if index==0 {self.cycle(delta)} }
    fn hint(&self) -> String { "Pick an audio source; SELECT opens companion".into() }
    // Leave the bridge up on navigation so other apps can be performed.
    // The global STOP/PANIC path is still free to stop the sound normally.
    fn draw(&mut self,fb:&mut FrameBuffer) {
        let bg=Rgb565::new(0,0,0);
        let accent=Rgb565::new(26,62,11);
        let white=Rgb565::new(30,60,30);
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new("PSYCHE / SYNESTHESIA",Point::new(16,35),MonoTextStyle::new(&SPLEEN_16X32,accent)).draw(fb).ok();
        for (i,(name,value,_)) in self.slint_rows().iter().enumerate() {
            let color=if i==self.list.selected {accent} else {white};
            let text=format!("{name}: {value}");
            let clipped:String=text.chars().take(94).collect();
            Text::new(&clipped,Point::new(20,78+i as i32*36),MonoTextStyle::new(&SPLEEN_6X12,color)).draw(fb).ok();
        }
        Text::new("Browser companion / ROVE audio monitor",Point::new(20,HEIGHT as i32-18),MonoTextStyle::new(&SPLEEN_6X12,white)).draw(fb).ok();
    }
}
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(PsycheApp::new(ctx.get::<AudioBus>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bass_and_treble_are_distinct_and_silence_is_zero() {
        let mut a=Analysis::new();
        let sine=|hz:f32| (0..N).map(|i| (std::f32::consts::TAU*hz*i as f32/NOMINAL_RATE).sin()*0.5).collect::<Vec<_>>();
        let bass=a.analyze(&sine(120.0));
        assert!(bass.bass>bass.high*10.0 && bass.bass>bass.mid);
        let high=a.analyze(&sine(8000.0));
        assert!(high.high>high.bass*10.0 && high.high>high.mid);
        let silence=a.analyze(&[0.0;N]);
        assert_eq!(silence.rms,0.0);
        assert_eq!(silence.bass+silence.mid+silence.high,0.0);
    }
    #[test]
    fn harmonic_spectrum_preserves_window_length_and_tonal_peak() {
        let mut a = HarmonicSpectrum::new();
        let data: Vec<f32> = (0..HARM_N).map(|i| (std::f32::consts::TAU*440.0*i as f32/NOMINAL_RATE).sin()*0.5).collect();
        assert_eq!(a.analyze(&data),HARM_N);
        let (bin,_) = a.power.iter().enumerate().max_by(|a,b|a.1.total_cmp(b.1)).unwrap();
        assert!((bin as f32*NOMINAL_RATE/HARM_N as f32-440.0).abs()<12.0);
        assert_eq!(a.analyze(&data[..256]),256);
        assert!(a.power.iter().all(|v|*v==0.0));
        assert_eq!(a.analyze(&[]),0);
    }
    #[test]
    fn both_companions_receive_real_feature_fallback() {
        assert!(companion_page(true).contains("window.ROVE_PSY_FEATURES.bass:0"));
        assert!(companion_page(false).contains("bands=[q.bass,q.mid,q.high]"));
        assert!(companion_page(false).contains("Live Onset"));
        assert!(companion_page(false).contains("return q?q.onset:0"));
        assert!(companion_page(true).contains("fetch('/features'"));
        let work = companion_page(false);
        assert!(work.contains("PsychePerformance.locked(graph.performance"));
        assert!(work.contains("PsychePerformance.validate(g.performance)"));
        assert!(work.contains("PsychePerformance.mount(graph,gName"));
        assert!(work.contains("PsychePerformance.step(PsychePerformance.beat"));
        assert!(work.contains("let b=PsychePerformance.beat(phase*"));
        assert!(work.contains("...PsycheHarmony.sources"));
        assert!(work.contains("return PsycheHarmony.signal(n.mod"));
        assert!(work.contains("PsycheHarmony.update(input)"));
        assert!(work.contains("...PsycheQuick.sources"));
        assert!(work.contains("PsycheQuick.mount(graph,graphSelected"));
        assert!(work.contains("PsycheQuick.delta(r,gSignal(r))"));
        assert!(work.contains("PsycheHarmony.attach(s,ac,audio)"));
        assert!(companion_page(true).contains("PsycheHarmony.attach(s,ac,audio)"));
    }
    #[test]
    fn rejects_cross_origin_requests() {
        assert_eq!(request_path("GET /features HTTP/1.1\r\nHost: 127.0.0.1:1234\r\n\r\n",1234),Some("/features"));
        assert_eq!(request_path("GET /features HTTP/1.1\r\nHost: attacker.invalid\r\n\r\n",1234),None);
        assert_eq!(request_path("GET /features HTTP/1.1\r\nHost: 127.0.0.1:1234\r\nOrigin: https://attacker.invalid\r\n\r\n",1234),None);
    }
}
