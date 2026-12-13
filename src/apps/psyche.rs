//! Native PSYCHE performance surface and retained desktop reference bridge.
//! Native procedural rendering and read-only audio analysis run on the UI
//! thread, not in the audio callback. Browser engine parity is outstanding.
use crate::app::{App, Input, RowShape};
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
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

#[path="psyche/native.rs"]
mod native;

// The viewer takes the latest frame; only a bounded CPU image crosses the
// UI boundary. No render work runs in the audio callback.
static PREVIEW: std::sync::Mutex<Option<(u32,u32,Vec<u8>)>> = std::sync::Mutex::new(None);
pub fn take_native_preview()->Option<(u32,u32,Vec<u8>)>{
    PREVIEW.lock().ok()?.take()
}
// Native bounded modulation graph. Each node may read live features, an LFO,
 // a macro or any earlier node. Earlier-node ordering excludes zero-delay cycles.
#[path="psyche/image_graph.rs"]
mod image_graph;
#[path="psyche/preset.rs"]
mod preset;
const PATCH_ROWS:usize=87;
#[derive(Clone,Copy,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchNode { a:usize,b:usize,op:usize,depth:f32,target:usize }
impl PatchNode {
    fn new()->Self{Self{a:0,b:6,op:0,depth:0.5,target:0}}
    fn evaluate(self,a:f32,b:f32)->f32{
        let v=match self.op{1=>a*b,2=>(a+b).min(1.),3=>1.-a,4=>(a-b).max(0.),_=>a};
        (v*self.depth).clamp(0.,1.)
    }
}
struct PatchGraph { enabled:bool, selected:usize,nodes:[PatchNode;4],macros:[f32;8],outputs:[f32;4],phase:f32 }
impl PatchGraph {
    fn new()->Self{Self{enabled:false,selected:0,nodes:[PatchNode::new();4],macros:[0.;8],outputs:[0.;4],phase:0.}}
    fn source(&self,i:usize,signals:[f32;5])->f32{
        match i{0..=4=>signals[i],5=>0.5+0.5*self.phase.sin(),6..=13=>self.macros[i-6],14..=17=>self.outputs[i-14],_=>0.}
    }
    fn apply(&mut self,signals:[f32;5],dt:f32,p:&mut[f32;6]){
        if !self.enabled{self.outputs.fill(0.);return}
        self.phase=(self.phase+dt.clamp(0.,0.1)*std::f32::consts::TAU).rem_euclid(std::f32::consts::TAU);
        for i in 0..4{
            let n=self.nodes[i];let a=self.source(n.a,signals);let b=self.source(n.b,signals);
            let out=n.evaluate(a,b);self.outputs[i]=out;
            if (1..=5).contains(&n.target){p[n.target-1]+=out;}
        }
    }
}
pub struct PsycheApp {
    bus: Arc<AudioBus>, source: Arc<AtomicUsize>, analyzer: Analysis,
    renderer:native::Renderer, layers:native::ImageLayers, graph:image_graph::Graph, mode:usize, palette:usize, params:[f32;6],
    signal:usize, target:usize, focus:usize, paused:bool, portrait:bool,
    bank:usize, route:usize, routes:[(usize,usize,f32);3], patch:PatchGraph,
    preset_dir:std::path::PathBuf, preset_slot:usize, factory_slot:usize, preset_status:String, occupied:[bool;8], overwrite_armed:bool,
    held:[bool;16], features:Features, connected:bool, effective:[f32;6],
    last_frame:Instant, dirty:bool, last_source:usize,
    // Legacy companion can still be explicitly launched from a desktop
    // diagnostic command, never the default native performance surface.
    bridge:Option<Bridge>, status:String,
}
impl PsycheApp {
    fn new(bus:Arc<AudioBus>)->Self{
        let preset_dir=std::path::PathBuf::from("saves").join(crate::util::instance::save_key("psyche")).join("presets");
        let occupied=std::array::from_fn(|i|preset::path(&preset_dir,i).is_file());
        Self{bus,source:Arc::new(AtomicUsize::new(NO_SOURCE)),analyzer:Analysis::new(),
            renderer:native::Renderer::new(),layers:native::ImageLayers::new(),graph:image_graph::Graph::new(),mode:0,palette:0,params:native::defaults(0),
            signal:0,target:1,focus:5,paused:false,portrait:false,bank:0,route:0,patch:PatchGraph::new(),preset_dir,preset_slot:0,factory_slot:0,preset_status:"Select a patch".into(),occupied,overwrite_armed:false,routes:[(0,1,0.7),(1,2,0.),(2,4,0.)],held:[false;16],
            features:Features::default(),connected:false,effective:native::defaults(0),
            last_frame:Instant::now(),dirty:true,last_source:NO_SOURCE,bridge:None,status:String::new()}
    }
    fn cycle(&mut self,delta:i32){let idx=self.source.load(Ordering::Relaxed);self.source.store(self.bus.cycle(idx,delta),Ordering::Relaxed);self.dirty=true;}
    fn level(&self)->f32{self.level_for(self.signal)}
    fn level_for(&self,signal:usize)->f32{
        if !self.connected{return 0.}
        match signal{0=>self.features.bass,1=>self.features.mid,2=>self.features.high,3=>(self.features.rms*2.).clamp(0.,1.),_=>self.features.onset}
    }
    fn select_route(&mut self,i:usize){
        self.routes[self.route]=(self.signal,self.target,self.params[5]);
        self.route=i;
        let (signal,target,amount)=self.routes[i];
        self.signal=signal;self.target=target;self.params[5]=amount;
    }
    fn select_engine(&mut self,mode:usize){
        if self.mode==mode{return}let amount=self.params[5];self.mode=mode;self.params=native::defaults(mode);self.params[5]=amount;self.renderer.reset();
    }
    fn save_preset(&mut self){
        let slot=self.preset_slot;
        if preset::path(&self.preset_dir,slot).exists()&&!self.overwrite_armed{self.overwrite_armed=true;self.preset_status="Slot occupied / press SAVE again".into();return}
        self.overwrite_armed=false;
        match preset::save(&self.preset_dir,slot,&preset::Preset::capture(self)){
            Ok(())=>{self.occupied[slot]=true;self.preset_status=format!("Saved slot {:02}",slot+1);},Err(e)=>self.preset_status=format!("Save failed: {e}"),
        }
    }
    fn recall_preset(&mut self,factory:bool){
        self.overwrite_armed=false;let slot=self.preset_slot;
        let p=if factory{Ok(preset::Preset::factory(self,self.factory_slot))}else{preset::load(&self.preset_dir,slot)};
        self.preset_status=if factory{format!("Loaded {}",preset::FACTORY[self.factory_slot])}else{format!("Loaded slot {:02}",slot+1)};
        if let Err(e)=p.and_then(|p|p.apply(self)){self.preset_status=format!("Load failed: {e}");}
    }
    fn command(&mut self,cmd:i32,v:f32){
        if !v.is_finite(){return}
        if cmd!=211{self.overwrite_armed=false;}
        match cmd{
            0..=7=>self.select_engine(cmd as usize),
            110..=125=>self.select_engine((cmd-110) as usize),
            10..=13=>self.palette=(cmd-10) as usize,
            20..=25=>{self.focus=(cmd-20) as usize;self.params[self.focus]=v.clamp(0.,1.);}
            30=>self.cycle(-1),31=>self.cycle(1),
            32=>{self.source.store(self.bus.index_of("DJ").unwrap_or(NO_SOURCE),Ordering::Relaxed);}
            33=>self.paused=!self.paused,
            34=>{let p=v>=0.5;if self.portrait==p{return}self.portrait=p;},
            35=>{self.graph.clear();self.layers.reset_history();self.renderer.reset();self.renderer.optics=native::OPTICS_DEFAULT;let amount=self.params[5];self.params=native::defaults(self.mode);self.params[5]=amount;}
            40..=44=>self.signal=(cmd-40) as usize,
            50..=54=>self.target=(cmd-50) as usize,
            60..=63=>{if self.bank==(cmd-60) as usize{return}self.bank=(cmd-60) as usize;self.focus=if self.bank==1{6}else if self.bank==2{5}else{0};},
            64..=66=>self.select_route((cmd-64) as usize),
            67..=71=>{let b=(cmd-63) as usize;if self.bank==b{return}self.bank=b;self.focus=0;},
            140..=143=>self.patch.selected=(cmd-140) as usize,
            144=>self.patch.enabled=!self.patch.enabled,
            145=>{let i=self.patch.selected;self.patch.nodes[i].a=(v.round() as usize).min(13+i);},
            146=>{let i=self.patch.selected;self.patch.nodes[i].b=(v.round() as usize).min(13+i);},
            147=>self.patch.nodes[self.patch.selected].op=(v.round() as usize).min(4),
            148=>self.patch.nodes[self.patch.selected].depth=v.clamp(0.,1.),
            149=>self.patch.nodes[self.patch.selected].target=(v.round() as usize).min(5),
            150=>self.patch.nodes[self.patch.selected]=PatchNode::new(),
            160..=167=>{let i=(cmd-160) as usize;self.patch.macros[i]=v.clamp(0.,1.);if self.bank==5{self.focus=i;}},
            170=>{let b=!self.layers.enabled;self.layers.set_enabled(b);},
            171=>self.layers.set_mode((v.round() as usize).min(15)),
            172=>self.layers.palette=(v.round() as usize).min(3),
            173=>self.layers.blend=(v.round() as usize).min(4),
            174..=180=>{let i=(cmd-174) as usize;self.layers.controls[i]=v.clamp(0.,1.);if self.bank==6{self.focus=i;}},
            181=>self.layers.reset_history(),
            190..=193=>self.graph.selected=(cmd-190) as usize,
            194=>self.graph.toggle(),
            195=>self.graph.output=(v.round() as usize).min(7),
            196|197=>{let i=self.graph.selected;let src=(v.round() as usize).min(3+i);if cmd==196{self.graph.nodes[i].a=src;}else{self.graph.nodes[i].b=src;}},
            198=>self.graph.nodes[self.graph.selected].op=(v.round() as usize).min(9),
            199=>{self.graph.nodes[self.graph.selected].amount=v.clamp(0.,1.);if self.bank==7{self.focus=0;}},
            200=>self.graph.nodes[self.graph.selected].modulation=(v.round() as usize).min(17),
            201=>{self.graph.nodes[self.graph.selected].depth=v.clamp(0.,1.);if self.bank==7{self.focus=1;}},
            202=>self.graph.nodes[self.graph.selected]=image_graph::Node::new(),
            203=>self.graph.clear(),
            210=>{self.preset_slot=(v.round() as usize).min(7);self.preset_status=if self.occupied[self.preset_slot]{"User patch / ready"}else{"Empty user slot"}.into();},
            211=>self.save_preset(),212=>self.recall_preset(false),
            213=>{self.factory_slot=(v.round() as usize).min(3);},214=>self.recall_preset(true),
            90..=95=>{self.focus=6+(cmd-90) as usize;self.renderer.optics[(cmd-90) as usize]=v.clamp(0.,1.);},
            // Explicit desktop diagnostics only (not on the native panel).
            80|81=>{if !cfg!(test){if self.bridge.is_none(){match Bridge::start(self.bus.clone(),self.source.clone()){Ok(b)=>self.bridge=Some(b),Err(e)=>{self.status=e.to_string();return;}}}
                if let Some(b)=&self.bridge{let url=format!("http://127.0.0.1:{}/{}",b.port,if cmd==81{"lab"}else{"workstation"});self.status=match open_browser(&url){Ok(())=>url,Err(e)=>e.to_string()};}}}
            82=>self.bridge=None,
            _=>return,
        }
        self.dirty=true;
    }
    fn update(&mut self){
        let now=Instant::now();let dt=now.duration_since(self.last_frame).as_secs_f32();
        if dt<0.04&&!self.dirty{return}
        self.last_frame=now;
        let idx=self.source.load(Ordering::Relaxed);
        if idx!=self.last_source{self.analyzer.reset();self.last_source=idx;}
        let mut samples=[0f32;N];let mut len=0;
        if let Some(buf)=self.bus.peek(idx){if let Ok(data)=buf.try_lock(){len=data.len().min(N);samples[..len].copy_from_slice(&data[data.len()-len..]);}}
        self.connected=idx!=NO_SOURCE&&len>0;
        self.features=self.analyzer.analyze(&samples[..len]);
        // Sum all three independent routes before clamping. The active route
        // is the editable one; selecting a different slot commits its controls.
        self.routes[self.route]=(self.signal,self.target,self.params[5]);
        self.effective=self.params;
        for &(signal,target,amount) in &self.routes{
            self.effective[target]+=self.level_for(signal)*amount;
        }
        let signals=std::array::from_fn(|i|self.level_for(i));
        self.patch.apply(signals,if self.paused{0.}else{dt},&mut self.effective);
        for p in &mut self.effective[..5]{*p=p.clamp(0.,1.);}
        // HOLD freezes phase and feedback until a direct edit requests a frame.
        if self.paused&&!self.dirty{return}
        let dt=if self.paused{0.}else{dt};
        let bass=self.level_for(0);
        let (w,h,rgb)=self.renderer.render(self.mode,self.palette,self.effective,self.portrait,dt);
        let mut mods=[0.;18];
        mods[1..6].copy_from_slice(&signals);
        mods[6..14].copy_from_slice(&self.patch.macros);
        mods[14..18].copy_from_slice(&self.patch.outputs);
        let (mix,second)=self.layers.render_pair(rgb,w,h,self.portrait,dt,bass,!self.paused);
        let rgb=self.graph.render(rgb,second,mix,w,h,&mods,!self.paused);
        if let Ok(mut frame)=PREVIEW.lock(){*frame=Some((w,h,rgb.to_vec()));}
        self.dirty=false;
    }
    fn rows(&self)->Vec<(String,String,bool)>{
        let mut r=Vec::with_capacity(32);
        for (i,p) in self.params.iter().enumerate(){r.push((native::LABELS[i].into(),format!("{p:.3}"),false));}
        let row=|name:&str,value:String|(name.into(),value,false);
        r.extend([
            row("Engine",self.mode.to_string()),row("Palette",self.palette.to_string()),
            row("Audio source",self.bus.source_name(self.source.load(Ordering::Relaxed))),
            row("Signal",self.signal.to_string()),row("Target",self.target.to_string()),
            row("Hold",if self.paused{"1"}else{"0"}.into()),row("Focus",self.focus.to_string()),
            row("Connected",if self.connected{"1"}else{"0"}.into()),
            row("Bass",format!("{:.3}",self.features.bass)),row("Mid",format!("{:.3}",self.features.mid)),
            row("Treble",format!("{:.3}",self.features.high)),row("Energy",format!("{:.3}",(self.features.rms*2.).clamp(0.,1.))),
            row("Onset",format!("{:.3}",self.features.onset)),row("Selected level",format!("{:.3}",self.level())),
            row("Effective",format!("{:.3}",self.effective[self.target])),
            row("Engine name",native::MODES[self.mode].into()),row("Palette name",native::PALETTES[self.palette].into()),
            row("Legacy diagnostic",self.status.clone()),
        ]);
        for (i,p) in self.renderer.optics.iter().enumerate(){r.push(row(native::OPTICS[i],format!("{p:.3}")));}
        r.push(row("Bank",self.bank.to_string()));r.push(row("Route",self.route.to_string()));
        let n=self.patch.nodes[self.patch.selected];
        r.extend([row("Patch node",self.patch.selected.to_string()),row("Patch enabled",(self.patch.enabled as u8).to_string()),
            row("Input A",n.a.to_string()),row("Input B",n.b.to_string()),row("Operation",n.op.to_string()),
            row("Depth",format!("{:.3}",n.depth)),row("Destination",n.target.to_string()),
            row("Node output",format!("{:.3}",self.patch.outputs[self.patch.selected]))]);
        for v in self.patch.macros{r.push(row("Macro",format!("{v:.3}")));}
        for v in self.patch.outputs{r.push(row("Output",format!("{v:.3}")));}
        r.extend([row("Layer enabled",(self.layers.enabled as u8).to_string()),row("Layer engine",self.layers.mode.to_string()),
            row("Layer palette",self.layers.palette.to_string()),row("Blend",self.layers.blend.to_string())]);
        for (i,v) in self.layers.controls.iter().enumerate(){r.push(row(["Opacity","Echo","Motion B","Scale B","Detail B","Color B","Bass mix"][i],format!("{v:.3}")));}
        r.push(row("Layer name",native::MODES[self.layers.mode].into()));
        let g=&self.graph;let n=g.nodes[g.selected];
        r.extend([row("Image node",g.selected.to_string()),row("Image graph",(g.enabled as u8).to_string()),
            row("Image output",g.output.to_string()),row("Image input A",n.a.to_string()),row("Image input B",n.b.to_string()),
            row("Image op",n.op.to_string()),row("Image amount",format!("{:.3}",n.amount)),
            row("Image modulation",n.modulation.to_string()),row("Image depth",format!("{:.3}",n.depth)),
            row("Image effective",format!("{:.3}",g.effective[g.selected])),row("Image op name",image_graph::OPS[n.op].into())]);
        r.extend([row("User slot",self.preset_slot.to_string()),row("Preset status",self.preset_status.clone()),row("Factory slot",self.factory_slot.to_string())]);
        for b in self.occupied{r.push(row("Occupied",(b as u8).to_string()));}
        r.push(row("Overwrite armed",(self.overwrite_armed as u8).to_string()));
        r
    }
}
impl App for PsycheApp{
    fn on_enter(&mut self){self.portrait=false;self.dirty=true;}
    fn tick(&mut self,input:&Input){
        if input.knob1!=0{if self.bank==8{self.command(210,(self.preset_slot as i32+input.knob1).rem_euclid(8) as f32);}else if self.bank==4{self.patch.selected=(self.patch.selected as i32+input.knob1).rem_euclid(4) as usize;self.dirty=true;}else if self.bank==5{self.focus=(self.focus as i32+input.knob1).rem_euclid(8) as usize;}else if self.bank==6{self.focus=(self.focus as i32+input.knob1).rem_euclid(7) as usize;}else if self.bank==7{self.focus=(self.focus as i32+input.knob1).rem_euclid(2) as usize;}else if self.bank==1{self.focus=6+(self.focus as i32-6+input.knob1).rem_euclid(6) as usize;}else{self.focus=(self.focus as i32+input.knob1).rem_euclid(6) as usize;}}
        if input.knob2!=0{let f=self.focus;if self.bank==8{self.command(213,(self.factory_slot as i32+input.knob2).rem_euclid(4) as f32);}else if self.bank==4{self.command(148,self.patch.nodes[self.patch.selected].depth+input.knob2 as f32*0.01);}else if self.bank==5{self.command(160+f as i32,self.patch.macros[f]+input.knob2 as f32*0.01);}else if self.bank==6{self.command(174+f as i32,self.layers.controls[f]+input.knob2 as f32*0.01);}else if self.bank==7{let n=self.graph.nodes[self.graph.selected];self.command(if f==0{199}else{201},(if f==0{n.amount}else{n.depth})+input.knob2 as f32*0.01);}else if f<6{self.command(20+f as i32,self.params[f]+input.knob2 as f32*0.01);}else{self.command(90+(f-6) as i32,self.renderer.optics[f-6]+input.knob2 as f32*0.01);}}
        let edges=std::array::from_fn::<bool,16,_>(|i|input.grid[i]&&!self.held[i]);self.held=input.grid;
        for (i,e) in edges.into_iter().enumerate(){if !e{continue}match i{0..=7=>self.command(i as i32,0.),8..=11=>self.command(10+(i-8) as i32,0.),12=>self.command(32,0.),13=>self.command(33,0.),14=>self.command(35,0.),15=>self.command(31,0.),_=>{}}}
        if input.nav_select||input.knob1_press{self.command(33,0.);}
        self.update();
    }
    fn slint_pointer_pick(&mut self,x:f32,y:f32){
        if !x.is_finite()||!y.is_finite(){return}
        if (100.0..=101.0).contains(&x){self.renderer.center=[(x-100.).clamp(0.,1.),y.clamp(0.,1.)];self.dirty=true;}
        else{self.command(x as i32,y);}
    }
    fn slint_rows(&self)->Vec<(String,String,bool)>{self.rows()}
    fn slint_selected(&self)->usize{if self.bank==4{37}else if self.bank==5{40+self.focus}else if self.bank==6{56+self.focus}else if self.bank==7{if self.focus==0{70}else{72}}else if self.bank==8{75}else if self.focus<6{self.focus}else{24+self.focus-6}}
    fn slint_row_shapes(&self)->Vec<RowShape>{let mut r=vec![RowShape::Plain;PATCH_ROWS];for i in 0..6{r[24+i]=RowShape::Slider(self.renderer.optics[i]);}r[30]=RowShape::choice(self.bank,9);r[31]=RowShape::choice(self.route,3);for i in 0..6{r[i]=RowShape::Slider(self.params[i]);}r[6]=RowShape::choice(self.mode,16);r[7]=RowShape::choice(self.palette,4);r[9]=RowShape::choice(self.signal,5);r[10]=RowShape::choice(self.target,5);r[11]=RowShape::Toggle(self.paused);r[32]=RowShape::choice(self.patch.selected,4);r[33]=RowShape::Toggle(self.patch.enabled);r[37]=RowShape::Slider(self.patch.nodes[self.patch.selected].depth);for i in 0..8{r[40+i]=RowShape::Slider(self.patch.macros[i]);}r[52]=RowShape::Toggle(self.layers.enabled);r[53]=RowShape::choice(self.layers.mode,16);r[54]=RowShape::choice(self.layers.palette,4);r[55]=RowShape::choice(self.layers.blend,5);for i in 0..7{r[56+i]=RowShape::Slider(self.layers.controls[i]);}let g=&self.graph;let n=g.nodes[g.selected];r[64]=RowShape::choice(g.selected,4);r[65]=RowShape::Toggle(g.enabled);r[66]=RowShape::choice(g.output,8);r[67]=RowShape::choice(n.a,4+g.selected);r[68]=RowShape::choice(n.b,4+g.selected);r[69]=RowShape::choice(n.op,10);r[70]=RowShape::Slider(n.amount);r[71]=RowShape::choice(n.modulation,18);r[72]=RowShape::Slider(n.depth);r[75]=RowShape::choice(self.preset_slot,8);r[77]=RowShape::choice(self.factory_slot,4);for i in [12usize,13,14,15,16,17,18,19,20,39,48,49,50,51,73,78,79,80,81,82,83,84,85,86]{if matches!(r[i],RowShape::Plain){r[i]=RowShape::Readout;}}let p=self.patch.nodes[self.patch.selected];r[34]=RowShape::choice(p.a,14+self.patch.selected);r[35]=RowShape::choice(p.b,14+self.patch.selected);r[36]=RowShape::choice(p.op,8);r[38]=RowShape::choice(p.target,6);r}
    fn adjust_setting(&mut self,i:usize,d:i32){if i<6{self.command(20+i as i32,self.params[i]+d as f32*0.01)}else{match i{6=>self.command(110+(self.mode as i32+d).rem_euclid(16),0.),7=>self.command(10+(self.palette as i32+d).rem_euclid(4),0.),8=>self.cycle(d),9=>self.command(40+(self.signal as i32+d).rem_euclid(5),0.),10=>self.command(50+(self.target as i32+d).rem_euclid(5),0.),11=>self.command(33,0.),24..=29=>self.command(90+(i-24) as i32,self.renderer.optics[i-24]+d as f32*0.01),30=>{let b=(self.bank as i32+d).rem_euclid(9);self.command(if b<4{60+b}else{63+b},0.);},31=>self.select_route((self.route as i32+d).rem_euclid(3) as usize),32=>self.command(140+(self.patch.selected as i32+d).rem_euclid(4),0.),33=>self.command(144,0.),37=>self.command(148,self.patch.nodes[self.patch.selected].depth+d as f32*0.01),40..=47=>self.command(160+(i-40) as i32,self.patch.macros[i-40]+d as f32*0.01),52=>self.command(170,0.),53=>self.command(171,(self.layers.mode as i32+d).rem_euclid(16) as f32),54=>self.command(172,(self.layers.palette as i32+d).rem_euclid(4) as f32),55=>self.command(173,(self.layers.blend as i32+d).rem_euclid(5) as f32),56..=62=>self.command(174+(i-56) as i32,self.layers.controls[i-56]+d as f32*0.01),64=>self.command(190+(self.graph.selected as i32+d).rem_euclid(4),0.),65=>self.command(194,0.),66=>self.command(195,(self.graph.output as i32+d).rem_euclid(8) as f32),67..=69|71=>{let g=&self.graph;let n=g.nodes[g.selected];let (cmd,val,count)=match i{67=>(196,n.a,4+g.selected),68=>(197,n.b,4+g.selected),69=>(198,n.op,10),_=>(200,n.modulation,18)};self.command(cmd,(val as i32+d).rem_euclid(count as i32) as f32);},70=>self.command(199,self.graph.nodes[self.graph.selected].amount+d as f32*0.01),72=>self.command(201,self.graph.nodes[self.graph.selected].depth+d as f32*0.01),75=>self.command(210,(self.preset_slot as i32+d).rem_euclid(8) as f32),77=>self.command(213,(self.factory_slot as i32+d).rem_euclid(4) as f32),_=>{}}}}
    fn supports_pad_lock(&self)->bool{true}
    fn hint(&self)->String{"Touch the picture • Pads 1–8 engines • 9–12 palettes • 13 DJ • 14 hold • 15 reset • 16 source".into()}
    fn draw(&mut self,fb:&mut FrameBuffer){
        let bg=Rgb565::new(0,0,0);let white=Rgb565::new(30,60,30);let accent=Rgb565::new(26,62,11);
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new("PSYCHE / PERFORMANCE",Point::new(16,35),MonoTextStyle::new(&SPLEEN_16X32,accent)).draw(fb).ok();
        Text::new(native::MODES[self.mode],Point::new(16,64),MonoTextStyle::new(&SPLEEN_6X12,white)).draw(fb).ok();
        // Non-Slint fallback: draw the actual native renderer pixels.
        if let Ok(frame)=PREVIEW.lock(){if let Some((w,h,rgb))=frame.as_ref(){
            let ox=(WIDTH as i32-*w as i32)/2;let oy=84;
            let pixels=rgb.chunks_exact(3).enumerate().map(|(i,c)|Pixel(Point::new(ox+(i%*w as usize) as i32,oy+(i/ *w as usize) as i32),Rgb565::new(c[0]>>3,c[1]>>2,c[2]>>3)));
            fb.draw_iter(pixels).ok();
        }}
    }
}
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(PsycheApp::new(ctx.get::<AudioBus>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_dj_route_changes_effective_parameter_and_silence_restores_base(){
        let bus=Arc::new(AudioBus::new());
        let published=bus.register("DJ");
        let mut a=PsycheApp::new(bus);
        a.command(32,0.);
        a.command(21,0.2); // scale base
        a.command(25,0.7); // amount
        a.command(51,0.); // scale target
        a.command(40,0.); // bass
        *published.lock().unwrap()=(0..N).map(|i|(std::f32::consts::TAU*120.*i as f32/NOMINAL_RATE).sin()*0.5).collect();
        a.update();
        assert!(a.connected);
        assert!(a.effective[1]>0.3);
        assert_eq!(a.params[1],0.2);
        assert_eq!(a.rows().len(),PATCH_ROWS);
        assert_eq!(a.slint_row_shapes().len(),PATCH_ROWS);
        published.lock().unwrap().fill(0.);
        a.dirty=true;a.update();
        assert_eq!(a.effective[1],0.2);
    }
    #[test]
    fn image_routing_controls_keep_order_and_state(){
        let mut a=PsycheApp::new(Arc::new(AudioBus::new()));
        a.command(70,0.);a.command(190,0.);a.command(196,7.);assert_eq!(a.graph.nodes[0].a,3);
        a.command(192,0.);a.command(196,5.);a.command(198,9.);a.command(199,0.4);a.command(200,6.);a.command(201,0.8);
        a.command(60,0.);assert_eq!(a.graph.nodes[2].a,5);assert_eq!(a.graph.nodes[2].op,9);
        assert_eq!(a.rows().len(),PATCH_ROWS);assert_eq!(a.slint_row_shapes().len(),PATCH_ROWS);
    }
    #[test]
    fn layer_controls_preserve_primary_and_graph(){
        let mut a=PsycheApp::new(Arc::new(AudioBus::new()));
        a.command(160,0.7);let base=a.params;
        a.command(69,0.);a.command(170,0.);a.command(171,12.);a.command(174,0.6);a.command(180,0.4);
        a.command(60,0.);assert_eq!(a.params,base);assert_eq!(a.patch.macros[0],0.7);
        assert!(a.layers.enabled);assert_eq!(a.layers.mode,12);assert_eq!(a.layers.controls[0],0.6);
        assert_eq!(a.rows().len(),PATCH_ROWS);assert_eq!(a.slint_row_shapes().len(),PATCH_ROWS);
    }
    #[test]
    fn native_graph_chain_and_bypass(){
        let mut a=PsycheApp::new(Arc::new(AudioBus::new()));
        a.command(21,0.1);a.command(160,0.8);
        a.command(145,6.);a.command(148,1.); // macro 1 -> node 1
        a.command(141,0.);a.command(145,14.);a.command(146,6.);
        a.command(147,1.);a.command(148,0.5);a.command(149,2.); // multiply -> scale
        a.command(144,0.);a.update();
        assert!((a.effective[1]-0.42).abs()<1e-5);
        assert_eq!(a.params[1],0.1);
        a.command(145,17.);assert_eq!(a.patch.nodes[1].a,14); // no forward or self link
        a.command(67,0.);a.command(68,0.);a.command(60,0.);
        assert_eq!(a.patch.macros[0],0.8);
        a.command(144,0.);a.update();assert_eq!(a.effective[1],0.1);
    }
    #[test]
    fn multiple_routes_retain_settings_and_sum(){
        let bus=Arc::new(AudioBus::new());let published=bus.register("DJ");
        let mut a=PsycheApp::new(bus);a.command(32,0.);
        a.command(21,0.1);a.command(25,0.2);a.command(51,0.);
        a.command(65,0.);a.command(40,0.);a.command(51,0.);a.command(25,0.3);
        a.command(64,0.);assert_eq!(a.params[5],0.2);
        *published.lock().unwrap()=(0..N).map(|i|(std::f32::consts::TAU*120.*i as f32/NOMINAL_RATE).sin()*0.5).collect();
        a.update();let expected=(0.1+a.level()*0.5).min(1.0);assert!((a.effective[1]-expected).abs()<1e-5);
        a.command(61,0.);a.command(91,0.7);assert_eq!(a.renderer.optics[1],0.7);
        a.command(63,0.);a.command(125,0.);assert_eq!(a.mode,15);assert_eq!(a.renderer.optics[1],0.7);
    }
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
