//! M5 acceptance: the PARTS solver, headless. The references are analytic results and, for the clipper, an
//! independent integrator written here (a scalar Runge-Kutta at 32 times the sample rate): not SPICE, and not a real
//! circuit. Every number is a measurement of the solver on a desktop.
use super::blocks::{make, BlockImpl, Ctx, Kind, Rail, Upd, Vc, CHUNK, MAXI, MAXK, MAXO, RISE_CAL_K};
use super::discrete::starters::*;
use super::discrete::*;
use super::model::expconv::Rises;
use super::model::rng::{hash, unit01};
use super::model::Env;
use crate::apps::studio::tests::alloc_guard;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
const IDEAL: Env = Env { t_amb: 25.0, age: 0.0, chaos: 0.0, serial: 1 };
const N1: u8 = FIRST_FREE;
const N2: u8 = FIRST_FREE + 1;

fn board(net: &Netlist, e: &Env) -> Board {
    let mut b = Board::compile(net, e.serial, 0).unwrap_or_else(|f| panic!("{}", f.words(net)));
    assert!(b.refresh(e, 0.0, 1.0, SR));
    b
}
fn run(b: &mut Board, n: usize, f: impl Fn(usize) -> [f32; 3]) -> Vec<[f32; 2]> {
    (0..n).map(|k| b.step(f(k))).collect()
}
fn ch(x: &[[f32; 2]], k: usize) -> Vec<f32> {
    x.iter().map(|v| v[k]).collect()
}
fn sine(hz: f32, amp: f32, n: usize) -> f32 {
    amp * (TAU * hz * n as f32 / SR).sin()
}
fn tone(x: &[f32], hz: f32) -> f32 {
    let cycles = (hz * x.len() as f32 / SR).floor().max(1.0);
    let len = ((cycles * SR / hz).round() as usize).min(x.len());
    let w = TAU as f64 * hz as f64 / SR as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, v) in x[..len].iter().enumerate() {
        re += *v as f64 * (w * n as f64).cos();
        im += *v as f64 * (w * n as f64).sin();
    }
    (2.0 * (re * re + im * im).sqrt() / len as f64) as f32
}
fn db(a: f32, b: f32) -> f32 {
    20.0 * (a.max(1e-12) / b.max(1e-12)).log10()
}
/// The gain from IN A to probe `k` at `hz`, after the board has settled.
fn gain_hz(b: &mut Board, hz: f32, amp: f32, k: usize) -> f32 {
    b.reset();
    let y = ch(&run(b, 24_000, |n| [sine(hz, amp, n), 0.0, 0.0]), k);
    tone(&y[9600..], hz) / amp
}

#[test]
fn an_rc_low_pass_follows_the_analytic_response_to_a_tenth_of_a_db() {
    // 10 k (plus the 100 ohms behind IN A) into 15.76 nF: a corner at 1 kHz
    let (r, c) = (10e3f32, 1.0 / (TAU * 10_100.0 * 1000.0));
    let mut b = board(&rc(r, c, false), &IDEAL);
    for hz in [50.0f32, 200.0, 500.0, 1000.0, 2000.0] {
        let want = 1.0 / (1.0 + (hz / 1000.0).powi(2)).sqrt();
        let got = gain_hz(&mut b, hz, 1.0, 0);
        assert!(db(got, want).abs() < 0.1, "{hz} Hz: {} dB against the formula's {} dB", db(got, 1.0), db(want, 1.0));
    }
    assert_eq!((b.unsettled, b.blowups), (0, 0));
    // a divider from a pot: a quarter of the way down the track leaves three quarters of the voltage
    let mut net = Netlist::named("DIVIDER");
    net.add(Comp::new(El::Pot, &[IN_A, N1, GND]).val(10e3).at(0.25));
    net.add(Comp::new(El::Probe, &[N1]));
    let mut b = board(&net, &IDEAL);
    let y = run(&mut b, 100, |_| [4.0, 0.0, 0.0]);
    assert!((y[99][0] - 3.0).abs() < 0.05, "{}", y[99][0]);
    b.set_pot(0, 0.75);
    assert!(b.refresh(&IDEAL, 0.0, 1.0, SR));
    assert!((run(&mut b, 100, |_| [4.0, 0.0, 0.0])[99][0] - 1.0).abs() < 0.05);
}

