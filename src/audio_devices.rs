//! Bridges the Settings app's device picker to the live cpal output
//! stream. Settings can only *request* a switch (from whatever thread
//! `tick()` runs on); the switch itself happens on `Os::run`'s loop,
//! since a cpal `Stream` isn't guaranteed `Send`/`Sync` across threads on
//! every backend -- keeping stream ownership on the one thread that
//! created it sidesteps that entirely.

use crate::audio::ActiveProcessor;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Host, Stream};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::sync::atomic::{AtomicU32, AtomicUsize};

/// Shared between the Settings app (writes `requested_output`, reads the
/// `current_*` names) and `AudioHost` (performs the switch, writes the
/// result back).
pub struct AudioDeviceState {
    current_output: Mutex<String>,
    current_input: Mutex<String>,
    requested_output: Mutex<Option<String>>,
    requested_input: Mutex<Option<String>>,
}

impl AudioDeviceState {
    pub(crate) fn new(initial_output: String) -> Self {
        Self {
            current_output: Mutex::new(initial_output),
            current_input: Mutex::new("Off".into()),
            requested_input: Mutex::new(None),
            requested_output: Mutex::new(None),
        }
    }

    pub fn current_output(&self) -> String {
        self.current_output.lock().unwrap().clone()
    }

    pub fn current_input(&self) -> String {
        self.current_input.lock().unwrap().clone()
    }

    pub fn request_output(&self, name: String) {
        *self.requested_output.lock().unwrap() = Some(name);
    }

    /// Explicit user selection starts capture; startup never opens a microphone.
    pub fn set_input(&self, name: String) {
        *self.requested_input.lock().unwrap() = Some(name);
    }

    fn take_output_request(&self) -> Option<String> {
        self.requested_output.lock().unwrap().take()
    }

    fn set_current_output(&self, name: String) {
        *self.current_output.lock().unwrap() = name;
    }
}

/// Owns the live output `Stream`. Lives on, and is only ever touched by,
/// the main thread -- see the module doc for why.
pub struct AudioHost {
    host: Host,
    stream: Option<Stream>,
    engine: ActiveProcessor,
    input_stream: Option<Stream>,
    input_bridge: Option<Arc<InputBridge>>,
}

#[allow(dead_code)] // not used by the main binary
impl AudioHost {
    pub fn open_default(
        engine: ActiveProcessor,
    ) -> Result<(Self, AudioDeviceState), Box<dyn std::error::Error>> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no output device found")?;
        let name = device.name().unwrap_or_else(|_| "Default output".into());
        println!("Output device: {name}");

        let stream = build_stream(&device, Arc::clone(&engine))?;
        stream.play()?;