/// The clipper of `starters::clipper` with a capacitor across it, integrated by brute force: an independent
/// reference for the solver (fourth-order Runge-Kutta at 32 times the sample rate, the same diode law written again).
fn clipper_reference(cap: f64, n: usize, input: impl Fn(f64) -> f64) -> Vec<f32> {
    let vt = 1.380_649e-23 * 298.15 / 1.602_176_6e-19;
    let d = |vf: f64, ideality: f64| (1e-3 / (vf / (ideality * vt)).exp(), ideality * vt);
    let (si, ge) = (d(0.6, 1.8), d(0.25, 1.3));
    let dvdt = |v: f64, vin: f64| ((vin - v) / 10_100.0 - si.0 * ((v / si.1).exp() - 1.0) + ge.0 * ((-v / ge.1).exp() - 1.0)) / cap;
    let h = 1.0 / (SR as f64 * 32.0);
    let (mut v, mut out) = (0.0f64, Vec::with_capacity(n));
    for k in 0..n {
        for sub in 0..32 {
            let t = (k as f64 + sub as f64 / 32.0) / SR as f64;
            let (a, m, e) = (input(t), input(t + h / 2.0), input(t + h));
            let k1 = dvdt(v, a);
            let k2 = dvdt(v + 0.5 * h * k1, m);
            let k3 = dvdt(v + 0.5 * h * k2, m);
            let k4 = dvdt(v + h * k3, e);
            v += h / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        }
        out.push(v as f32);
    }
    out
}

#[test]
fn a_diode_clipper_has_the_harmonics_of_an_independent_reference_within_a_db() {
    let mut net = clipper();
    net.comps.insert(1, Comp::new(El::CFilm, &[N1, GND]).val(10e-9));
    let mut b = board(&net, &IDEAL);
    let hz = 110.0f32;
    let y = ch(&run(&mut b, 24_000, |n| [sine(hz, 5.0, n), 0.0, 0.0]), 0);
    // the solver's sample k is the state at time k; the reference's k-th step ends there, so it starts a sample earlier
    let want = clipper_reference(10e-9, 24_000, |t| 5.0 * (std::f64::consts::TAU * hz as f64 * (t - 1.0 / SR as f64)).sin());
    let (y, want) = (&y[9600..], &want[9600..]);
    for k in 1..=5 {
        let (got, r) = (tone(y, hz * k as f32), tone(want, hz * k as f32));
        assert!(db(got, r).abs() < 1.0, "harmonic {k}: {got} V against the reference's {r} V ({} dB)", db(got, r));
        assert!(r > 1e-3, "harmonic {k} is there to be compared: {r} V");
    }
    // lopsided: the germanium diode clips lower than the silicon one
    let (top, bottom) = y.iter().fold((0.0f32, 0.0f32), |(a, b), v| (a.max(*v), b.min(*v)));
    assert!(top > 0.5 && top < 0.8 && bottom < -0.2 && bottom > -0.45, "clips at {top} V and {bottom} V");
    assert_eq!((b.unsettled, b.blowups), (0, 0), "Newton settled on every sample");
    assert!(b.last_iterations <= MAX_IT as u32);
}

#[test]
fn a_long_tailed_pair_is_a_tanh_to_two_percent() {
    let mut b = board(&pair(), &IDEAL);
    let vt = 1.380_649e-23f32 * 298.15 / 1.602_176_6e-19;
    let out = |b: &mut Board, mv: f32| {
        let y = run(b, 600, |_| [mv * 1e-3, 0.0, 0.0]);
        y[599][1] - y[599][0]
    };
    let full = out(&mut b, 100.0) / (0.1 / (2.0 * vt)).tanh();
    assert!(full > 0.8 && full < 1.2, "the tail current through 10 k is about a volt: {full}");
    for mv in [-100.0f32, -60.0, -30.0, -10.0, 0.0, 5.0, 20.0, 45.0, 80.0] {
        let (got, want) = (out(&mut b, mv) / full, (mv * 1e-3 / (2.0 * vt)).tanh());
        assert!((got - want).abs() < 0.02, "{mv} mV: {got} of full swing, tanh says {want}");
    }
    assert_eq!(b.blowups, 0);
    // a real pair has an offset: zero in is not zero out, by the pair's own millivolts
    let worst = (1..30).map(|s| out(&mut board(&pair(), &Env { chaos: 1.0, serial: s, ..IDEAL }), 0.0).abs()).fold(0.0f32, f32::max);
    assert!(worst > 0.005 && worst < 0.2, "the worst of 29 unmatched pairs is {worst} V off balance");
}

#[test]
fn an_op_amp_stage_has_the_gain_of_its_resistors_and_stops_at_its_rails() {
    let mut b = board(&gain(), &IDEAL);
    let g = gain_of(&mut b);
    assert!((g / (47_000.0 / 10_100.0) - 1.0).abs() < 0.01, "gain {g}, the resistors say {}", 47_000.0 / 10_100.0);
    let y = ch(&run(&mut b, 4800, |n| [sine(100.0, 5.0, n), 0.0, 0.0]), 0);
    let peak = y[2400..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 12.5 && peak < 14.5, "5 V times 4.7 does not fit between the rails: it stops at {peak} V");
    // inverting: the output is the input upside down
    let y = run(&mut b, 600, |_| [1.0, 0.0, 0.0]);
    assert!((y[599][0] + 47.0 / 10.1).abs() < 0.05, "{}", y[599][0]);
    // a sagging supply brings the rails in
    assert!(b.refresh(&IDEAL, 0.0, 0.8, SR));
    let y = ch(&run(&mut b, 4800, |n| [sine(100.0, 5.0, n), 0.0, 0.0]), 0);
    assert!(y[2400..].iter().fold(0.0f32, |m, v| m.max(v.abs())) < 11.5);
}
fn gain_of(b: &mut Board) -> f32 {
    gain_hz(b, 1000.0, 0.5, 0)
}

#[test]
fn a_resonant_filter_built_on_the_bench_peaks_where_and_as_high_as_its_parts_say() {
    // a unity-gain Sallen-Key low-pass with unequal capacitors: Q = sqrt(R1 R2 C1 C2) / (C2 (R1 + R2)) = 2
    let (r1, r2, c1, c2) = (10_100.0f32, 10_000.0f32, 64e-9f32, 4e-9f32);
    let mut net = Netlist::named("SALLEN KEY");
    net.add(Comp::new(El::R, &[IN_A, N1]).val(10e3));
    net.add(Comp::new(El::R, &[N1, N2]).val(r2));
    net.add(Comp::new(El::CFilm, &[N1, N2 + 1]).val(c1));
    net.add(Comp::new(El::CFilm, &[N2, GND]).val(c2));
    net.add(Comp::new(El::OpAmp, &[N2, N2 + 1, N2 + 1]));
    net.add(Comp::new(El::Probe, &[N2 + 1]));
    let mut b = board(&net, &IDEAL);
    let root = (r1 * r2 * c1 * c2).sqrt();
    let (f0, q) = (1.0 / (TAU * root), root / (c2 * (r1 + r2)));
    let h = |hz: f32| {
        let x = hz / f0;
        1.0 / ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt()
    };
    let peak_hz = f0 * (1.0 - 1.0 / (2.0 * q * q)).sqrt();
    assert!((q - 2.0).abs() < 0.02 && db(h(peak_hz), 1.0) > 6.0);
    for hz in [0.3 * f0, peak_hz, f0, 2.0 * f0] {
        let got = gain_hz(&mut b, hz, 0.2, 0);
        assert!(db(got, h(hz)).abs() < 1.0, "{hz} Hz: {} dB, the parts say {} dB", db(got, 1.0), db(h(hz), 1.0));
    }
    assert_eq!((b.unsettled, b.blowups), (0, 0));
}