        let state = AudioDeviceState::new(name);
        Ok((Self { host, stream: Some(stream), engine, input_stream:None, input_bridge:None }, state))
    }

    /// Keep device failure separate from app/UI startup. The same host can
    /// later acquire a real stream through Settings without restarting apps.
    pub fn open_resilient(engine: ActiveProcessor) -> (Self, AudioDeviceState) {
        Self::open_or_offline(engine, Self::open_default)
    }

    fn open_or_offline(
        engine: ActiveProcessor,
        open: impl FnOnce(ActiveProcessor) -> Result<(Self, AudioDeviceState), Box<dyn std::error::Error>>,
    ) -> (Self, AudioDeviceState) {
        match open(Arc::clone(&engine)) {
            Ok(opened) => opened,
            Err(error) => {
                eprintln!("audio: output unavailable; continuing without audio: {error}");
                (Self { host: cpal::default_host(), stream: None, engine, input_stream:None, input_bridge:None },
                 AudioDeviceState::new("Unavailable — select output".into()))
            }
        }
    }

    pub fn is_connected(&self) -> bool { self.stream.is_some() }

    /// Call once per frame from the main thread. If Settings has
    /// requested a different output device, tears down the old stream
    /// and builds a new one in its place.
    pub fn poll(&mut self, state: &AudioDeviceState) {
        let input_request=state.requested_input.lock().unwrap().take();
        if let Some(name)=input_request {
            match self.switch_input(&name) {
                Ok(())=>*state.current_input.lock().unwrap()=name,
                Err(e)=>{*state.current_input.lock().unwrap()=format!("Unavailable: {e}");eprintln!("audio input: {e}");}
            }
        }
        let Some(name) = state.take_output_request() else {
            return;
        };
        match self.switch_to(&name) {
            Ok(()) => state.set_current_output(name),
            Err(e) => eprintln!("audio: couldn't switch to '{name}': {e}"),
        }
    }

    /// The bridge is dormant until Settings selects an input device. Its output
    /// port is metadata only at startup; the stream and queue are created on demand.
    pub fn attach_input(&mut self, output: Arc<Mutex<Vec<f32>>>) {
        let bridge=Arc::new(InputBridge { ring:InputRing::new(), rate:crate::util::AtomicF32::new(48000.), enabled:AtomicBool::new(false), output });
        // First in the mix: the mic's block is on the bus before any app reads it, so the bus adds no block of delay (docs/AUDIO_PATHS.md).
        self.engine.add_front(Box::new(InputReader::new(bridge.clone())));
        self.input_bridge=Some(bridge);
    }
    fn switch_input(&mut self,name:&str)->Result<(),Box<dyn std::error::Error>> {
        let bridge=self.input_bridge.as_ref().ok_or("Input capture requires the main UI")?.clone();
        if name=="Off" { self.input_stream=None;bridge.enabled.store(false,Ordering::Release);bridge.ring.request_flush();bridge.output.lock().unwrap().fill(0.);return Ok(()) }
        let device=self.host.input_devices()?.find(|d|d.name().map(|n|n==name).unwrap_or(false)).ok_or("input device not found")?;
        let config=device.default_input_config()?;
        let (config,fixed)=with_block(config);
        let input_rate=config.sample_rate().0 as f32;
        let stream=match config.sample_format() {
            cpal::SampleFormat::F32=>build_input::<f32>(&device,&fixed,bridge.clone())?,
            cpal::SampleFormat::I16=>build_input::<i16>(&device,&fixed,bridge.clone())?,
            cpal::SampleFormat::U16=>build_input::<u16>(&device,&fixed,bridge.clone())?,
            cpal::SampleFormat::I32=>build_input::<i32>(&device,&fixed,bridge.clone())?,
            _=>return Err("Unsupported capture sample format".into()),
        };
        stream.play()?;
        self.input_stream=Some(stream);bridge.ring.request_flush();bridge.rate.set(input_rate);bridge.enabled.store(true,Ordering::Release);Ok(())
    }

    fn switch_to(&mut self, name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let device = if name == DEFAULT_OUTPUT {
            self.host.default_output_device().ok_or("no default output device found")?
        } else {
            self.host.output_devices()?
                .find(|d| d.name().map(|n| n == name).unwrap_or(false))
                .ok_or("device not found")?
        };
        let stream = build_stream(&device, Arc::clone(&self.engine))?;
        stream.play()?;
        self.stream = Some(stream); // dropping the old stream stops it
        Ok(())
    }
}

fn build_stream(device: &Device, engine: ActiveProcessor) -> Result<Stream, Box<dyn std::error::Error>> {
    let supported = device.default_output_config()?;
    let sample_rate = supported.sample_rate().0 as f32;
    let channels = supported.channels() as usize;
    let (supported, fixed) = with_block(supported);
    let _ = supported;
    let engine2 = Arc::clone(&engine);
    let build = |config: &cpal::StreamConfig, engine: ActiveProcessor| device.build_output_stream(
        config,
        move |data: &mut [f32], _| {
            engine.process(data, channels, sample_rate);
            crate::run_inference(data);
        },
        |err| eprintln!("output stream error: {err}"),
        None,
    );
    // A fixed small block when the device offers one (the platform default can be 10-40 ms); else whatever it gives.
    match build(&fixed, engine) {
        Ok(stream) => Ok(stream),
        Err(_) => { let mut plain = fixed.clone(); plain.buffer_size = cpal::BufferSize::Default; Ok(build(&plain, engine2)?) }
    }
}

pub const DEFAULT_OUTPUT: &str = "System default (retry)";

pub fn output_device_names() -> Vec<String> {
    let host = cpal::default_host();
    let mut names = vec![DEFAULT_OUTPUT.to_string()];
    if let Ok(devices) = host.output_devices() {
        names.extend(devices.filter_map(|d| d.name().ok()));
    }
    names
}