#[test]
fn the_ota_cell_follows_its_bias_and_shuts_when_the_gate_is_low() {
    let mut b = board(&vca(), &IDEAL);
    let level = |b: &mut Board, gate: f32| {
        b.reset();
        tone(&ch(&run(b, 12_000, |n| [sine(500.0, 2.0, n), 0.0, gate]), 0)[4800..], 500.0) / 2.0
    };
    let (open, half, shut) = (level(&mut b, 10.0), level(&mut b, 5.0), level(&mut b, 0.0));
    assert!(open > 0.5 && open < 2.0, "open: gain {open}");
    assert!((half / open - 0.5).abs() < 0.05, "half the bias is half the gain: {}", half / open);
    assert!(db(shut, open) < -60.0, "shut: {} dB", db(shut, open));
}

/// A board at the complexity limit: twelve diodes along a chain of resistors and capacitors.
fn full_board() -> Netlist {
    let mut net = Netlist::named("FULL");
    let mut last = IN_A;
    for k in 0..MAX_NL as u8 {
        let node = FIRST_FREE + k;
        net.add(Comp::new(El::R, &[last, node]).val(4.7e3));
        net.add(Comp::new(El::CFilm, &[node, GND]).val(4.7e-9));
        net.add(Comp::new(if k % 2 == 0 { El::DSi } else { El::DGe }, &if k % 2 == 0 { [node, GND] } else { [GND, node] }));
        last = node;
    }
    net.add(Comp::new(El::Probe, &[last]));
    net
}

#[test]
fn a_board_at_the_limit_runs_bounded_and_one_past_it_is_refused_in_plain_words() {
    let net = full_board();
    assert_eq!(net.nonlinear(), MAX_NL);
    assert!(net.complexity() <= 1.0 && net.complexity() > 0.9, "{}", net.complexity());
    let mut b = board(&net, &IDEAL);
    let mut worst = 0;
    for n in 0..9600 {
        let y = b.step([sine(220.0, 5.0, n), 0.0, 0.0]);
        assert!(y[0].is_finite() && y[0].abs() < 16.0);
        worst = worst.max(b.last_iterations);
    }
    assert!(worst <= MAX_IT as u32, "Newton never runs more than {MAX_IT} steps: {worst}");
    assert!(b.unsettled < 96 && b.blowups == 0, "{} samples of 9600 did not settle", b.unsettled);
    assert!(b.cost() > 0 && b.unknowns() <= NMAX);
    // one diode more: refused, with words, and it never runs
    let mut over = net.clone();
    over.add(Comp::new(El::DSi, &[N1, GND]));
    assert!(over.complexity() > 1.0);
    let f = Board::compile(&over, 1, 0).err().expect("a board over the limit does not compile");
    assert_eq!(f, Fault::TooManyNonlinear(MAX_NL + 1));
    assert!(f.words(&over).contains("13") && f.words(&over).contains("12"), "{}", f.words(&over));
    // as a block it is silent rather than wrong
    let mut blk = BoardBlock::new(&over, 1, 0);
    assert!(blk.board().is_none());
    let mut o = [[1.0f32; CHUNK]; MAXO];
    blk.process(&[[1.0; CHUNK]; MAXI], &mut o, CHUNK, &Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc::default() });
    assert!(o[0].iter().chain(&o[1]).all(|v| *v == 0.0));
}