pub fn input_device_names() -> Vec<String> {
    let host = cpal::default_host();
    let mut names=vec!["Off".into()];
    if let Ok(devices)=host.input_devices(){names.extend(devices.filter_map(|d|d.name().ok()));}
    names
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    #[test]
    fn unavailable_audio_preserves_engine_and_accepts_reconnection_request() {
        let engine = crate::audio::new_engine(Arc::new(crate::util::AtomicF32::new(1.0)));
        let (mut host, state) = AudioHost::open_or_offline(Arc::clone(&engine), |_| Err("test unavailable device".into()));
        assert!(!host.is_connected());
        assert!(Arc::ptr_eq(&host.engine, &engine));
        assert!(state.current_output().contains("Unavailable"));
        host.poll(&state); // no request: no driver access, no crash
        state.request_output(DEFAULT_OUTPUT.into());
        assert_eq!(state.take_output_request().as_deref(), Some(DEFAULT_OUTPUT));
        assert!(state.take_output_request().is_none());
    }
}

/// The block size (frames) the simulator asks the sound card for, output and input, when the device offers it.
pub const DEVICE_BLOCK_FRAMES: u32 = 256;

/// The device's stream config with `DEVICE_BLOCK_FRAMES` as its buffer size, clamped to what the device supports.
fn with_block(supported: cpal::SupportedStreamConfig) -> (cpal::SupportedStreamConfig, cpal::StreamConfig) {
    let mut config: cpal::StreamConfig = supported.clone().into();
    if let cpal::SupportedBufferSize::Range { min, max } = supported.buffer_size() {
        config.buffer_size = cpal::BufferSize::Fixed(DEVICE_BLOCK_FRAMES.clamp(*min, *max));
    }
    (supported, config)
}

/// Mic / line input latency (docs/AUDIO_PATHS.md). The capture side pushes whatever chunk the device delivers into
/// a lock-free ring; the output side reads it a block at a time, resampled, and keeps the ring near a TARGET fill
/// (that fill IS the latency). Before this the queue was a locked `VecDeque` that held up to one second and never
/// drained: whatever head start the capture had at start-up (or any later stall) stayed as delay for good, 260-500 ms.
///
/// Fill the ring is held at, in milliseconds of input: the larger of this and one output block plus one capture chunk.
pub const INPUT_TARGET_MS: f32 = 8.0;
/// Above this much audio waiting the oldest is dropped down to the target (a stall, a clock that runs fast).
pub const INPUT_MAX_MS: f32 = 30.0;
/// The most the resampling step is nudged to steer the fill back to the target (a fraction, 0.01 = 1 %).
const SERVO_MAX: f32 = 0.01;
const RING_FRAMES: usize = 1 << 15;

/// Single-producer single-consumer ring of mono samples: the capture callback pushes, the audio callback pops.
/// Fixed size, atomics only: nothing allocates or waits after `new`.
pub struct InputRing {
    buf: Box<[AtomicU32]>,
    /// Frames ever written / read (they wrap; the difference is the fill).
    head: AtomicUsize,
    tail: AtomicUsize,
    /// The largest capture chunk seen lately (frames), for the target fill.
    chunk: AtomicUsize,
    /// Asked of the consumer (the producer may not move `tail`): drop everything waiting.
    flush: AtomicBool,
}

impl InputRing {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { buf: (0..RING_FRAMES).map(|_| AtomicU32::new(0)).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0), chunk: AtomicUsize::new(0), flush: AtomicBool::new(false) })
    }
    /// Producer: one capture callback's worth of mono frames. Frames that do not fit are dropped (the newest).
    pub fn push_chunk(&self, frames: impl ExactSizeIterator<Item = f32>) {
        self.chunk.store(frames.len(), Ordering::Relaxed);
        let mut head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        for x in frames {
            if head.wrapping_sub(tail) >= RING_FRAMES { break; }
            self.buf[head % RING_FRAMES].store((if x.is_finite() { x } else { 0.0 }).to_bits(), Ordering::Relaxed);
            head = head.wrapping_add(1);
        }
        self.head.store(head, Ordering::Release);
    }
    pub fn request_flush(&self) { self.flush.store(true, Ordering::Release); }
    /// Frames waiting.
    pub fn len(&self) -> usize { self.head.load(Ordering::Acquire).wrapping_sub(self.tail.load(Ordering::Relaxed)) }
    fn at(&self, k: usize) -> f32 { f32::from_bits(self.buf[self.tail.load(Ordering::Relaxed).wrapping_add(k) % RING_FRAMES].load(Ordering::Relaxed)) }
    fn drop_frames(&self, n: usize) { self.tail.store(self.tail.load(Ordering::Relaxed).wrapping_add(n), Ordering::Release); }
}

struct InputBridge { ring:Arc<InputRing>,rate:crate::util::AtomicF32,enabled:AtomicBool,output:Arc<Mutex<Vec<f32>>> }

/// The consumer half: pulls a block of the ring at the output rate and counts what it had to do.
pub struct InputPull { phase:f32, primed:bool, pub underruns:u32, pub trims:u32 }
impl InputPull {
    pub fn new() -> Self { Self { phase:0., primed:false, underruns:0, trims:0 } }
    /// Fill (input frames) the ring is steered to for an output block of `out_frames` at the given rates.
    pub fn target(ring:&InputRing,out_frames:usize,in_rate:f32,out_rate:f32)->f32 {
        let block_in=out_frames as f32*in_rate/out_rate.max(1.);
        (INPUT_TARGET_MS*in_rate/1000.).max(block_in+ring.chunk.load(Ordering::Relaxed) as f32).min(INPUT_MAX_MS*in_rate/1000.*0.75)
    }
    /// Appends `out_frames` mono samples at `out_rate` to `dest`. Before the ring has filled to the target it
    /// writes silence (priming); a stall that drains it re-primes. Audio thread: no locks, no allocation
    /// (`dest` must have the capacity).
    pub fn pull(&mut self,ring:&InputRing,in_rate:f32,out_rate:f32,out_frames:usize,dest:&mut Vec<f32>) {
        if ring.flush.swap(false,Ordering::AcqRel) { ring.drop_frames(ring.len()); self.primed=false; self.phase=0.; }
        let target=Self::target(ring,out_frames,in_rate,out_rate);
        let base=in_rate/out_rate.max(1.);
        let max_in=INPUT_MAX_MS*in_rate/1000.;
        let mut len=ring.len();
        if len as f32>max_in { let drop=len-target as usize; ring.drop_frames(drop); self.trims+=1; len-=drop; }
        if !self.primed { if len as f32>=target { self.primed=true; } else { dest.extend(std::iter::repeat(0.).take(out_frames)); return; } }
        // Steer the fill to the target: read a little faster when it is above, slower when below.
        let err=((len as f32-target)/target.max(1.)).clamp(-1.,1.);
        let step=base*(1.+SERVO_MAX*err);
        for k in 0..out_frames {
            if ring.len()<2 { // ran dry mid-block: silence, and fill up again before playing on
                self.underruns+=1; self.primed=false; dest.extend(std::iter::repeat(0.).take(out_frames-k)); return;
            }
            dest.push(ring.at(0)*(1.-self.phase)+ring.at(1)*self.phase);
            self.phase+=step; let adv=self.phase as usize; self.phase-=adv as f32; ring.drop_frames(adv);
        }
    }
}