#[test]
fn faults_are_said_in_plain_words() {
    let mut net = Netlist::named("X");
    assert_eq!(net.faults(), vec![Fault::Empty]);
    net.add(Comp::new(El::R, &[IN_A, N1]));
    let f = net.faults();
    assert!(f.contains(&Fault::NoGround) && f.contains(&Fault::Floating(N1)) && f.contains(&Fault::NoProbe), "{f:?}");
    assert_eq!(Fault::Floating(N1).words(&net), "FLOATING NODE: ONLY ONE PIN IS ON N1");
    assert_eq!(Fault::NoGround.words(&net), "NO GROUND: NOTHING IS CONNECTED TO GND");
    net.add(Comp::new(El::CFilm, &[N1, N1]));
    assert!(net.faults().contains(&Fault::Shorted(1)));
    assert_eq!(Fault::Shorted(1).words(&net), "C1 HAS BOTH ENDS ON N1");
    net.add(Comp::new(El::R, &[VPOS, GND]).val(0.1));
    assert!(net.faults().contains(&Fault::SupplyShorted));
    assert!(Fault::SupplyShorted.words(&net).starts_with("SUPPLY SHORTED"));
    assert!(Board::compile(&net, 1, 0).is_err(), "a shorted board does not run");
    // labels count per letter
    assert_eq!((net.label(0), net.label(1), net.label(2)), ("R1".to_string(), "C1".to_string(), "R2".to_string()));
    for f in [Fault::Empty, Fault::TooManyParts(60), Fault::TooManyNonlinear(13), Fault::TooManyNodes, Fault::NoGround, Fault::Shorted(0), Fault::SupplyShorted, Fault::Floating(9), Fault::NoProbe, Fault::Singular] {
        let w = f.words(&net);
        assert!(!w.is_empty() && w == w.to_uppercase() && w.len() <= 60, "{w}");
    }
    // every starter is a board that runs, except the bare one, which says it is empty
    for i in 0..NAMES.len() {
        let n = build(i);
        assert_eq!(n.name, NAMES[i]);
        if i + 1 < NAMES.len() {
            assert!(n.faults().is_empty(), "{}: {:?}", NAMES[i], n.faults());
            let mut b = board(&n, &IDEAL);
            assert!(run(&mut b, 2000, |k| [sine(220.0, 2.0, k), 0.0, 10.0]).iter().all(|y| y[0].is_finite()));
        } else {
            assert_eq!(n.faults(), vec![Fault::Empty]);
        }
    }
}

fn random_board(seed: u32) -> Netlist {
    let r = |k: u32| unit01(hash(seed, 0xB0A2, k));
    let mut net = Netlist::named("RANDOM");
    let parts = 2 + (r(0) * 18.0) as usize;
    let nodes = FIRST_FREE + 1 + (r(1) * 8.0) as u8;
    for i in 0..parts as u32 {
        let el = ELS[(r(10 + i * 8) * ELS.len() as f32) as usize % ELS.len()];
        let mut pins: [u8; 4] = std::array::from_fn(|j| (r(11 + i * 8 + j as u32) * nodes as f32) as u8);
        // (a part with both ends on one node is refused before it runs, which would leave little to test)
        if pins[0] == pins[1] {
            pins[1] = (pins[0] + 1) % nodes;
        }
        if pins[2] == pins[0] {
            pins[2] = (pins[0] + 2) % nodes;
        }
        let (_, lo, hi, _) = el.value();
        let mut c = Comp::new(el, &pins);
        if hi > 0.0 {
            c.value = lo * (hi / lo).powf(r(16 + i * 8));
        }
        c.pos = r(17 + i * 8);
        net.add(c);
    }
    net
}

#[test]
fn a_thousand_random_boards_never_give_a_non_finite_or_unbounded_sample_and_never_allocate() {
    let (mut ran, mut refused, mut allocs, mut blowups, mut unsettled) = (0, 0, 0, 0u32, 0u64);
    for seed in 0..1000u32 {
        let net = random_board(seed);
        let Ok(mut b) = Board::compile(&net, seed, 0) else {
            refused += 1;
            continue;
        };
        ran += 1;
        let e = Env { t_amb: -10.0 + 55.0 * unit01(hash(seed, 1, 1)), age: unit01(hash(seed, 1, 2)), chaos: 1.0, serial: seed };
        let ((), n) = alloc_guard::count(|| {
            for k in 0..800 {
                if k % 200 == 0 {
                    b.set_pot(0, k as f32 / 800.0);
                    let _ = b.refresh(&e, 6.0, 1.0 - 0.2 * (k as f32 / 800.0), SR);
                }
                let y = b.step([sine(330.0, 5.0, k), sine(47.0, 5.0, k), if k % 400 < 200 { 10.0 } else { 0.0 }]);
                assert!(y.iter().all(|v| v.is_finite() && v.abs() <= 100.0), "board {seed}: {y:?}");
            }
        });
        allocs += n;
        for node in 0..MAX_NODES as u8 {
            assert!(b.node_v(node).is_finite() && b.node_v(node).abs() <= 1e4, "board {seed} node {node}");
        }
        blowups += b.blowups;
        unsettled += b.unsettled as u64;
    }
    assert!(ran >= 500, "only {ran} of 1000 random boards could run ({refused} refused)");
    assert_eq!(allocs, 0, "the solver allocated {allocs} times");
    println!("{ran} boards ran, {refused} refused; {blowups} resets after a non-finite result; {unsettled} unsettled samples of {}", ran * 800);
    // random boards are mostly not sensible circuits (floating nodes, chips fed back on themselves): Newton does not
    // always settle on them, and that is allowed as long as every sample stays finite and bounded, which is asserted above
    assert!((unsettled as f32) < 0.5 * (ran * 800) as f32, "{unsettled} unsettled samples");
    assert!((blowups as f32) < 0.01 * (ran * 800) as f32, "{blowups} resets after a non-finite result");
}

#[test]
fn wear_changes_a_board_as_it_changes_the_same_circuit_in_a_block() {
    // an RC lag with an electrolytic, on the bench and as the SLEW block: both lose the same capacitance
    let t63 = |y: &[f32], top: f32| y.iter().position(|v| *v >= top * (1.0 - (-1.0f32).exp())).unwrap() as f32;
    let old = Env { age: 1.0, ..IDEAL };
    let bench = |e: &Env| {
        let mut b = board(&rc(10e3, 1e-6, true), e);
        t63(&ch(&run(&mut b, 4800, |_| [5.0, 0.0, 0.0]), 0), 5.0)
    };
    let (new_b, old_b) = (bench(&IDEAL), bench(&old));
    assert!((new_b / SR / 0.0101 - 1.0).abs() < 0.03, "new: 63 % after {} s, RC is 10.1 ms", new_b / SR);
    let slew = |e: &Env| {
        let warm = Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: 0.0 };
        let mut b = make(Kind::Slew, 1, 0);
        b.update(&Upd { env: e, th: &warm, rail: Rail::NOMINAL, sr: SR }, &[0.25, 0.25, 0.5, 0.5, 0.5, 0.5]);
        let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc::default() };
        let mut y = Vec::new();
        for _ in 0..150 {
            let mut o = [[0.0f32; CHUNK]; MAXO];
            b.process(&[[5.0; CHUNK]; MAXI], &mut o, CHUNK, &ctx);
            y.extend_from_slice(&o[0]);
        }
        t63(&y, 5.0)
    };
    let (bench_ratio, block_ratio) = (old_b / new_b, slew(&old) / slew(&IDEAL));
    assert!(bench_ratio > 0.6 && bench_ratio < 0.8, "the worn electrolytic has lost about 30 %: {bench_ratio}");
    assert!((bench_ratio / block_ratio - 1.0).abs() < 0.1, "bench {bench_ratio}, block {block_ratio}");
    // and a wrapped board is the same board: same unit, same wear, same samples
    for e in [IDEAL, old] {
        let net = rc(10e3, 1e-6, true);
        let mut direct = board(&net, &e);
        let mut blk = BoardBlock::new(&net, e.serial, 0);
        let cold = Rises { q1: 0.0, q2: 0.0, res: 0.0 };
        blk.update(&Upd { env: &e, th: &cold, rail: Rail::NOMINAL, sr: SR }, &[0.5; MAXK]);
        let mut o = [[0.0f32; CHUNK]; MAXO];
        blk.process(&[[5.0; CHUNK]; MAXI], &mut o, CHUNK, &Ctx { sr: SR, rail: 1.0, quality: 1, vc: Vc::default() });
        let want = ch(&run(&mut direct, CHUNK, |_| [5.0, 5.0, 5.0]), 0);
        assert_eq!(o[0].to_vec(), want, "a wrapped board is the bench board");
        assert_eq!(blk.part_count(), 2);
        assert!((blk.part(1).wear_eff(e.age) - e.age).abs() < 1e-6, "its electrolytic wears with AGE");
    }
}