struct InputReader { bridge:Arc<InputBridge>,pull:InputPull }
impl InputReader { fn new(bridge:Arc<InputBridge>)->Self{Self{bridge,pull:InputPull::new()}} }
impl crate::audio::AudioProcessor for InputReader {
    fn is_active(&self)->bool{self.bridge.enabled.load(Ordering::Acquire)}
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
        out.fill(0.);if channels==0{return}
        // Input is published to the patch bus only. Monitoring is app-controlled.
        if let Ok(mut dest)=self.bridge.output.try_lock(){
            dest.clear();
            self.pull.pull(&self.bridge.ring,self.bridge.rate.get(),rate,out.len()/channels,&mut dest);
        }
    }
}
fn build_input<T>(device:&Device,config:&cpal::StreamConfig,bridge:Arc<InputBridge>)->Result<Stream,cpal::BuildStreamError>
where T:cpal::SizedSample, f32:cpal::FromSample<T> {
    let channels=config.channels as usize;
    device.build_input_stream(config,move|samples:&[T],_|{
        bridge.ring.push_chunk(samples.chunks(channels).map(|frame|frame.iter().map(|s|<f32 as cpal::FromSample<T>>::from_sample_(*s)).sum::<f32>()/channels as f32));
    },|e|eprintln!("capture stream: {e}"),None)
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use crate::audio::AudioProcessor;

    fn bridge(rate:f32)->(Arc<InputBridge>,Arc<Mutex<Vec<f32>>>){
        let output=Arc::new(Mutex::new(Vec::with_capacity(4096)));
        (Arc::new(InputBridge{ring:InputRing::new(),rate:crate::util::AtomicF32::new(rate),enabled:AtomicBool::new(false),output:output.clone()}),output)
    }

    #[test]
    fn input_bridge_is_dormant_and_never_monitors_directly() {
        let (bridge,output)=bridge(48000.);
        let mut reader=InputReader::new(bridge.clone());assert!(!reader.is_active());
        bridge.enabled.store(true,Ordering::Relaxed);bridge.ring.push_chunk((0..2000).map(|_|0.5f32));
        let mut audio=[1.;512];reader.process(&mut audio,2,48000.);
        assert!(audio.iter().all(|v|*v==0.),"the mic is published to the bus only, never to the Mixer");
        assert_eq!(output.lock().unwrap().len(),256);
        let state=AudioDeviceState::new("test".into());state.set_input("microphone".into());assert_eq!(state.current_input(),"Off");assert_eq!(state.requested_input.lock().unwrap().as_deref(),Some("microphone"));
    }

    #[test]
    fn resamples_a_half_rate_input() {
        let (bridge,output)=bridge(24000.);
        let mut reader=InputReader::new(bridge.clone());bridge.enabled.store(true,Ordering::Relaxed);
        // A ramp at 24 kHz is a ramp at half the slope at 48 kHz.
        bridge.ring.push_chunk((0..2400).map(|i|i as f32));
        let mut audio=[0.;512];reader.process(&mut audio,2,48000.);
        let o=output.lock().unwrap();
        let first=o.iter().position(|v|*v!=0.).expect("primed and playing");
        assert!(o.len()==256);
        for w in o[first..].windows(2){assert!((w[1]-w[0]-0.5).abs()<0.02,"slope {}",w[1]-w[0]);}
    }

    /// Simulates a capture device delivering `chunk`-frame callbacks (its clock runs `drift` fast against the output's)
    /// and the output pulling `block`-frame blocks, with one impulse injected every quarter second. `head_ms` of audio
    /// is already queued when the output starts. Returns the latency of each impulse in ms (capture to output), the
    /// underruns, the trims and the final fill in frames.
    fn simulate(block:usize,chunk:usize,drift:f64,secs:f32,head_ms:f32)->(Vec<f32>,u32,u32,usize){
        let rate=48000.0f32;let ring=InputRing::new();let mut pull=InputPull::new();
        let period=12000usize;let head=(head_ms*rate/1000.) as usize;
        let mut delivered=0usize;let mut pending:Vec<usize>=Vec::new();let mut lat=Vec::new();
        let mut dest=Vec::with_capacity(block);let mut prev=0.0f32;
        let blocks=(secs*rate/block as f32) as usize;
        for b in 0..blocks{
            let t=head+b*block; // real time (frames) at which this output block is asked for
            let due=((t as f64)*(1.0+drift)) as usize;
            while delivered+chunk<=due{
                let base=delivered;
                ring.push_chunk((0..chunk).map(|i|if (base+i)%period==0&&base+i>0{1.0}else{0.}));
                for i in 0..chunk{if (base+i)%period==0&&base+i>0{pending.push(base+i);}}
                delivered+=chunk;
            }
            dest.clear();pull.pull(&ring,rate,rate,block,&mut dest);
            for (i,v) in dest.iter().enumerate(){
                if *v>0.3&&prev<=0.3{
                    let now=(t+i) as f64;
                    while pending.len()>1&&(pending[1] as f64)/(1.0+drift)<=now{pending.remove(0);}
                    if !pending.is_empty(){let p=pending.remove(0);lat.push(((now-(p as f64)/(1.0+drift))/48.0) as f32);}
                }
                prev=*v;
            }
        }
        (lat,pull.underruns,pull.trims,ring.len())
    }

    #[test]
    fn mic_latency_is_under_30_ms_with_the_bus_hop_at_128_and_256_frame_blocks_and_does_not_underrun() {
        for block in [128usize,256] {
            for chunk in [128usize,256,480,512] {
                let (lat,under,_trims,_fill)=simulate(block,chunk,0.0,8.0,40.0);
                assert!(lat.len()>=20,"impulses arrived: {}",lat.len());
                let worst=lat.iter().skip(8).fold(0.0f32,|m,x|m.max(*x));
                eprintln!("mic ring latency block {block} chunk {chunk}: worst steady {worst:.1} ms, underruns {under}");
                assert!(worst+block as f32/48.0<30.0,"ring + one bus block under 30 ms: {worst}");
                assert!(worst<23.0,"block {block} chunk {chunk}: ring latency {worst} ms");
                assert_eq!(under,0,"no underruns at block {block} chunk {chunk}");
            }
        }
    }

    #[test]
    fn a_capture_head_start_does_not_stay_as_delay() {
        // 400 ms of audio queued before the output started: the old queue kept all of it forever.
        let (lat,under,trims,fill)=simulate(256,512,0.0,6.0,400.0);
        assert!(trims>=1,"the head start was trimmed");
        for l in lat.iter().rev().take(5){assert!(*l<25.0,"late impulses are not 400 ms behind: {lat:?}");}
        assert!((fill as f32/48.0)<30.0,"fill {fill}");
        assert_eq!(under,0);
    }

    #[test]
    fn a_capture_clock_that_runs_fast_or_slow_is_steered_not_accumulated() {
        for drift in [0.002f64,-0.002] {
            let (lat,under,_t,fill)=simulate(256,512,drift,30.0,20.0);
            let last=*lat.last().unwrap();
            assert!(last<30.0,"drift {drift}: still {last} ms after 30 s");
            assert!((fill as f32/48.0)<30.0);
            assert!(under<=2,"drift {drift}: underruns {under}");
        }
    }

    /// A processor that plays the mic's bus block straight to the Mixer (what a pass-through effect does).
    struct BusToOut { src: Arc<Mutex<Vec<f32>>> }
    impl AudioProcessor for BusToOut {
        fn process(&mut self, out: &mut [f32], channels: usize, _rate: f32) {
            out.fill(0.);
            if let Ok(b) = self.src.try_lock() {
                for (i, frame) in out.chunks_mut(channels).enumerate() {
                    let v = b.get(i).copied().unwrap_or(0.);
                    frame.iter_mut().for_each(|o| *o = v);
                }
            }
        }
    }

    /// Mic in -> ring -> bus -> a processor reading it -> the master mix, in real `MixBus` order. Returns the steady
    /// latency in ms of an impulse (capture to master) with the input reader first (how the app adds it) or last.
    fn through_the_mix(block: usize, chunk: usize, reader_first: bool) -> f32 {
        let rate = 48000.0f32;
        let engine = crate::audio::MixBus::new(Arc::new(crate::util::AtomicF32::new(1.0)));
        let (bridge, output) = bridge(rate);
        bridge.enabled.store(true, Ordering::Release);
        let reader = Box::new(InputReader::new(bridge.clone()));
        let tap = Box::new(BusToOut { src: output });
        if reader_first { engine.add_front(reader); engine.add(tap); } else { engine.add(tap); engine.add(reader); }
        let period = 12000usize;
        let (mut delivered, mut pending, mut worst) = (0usize, Vec::<usize>::new(), 0.0f32);
        let mut buf = vec![0.0f32; block * 2];
        let mut prev = 0.0f32;
        for b in 0..(6.0 * rate / block as f32) as usize {
            let t = 8000 + b * block;
            while delivered + chunk <= t {
                let base = delivered;
                bridge.ring.push_chunk((0..chunk).map(|i| if (base + i) % period == 0 && base + i > 0 { 0.5 } else { 0. }));
                for i in 0..chunk { if (base + i) % period == 0 && base + i > 0 { pending.push(base + i); } }
                delivered += chunk;
            }
            engine.process(&mut buf, 2, rate);
            for i in 0..block {
                let v = buf[i * 2];
                if v > 0.15 && prev <= 0.15 {
                    while pending.len() > 1 && pending[1] <= t + i { pending.remove(0); }
                    if !pending.is_empty() { let p = pending.remove(0); if b as f32 * block as f32 > rate { worst = worst.max(((t + i) - p) as f32 / 48.0); } }
                }
                prev = v;
            }
        }
        worst
    }

    #[test]
    fn mic_to_master_through_the_bus_is_under_30_ms_and_the_bus_adds_at_most_one_block() {
        for block in [128usize, 256] {
            let chunk = block; // Fixed(DEVICE_BLOCK_FRAMES) capture: the chunk follows the block
            let first = through_the_mix(block, chunk, true);
            let last = through_the_mix(block, chunk, false);
            eprintln!("mic -> master, block {block}: reader first {first:.1} ms, reader last {last:.1} ms");
            assert!(first < 30.0 && last < 30.0, "block {block}: {first} / {last} ms");
            let hop = last - first;
            assert!(hop <= block as f32 / 48.0 + 0.5, "the bus adds at most one block ({} ms), measured {hop}", block as f32 / 48.0);
            assert!(hop >= 0.0, "reader first is never slower");
        }
    }
}