/// `cargo test --release --bin portamax-sim circuits::discrete_tests::solver_cost -- --ignored --nocapture`
/// prints what the solver costs at the complexity limit (desktop numbers; the 800 MHz target is not measured).
#[test]
#[ignore]
fn solver_cost() {
    for (name, net) in [("RC LOWPASS", rc(10e3, 10e-9, false)), ("CLIPPER", clipper()), ("TAIL PAIR", pair()), ("OP GAIN", gain()), ("OTA VCA", vca()), ("FULL (12 DIODES)", full_board())] {
        for (q, rate) in [("ECO", SR), ("NORMAL", SR), ("HIGH", 2.0 * SR)] {
            let mut b = Board::compile(&net, 1, 0).unwrap();
            assert!(b.refresh(&IDEAL, 0.0, 1.0, rate));
            let steps = if rate > SR { 2 } else { 1 };
            let best = (0..5)
                .map(|_| {
                    let t = std::time::Instant::now();
                    for n in 0..48_000 {
                        for _ in 0..steps {
                            std::hint::black_box(b.step([sine(220.0, 5.0, n), 0.0, 10.0]));
                        }
                    }
                    t.elapsed().as_nanos() as f32 / 48_000.0
                })
                .fold(f32::MAX, f32::min);
            println!("| {name} | {q} | {} | {best:.0} | {} |", b.unknowns(), b.cost());
        }
    }
}

/// `cargo test --release --bin portamax-sim circuits::discrete_tests::random_board_report -- --ignored --nocapture`
/// says which kinds of part the random boards that do not settle have in them.
#[test]
#[ignore]
fn random_board_report() {
    let mut tally: Vec<(u64, u64, u32)> = vec![(0, 0, 0); ELS.len() + 1];
    let mut only = [(0u64, 0u64, 0u32); 6];
    for seed in 0..1000u32 {
        let net = random_board(seed);
        let Ok(mut b) = Board::compile(&net, seed, 0) else { continue };
        let _ = b.refresh(&Env { t_amb: 25.0, age: 0.3, chaos: 1.0, serial: seed }, 6.0, 1.0, SR);
        let mut its = 0u64;
        for k in 0..800 {
            b.step([sine(330.0, 5.0, k), sine(47.0, 5.0, k), if k % 400 < 200 { 10.0 } else { 0.0 }]);
            its += b.last_iterations as u64;
        }
        for (i, el) in ELS.iter().enumerate() {
            if net.comps.iter().any(|c| c.el == *el) {
                tally[i].0 += b.unsettled as u64;
                tally[i].1 += its;
                tally[i].2 += 1;
            }
        }
        // boards whose only chip, switch or JFET is of one kind (index 0: none of them at all)
        let hard = [El::OpAmp, El::Comparator, El::Switch, El::Ota, El::Jfet];
        let has: Vec<usize> = (0..hard.len()).filter(|k| net.comps.iter().any(|c| c.el == hard[*k])).collect();
        let slot = match has.len() {
            0 => Some(0),
            1 => Some(1 + has[0]),
            _ => None,
        };
        if let Some(k) = slot {
            only[k].0 += b.unsettled as u64;
            only[k].1 += b.blowups as u64;
            only[k].2 += 1;
        }
    }
    for (i, t) in tally.iter().enumerate().take(ELS.len()) {
        println!("{:18} boards {:4}  unsettled {:5.1} %  mean Newton steps {:.2}", ELS[i].name(), t.2, 100.0 * t.0 as f32 / (t.2.max(1) * 800) as f32, t.1 as f32 / (t.2.max(1) * 800) as f32);
    }
    for (i, t) in only.iter().enumerate() {
        let name = ["NO CHIP/SWITCH/JFET", "ONLY OP-AMPS", "ONLY COMPARATORS", "ONLY SWITCHES", "ONLY OTAS", "ONLY JFETS"][i];
        println!("{name:20} boards {:4}  unsettled {:5.1} %  resets {:5.1} %", t.2, 100.0 * t.0 as f32 / (t.2.max(1) * 800) as f32, 100.0 * t.1 as f32 / (t.2.max(1) * 800) as f32);
    }
}
