# CIRCUITS: build a synth from the ground up, and let it age

**Status: M0 to M6 are built and tested (M0 skeleton, M1 part model and wear engine, M2 block graph and live engine, M3 screens, M4 wear and environment, M5 the PARTS solver, M6 the BENCH page and wrap-as-block), each with the gaps listed in section 8 under its own status note; M7 (the patch library and the factory bank), M8 (DRAMA) and the release gate (M9) are built as section 11 describes, with the gaps listed there; the first release is complete except for what section 11 names as not done, and nothing in it has been heard. The block library has 101 blocks (the 36 of the first plan, the 30 "build first" blocks of the catalogue and 35 of the catalogue's second tier of 38, section "Catalogue blocks" below; KEYER, FOOTAGES and ARPEGGIO are not built, they need a polyphonic bus the app does not have). Nothing here has been heard by ear or run on the device: every number is a measurement of the model on a desktop.** Branch `circuits-m5`. Owner: Max. Changes to scope go through the Work log in `AGENTS.md`. The owner's four open questions are answered in section 0 and the rest of the brief follows them.

Owner's vision, verbatim: "an app called Circuits. you build a synth from the ground up. Not just chips and resistors and capacitors and let people make them themselves only. That can be an option, but make collections of oscillators and chips that you can link together to make a synth from scratch. And each component, like a resistor or capacitor or anything like that, I want you to be able to simulate wear, temperature, and all the things that make old synths old synths. Replicate any kinds of things that make analog analog what it is."

Contents: 0 Owner decisions, 1 Summary, 2 Research, 3 Component model, 4 Block library, 5 Advanced (discrete) mode and DRAMA, 6 UI and controls, 7 Real-time budget, 8 Milestones, 9 Module layout, 10 Risks.

## 0. Owner decisions (2026-11-11)

The four open questions of the first draft, answered by Max. Everything below was revised to match.

1. **PARTS mode ships in the first release.** It is not deferred. The milestones were re-planned (section 8): the solver (M5), the bench editor with wrap-as-block (M6) and bench presets (M7) are all inside the first release, and the release gate (M8) cannot pass without them.
2. **Parts age only through the AGE control and per-part wear.** There is no wall-clock ageing: no "break-in" drift, no `power_on_hours`, nothing that changes because the app has been used for a long time. A saved unit sounds the same after a year in a drawer. This is a tested rule (`apps::circuits::tests::nothing_ages_with_the_clock_only_with_the_age_control`). The WARM-UP thermal state is not ageing: it is simulated physical temperature, it restarts at the WARM-UP setting every time, and it is never saved.
3. **A failure DRAMA mode exists.** Parts can fail audibly in characterful ways (lifted-cap squeal, dying electrolytic hum, drifting transistor, thermal runaway). It is an opt-in toggle, OFF by default, never stored in a preset, never touched by RANDOM or MUTATE, and it has a safe reset. Specification in section 5.5, milestone M8.
4. **HIGH is the default quality level.** The levels are ECO, NORMAL and HIGH (the draft's HQ is renamed HIGH and promoted to the default). On the 800 MHz device HIGH will often be more than the budget allows, so the overload policy steps down automatically and shows it (section 7.4); the chosen level stays HIGH. M2 measures what HIGH really costs on the target.

## 1. Summary

Circuits is a synth workshop with two levels that share one wear engine.

* **BLOCKS mode (default).** Drag ready-made blocks (oscillators, filters, amps, envelopes, LFOs, mixers, effects) onto a patch canvas and wire them with cables. Every block is a small model of a real circuit and *contains* a short parts list. The parts list is what ages.
* **PARTS mode (advanced, "bench"; ships in the first release).** Open one block (or an empty board) and build it from resistors, capacitors, diodes, transistors, OTAs, op-amps and pots on a small nodal solver. Same part model, same wear controls, but the behaviour comes from the circuit, not from a hand-written block.
* **Wear and environment** apply to both: global AGE and TEMP, a warm-up clock, a power-supply model, and per-part wear that can override the globals. Wear comes only from those controls, never from the clock (section 0).
* **DRAMA (opt-in).** Worn parts may fail audibly and characterfully; off by default, with a safe reset (section 5.5).

The point of the feature is that old synths are not "a clean synth plus noise". They are a set of small, correlated, slowly moving errors with specific causes. The design therefore models *causes* (a 1% resistor, a capacitor that lost 12% of its value, a transistor pair 1.5 mV apart, a rail that sags 0.4 V under load) and lets the sound fall out, instead of adding a "vintage" effect on the output.

Non-goals: copying any named instrument, schematic or brand; full SPICE; PCB layout; anything heard-by-ear certification (all acceptance below is measured).

Naming rule (CLAUDE.md, `docs/NAMING_AND_LICENCES.md`): no brand, product or artist names in UI strings, identifiers, preset names, file names or asset names. Block and part names are generic engineering words (Ladder, Integrator, Bucket chain). Generic terms such as OTA, BBD, op-amp, JFET are fine.

## 2. Research: what makes analog analog

Each row: cause, size of the effect, and how Circuits models it. Sizes are typical datasheet or textbook values and are **starting points to be calibrated by measurement in tests (section 8, M1)**, not claims about any particular product. Sources searched while writing this brief are listed at the end of the section.

### 2.1 Passive parts

| Effect | Typical size | Model |
|---|---|---|
| Resistor tolerance | carbon composition 5 to 20%, carbon film 5%, metal film 1% (0.1% precision) | Per-instance draw from a clipped Gaussian (sigma = tol/2, clipped at tol, the way a binned part really is) |
| Resistor tempco | metal film 25 to 100 ppm/K, carbon film -200 to -500 ppm/K, special "tempco" resistor +3500 ppm/K (used in exponential converters) | `R(T) = R0 * (1 + tc*(T - 25))` |
| Resistor ageing | metal film < 0.1%/decade-hour; carbon comp drifts up with humidity (+1 to 3% over decades); trimmer pots drift and go scratchy | Slow monotone drift `+a * log10(1 + t/t0)`; humidity coupling on carbon types |
| Resistor noise | thermal: `vn = sqrt(4 k T R)` per root Hz (1 k = 4 nV, 100 k = 40 nV, 1 M = 130 nV); excess (current) noise on carbon, ~1/f | Per-part white noise scaled by sqrt(R) and sqrt(T); 1/f term only on carbon parts with DC through them |
| Pot (wiper) | taper error, end resistance, wiper noise (crackle) rising with wear and dirt, backlash | Taper curve error; noise bursts on movement, rate and level from wear |
| Capacitor tolerance | C0G/film 1 to 5%, X7R 10 to 20%, electrolytic -20/+80% | Same draw as resistors |
| Capacitor tempco and bias | C0G +-30 ppm/K; polypropylene about -200 ppm/K; polystyrene -150; PET +300; X7R +-15% across range **and** -20 to -40% C at rated DC bias (Y5V worse); voltage coefficient also makes X7R distort | `C(T, V)`: linear tempco plus a bias curve; X7R gets a cubic term in the signal path (adds 3rd harmonic) |
| Dielectric absorption (DA) | polypropylene 0.05%, polystyrene 0.02%, PET 0.2 to 0.5%, ceramic X7R 1 to 2.5%, electrolytic 10%+ | One extra RC "soakage" branch in parallel (tau seconds). Affects sample-and-hold droop and integrator timing capacitors |
| Electrolytic ageing | life halves per +10 K ("10 degree rule", Arrhenius); capacitance falls 10 to 30% by end of life; ESR rises 2x or more (up to several x); leakage current rises after long disuse and falls after reforming; electrolyte dries faster when hot | `age_factor = 2^((T_core - 85)/10)` per hour of life; `C = C0*(1 - 0.3*x)`, `ESR = ESR0*(1 + 3*x)`, leakage `I = k*C*V*(1 + 4x)` where `x` is wear 0..1 (consumed life) |
| Inductors and transformers | core saturation and hysteresis, DCR, tempco of permeability | Soft-saturation curve on flux (tanh-like); hysteresis via a one-state Jiles-Atherton-style lag (optional, M5) |

### 2.2 Semiconductors

| Effect | Typical size | Model |
|---|---|---|
| BJT Vbe tempco | about -2 mV/K at constant current | `Vbe(T) = Vbe0 - 2.0 mV*(T - T0)` plus `Is(T)` growth (doubles about every 5 K) |
| Exponential converter gain | `I = Is*exp(Vbe/Vt)`, `Vt = kT/q = 25.85 mV at 300 K`; **gain proportional to T: +3300 ppm/K, so 1 K = about 0.33% of the interval = 4 cents per octave of control** | Pitch scale error `S(T) = 1 + 0.0033*(T - T_cal)`; compensated by +3500 ppm/K resistor only as well as its own tolerance, the part's thermal tracking with the pair, and warm-up allow |
| Vbe mismatch in a pair | unmatched discrete 1 to 3 mV; matched pair < 0.1 mV; **1 mV = `exp(1/25.85)` = 3.9% current ratio = 67 cents** | Per-device `dVbe` draw; produces fixed offset at the converter output (tuning offset) and tracking error that grows with CV |
| Thermal gradient between pair | pair on one die: 0.1 K; discrete or distant: 1 to 5 K, seconds to minutes time constant | Two thermal nodes per converter, `dT` gives `dVbe = -2 mV/K*dT` |
| Base resistance (rbb') and high-current rolloff | tens of ohms; at high collector current the converter flattens, so the top octaves sag flat | Series `rbb'` term in the converter; appears as high-note flattening |
| Beta (hFE) | spread 2:1 within a batch, tempco +0.5%/K; ageing drift small | Input current error; bias-point shift |
| Op-amp | input offset 0.1 to 5 mV (more with age), bias current, finite GBW, slew rate (V/us), clipping to rails minus headroom | Macro model: offset, one-pole GBW, slew limiter, rail clip with soft knee; slew and GBW tempco small |
| Schmitt/comparator | thresholds, hysteresis 10 to 200 mV, propagation delay → oscillator period error at high frequency | Hysteresis state; delay adds `t_pd` to every half-cycle, so top-octave flattening |

### 2.3 Oscillators, filters, amplifiers

| Circuit | Behaviour | Model |
|---|---|---|
| Sawtooth/triangle core (integrator + comparator reset) | f = Iexp/(C*dV); hard-sync/reset takes finite time (fall time, reset error → "fatter" top octave detune); timing cap tempco and DA; waveform non-linearity from op-amp slew | Phase-accumulator core with analytic corrections (PolyBLEP + per-sample reset delay + leakage curvature) driven by the part values |
| Exponential converter drift | See 2.2: slow pitch wander during warm-up, scale error across temperature, tracking error across range | Closed form from part values and thermal states; evaluated at control rate (see 7.2) |
| Pitch CV summing | each summing resistor's tolerance gives a per-input scale error (0.1% = 1.2 cents/oct) | Per-input gain from the actual resistor ratio |
| Ladder filter (4 transistor-stage, tanh per stage) | each stage is a differential pair: `tanh(v/2Vt)`; cutoff proportional to bias current; resonance by feedback limited by tanh clipping; passband gain loss at high resonance; self-oscillates as sine, distorts as input rises; cutoff tempco follows Vt | 4 one-pole sections with `tanh` each, feedback `k` from part ratio; cutoff `fc = Ibias/(4 pi C Vt)`; ADAA or 2x oversampling |
| OTA filter / OTA VCA | gm = Iabc/(2 Vt); linear only for inputs of about +-10 to 25 mV; hard-bias spread, leaky control-feedthrough, rising noise at low Iabc | `gm*tanh(vin/2Vt)` stage, Iabc from CV through exponential or linear converter with real tolerance |
| State-variable and Sallen-Key | Q set by resistor ratio; tolerance moves peaking and cutoff between left/right (stereo detune) | Coefficients from live R/C values; diode clamps give soft clip |
| VCA bleed and feedthrough | CV feedthrough 40 to 60 dB down (thump on gate), audio bleed at zero CV (-60 to -80 dB) from imperfect balance trimmer; exponential-converter VCA has a different curve than linear | `out = a(cv)*in + bleed*in + feed*cv_derivative`; bleed and feed set by wear and trim error |
| Envelope generator | RC charge to a rail slightly above target: attack curves ~63% per tau, **never quite reaches the top; decay not to zero** (leakage), shape depends on supply and cap leakage | Real RC solution with target rail (e.g. 12 V vs 10 V gate); leakage resistor in parallel with C |
| Triangle/LFO | rate drifts with supply and temperature, waveform slightly asymmetric | As the oscillator, with different part values |
| Bucket-brigade delay | clock-dependent bandwidth, companding noise, clock bleed, rising noise with age | Delay line with clock-rate filter, 2 compander time constants, clock tone leak scaled by wear |
| Spring or plate-like tanks | **not in v1** | n/a |

### 2.4 Whole-instrument behaviour

| Effect | Typical size | Model |
|---|---|---|
| Power-supply ripple | after full-wave rectify: 100 or 120 Hz; 10 to 100 mV ripple at the raw rail, 1 mV or less after regulator (PSRR 60 dB at 100 Hz); ripple rises with ageing of reservoir cap (ESR up, C down) | Rails are a model: raw rail (mains ripple through an ESR/C model) → regulator (PSRR frequency response) → distribution (shared impedance) |
| Supply sag and rail interaction | load-dependent rail droop, notes dim bass when many voices sound, envelope top and VCA headroom move with the rail, clipping level moves | Rail impedance `Zrail`; rail voltage = nominal − sum(load currents)*Z; slow (control-rate) except the 100 Hz ripple |
| Crosstalk / bleed between channels | -50 to -80 dB; increases with poor ground and age; frequency dependent (capacitive tilts up with frequency) | Per-neighbour leak coefficient, high-passed (cap coupling) or via shared-rail term (the voltage the ripple/load puts on the rail leaks into everyone) |
| Warm-up | exponential with tau 5 to 30 min; the cases heat, the converters drift most in the first minutes; self-heating by regulators and power transistors | Per-block thermal state `T = T_amb + dT_self*(1 - exp(-t/tau))`; "COLD START" restarts the clock |
| Noise floor | thermal, shot and 1/f summed per stage, referred to each stage's gain | Noise sources are components (2.1), not a master hiss; they scale with the stage they sit in |
| Hysteresis (mechanical and magnetic) | switch bounce, pot backlash, transformer/inductor lag | State on the part that has it, never global |
| Component failure (DRAMA mode, opt-in) | open or lifted cap, dying electrolytic, drifting transistor, thermal runaway; also short, dry joint, dead battery later | Opt-in toggle; four named failure models in section 5.5 (M8); the default must never silence the app |

### 2.5 Sources searched

Direct pages were not fetched in full; the numbers above are standard and flagged as calibration targets. Links found during research: exponential-converter and tempco resistor pages [sdiy wiki](https://sdiy.info/wiki/Exponential_converter?oldid=3098), [1V/oct tracking design notes](https://musicfromouterspace.com/analogsynth_new/VCO20120618REV0/VCO20120618REV0.html), [physics of 1V/octave scaling](https://vectree.io/pdf/c/physics-and-engineering-of-analog-control-voltages-and-1voctave-scaling-circuits); electrolytic ageing [Wurth "Afraid of ageing"](https://www.we-online.com/components/media/o467325v410%20SN019b_Afraid%20of%20aging%20The%20effects%20of%20time%20on%20electrolytic%20capacitors.pdf), [TDK primer](https://www.tdk.com/en/tech-mag/electronics_primer/10), [DigiKey life calculation](https://forum.digikey.com/t/calculating-the-operational-life-of-an-aluminum-electrolytic-capacitor/45517); OTA/ladder nonlinearity [DAFx 2004 paper](https://dafx.de/paper-archive/2004/P_061.PDF) and the synth-DIY list threads on VC drive; tolerance modelling in virtual analog [Esqueda et al., Applied Sciences 2017](https://mdpi.com/2076-3417/7/12/1328), [CCRMA "Bad Circuit Modelling: Tolerances"](https://ccrma.stanford.edu/~jatin/Bad-Circuit-Modelling/Tolerances.html).

## 3. Component model

### 3.1 One struct for every part

Every resistor, capacitor, transistor and chip is a `Part`. A part is data plus a small set of pure functions; it holds no buffers.

```rust
pub struct PartSpec {            // static, per part type and grade (a table in model/catalog.rs)
    pub kind: PartKind,          // Resistor, Pot, CapFilm, CapCeramic, CapElectro, Diode, Bjt, Jfet, Ota, OpAmp, ...
    pub nominal: f32,            // ohms, farads, volts, ... (kind decides)
    pub tol: f32,                // fractional, e.g. 0.01 (the bin width)
    pub tempco_ppm: f32,         // per kelvin around 25 C (signed)
    pub age_rate: AgeCurve,      // how this kind wears: drift, ESR, leakage, noise (see 3.3)
    pub noise: NoiseSpec,        // thermal on/off, excess (1/f) corner and level
    pub grade: Grade,            // Premium, Standard, Cheap, Vintage: selects tol/tempco/age presets
}
pub struct Part {                // runtime, per instance, plain Copy data
    pub spec: &'static PartSpec,
    pub seed: u32,               // from (serial, patch path, part id): same unit every time
    pub wear: f32,               // 0..1, per-part override of the global age (3.4)
    pub draw: f32,               // frozen tolerance draw in -1..1 (from seed)
}
pub struct PartState {           // derived at control rate (7.2), read by blocks
    pub value: f32,              // effective R, C, gm, Is ... after tol, tempco, age, bias
    pub aux: [f32; 3],           // ESR, leakage, DA branch, offset, whatever the kind needs
    pub noise_rms: f32,          // per-root-Hz density converted to the block's bandwidth
}
```

Effective value, the single rule that everything uses:

```
x_eff = nominal
      * (1 + tol * draw)                         // tolerance, frozen
      * (1 + tempco * (T_part - 25) * 1e-6)      // temperature
      * (1 + age_drift(kind, wear_eff, hours))   // wear
      * bias_curve(kind, v_dc)                   // voltage dependence (ceramic caps, JFETs)
```

`T_part = T_amb + warmup_rise(block)`. `wear_eff` is section 3.4. Randomness: a SplitMix64-style hash from `(serial, part_path)`; no global RNG, so a saved patch sounds the same tomorrow, and a different **SERIAL** is a different physical "unit" of the same design (the familiar "no two units sound the same").

### 3.2 How part errors become block behaviour

Blocks never see raw parts. Each block owns a short list of parts and an `update(&[PartState], &Env) -> Coeffs` function that runs at **control rate** (about 200 Hz and on any knob move) and produces plain numbers the audio loop uses. Examples of the propagation:

| Block | Parts inside | `Coeffs` produced |
|---|---|---|
| Saw/triangle oscillator | timing cap (film), 2 integrator resistors, exp-converter pair (2 BJT), tempco resistor, summing resistors x3, comparator | `pitch_scale` (cents/oct error), `pitch_offset` (cents), `fall_time`, `slew_limit`, `shape_asym`, `drift_rate` |
| Ladder filter | 4 stage caps, bias-source transistors, resonance feedback pair, input resistor, op-amp buffer | `fc_scale`, `fc_offset`, `k_max`, `stage_mismatch[4]`, `tanh_drive`, `passband_gain` |
| OTA VCA | OTA (Iabc spread), CV resistor, bleed trimmer, output resistor | `gain_curve` (exp vs linear error), `bleed`, `feedthrough`, `noise_floor` |
| Envelope | timing cap, charge/discharge resistors, rail, leakage | `tau_a`, `tau_d`, `top_level`, `floor_level`, `leak` |
| Supply | reservoir cap, ESR, regulator, load | `ripple_amp`, `ripple_hz`, `sag_per_amp` |

The rule: **errors enter as part values and exit as the physical consequence**. There is no "detune" knob inside a block; the detune is the result of a resistor ratio.

Correlation matters and is explicit: parts in the same block share a thermal node (they warm together), parts on the same rail share its ripple and sag, and parts of the same batch share a draw bias (optional `batch` knob in Advanced mode, M5). Two voices built from two copies of a block get independent draws (voice-to-voice variation), unless the block says its parts are a matched pair.

### 3.3 Wear curves

`AgeCurve` per kind, input is `wear_eff` in 0..1 (0 new, 0.5 decades old, 1 end of life) and hours of use:

| Kind | Effect with wear |
|---|---|
| Carbon comp resistor | +0..+8% value, noise up 6 dB, humidity-sensitive |
| Metal film | +0..+0.5%, no extra noise |
| Trim pot / pot | wiper noise events, taper error, end-resistance, backlash (all up) |
| Film cap | C −0..−1%, DA up slightly |
| Ceramic cap (X7R) | −0..−10% (ageing per decade-hour), bias curve unchanged |
| Electrolytic | C −0..−30%, ESR x1..x4 (`1 + 3w`), leakage x1..x6 (`1 + 5w`), ripple/hum on rails follows. (M1 uses the table's x6 for leakage; the 2.1 formula's `1 + 4x` is superseded) |
| Diode | Vf shifts 0..+30 mV, leakage up (germanium types: leakage x10 with temperature) |
| BJT / FET | Is, beta drift ±5%, mismatch in pair grows by ~0.5 mV, noise up |
| Op-amp / OTA | offset +0..±3 mV, bias current up, GBW −10% |
| Switch / jack contact (Advanced) | contact resistance and noise bursts, intermittent drop-outs at high wear |

Wear is a pure function of the AGE control, the part's kind and its own WEAR override. It is never a function of wall-clock time or of how long the app has run (owner decision 2). The first draft's `power_on_hours` and "break-in" drift are removed.

### 3.4 Controls: global AGE and TEMP, per-part wear

Global (the **ENV** panel, one tap from anywhere):

| Control | Range | Meaning |
|---|---|---|
| AGE | 0 to 60 years (display), stored 0..1 with a log-ish map | Sets `wear_global`. 0 = freshly built with premium parts; 1 = a very tired instrument |
| TEMP | −10 to +45 C (ambient) | `T_amb`. Drives every tempco, thermal noise, electrolyte life, the exp converter scale |
| WARM-UP | on/off; "COLD START" button | When on, all thermal nodes start at `T_amb` and rise with their own tau; off = thermal steady state |
| SERIAL | 1..9999 | The unit seed: same design, different tolerances |
| SUPPLY | 100/120 Hz, sag, ripple trims | Mains frequency (50/60 Hz mains) and supply health |
| TRIM / SERVICE | button | Re-tunes (cancels the *offset* part of the pitch and VCA errors, i.e. what a technician would calibrate); does not undo drift in the scale, tempco or noise |
| CHAOS | 0..1 | Scales only the *random* parts (tolerance draws, noise); 0 = idealised, 1 = as drawn |
| QUALITY | ECO / NORMAL / **HIGH** | Control-rate update (M1: 100 / 200 / 400 Hz) and oversampling (M2 on). HIGH is the default |
| DRAMA | off / on | Opt-in failures (section 5.5). Default OFF, never saved in a preset, SAFE RESET always one tap away while on |

Per part (open from the block's parts list, or in PARTS mode on the selected part):

* **WEAR** slider 0..1 or "inherit" (default). `wear_eff = max(inherit ? wear_global*age_factor(kind) : 0, local)` where `age_factor` is the per-kind weight (an electrolytic ages faster than a metal film for the same years). A local value overrides upward or downward (set "NEW" to model a replaced cap in an old synth: the classic "recap").
* **GRADE** (premium/standard/cheap/vintage): the tolerance and tempco bins.
* **VALUE** (Advanced) or the block's own knob (Blocks).
* **REPLACE** (resets wear to 0 and redraws no tolerance), **REDRAW** (new draw, same grade).

The model must be able to answer "which part made it sound like that": each block shows its **parts list sorted by contribution** (cents, dB or Hz of error) so a player can recap the worst offender and hear the change. That is both the teaching hook and the debugging tool.

## 4. Block library (BLOCKS mode)

Original circuits and original names. Each block states its parts list, its jacks, and its default size on the canvas. "Collections" are ready-made groups of blocks (a mini patch) placed in one tap; they are ordinary patches, not special code.

### 4.1 Blocks (v1 target: 36, in four milestones)

| Group | Block | Notes (parts that age) |
|---|---|---|
| Sources | CORE SAW (integrator/comparator, exp converter) | timing cap, converter pair, tempco R, reset delay |
| | CORE PULSE (comparator reset, PWM) | threshold resistors, hysteresis |
| | TWIN CORE (2 cores, detune, sync) | two sets of parts, thermal coupling |
| | SINE (shaped triangle, diode shaper) | diode symmetry |
| | SUB (divide-by-2/4) | flip-flop threshold, jitter |
| | NOISE (white, pink, crackle) | reverse-biased junction, ageing grows hiss |
| | RING (diode ring) | diode matching = carrier leak |
| | WAVEFOLD (diode/transistor folder) | |
| Filters | LADDER-4 (4 pole, tanh, resonance) | stage caps, bias pair |
| | SVF (state variable, LP/BP/HP) | |
| | OTA-2 (2 pole OTA, soft) | OTA bias spread |
| | DIODE-4 (4 pole diode-bridge ladder) | diode matching |
| | SALLEN (2 pole, fixed Q) | R/C tolerance |
| | PHASER-6 (all-pass chain) | |
| Amps | VCA-OTA, VCA-EXP, VCA-LIN, BALANCED (4 quadrant) | bleed, feedthrough, curve error |
| | DRIVE (soft clip: diode/tube-like triode/transistor) | |
| Control | ADSR (RC charge, rail, leakage), AD (trigger), FUNCTION (slew) | cap leakage, rail |
| | LFO-TRI, LFO-SQ/SAW (shared core), S&H (droop on DA) | |
| | CV-MIX, ATTENUVERT, OFFSET, QUANTISE-LITE | summing-resistor scale errors |
| | GATE (gate/trig utilities) | |
| Mix | MIX-PASSIVE (resistor), MIX-OPAMP (summer), CROSSFADE, PAN | |
| FX | CHORUS-BUCKET (BBD, 2-tap), DELAY-BUCKET, FLANGE, TAPE-ECHO (wow/flutter, head bump), SPRING-LITE (v2), REVERB-FDN (reuse src/synthesis) | clock bleed, compander, wow depth by age |
| I/O | KEYS (note bus in: pitch CV, gate, velocity), OUT (to AudioBus), MIDI-CV, CV-IN (mod bus ports) | |

**As built (36 blocks, `blocks.rs` and `blocks3.rs`).** Sources: KEYS, CORE SAW, CORE PULSE, TWIN CORE, SINE, SUB, NOISE, RING, WAVEFOLD. Filters: LADDER-4, SVF, OTA-2, DIODE-4, SALLEN, PHASER-6. Amplifiers: VCA-OTA, VCA-EXP, VCA-LIN, BALANCED, DRIVE. Control: ADSR, AD, SLEW (the table's FUNCTION), LFO-TRI, LFO-SQ, S&H, CV-MIX, ATTENUVERT, QUANTISE. Mixing: MIX-OPAMP, CROSSFADE, PAN. Effects: CHORUS-BBD, DELAY-BBD, FLANGE. Output: OUT. From the table above these are **not built**: OFFSET (CV-MIX and ATTENUVERT each have an offset knob), GATE, MIX-PASSIVE, TAPE-ECHO, SPRING-LITE, REVERB-FDN, MIDI-CV and CV-IN. A 37th kind, BOARD, is not a library block: it is a BENCH board wrapped as a block (section 5) and is not offered on the ADD sheet.

### 4.2 Collections (quick start, original)

MONO LEAD (core saw + sub + ladder + OTA VCA + 2 ADSR + LFO), DUO PAD (twin core + SVF + chorus), PLUCK (pulse + diode ladder + AD), BASS (core + ladder, drive), BRASS (twin core, OTA filter, slow ADSR), NOISE PERC (noise + SVF + AD), STRINGS (saw + phaser + chorus), CLEAN SINE KEYS (sine, VCA, tape echo). Each collection is a 4 to 8 block patch with sensible knob values and a one-line "what you learn" text. A **BARE BOARD** collection starts PARTS mode empty.

As built there are thirty-nine (the twenty-seven described here, then twelve more that are listed in section 11). The first twelve: REFERENCE, MONO LEAD, DUO PAD, PLUCK, BASS, BRASS, NOISE PERC, STRINGS, and four that use the later blocks: ECHO LEAD (saw, ladder, DELAY-BBD), CHORUS PAD (TWIN CORE, OTA-2, CHORUS-BBD to both sides), FOLD BELL (sine through WAVEFOLD and a VCA under one AD) and BENCH DRIVE (a saw through a wrapped BENCH board, the op-amp gain stage, driven to its rails). CLEAN SINE KEYS and the BARE BOARD collection of the list above are not built (the bare board is a BENCH starter instead). Five more show the catalogue blocks: DRUM KIT (hold a key: CLOCK pings KICK-T on every beat and steps a SEQ-8 row of two, whose STEP1 output is the backbeat for SNARE-2T and CLAP-4; the clock's X2 output closes the HI-HAT on METAL-6; the clap goes straight to OUT, because three voices fill a column of the canvas), ENSEMBLE (DIVIDEDOWN, FORMANT-3, a VCA, ENSEMBLE-3 to both sides: a string machine), WEST COAST (TRI CORE folded by WAVEFOLD into LP GATE, both under one FUNC GEN, then SPRING), SEQUENCE (hold a key: CLOCK and SEQ-8 play DCO RAMP from that note, every step strikes an LP GATE and ACCENT opens it further on the first step of each round) and HAND WAVE (PROXIMITY as pitch, by linear FM up to an octave, and loudness of a TRI CORE sine into TAPE ECHO; the role controls Detune and Depth are its two hands, so the ASSIGN sheet can route the hand sensors there). Ten more use the second tier and the twelve first-tier blocks that were in no collection: RHYTHM BOX (CLOCK, CLOCK DIV and LOGIC play KICK-VCO, TOM-T and COWBELL-2; the logic block's XOR is the tom's pattern), CHAOS RACK (RAND VOLT steps a SHIFT REG whose taps meet in MIN-MAX, which sets the cutoff of CMOS-SVF; COMPARATOR and CHAOS REG add a gate), THRU ZERO (a saw pushes THRU-ZERO through zero into SUBHARM), ROTARY ORGAN (DIVIDEDOWN, VIBE-4, ENV FOLLOW setting the cabinet's SPEED, ROTARY to both sides), TRAP SOLO (a looping TRAPEZOID sweeps FREQ SHIFT, OPTO COMP at the end), TUBE AMP (ANIMATOR, TRIODE, SWING VCA), RIBBON LEAD (RIBBON is the pitch, PRESSURE the depth of a QUADRATURE vibrato, SWING VCA), VOICE BOX (NOISE-LFSR through a VCA into VOCODER-10, a saw as the carrier, RES EQ), TOUCH PAD (TOUCHPLATE sets the pitch of a TRI CORE and the cutoff of GRIT-12) and FILTER PAIR (MULTI-IN12 then POLE-MIX). Every one has a KEYS envelope or the clock's RUN, so each is silent when no key is held. A starter patch is at most five blocks deep (six columns with KEYS), so no collection has a mixer where three voices can go straight to OUT. In DRUM KIT, RHYTHM BOX and SEQUENCE nothing sounds until a key is held, and it stops when the key is let go: the clock's RUN input is normalled to the gate.

### 4.3 Jacks and signals

Three signal classes shown by cable colour and shape (not colour alone, for accessibility): AUDIO (±1 nominal, internally in volts via a 5 V full-scale mapping so clipping to rails is physical), CV (1 V/oct pitch, 0 to 10 V envelopes in volts), GATE. A patch cable between classes is allowed (as in a modular); the sim treats all as volts. Normalling (default connections when nothing is patched, e.g. KEYS pitch → every CORE) is drawn as a faint dotted line so a beginner patch works with zero cables.

### 4.4 Block contract (code)

```rust
pub trait Block: Send {
    fn spec(&self) -> &'static BlockSpec;                       // jacks, knobs, parts list, cost
    fn update(&mut self, parts: &[PartState], env: &Env);       // control rate; may use scratch, never allocates
    fn process(&mut self, io: &mut Io, n: usize);               // audio rate; no alloc, no lock, no panic
    fn reset(&mut self);
}
```

Blocks are compiled from the patch into a fixed array (`graph/compile.rs`) in topological order; feedback cables get an explicit one-block-delay inserted at the cable with the lowest cost (shown as a dot on the cable). All buffers are allocated at compile, on the UI thread, then handed to the audio thread by the pending/retired slot swap and crossfade already used by Atlas (`docs/SYNTH_PLATFORM.md`).

## 5. PARTS mode (advanced, discrete)

### 5.1 Scope: which parts

First release (solver M5, editor M6): R, pot, C (film, ceramic with bias, electrolytic with ESR/leak/DA), diode (Si, Schottky, Ge, LED, Zener), NPN/PNP BJT (Ebers-Moll with Is, beta, Early, rbb', tempco), JFET (Shichman-Hodges), OTA (macro, tanh), op-amp (macro: offset, GBW, slew, rail clip), comparator, analogue switch, DC/AC sources (CV, gate, audio in), supply rails, ground, probe (scope/meter), test-points. Each is a `Part` in the same catalogue as Blocks use, so the wear controls are identical.

After the first release (M9): inductors/transformers with saturation, vacuum-tube triode (Koren-style table), MOSFET, photocell (vactrol: slow and hysteretic), BBD as a part, multi-section ICs.

Board limits (enforced, shown as a "complexity bar"): at most 32 nodes and 12 nonlinear devices per board; at most 8 parts per tap-through "sub-block" for nesting. An advanced board can be **wrapped as a custom block**: pick jacks, name it, and it becomes a Block usable in BLOCKS mode (its wear is its own).

### 5.2 Solver

Real-time nodal analysis, deliberately not SPICE:

1. **Netlist to modified nodal analysis (MNA)** at compile time: `G*v + C*dv/dt + i_nl(v) = s(t)`.
2. **Trapezoidal (bilinear) companion models** for C and L at the sample rate (or 2x). Linear part `A = G + 2C/T` is factored **once** at compile (LU or Cholesky with a fixed pivot order, dense for <= 32 nodes, which is small).
3. **Nonlinear devices by the K-method / state-space reduction**: move the nonlinear port equations into a low-dimension (<= 12) system `p = f(K*p + z)` solved by **1 or 2 Newton steps per sample warm-started from the previous sample** with a lookup table for `exp` and `tanh` (rational `fast_tanh` already exists in `src/synthesis/blocks.rs`). Convergence failure falls back to damped step; never loops unboundedly.
4. **Island splitting**: op-amp and OTA outputs are low-impedance; the netlist is cut there into islands with a one-sample delay (or a predictor) between them. Most boards become 2 to 4 small solves instead of one big one. Cost scales with the sum of island sizes cubed (small), not the whole.
5. **Parameter changes** (a knob, wear, temperature) change `G` and `C`: re-factor at control rate only for islands whose values changed, using a fixed-size scratch; the audio thread switches factors at a block boundary (no blocking). Smooth over one block to avoid zipper.
6. **Wear** enters as part values, ESR/leak branches (extra resistors/RC in the netlist, so ESR is real) and offsets (extra sources). The solver does not know about "age".
7. **Oversampling**: islands with hard nonlinearities (folder, clipper, ring) run at 2x with a polyphase half-band; linear/smooth islands run at 1x.

### 5.3 Why not full SPICE

* SPICE needs a general sparse solver with dynamic allocation, adaptive timestep and Newton to convergence; none of that is real-time safe, and convergence failures on a handheld glitch the audio.
* Dimension is unbounded; our target budget is milliseconds on an 800 MHz core with other apps running.
* The synth boards in scope are small, well-conditioned and mostly op-amp isolated, so a fixed-step bilinear + K-method gives the same audible nonlinearity at a fraction of the cost, and its error can be measured against a real SPICE run offline.
* We still use SPICE as the **referee**: `tools/circuits_ref/` exports a board to a netlist and an offline test compares the solver's THD, frequency response and step response to a reference run on the Mac (dev tool only, not shipped, not required to build; if ngspice is not installed the comparison test is skipped and a stored golden CSV is used).

### 5.4 UX in PARTS mode

A parts tray (swipe list), a grid board (24 x 14 cells at 28 px hit areas on the 800x480 screen, snap to grid, wires as orthogonal traces), pinch or K-click to zoom the board 1x/2x. Select a part: WEAR/GRADE/VALUE strip and live numbers (voltage, current, temperature) on it. Probe: place a probe on any node and pick SCOPE (live trace) or METER. Errors are shown in plain words ("floating node", "no ground", "supply shorted").

### 5.5 DRAMA mode: audible failures

Owner decision 3. Purpose: the instrument can break the way an old one does, with character, for teaching and fun. Rules that make it safe:

* **Opt-in and invisible by default.** One DRAMA toggle on the ENV page, OFF at install, OFF after every preset or patch load (it is not a preset value, so it is not in `Generic`'s label list), not moved by RANDOM or MUTATE. While it is ON a **SAFE RESET** button is always on screen (hardware: L1 + R1 + K2 click on any page).
* **Driven by wear, not by the clock** (owner decision 2). A part can only fail when its effective wear `wear_eff` is at least 0.9, or when the player forces it from the parts list (a FAIL button per part). The severity ramps from 0 at 0.9 to full at 1.0. Which wear-worn part fails first is fixed by SERIAL, so a unit fails the same way every time. Thermal runaway is driven by temperature and bias, which is simulated physics with its own seconds-long time constant, not ageing.
* **Bounded.** The output passes a limiter with a -3 dBFS ceiling whenever DRAMA is on; a failure model never produces NaN, never loops unboundedly, and costs less than 5 % of one core extra. The default (DRAMA off) patch with every part at wear 1 stays playable (output above -40 dBFS, section 10).
* **SAFE RESET**: fades the output over 50 ms, clears every failure, sets the failed parts to wear 0 (a recap and a re-solder), zeroes the thermal state and restarts the voices; it does not touch AGE, TEMP, SERIAL or the patch.

| Failure | Cause modelled | What is heard | Acceptance (M8, measured) |
|---|---|---|---|
| Lifted-cap squeal | a decoupling or bypass capacitor loses one lead: its value falls to leakage-only and its ESR to infinity, so the rail impedance `Zrail` is no longer low at audio frequencies and a stage's output couples back to its own supply or bias: loop gain rises with severity | a thin tonal squeal (or motorboating below 20 Hz) that rises as the part's wear passes 0.9 and follows the loudest note | with the part lifted at severity 1, a spectral peak above -30 dBFS within 10 % of the frequency the loop model predicts; with the cap replaced (wear 0) the peak is below -80 dBFS |
| Dying electrolytic hum | the reservoir capacitor at wear 1 and beyond: capacity down by half, ESR x10 | 100 or 120 Hz hum with strong harmonics, rising | ripple spur at the model level within 3 dB, 2nd harmonic within 6 dB of the fundamental at severity 1; recap removes at least 20 dB |
| Drifting transistor | one transistor's Is, beta and Vbe offset random-walk slowly (seeded) within bounds | a pitch or bias that wanders by up to ±100 cents (converter) or shifts the filter and the VCA operating point | wander bounded to ±100 cents over 2 minutes of simulated time, never NaN, repeats exactly for the same SERIAL |
| Thermal runaway | a bipolar stage whose dissipation heats it: `Is` doubles about every 5 K, so current and dissipation rise: positive thermal feedback with a thermal time constant of seconds | the stage's bias slides, the sound brightens, distorts and swells, then the stage current-limits and sags: a warbling hot collapse | onset reproducible for the same SERIAL and TEMP; hot collapse reaches the limiter ceiling and holds there without growing; SAFE RESET returns to the pre-failure sound within 0.5 s |

## 6. UI, controls and shell integration

### 6.1 Screen (800x480, 5 inch touch)

Rule set copied from the Dread UI pass and `docs/LAYOUT_STABILITY.md`/`DISPLAY_800_480.md`: hit zones at least 48 px and 8 px apart, no glyph under 12 px, contrast at least 7:1, layout as data (`ui::build(page, sub)`, `Ui::zones()`) so tests assert it. Fixed skeleton on every page: tabs row, preset bar (prev, name, star, next, meter), canvas, focus dock (value strip, - / +, COARSE/FINE).

Pages:

| Page | Content |
|---|---|
| PATCH | The canvas: blocks as tiles (96 x 64 px minimum, jack dots 20 px with 48 px hit pads), cables as thick curved paths with class shape. Pan with one finger on empty space, drag from a jack to a jack to cable, tap a cable for DELETE/INSERT-ATTENUATOR. Zoom 1x/2x. A "tidy" button auto-lays out left to right by compile order |
| BLOCK | One block full screen: its panel (knobs as tiles), a live scope of its output, and the PARTS LIST sorted by error contribution, each row with wear bar and a NEW button |
| PLAY | Keys and macros: the 4 to 8 knobs the patch owner pinned (pin from any knob), keyboard/pads, AGE/TEMP shortcuts. This is the page built on the play kit so ASSIGN works (6.3) |
| ENV | Global AGE, TEMP, WARM-UP, SERIAL, SUPPLY, TRIM, CHAOS, QUALITY, DRAMA (opt-in) with SAFE RESET; a **wear map**: the patch as a heat-map of per-block error (cents, dB), live; a drift scope (pitch error versus time) |
| BENCH | PARTS mode (section 5.4) |
| SCOPE | Full-screen scope and spectrum of any jack (tap a jack to probe) |

Flavour: **Family 2 "Modular"** (`src/flavour/modular.rs`) with a new `CIRCUITS` entry in `ENTRIES` (id `circuits`): anodised-green-on-black bench look, solder-mask board hero picture on the BENCH page (hero visual per rule 1 of APP_FLAVOURS: a board, not a recolour), phosphor scope (`scope = 1`), stepped-switch dials (`dial = 5`), lamp-pill buttons for ON states, `anim = 1` level glow only (no time-only loops). Fonts only from the bundled set (Share Tech Mono for numbers, Barlow Condensed for labels). Contrast tests in `src/flavour/mod.rs` must pass. Colour is never the only carrier: cable class is also dash/solid/dotted, wear is also a bar length and a number.

### 6.2 Hardware controls (CONTROL_CONTRACT.md and Dread's mapping)

| Control | PATCH / BLOCK / BENCH | PLAY |
|---|---|---|
| D-pad | Move the selection cursor along blocks/jacks/parts; CENTER = pick up a jack (next press on another jack = cable) | Up/down choose pinned knob; left/right adjust |
| Stick | Pan canvas (PATCH/BENCH); fine-adjust selected value (BLOCK) | Hands-free: owned by ASSIGN's targets (below) |
| K1 | Page; L1+K1 steps presets; K1 click opens the browser sheet | same |
| K2 | Value of the focused control; click resets it | same |
| L1 / R1 | R1 next card/part; L1 hold = peek ENV mini-panel; **L1 + stick click = ASSIGN sheet (PLAY page only)** | same |
| Pads (16) | Notes by default; in BENCH, pad row = quick part tray (R, C, D, Q, OP, ...) | Notes, pressure = aftertouch |
| F1..F4 | F1 = undo, F2 = hold 0.5 s opens the shared preset sheet (the standard gesture), F3 = tidy/zoom, F4 = probe | Standard |
| Depth sensors | Not owned. Offered through ASSIGN: AGE sweep, TEMP sweep, filter, tune | Hand over the board "heats" or "ages" the instrument |
| Home | Always works (contract principle 6) | |

Nothing destructive on a single tap: delete a block or part asks for a second press (toast with UNDO), "replace all parts" and CHAOS 0 are in the ENV page behind a confirm.

### 6.3 ASSIGN

Follow `docs/ASSIGN.md`. PLAY is built on the play kit (`src/play_kit.rs`), so the stick, hands, mod wheel, aftertouch and pad pressure targets are chosen in the shared ASSIGN sheet; the picker lists every parameter the app exposes through `instance_params` (all block knobs, plus `Circuits: Age`, `Circuits: Temp`, `Circuits: Supply Sag`, `Circuits: Chaos`). Defaults: stick X = cutoff of the first filter, stick Y = AGE sweep in the *positive* direction only (so it never silences), left hand = TEMP, right hand = pitch. Only the PLAY page is play-kit based: PATCH, BLOCK and BENCH own the stick, so the ASSIGN chip is hidden there with the standard toast; in `src/assign_menu.rs` do **not** add Circuits to `EXCLUDED` (it is not one of the apps that owns all surfaces everywhere).

Modulation: register mod inputs as `"Circuits: <Param>"` (`modbus.register`), outputs for envelopes and LFOs inside the patch as `"Circuits: Env 1"` etc., run `tools/sync_manifests.sh` (otherwise `cargo test` fails on drift). Stable ids: ports are named by the pinned slot, not by the block, so renaming or moving a block does not break a saved routing.

### 6.4 Presets

The shared sheet (F2 hold) and `src/presets/` are the framework. The generic backend stores `label -> normalised value` only, which cannot hold a patch topology. Decision:

* **M1 to M3**: topology is chosen by one stepped parameter `Circuits: Collection` (the starter patches of 4.2, a fixed list), and the generic backend drives everything else (knobs, AGE, TEMP, SERIAL, wear overrides as `wear:<part id>` labels). That works with zero shell changes and with the standard acceptance harness (`src/presets/features.rs`).
* **M5**: a **native `PresetSource`** (as Prophet, Hydra and Tessera did, `App::presets()`) so a preset can carry an arbitrary patch (blocks, cables, pinned knobs, wear map) as JSON. Factory bank in `assets/presets/circuits.json` generated by `tools/gen_circuits.py`; user patches in `saves/presets/circuits/`. Categories: LEADS, BASS, PADS, KEYS, FX, DRONE, LAB (teaching: a deliberately worn unit), BENCH (discrete boards). Every preset carries `category`, `character` and a one-line `purpose` (e.g. "Warm-up drift in the first minute"). Starting count: 60 at M5, 120 later.
* RANDOM and MUTATE must **never** move loudness, tuning or AGE/TEMP/SERIAL (existing rule, `docs/PRESETS.md`); add a Circuits-specific "SWAP SERIAL" that redraws the unit. DRAMA is not a preset value at all: a load always leaves it OFF.

## 7. Real-time and CPU budget

Target: an 800 MHz class core at the device's audio rate (sample rate arrives in `AudioProcessor::process(buffer, channels, sample_rate)`; design at 48 kHz). The audio thread is shared with the other apps' background audio, so Circuits may use at most **35% of one core at its default patch** (about 5800 cycles per 48 kHz sample is the whole machine; ~2000 is ours). Hard rules from CLAUDE.md and `docs/ADDING_AN_APP.md`: no allocation, no `Mutex::lock`, no I/O, no unbounded loops on the audio thread; anything slow goes to `background_tick`.

### 7.1 Where cost goes and how it is capped

* **Control-rate work is where all the wear math lives.** `Part -> PartState -> Coeffs` (section 3) runs about 200 times a second per block (and on knob change), never per sample. Only noise and the 100/120 Hz ripple are per-sample, and the ripple is one shared oscillator multiplied by a per-block coefficient.
* **Per-block cost** in the platform's unit (one plain oscillator voice-sample, see `docs/SYNTH_PLATFORM.md`, measured with an ignored test `block_costs`). Budgets at 1x: CORE SAW 2.5, LADDER-4 with tanh 4 (2x oversampled: 8), VCA 0.5, ADSR 0.3, LFO 0.5, DELAY-BUCKET 6, REVERB-FDN 14 (global, not per voice). A default voice is about 25 units; the default budget is 400 units, so **8 voices at the default patch**, fewer when the patch costs more. Like Atlas, polyphony is capped with `voices_within(budget)` so an expensive patch plays fewer notes instead of glitching, and the ENV page shows a cost bar.
* **Voice model**: polyphony is a *patch property*. The voice sub-graph (KEYS to VCA out) is compiled once and cloned `N` times with its own draws (voice-to-voice variation is the point); global blocks (LFO shared, supply, FX) are compiled once. Mono/duo patches cost one voice. A voice that is silent and released is skipped (envelope below -90 dB), which is what stops cost growing with note count in practice.
* **PARTS mode**: at most 12 nonlinear devices and 32 nodes (section 5.1). Budget: the solver costs 1 to 2 Newton steps of a 12x12 dense solve per sample per island, about 600 to 1500 cycles each; 2 islands mono is within 35%, 4 islands only at 1x. The complexity bar is the sum of `n^3` over islands and is refused above the limit (the board will not "run" with a red bar, it never glitches).

### 7.2 Smoothing and update rates

Control-rate coefficients are interpolated linearly per block to avoid zippering; discrete changes (adding a cable, swapping a part) go through the compile-and-crossfade handover (new engine built on the UI thread, 10 ms crossfade, old engine retired on the UI thread). Thermal and age state evolve at 10 Hz and are written as atomics read by the audio thread. The UI never touches the engine except through that handover and atomic parameters (the `ctx` shared services described in CLAUDE.md).

### 7.3 Oversampling plan

* **Antiderivative anti-aliasing (ADAA, first order)** on `tanh`/clip stages and polyBLEP/BLAMP on oscillators at every level: no extra filtering cost.
* **2x polyphase half-band** (about 12 taps) only where the nonlinearity is hard and the input is bright: LADDER-4 at high drive, WAVEFOLD, RING, DRIVE, diode ladder. Per-block `oversample: 1|2|4` set by the QUALITY switch: ECO = 1x everywhere (and the wear model at 100 Hz), NORMAL = 2x on the listed blocks (200 Hz), **HIGH = 4x on the folder and 2x elsewhere on the listed blocks, BENCH islands at 2x (400 Hz) and is the default** (owner decision 4). On the device HIGH will often exceed the budget, so section 7.4 steps down automatically while the setting stays HIGH.
* The rest of the chain (VCA, envelopes, mixer) runs at 1x.
* Denormals: flush-to-zero on all feedback state; add a tiny noise floor (which the thermal noise already supplies).

### 7.4 Latency and glitch policy

No block may add latency beyond its polyphase delay (reported, compensated for crosstalk parity). Overload: if measured cost exceeds the budget three blocks in a row, the engine steps the effective quality down one level (HIGH to NORMAL to ECO), then sheds the quietest voice, and shows the "CPU" lamp with the level in force; it steps back up after two seconds under 70 % of the budget; it never blocks. The QUALITY setting the player chose does not change.

## 8. Milestones and acceptance criteria

All criteria are **measurements in tests** (`cargo test --release --lib circuits`); nothing is certified by ear. Each milestone ends with: clean `cargo build` (no new warnings from the milestone's code), the registry-wide audits passing (`every_installed_app_*`, `docs_audit`, `row_audit`, `defaults`, `port_audit`, `stop_audit`, `app_walk_audit`, `rt_audit`, `assign_menu`), an `AGENTS.md` log entry, and a pictures run in `progress-shots/circuits<n>-*.png`.

**The first release is M0 to M8.** BLOCKS, PARTS, the wear engine and DRAMA are all in it (owner decisions 1 and 3); the order below builds the solver headless (M5) before its editor (M6) so each step can be measured on its own. After the release: M9.

| | Milestone | State |
|---|---|---|
| M0 | Skeleton | **built** |
| M1 | Part model and wear engine, no blocks | **built** |
| M2 | Blocks core and BLOCKS engine | **built** (see below) |
| M3 | UI: PATCH, BLOCK, PLAY, ENV; presets via Collection | **built** (see below) |
| M4 | Full wear and environment | **built** (see below) |
| M5 | PARTS solver (headless) | **built**, with gaps (see below) |
| M6 | BENCH editor and wrap-as-block | **built**, with gaps (see below) |
| M7 | Presets and bank (native source, BENCH and LAB categories) | design |
| M8 | DRAMA mode and the release gate | design |
| M9 | After the release: polish, teaching, more parts | open |

**M0. Skeleton (built).** `apps/circuits/manifest.toml`, `src/apps/circuits/` registered through the normal manifest and registry, `create`, `Params` (`params.rs`), eight sine voices through the note bus, pads, MIDI keys, V/Oct and Trig jacks to the Mixer and the audio bus, a Modular-family flavour entry, an 800x480 self-drawn screen with tabs (PLAY, ENV, PARTS). ASSIGN routes through the generic menu path (the app does not read the stick, so it is not on `assign_menu::EXCLUDED`). Accept (all pass): a pad sounds and dies away on release; the processor is taken once; layout test (every zone at least 48 px and 8 px apart, on screen, no glyph under 12 px, text contrast at least 7:1); every control is on a page and reachable from the hardware keys; the audio path makes no allocator call with every control moving; patch round trip ignores unknown labels; registry audits.

**M1. Part model and wear engine (built).** `model/`: `PartSpec`, `Part`, `PartState`, the single effective-value rule, tolerance draws seeded by SERIAL, tempco, age curves, thermal nodes, rails (reservoir ripple and sag), and the exponential converter built from parts. The reference oscillators in the app use it, so AGE, TEMP, SERIAL, CHAOS, WARM-UP and QUALITY are audible as pitch, and the PARTS page lists the parts by the cents each is responsible for. Measured by `model_tests.rs` and `tests.rs` (all pass):

* **Draws.** 10 000 1 % metal-film resistors: sample sigma within 5 % of tol/2, none outside the bin, no bias; the same serial gives bit-identical parts and another serial differs. The pre-clip sigma is 0.5211, which gives a clipped sample sigma of 0.496 of the bin half-width times two (1 % under tol/2; checked against 2 million draws).
* **Tempco.** A 100 ppm/K resistor at +40 K changes by 0.4 % within 0.1 %; carbon goes the other way. Resistor noise is the Johnson figure within 3 % (1 k 4.1 nV, 100 k 40.7 nV, 1 M 128.7 nV per root Hz).
* **Electrolytic.** At wear 1: C at 70 % ± 2 %, ESR at least 3x, leakage at least 4x; at wear 0 the values are untouched. Life rate doubles per 10 K. Global AGE 1 wears an electrolytic fully and a metal film by under 0.1 %; a local `NEW` overrides AGE.
* **Exponential converter.** Uncompensated scale moves 0.33 % ± 0.02 % per kelvin (about 4 cents per octave of control). One millivolt of Vbe offset is 67 cents ± 1 (closed form), and half a kelvin across the pair gives the same through the converter. With the +3500 ppm/K resistor, +20 K costs under 10 % of the uncompensated error; the compensation is only as good as the resistor's tempco spread (cheap grade measurably worse than premium). A matched pair's offset sigma is about 3.3 cents, a 1 mV pair's about 67.
* **Parts list.** With only Q1 worn out, Q1 is blamed for about 33 cents (0.5 mV) and every other part for under 0.5 cent; the contributions add to the total error.
* **TRIM (SERVICE)** cancels the offset (under 0.01 cent) and leaves the scale error unchanged.
* **Thermal.** 10 to 90 % rise equals 2.2 tau within 2 %; stepping does not depend on step length; COLD START restarts the clock; one tau of audio time after a cold start the pair is at 63 % of its rise. Warm-up pitch walk stays inside 25 cents and finishes.
* **Rails.** A worn reservoir makes more than 1.5x the ripple of a recapped one; 60 dB regulator; 100 Hz on 50 Hz mains, 120 Hz on 60.
* **Measured pitch equals the model.** The frequency of the rendered sine, measured from zero crossings, matches the model's error within 0.6 cent on three units at AGE 0.8 and 35 C; at least one of 59 units moves by 3 cents or more between AGE 0 and 1.
* **No clock ageing.** Five minutes of play before a note changes nothing, to the bit (owner decision 2).
* **No allocation** in the model's update path or in `process` with every control moving (counting allocator).

M1 deviations from the first draft, all deliberate: leakage x6 (the 3.3 table) replaces the 2.1 formula's x5; the reference oscillators are premium grade (a matched pair on one die, 1 % apart in thermal time constant) so a new unit is in tune to a few cents; the tempco resistor is clamped against the pair, shares its steady-state rise and follows it 5 % later, and the converter is calibrated at 25 C ambient with the unit warm (a technician calibrates a warm instrument); QUALITY in M1 sets only the wear model's update rate (100 / 200 / 400 Hz). The uncompensated scale error at +20 K is -6.3 % of the interval (the octave shrinks); the same 20 K expressed as the correction needed is +6.7 %, which is the number M2's criterion below must use.

**M2. Blocks core and BLOCKS engine (1 week).** Compile (graph to arrays, topological order, delay insertion), crossfade handover, blocks: CORE SAW, CORE PULSE, SINE, NOISE, LADDER-4, SVF, VCA-OTA, VCA-LIN, ADSR, AD, LFO-TRI, MIX-OPAMP, OUT, KEYS; `block_costs` at ECO, NORMAL and HIGH. Accept:
* With AGE 0, CHAOS 0, TEMP 25: pitch error < 0.5 cent over 6 octaves for CORE SAW; ladder resonance self-oscillates between k = 3.9 and 4.1 at the nominal parts; THD of VCA at -10 dBFS < -60 dB.
* With AGE 1: pitch scale error measurable (>= 3 cents at 6 octaves for some serial), VCA bleed -60 dB or worse, ADSR top level < 98 % of the rail target, pot noise events present.
* TEMP +20 K from calibration with an uncompensated converter: the octave shrinks by 6.3 % ± 0.3 % (about 226 cents at 3 octaves of control); with the tempco resistor fitted the residual is below 10 % of that.
* Warm-up: pitch drifts monotonically by 0 to 25 cents in the first 10 minutes of simulated time, then settles to < 1 cent per minute.
* All blocks silent for 5 s at rest (no denormal CPU spike: cost on silence < 1.2x idle).
* Cost: default patch within the 25-unit voice budget at NORMAL; the HIGH cost is measured and recorded (it decides the step-down thresholds of 7.4).

**M2 status (built, measured by `blocks_tests.rs` and `blocks2_tests.rs`).** Code: `src/apps/circuits/blocks.rs` (the `BlockImpl` trait and all 14 blocks: KEYS, CORE SAW, CORE PULSE, SINE, NOISE, LADDER-4, SVF, VCA-OTA, VCA-LIN, ADSR, AD, LFO-TRI, MIX-OPAMP, OUT), `graph.rs` (patch data, normalled inputs, topological compile with a delay on feedback cables, voice cloning, `voices_within`, the `Handover` slots and the `Runner` with a 480 frame crossfade, `Graph::reseed` to draw a new unit in place), `engine.rs` (the live engine: the graph is what the app plays, the M1 reference oscillators are gone; they are the first collection). Passing criteria: CORE SAW pitch error under 0.5 cent over C2 to C8 at AGE 0, CHAOS 0, 25 C and equal to what the block reports (measured from zero crossings); ladder self-oscillation onset between k 3.9 and 4.1 (zero-delay-feedback stages, so the loop edge is 4); VCA-OTA THD under -60 dB at -10 dBFS and the worst of 39 aged units leaking -60 dB or worse (new units better than -65 dB); AGE moves C8 by 3 cents or more for some serial; wiper crackle events present when a worn pot moves (more than 20 in 200 moves, new under 5); ADSR top level under 98 % of 10 V on the slowest attack with a leaky capacitor; TEMP +20 K shrinks an uncompensated octave by 6.3 % (226 cents at 3 octaves) and the tempco resistor leaves under 10 %; warm-up moves a C7 sine by under 25 cents over 20 simulated minutes and settles under 1 cent per minute; the parts list blames only the worn part; silent voices are skipped; a graph swap crossfades without a click and returns the old graph to the UI thread; zero allocator calls with notes, knob moves and a swap (a counting allocator, 600 blocks). The second half: the pulse width follows the knob and 2 V of PWM moves it by 0.2; NOISE is about 3.5 V rms, white is white, pink has less top end, and a worn junction hisses at least 1.5 times as much; the SVF has an LP, BP and HP with the right slopes at 1 kHz; the AD has no sustain whether or not the gate is held; the LFO rate follows the square root of the supply; `reseed` equals a graph built for that serial; the overload policy (`Overload`: three slow blocks step the quality down one level, at ECO the fourth step sheds a voice, two seconds under 70 % of the budget climb one level, never above the player's setting) and the engine showing it (`q_eff`, the CPU lamp on every page); every collection compiles, has a KEYS and an OUT, and renders finite audio at AGE 0 and 1. Findings: a mutex may allocate on first lock on some platforms, so `Handover::new` locks both once.

Deviations and what is still open in M2, stated plainly. QUALITY now sets the wear model's update rate (100 / 200 / 400 Hz) and the ladder's oversampling (ECO 1x, NORMAL and HIGH 2x with a 3-tap decimator, not the 12-tap half-band of 7.3; nothing else oversamples and HIGH has no 4x stage, because only the ladder has a hard nonlinearity so far). Oscillators use polyBLEP at every level. The CPU lamp measures wall time per audio callback against 35 % of one core (`CPU_BUDGET`) on the machine it runs on: it is a real measurement but the desktop is not the 800 MHz device, so the step-down thresholds have never been tuned on hardware. `block_costs` (an ignored test) prints desktop ns per sample for every block at HIGH; it is not tabulated per quality level and not measured on the target. Sag and ripple are in the graph since M4. The OUT block has a stage gain (`Level` knob, four times the knob), because the ladder's output is physically limited to about 2.5 V and a patch needs makeup gain to reach a sane level. The acceptance line "pitch drifts monotonically in the first 10 minutes" is measured as a bounded walk, not as strictly monotonic: the pair and the tempco resistor have slightly different time constants, which makes a small transient. The CORE SAW at 25 C is not exactly zero cents at C7: the comparator's propagation delay (0.02 over its GBW) costs about 0.02 cent there, a real effect, so the M1 criterion of 0.01 cent is 0.05 cent for the graph.

**M3. UI: PATCH, BLOCK, PLAY, ENV, presets via Collection (1 to 2 weeks).** Canvas, cabling, parts list with wear bars, ENV page with AGE/TEMP/QUALITY, collections, ASSIGN on PLAY, hardware map (6.2). Accept: layout test (every zone >= 48 px, 8 px apart, on screen, no glyph < 12 px, contrast >= 7:1); every parameter of `params.rs` is reachable from a page; ASSIGN picker lists them and routes a stick axis to cutoff and moves it; preset harness (`features.rs`) passes for 24 factory presets (level 0.1..0.9, ring-out within 12 s, distinct audio distance); hardware keys drive every page in the sim; pictures `circuits-*.png` with 48 px finger circles.

**M3 status (built, measured by `tests.rs`, `preset_tests.rs` and the pictures).** Code: `ui.rs` (layout as data: `build(page)` lists every zone a page can have, `Ui::zones()` filters to the patch), `collections.rs`, `params.rs` (16 controls: the 7 of M1, `Collection`, and the eight role controls Cutoff, Resonance, Attack, Release, Shape, Detune, Rate, Depth), `engine.rs`, and the glue in `mod.rs` (`sync_patch`: a collection change or a patch edit compiles off the audio thread, hands the graph over and frees what comes back). Pages, as built:

* **PATCH.** The patch as a grid of up to 24 block boxes with its cables drawn between them (bright for patched, dim for the inputs normalled from the first KEYS). Patching is tap-then-tap, not drag: tap a block to select it, tap one of its input jacks to arm it (the jack shows what it is wired to), tap the source block to cable it in (a new cable replaces the old one on that jack; arming again and tapping the same source takes its next output); tapping an armed jack pulls the cable out. ADD (with TYPE arrows over the 14 kinds) and DELETE (which removes the block's cables and re-numbers the rest). COLL arrows pick the collection. A patch that does not compile says why in a status line instead of crashing.
* **BLOCK.** One block: its knobs as tiles (6 at most), a focus dock (value strip, - / +, COARSE/FINE, previous / next block), and its parts sorted by the error each is responsible for, with wear bars and the cents (or dB, ppm, percent) the block would gain if only that part were new.
* **PLAY.** The eight role controls, the level and the collection as tiles, 16 pads and a value strip. A role control moves the one block knob its collection pinned it to (and the other way: turning that knob on BLOCK moves the role control); an unpinned one says NOT WIRED.
* **ENV.** AGE, TEMP, WARM-UP, SERIAL, CHAOS, QUALITY, COLD START and SERVICE (TRIM), and the first oscillator's pitch error.

Hardware map (as tested in the simulator): K1 turns the page; the D-pad walks the blocks (PATCH), the knobs (BLOCK) or the controls (PLAY, ENV); K2 turns the value (PATCH: the collection) and a click resets it; L1 held makes K2 fine; R1 is COLD START and L1+R1 is SERVICE. ASSIGN is on the generic menu path (`assign_menu`), not on the play kit: PLAY does not own the stick, so every one of the 16 controls is a target and the eight role controls are exactly what a stick axis should push; a test routes stick X to Cutoff through the real generic router and checks that it moves and comes back to its value.

Passing criteria: every zone at least 48 px, 8 px apart and on screen on all four pages (checked over every possible zone: 24 blocks, 4 jacks, 6 knobs); no glyph under 12 px; text contrast at least 7:1; every parameter is on a page; touch walks the tabs, sets values, plays pads, wires, adds and deletes blocks, switches collections (the held note carries over into the new graph) and the sound follows (a closed filter in the path darkens it; a role control opens the cutoff and the brightness measurably rises); hardware keys drive every page; ASSIGN routes a stick axis to cutoff; every page paints for every block of every collection; the audio path still makes no allocator call. Factory bank: 24 presets (each of the 8 collections as a new unit, as a thirty-year-old unit and warming up in a different room) through the real `Generic` backend and the real processor: level 0.1 to 0.9, ring-out under 12 s (all die away to under 1e-3 within 3 s of release), the reference collection's measured pitch equals the model within 0.7 cent, no preset moves the loudness, and `init` names every control. A role control saved exactly at its centre default follows the collection when a preset loads (a preset cannot save a role at exactly 0.5; this is deliberate, so that presets set only what they mean to). Not built from the M3 list: the preset bar and star of the shared skeleton (the shared F2 sheet is the preset path), pan/zoom/tidy on PATCH, drag-to-cable, the live scope on BLOCK, the SCOPE and BENCH pages, and the "distinct audio distance" criterion of the shared harness is not a Circuits claim: the presets of one collection differ by tuning, not by timbre.

**M4. Full wear and environment (1 week).** Supply model (ripple, sag, crosstalk), BBD effects, remaining blocks to 36, per-part WEAR / NEW / REPLACE / REDRAW, TRIM for the VCA, drift scope, wear map. Accept: 100/120 Hz ripple spur visible at expected level (|spur - model| < 3 dB) and shrinks 20 dB with a new reservoir cap; sag: 8 notes drop output level of the bass note by 0.5 to 2 dB at AGE 1 (and < 0.2 dB at AGE 0); crosstalk -50 to -80 dB per wear, with the right spectral tilt; TRIM removes offset but not scale error; "recap" (REPLACE on electrolytics) measurably cuts hum; deterministic per serial.

M4 status, stated plainly. Built and tested (`m4_tests.rs`): the supply model (a reservoir electrolytic part with its own ESR and capacity wear, a regulator with 2 V dropout, a source resistance, the rail sagging by the mean shortfall and the ripple passing only while the raw valley is below the headroom; ripple amplitude-modulates the rail and is added as hum at OUT; load is 0.05 A idle plus 0.02 A per cost unit of sounding voices), so 8 notes cost the bass note under 0.2 dB new and 0.5 to 2 dB at AGE 1, the 100 Hz spur shrinks with a new reservoir and a REPLACE of it is a recap, and the supply is deterministic per serial. Crosstalk at OUT is a first-order high-pass (2 kHz corner) coupling the channels, -80 dB new and -50 dB worn with the 11 dB tilt from C5 to C8 measured. Per-part WEAR / NEW / REPLACE / REDRAW exist for every part of every block and for the supply reservoir, on a fifth page (WEAR) of the UI; an override survives until the patch is edited or AGE is chosen again for that part. The constants (RAW_DC_V 22.7, R_SRC 1.0, REG_PASS 0.1, LOAD_PER_COST) were tuned until the acceptance windows held, so they are fitted, not derived from a particular supply. The ripple spur is checked against the model's own prediction, never against a real unit.

M4, the rest (built later, measured by `blocks3_tests.rs` and `patch_tests.rs`). **Blocks 15 to 36** (list in 4.1), each with a test of what it is for: TWIN CORE detune and sync, SUB division and comparator jitter, RING product and carrier leak, WAVEFOLD harmonics and less aliasing at higher QUALITY (1x / 2x / 4x), OTA-2 slope and gm spread, DIODE-4 spread poles and the frequency it sings at, SALLEN Butterworth with nominal parts and Q as a capacitor ratio, PHASER-6 notches where the phases add up, VCA-EXP 10 dB per volt following 1/T, BALANCED feedthrough and its null, DRIVE three curves, SLEW RC lag, LFO-SQ, S&H droop and dielectric absorption, CV-MIX resistor ratios in cents per octave, ATTENUVERT null, QUANTISE scales, CROSSFADE, PAN. **Bucket-brigade effects**: one clocked line shared by DELAY-BBD (1024 buckets, compander, feedback), CHORUS-BBD (two lines of 512 swept in opposite directions) and FLANGE (256); delay = buckets / clock, so a long delay has a slow clock and a narrow band and images; clock bleed and noise grow with the chip's wear and charge left behind dulls it. **Pot backlash**: `Wiper` in `model/part.rs`, 0.2 % of travel new and 2.2 % worn out, on the pots of MIX-OPAMP, ADSR, AD, SLEW, ATTENUVERT and PAN (the same knob position gives two values depending on the way it was reached). **Noise as parts**: `model/noise.rs`; the VCA-OTA noise floor is the thermal noise of its input resistor over 20 kHz times the make-up gain, goes through the gain cell with the signal, follows the root of absolute temperature and is off at CHAOS 0; the bucket line's noise is its own. Only these two stages and the NOISE block carry part-based noise: the other blocks are still noiseless. **VCA TRIM**: SERVICE nulls the VCA-OTA bleed, the VCA-LIN and VCA-EXP offsets, the RING carrier and the BALANCED inputs, and leaves every gain or scale error (tested). **Wear map and drift scope** on ENV: every block as a cell that fills with the wear of its most worn part, the worst block named, the selected block's error in its own unit; the first oscillator's pitch error over the last two minutes of audio time. **Per-quality cost table** below.

Fitted or assumed in these blocks, not derived from a particular circuit: the share of an OTA's gm spread left after factory trim (0.25), the bucket loss per stage (1e-4, 20 times worse worn out), the bucket noise and clock bleed levels (-70 dB new, +12 dB and +30 dB at the end of life), the S&H FET leakage share (1 % of the bipolar bias current), the VCA-OTA make-up gain (100), the DIODE-4 resonance range (1.3 times the edge of oscillation), the wear spread between diodes (half of the mean shift either way), the input dividers of SUB (200:1) and BALANCED (100:1). Oscillator sync in TWIN CORE and the square edges of SUB and LFO-SQ are not band-limited.

Cost of every block, desktop nanoseconds per sample (best of five runs, one core of the development Mac while another program was using the machine heavily, so read them as ratios; the 800 MHz target has not been measured). "budget units" is the figure the voice budget uses (`Spec::cost`); it was set by hand and does not track these measurements (SUB, NOISE and OUT cost more than their budget says).

| Block | ECO ns | NORMAL ns | HIGH ns | budget units |
|---|---|---|---|---|
| KEYS | 0.1 | 0.1 | 0.1 | 0.1 |
| CORE SAW | 3.4 | 3.4 | 3.2 | 2.5 |
| CORE PULSE | 4.7 | 4.7 | 4.9 | 2.5 |
| TWIN CORE | 7.7 | 7.7 | 7.7 | 5 |
| SINE | 4.2 | 4.2 | 4.2 | 2 |
| SUB | 7.4 | 7.4 | 7.4 | 0.4 |
| NOISE | 16.8 | 17.2 | 17.3 | 0.8 |
| RING | 3.0 | 3.0 | 3.0 | 0.6 |
| WAVEFOLD | 3.3 | 5.2 | 8.8 | 1.5 |
| LADDER-4 | 39.4 | 81.4 | 82.4 | 4 |
| SVF | 8.9 | 8.9 | 8.9 | 1.5 |
| OTA-2 | 9.9 | 9.9 | 10.3 | 1.5 |
| DIODE-4 | 45.4 | 139.5 | 140.4 | 4 |
| SALLEN | 10.1 | 10.3 | 10.4 | 1.2 |
| PHASER-6 | 28.7 | 28.7 | 28.7 | 2 |
| VCA-OTA | 6.9 | 6.9 | 7.1 | 0.5 |
| VCA-EXP | 3.6 | 3.6 | 3.6 | 0.6 |
| VCA-LIN | 0.3 | 0.3 | 0.3 | 0.4 |
| BALANCED | 2.6 | 2.6 | 2.6 | 0.5 |
| DRIVE | 7.9 | 13.0 | 13.0 | 1 |
| ADSR | 1.8 | 1.8 | 1.8 | 0.3 |
| AD | 1.8 | 1.8 | 1.8 | 0.3 |
| SLEW | 6.2 | 5.8 | 5.8 | 0.3 |
| LFO-TRI | 2.6 | 2.6 | 2.6 | 0.5 |
| LFO-SQ | 2.7 | 2.7 | 2.7 | 0.5 |
| S&H | 4.1 | 4.1 | 4.4 | 0.3 |
| CV-MIX | 0.6 | 0.6 | 0.6 | 0.3 |
| ATTENUVERT | 0.4 | 0.4 | 0.4 | 0.2 |
| QUANTISE | 0.9 | 0.9 | 0.9 | 0.3 |
| MIX-OPAMP | 2.9 | 2.9 | 2.7 | 0.5 |
| CROSSFADE | 0.5 | 0.5 | 0.4 | 0.5 |
| PAN | 3.0 | 3.0 | 3.0 | 0.3 |
| CHORUS-BBD | 27.5 | 27.2 | 27.4 | 5 |
| DELAY-BBD | 30.3 | 30.3 | 30.4 | 6 |
| FLANGE | 27.7 | 27.7 | 26.4 | 4 |
| OUT | 8.3 | 8.3 | 8.3 | 0.2 |

The catalogue blocks 06 to 30, measured the same way on 2026-11-13 (the same Mac, again not idle; ratios only). Their budget units were set by hand; after this measurement four were corrected (CMOS-SVF 1.5 to 4: it works out six soft clips a sample; MULTI-IN12 and POLE-MIX 1.5 to 2; ENSEMBLE-3 9 to 7) and the rest left. CMOS-SVF and SPRING cost the most; the logic and control blocks cost very little.

| Block | ECO ns | NORMAL ns | HIGH ns | budget units |
|---|---|---|---|---|
| LP GATE | 13.0 | 13.1 | 12.9 | 1 |
| MULTI-IN12 | 34.8 | 34.4 | 34.7 | 2 |
| CMOS-SVF | 105.8 | 107.0 | 107.1 | 4 |
| POLE-MIX | 34.4 | 34.3 | 35.2 | 2 |
| FORMANT-3 | 17.3 | 17.0 | 16.7 | 1.5 |
| FUNC GEN | 17.9 | 17.9 | 18.7 | 0.4 |
| ENV FOLLOW | 5.2 | 5.2 | 5.1 | 0.3 |
| KICK-T | 13.5 | 13.3 | 13.6 | 0.4 |
| SNARE-2T | 11.7 | 12.5 | 12.3 | 0.6 |
| METAL-6 | 22.8 | 22.6 | 22.5 | 1.6 |
| HI-HAT | 6.5 | 6.2 | 6.2 | 0.3 |
| CLAP-4 | 10.9 | 10.7 | 10.5 | 0.5 |
| SPRING | 75.1 | 78.3 | 75.0 | 9 |
| TAPE ECHO | 18.5 | 17.8 | 18.6 | 2.5 |
| ENSEMBLE-3 | 47.5 | 49.0 | 48.4 | 7 |
| FREQ SHIFT | 20.3 | 20.1 | 20.3 | 2.5 |
| OPTO COMP | 10.6 | 10.7 | 10.4 | 0.8 |
| SEQ-8 | 2.5 | 2.5 | 2.5 | 0.2 |
| CLOCK | 3.9 | 3.9 | 3.9 | 0.2 |
| SHIFT REG | 1.8 | 1.8 | 1.8 | 0.2 |
| COMPARATOR | 7.6 | 7.7 | 7.6 | 0.2 |
| LOGIC | 0.5 | 0.5 | 0.5 | 0.1 |
| RAND VOLT | 7.6 | 7.7 | 7.6 | 0.4 |
| ACCENT | 5.3 | 5.2 | 5.2 | 0.2 |
| PROXIMITY | 5.4 | 5.4 | 5.4 | 0.2 |

**PATCH as built now** (it replaced the grid of boxes of M3; `patch_view.rs`, `patch_tests.rs`). A canvas of block cards, 104 x 80 px, six columns by three rows on screen, laid out along the signal: a block sits one column right of the furthest thing that feeds it, a block that only drives others (an envelope, an LFO) sits next to what it drives, a full column spills into the next and more columns scroll (VIEW arrows, a finger dragged across the empty canvas, or the selection). A card carries the block's name, its picture, its number, its jacks as ports on its edges (disc audio, square control voltage, ring gate), and a bar and a percentage for the wear of its most worn part. Cables are drawn curves: audio thick and solid, control voltage dashed, gate dotted, normalled connections a faint dotted hairline, a cable that closes a loop marked with a dot (the same cable the compiler delays: `graph::plan`). Under the canvas: one button per input jack of the selected block (tap it, then the block that feeds it; the jack again unplugs it; the block's own card takes the question back), ADD (a sheet of all the kinds as tiles, two pages), DELETE (asks first), VIEW, and the collection arrows with the collection's lesson and a line saying what the next tap does. Not built from the M3 list: drag-to-cable, tap-a-cable, zoom, a tidy button (the layout is always automatic), the preset bar.

**M5. PARTS solver, headless (2 weeks).** Netlist, MNA, K-method, island split, the part catalogue of 5.1 on top of the M1 `Part`, complexity bar, the offline SPICE referee (`tools/circuits_ref/`), no UI. Accept: against stored golden references, RC low-pass response within 0.1 dB, diode clipper THD within 1 dB (harmonics 2 to 5), BJT differential pair tanh transfer within 2 %, a transistor ladder reproduces within 1 dB resonance peak; solver never exceeds budget on the complexity-bar limit (measured cycles, at ECO, NORMAL and HIGH) and never diverges (1000 random boards, no NaN, bounded, no allocation); wear changes the result as in BLOCKS mode for the same circuit within 10 %.

**M5 status (built with gaps, measured by `discrete_tests.rs`).** Code: `discrete.rs`. Every node voltage is an unknown; the linear parts (resistors, pot halves, the capacitors' companion conductances, the sources behind their source resistances, the linear half of the op-amp model) make one matrix that is inverted when the board is compiled and again at control rate only when a value has moved; the nonlinear devices are reduced to their controlling voltages `u = z + K f(u)` and solved by Newton's method warm-started from the last sample, at most 12 steps, with junction limiting (also on a zener's reverse knee), the steps halved after six, and a rule for a sample that does not settle (the unfinished step is kept as the next start unless it asks for more than 10 A, in which case the devices keep the voltages they had). Capacitors use the trapezoidal rule, the op-amp's compensation capacitor backward Euler. Parts: resistor, pot (three pins), film, ceramic (capacitance falls with the voltage across it, re-read at control rate) and electrolytic capacitors (ESR in series on a node of its own, leakage across), silicon, Schottky, germanium, LED and zener diodes, NPN and PNP transistors (Ebers-Moll, with the part's Is, beta and Vbe offset), an n-channel JFET, an OTA with an optional bias input and an output that cannot pass the rails, an op-amp and a comparator (one gain stage running out of current into a compensation capacitor, a 50 ohm output, rails that follow the supply), an analogue switch, and a probe. Fixed nodes: ground, the two rails (behind 1 ohm, rising over 5 ms at power-up), IN A, IN B and GATE (behind 100 ohms). Every part is the M1 `Part` (a new JFET kind was added), so AGE, TEMP, SERIAL, CHAOS and a part's own wear change a board exactly as they change a block.

Passing: an RC low-pass within 0.1 dB of the formula from 50 Hz to twice its corner; a lopsided diode clipper with a capacitor has harmonics 1 to 5 within 1 dB of an independent reference; a long-tailed pair is a tanh within 2 % of full swing and an unmatched pair is off balance by its own millivolts; an inverting op-amp stage has the gain of its resistors within 1 % and stops at rails that come in with a sagging supply; a Sallen-Key low-pass with Q 2 built from parts peaks within 1 dB of its formula; an OTA cell's gain follows its bias and is more than 60 dB down when shut; a board with 12 nonlinear devices runs with Newton settling on at least 99 % of samples and a 13th is refused with the reason in words; 1000 random boards (899 of them could run) never gave a non-finite or unbounded sample and the solver made no allocator call; a worn electrolytic shortens an RC lag on the bench by the same 30 % as in the SLEW block (within 10 %); a wrapped board gives the same samples as the bench board.

Gaps, stated plainly. **The references are not SPICE**: they are formulas and, for the clipper, a Runge-Kutta integrator written in the test with the same diode law; `tools/circuits_ref/` and the golden CSVs do not exist. **The transistor-ladder resonance criterion is not met or attempted**; the Sallen-Key peak stands in for "a resonant filter built from parts". **No island splitting**: a board is one system. **No budget**: at the limit (12 diodes, 17 unknowns) one sample costs about 3.3 microseconds at ECO and NORMAL and 6.1 at HIGH on the development Mac (HIGH runs the board twice per sample; ECO and NORMAL are the same for a board); a typical small board costs 0.5 to 1.2 microseconds. That is far more than the 600 to 1500 cycles of 7.1 would allow on an 800 MHz core, where nothing has been measured; a wrapped board is charged 12 budget units, a guess. **Random boards do not always settle**: on boards that are sensible circuits Newton settled on every sample of every test, but on the random boards (mostly nonsense: floating nodes, chips fed back on themselves) 13.5 % of samples did not settle in 12 steps (about 1 % on boards of passive parts, diodes and transistors, 4 to 10 % on boards with op-amps, comparators or OTAs); those samples are bounded but wrong. **Missing device physics**: no Early effect and no base resistance in the transistors, no gate current in the JFET, no hysteresis in the comparator beyond what its feedback gives, no DC operating-point solve (a board powers up from zero). Op-amp dynamics above the sample rate are not resolved (a 4 MHz op-amp is simply fast), so slew limiting is only visible on steps of volts per sample. Constants chosen, not derived: 30 pF and 3 pF compensation, 50 ohm output, a 100 ohm rail clamp with a 50 mV knee, the source resistances, the soft start, the JFET's Idss and pinch-off spread, a 100 megohm path from every node to ground.

Cost of the solver, desktop nanoseconds per sample (same caveats as the block table): RC LOWPASS 48 / 47 / 84 (ECO / NORMAL / HIGH), CLIPPER 679 / 666 / 948, TAIL PAIR 773 / 780 / 1147, OP GAIN 561 / 542 / 1126, OTA VCA 1180 / 1201 / 2043, FULL (12 diodes) 3298 / 3347 / 6058.

**M6. BENCH editor and wrap-as-block (1 to 2 weeks).** The BENCH page (5.4): tray, grid board, wires, probes, SCOPE / METER, plain-word errors, zoom, wrap a board as a custom block with chosen jacks. Accept: layout test for BENCH (zones, glyphs, contrast); every part and every probe is reachable from the hardware keys; 1000 random edit sequences never panic and leave a valid board; the complexity bar refuses an over-limit board with a message and the board never runs; a wrapped board plays in BLOCKS mode and wears like the unwrapped board (within 10 %); pictures with finger circles.

**M6 status (built with gaps, measured by `bench_tests.rs`).** Code: `bench.rs`, the sixth page (BENCH). A board is edited as a drawn schematic (below) or as a list of parts, four rows on screen: each row is a part with its picture, label (R1, C2, Q3, U1 ...), value, the node every pin is on and its own wear. One field of the selected part is in focus (a pin's node, the value, a pot's position): FIELD steps to the next, - / + change it; one node past the highest in use is always reachable, which is how a new node is made. ADD opens a tray of the 18 kinds of part (a new part arrives with its first pin on a new node), DELETE asks first, BOARD < > loads the six starter boards (RC LOWPASS, CLIPPER, TAIL PAIR, OP GAIN, OTA VCA, BARE BOARD), the WEAR field gives the selected part a wear of its own for the bench, TEST SIGNAL picks what the bench feeds IN A (220 Hz, 2 kHz, a 110 Hz square, a gate step). The panel on the right runs the board on the UI thread against that signal and shows the first probe on a scope (10 ms), its peak, and the voltage across the selected part. One line says what is wrong in plain words (empty, no ground, floating node, both ends on one node, supply shorted, no probe, too many parts, more than 12 devices that bend, no solution) or that the board runs, with a bar for how full it is. WRAP turns the board into a BOARD block of the patch (it replaces the patch's BOARD block if there is one): three inputs (IN A, IN B, GATE), two outputs (the first two probes), four knobs (the board's first four pots), its parts on the WEAR page under their own labels, 12 budget units. A board that cannot run is not wrapped and the compiler refuses a patch that carries one, in the same words. Hardware: the D-pad walks the parts, K2 changes the field in focus, a K2 click steps to the next field.

Passing: every zone at least 48 px, 8 px apart, on screen and clear of the instrument panel; every word fits where it is drawn at 16 px; an RC low-pass is built from a bare board by touch alone, runs on the bench (the scope shows it, a brighter test signal comes through lower), is wrapped, wired by touch between the reference voice's oscillator and VCA and is in the sound, and a hundred times more capacitance on the bench and a second WRAP nearly removes the note; the hardware keys reach every part, both probes and every field; DELETE asks first; a board over the limit shows the reason, does not run on the bench and is not wrapped; 1000 random sequences of 40 taps never panicked and left a valid board each time (and the patches with boards wrapped on the way rendered finite audio).

**The schematic (`schem.rs`, added after the first M6).** BENCH opens on a drawing of the board, laid out from the netlist every time it changes (nothing is placed by hand and nothing is stored): every signal node is a vertical bus, in the order the signal reaches it from the inputs, left to right; V+ is a rail along the top and ground a rail along the bottom; a two-pin part between a node and a rail stands upright on that node's bus (to V+ above, to ground below), a probe is a numbered flag on its node, and every other part gets a lane of its own between the buses it joins, with pins that go to a rail ending in a small flag. Parts are drawn as symbols (resistor, pot, the three capacitors, five diodes, NPN, PNP, JFET, OTA, op-amp, comparator, switch) in a 48 px box that is the touch target. A tap selects a part (the same selection as the list and the panel), a drag pans, the D-pad brings the selected part into the window, arrowheads on the window's edges say where the sheet goes on, and each symbol is tinted from teal to amber by its wear (its bench wear, or AGE). LIST / DRAWN switches to the rows and back. A board opens in FIT: the whole sheet scaled into the window (never above life size), and FIT brings that back; ZOOM - / + step through 35, 50, 75, 100 and 150 % (a step at or under FIT is FIT), with the scale written in the window's corner. Under 75 % the names and node labels are left out (they are 16 px type and are never drawn smaller) except the selected part's; the panel on the right always names the selected part. A tap takes the nearest symbol within 24 px, so a small symbol is still a 48 px target. Everything is clipped to the window, and `bench_tests.rs` checks that every starter board is wholly in the window in FIT, that nothing is drawn on the window's edge or outside it at any zoom, and that every part can be tapped where it is drawn. The layout is data and `bench_tests.rs` checks it on the starters, a board with one of every part, a full board and 300 random boards: one symbol per part, no two closer than 8 px, all on the sheet and between the rails, every pin joined to its node's bus or rail by wires of that node, wires only level or upright, no wire along a wire of another node or through a symbol, names at 16 px and clear of the symbols. Not checked and not promised: that wires of different nodes never cross (they do, with a dot only on a real join), and that the picture is the neatest one possible. Parts cannot be moved by hand, and ZOOM and FIT are touch only.

**Keys and names.** On BENCH, R1 opens the parts tray (D-pad picks, R1 or a K2 click adds), L1+R1 wraps the board (COLD START and SERVICE are on the other pages), a K1 click is DELETE (it asks, a second click deletes), K2 changes the field in focus, a K2 click is the next field, and L1 with a K2 click is NAME. NAME (also a button) turns the field into the board's name, ten characters from A-Z, 0-9, space and dash: - / + change the letter, FIELD steps along. A wrapped block's card carries that name. A part's own wear is now its last field (WEAR AGE, or a percentage) instead of two buttons.

Gaps, stated plainly. **No METER mode and no probe placement by tap**: the scope shows the first probe only and the meter is the one "across it" figure. **The pad row is not a parts tray**; the starter boards, the test signal and LIST / DRAWN are touch only. A wrapped block's jacks are fixed by which fixed nodes and probes the board uses, not picked. **WEAR on the bench stays on the bench**: a wrapped board wears by AGE and on the WEAR page like any block (its first eight parts). The bench board is not saved: it is lost when the app closes, and a collection change replaces the patch and the wrapped block with it (M7 is where patches and boards get saved). The BLOCK page's error column is empty for a BOARD block (a board has no single error figure).

**Catalogue blocks (`blocks4.rs` to `blocks8.rs`, measured by `blocks4_tests.rs` to `blocks8_tests.rs`).** A catalogue of 68 further blocks, researched from 1960s-to-present analog designs, has a "build first" set of 30. All 30 are built, in its order, each with the catalogue's acceptance test as a passing test (where the catalogue's figure could not be met honestly the test says what was measured instead, and the list under the table repeats it). Every figure is a measurement of the model on a desktop: none of these blocks has been heard by ear or run on the device.

| # | Block | What it is | Acceptance test (measured on the model) |
|---|---|---|---|
| 01 | TRI CORE | integrator and two-threshold comparator; TRI, SINE (differential-pair shaper), SQR; LIN FM stalls at zero, SYNC restarts | 440 Hz, nominal parts: sine THD under 1.5 % (1.36 % is the shaper's best); thresholds 5 % apart: 2nd harmonic above -40 dB |
| 02 | DCO RAMP | ramp capacitor reset by a clock; SAW, PULSE, SUB | pitch within 0.1 cent over 60 s at 60 C and at -10 and 25 C; with 5 % parts the saw's level stays inside +-1 dB over 5 octaves and steps from note to note |
| 03 | THRU-ZERO | triangle core that runs backwards when the current sum is negative | carrier 200 Hz, modulator 200 Hz, index 4: over 99.5 % of the power is on multiples of 200 Hz and under half would be 2 cents away; carrier 2 kHz: sideband pairs level within 1 dB with BIAS at zero, not with it moved |
| 04 | DIVIDEDOWN | one master, twelve whole-number dividers, flip-flops below | C3 and C4 of two voices: under 0.002 Hz from exactly 2:1; the scale's errors equal the divider table (each under 3 cents) whatever the master does; un-keyed notes at -60 dB +-6 dB |
| 05 | SUBHARM | four counters on a master, each a saw | master 1200 Hz, divisors 2 / 3 / 4 / 6: 600 / 400 / 300 / 200 Hz within 0.01 Hz |
| 06 | LP GATE | a lamp and a light cell: one control opens loudness and brightness; GATE / LOWPASS / BOTH | a 1 ms strike: -20 dB after 60 to 300 ms for 12 units new, old, cold and warm (they differ by over 60 ms); ten strikes at 20 Hz leave it over 3 dB more open than one |
| 07 | MULTI-IN12 | two-pole diode-tuned loop with a low, a band and a high input | LP IN falls 12 dB/oct within 1 dB; a nominal unit sings from RES 0.80 (within 0.02), three aged units within 0.1; control feedthrough -40 dB within 1 dB with matched strings, over 3 dB worse with mismatched ones |
| 08 | CMOS-SVF | two-integrator loop whose amplifiers are logic inverters; LP, BP, HP | with DRIVE full up: 100 mV in under 2 % THD, 2 V in over 15 %; a supply 10 % lower moves the resonance peak by over 2 dB |
| 09 | POLE-MIX | four one-pole stages and a resistor network: LP24/18/12/6, BP12, HP12, HP24, NOTCH | LP24 falls 24 dB/oct within 1.5 dB; notch over 30 dB deep with 0.1 % resistors; with 5 % resistors 20 to 29 dB (the catalogue's "under 18 dB" is not reached, see below) |
| 10 | FORMANT-3 | three resonant cells tuned from a vowel table, after a clipping stage | AH: peaks within 5 % of 700 / 1100 / 2500 Hz; Q knob: 3 dB bandwidths of a half, a quarter and an eighth of an octave within 20 % |
| 11 | FUNC GEN | a capacitor charged and discharged by two currents: envelope, LFO, slew, divider | rise 10 ms and 10 s within 3 %; cycles over 1 kHz with 5 V on RISE and FALL; a 30 s rise reaches the top with a new capacitor and stalls under 9 V with a worn-out one |
| 12 | ENV FOLLOW | rectifier, lag, peak-hold capacitor, comparator | 100 Hz sine, release 50 ms: ripple under 10 %; a tone switched on reaches 90 % within 20 % of the set attack at three settings |
| 13 | KICK-T | bridged-T resonator pinged by a pulse, tuned higher while the pulse lasts | settles between 50 and 60 Hz; -60 dB after under 80 ms to over 800 ms across DECAY; the first half-cycle is at least 1.2 times the settled pitch |
| 14 | SNARE-2T | two bridged-T resonators and a burst of high-passed noise | two peaks within 10 % of 180 and 330 Hz; the energy above 1 kHz spans over 20 dB across SNAPPY |
| 15 | METAL-6 | six square oscillators at unrelated pitches, two band-pass filters | the six are between 200 Hz and 1.2 kHz and no two are within 2 % of a ratio of whole numbers up to 6; the two filters' centres are within 10 % of 3.5 and 7 kHz for 8 units |
| 16 | HI-HAT | two envelope capacitors, a transistor gate, a high-pass; the closed trigger empties the open capacitor | closed -40 dB after 60 to 100 ms, open after 500 to 900 ms; the open envelope falls over 30 dB in the 20 ms after a closed trigger |
| 17 | CLAP-4 | four noise bursts and a tail through a 1 kHz band-pass | exactly 4 bursts, 8 to 14 ms apart at the default; band-pass centred between 900 and 1100 Hz |
| 18 | SPRING | two springs of unequal length: delays whose high notes travel slower, so every echo is a chirp | first arrivals 25 to 45 ms after the input and over 3 ms apart; within an echo the wave gets faster (over 1.5 times the zero crossings later on); RT60 between 1.5 and 3 s at the default |
| 19 | TAPE ECHO | a tape loop: delay is distance over speed, every pass dulls and saturates | first echo at 60 and 600 ms; one pass loses 2 to 6 dB at 5 kHz against 500 Hz; wow 0.1 % at 0.5 Hz to 1 % at 2 Hz; worn tape: ten or more dropouts of over 6 dB in 19 s at uneven intervals, new tape none |
| 20 | ENSEMBLE-3 | three bucket lines swept by a slow and a fast oscillator, a third of a turn apart | a sine comes out as lines 0.6 Hz apart and again round 6 Hz either side, nothing between them; a saw never dips more than 3 dB over a slow cycle (a single sine does, see below); clock residue under -60 dB |
| 21 | FREQ SHIFT | two all-pass chains a quarter turn apart, a two-phase oscillator, two multipliers | 1 kHz in, +100 Hz: 1100 Hz at full level; 900 Hz under -40 dB for eight units with 1 % capacitors as drawn (under -36 dB with all eight at the ends of the bin), under -20 dB with 5 % ones |
| 22 | OPTO COMP | lamp and cell: slow levelling with a two-stage release | 10 dB over the threshold: 6 to 8 dB of reduction; half recovered in under 100 ms, all in 1 to 5 s after 10 s of compression and in under half that after 0.2 s |
| 23 | SEQ-8 | a counter steps through eight voltages (four pots read twice) | every step repeats within 1 mV over 20 rounds, nominal and a real new unit; with worn pots the spread is 3 to 80 mV |
| 24 | CLOCK | a capacitor, a pot and a comparator; swing; X2 and /4 | 120 BPM within 0.3 % at 20, 25 and 30 C; period jitter under 0.1 % rms; swing 50, 62.5 and 75 % within 0.2 % |
| 25 | SHIFT REG | three sample-and-holds in a row | stage N is the input N clocks ago within 2 mV at a 10 Hz clock; DROOP at half: 50 mV/s within 5 % at a 0.2 Hz clock |
| 26 | COMPARATOR | A against B plus a threshold, with hysteresis and a window | trips within 5 mV for 10 units new, cold and warm; a noisy slow ramp: more than 5 edges with no hysteresis, exactly 1 with 50 mV |
| 27 | LOGIC | AND, OR, XOR of two inputs read by a logic chip | truth table exact under 1 V and over 3 V for 8 old units, every threshold, full and sagging supply; XOR of 440 and 550 Hz squares: the 110 and 990 Hz lines within 1 dB of the ideal |
| 28 | RAND VOLT | noise source, sample-and-hold, slow filter | 10 000 steps: every 1 V bin from -5 to +5 V within 10 % of its share; CORRELATION full up: lag-1 autocorrelation between 0.8 and 0.95 |
| 29 | ACCENT | a capacitor topped up through a diode on accented notes | three accents 125 ms apart: the second at least 1.15 and the third at least 1.25 times the first, for the nominal unit and 10 new ones; one accent after 2 s of rest within 5 % of the first |
| 30 | PROXIMITY | two hand distances as two voltages with an antenna's curve, drift, smoothing and a NEAR gate | 5 / 15 / 30 cm: falling voltage, five visits each within 2 % of full scale at SMOOTH 50 % with the modelled sensor noise; half of a jump is followed within 15 ms |

Where a block differs from its catalogue entry, plainly. Names are cut to the 10 characters a card holds (DIVIDEDOWN, SUBHARM), and SQUARE is SQR on a jack. DIVIDEDOWN has no polyphonic bus (the app has none): every voice has its own copy with the same master parts, so the keyboard drifts as one and octaves never beat; its jacks are KEY, VIBRATO, NOTE and OCTS (the note with the octave under and over it), and a key between two notes plays the nearer one. SUBHARM has three outputs (MIX, DIV A, DIV B; a block has at most three), so dividers C and D are heard in the mix only. Assumed or fitted, not derived: the leak level of DIVIDEDOWN (-60 dB new, 5 dB more worn out) and that it is the same for every note; the quarter of the ramp a worn-out reset transistor leaves in DCO RAMP and its one-pole dulling; the sign pattern of the DCO's ladder errors; the bias sensitivity of THRU-ZERO (1 V of offset drift for the whole carrier) and 2 % from a worn trimmer and mirror; a worn shape trimmer halving the sine shaper's drive; the rate at which a worn SUBHARM comparator miscounts (none under 4 kHz); SUBHARM's saw levels following their capacitors only. The oscillators here are tuned at the factory (tolerance trimmed out, drift and wear left in) and have no SERVICE trim of their own yet; TRI CORE and THRU-ZERO use a tempco resistor for their scale, not the two-transistor converter of the CORE blocks. ENSEMBLE, WEST COAST, SEQUENCE and HAND WAVE use DIVIDEDOWN, TRI CORE and DCO RAMP. The twelve first-tier blocks that were in no collection (THRU-ZERO, SUBHARM, MULTI-IN12, CMOS-SVF, POLE-MIX, ENV FOLLOW, FREQ SHIFT, OPTO COMP, SHIFT REG, COMPARATOR, LOGIC and RAND VOLT) are now in the second-tier collections below.

Blocks 06 to 30, where each differs from its catalogue entry or rests on an assumption, plainly.

* **All of them.** A block has at most 4 inputs, 3 outputs, 6 knobs and 8 parts, names of 10 characters, input jack names of 7 and output jack names of 5, and there is no polyphonic bus: every difference of jacks below comes from that. The lamp, the light cell, the springs, the tape, its roller and its motor are not kinds of the part model: each borrows the tolerance bin and the wear rate of an electrical kind (a diode, a carbon resistor, a pot, an electrolytic). That is an assumption. The part model has no dial for supply noise, so "noisy supply" is read off the rail's sag.
* **One for the whole patch, not one per voice:** the five drum voices, SPRING, TAPE ECHO, ENSEMBLE-3, FREQ SHIFT, OPTO COMP, SEQ-8, CLOCK, SHIFT REG, LOGIC, RAND VOLT and PROXIMITY. They run with no key held. Voice blocks (oscillators, filters, COMPARATOR, ACCENT, FUNC GEN, ENV FOLLOW, LP GATE) still only run while their voice sounds, so a sequenced voice needs a held key. A gate from KEYS into a whole-patch block is the sum of the held keys' gates; a second key on a held one counts as a new trigger.
* **LP GATE.** STRIKE is not normalled to the key's gate (a held gate would hold it open). Cell fall 70 ms at 25 C, 1 % per kelvin slower in the cold, 15 % of its conductance on slow traps with 0.4 s: assumed.
* **MULTI-IN12** (name cut). CUTOFF is a fixed volt per octave. The feedthrough is modelled as the control voltage AC-coupled (5 ms) into the output; how much worse it gets with mismatch (half again per percent) is assumed.
* **CMOS-SVF.** The catalogue's volts are an inverter's, and a 5 V oscillator would always be fuzz, so DRIVE runs from a sixteenth to one and the test is at one. The inverter's clean swing (0.8 V), the damping its finite gain adds (0.12) and its fourth-power fall with the supply are assumed; the catalogue marks this block's source as unverified.
* **POLE-MIX.** The catalogue asks for a notch under 18 dB deep with 5 % mix resistors. Two resistors 5 % out move the notch and fill it to about 26 dB (worked out by hand, 28 dB measured): they cannot fill it to 18, so the test says 20 to 29. The four stages are two matched pairs. KEY TRACK has its own input, normalled to the pitch.
* **FORMANT-3.** No F3 input (four inputs: IN, F1, F2, MORPH). The other four vowels are textbook averages. The bandwidth is measured with SPREAD full up, where the third cell stands alone.
* **FUNC GEN.** END is high from the top of the rise until the fall is over, not a pulse at the end. The knobs stop at 10 ms, so cycling past 1 kHz needs voltage on RISE and FALL (50 Hz without). CURVE changes the time by up to a fifth. Hold time of a worn-out capacitor (20 s) and 0.4 % per kelvin: assumed.
* **ENV FOLLOW.** ATTACK is the time to 90 %. Dead zone 50 mV at 25 C growing 3 % per kelvin of cold: assumed.
* **KICK-T, SNARE-2T, CLAP-4.** ACCENT runs from a quarter (0 V) to full (10 V). The kick's onset sweep (0.8 of the pitch, 10 ms) is assumed. With DECAY full up and a feedback resistor at the top of its bin the kick never stops (tested), as the catalogue says. CLAP-4's NOISE jack has the voice's own noise normalled to it; the test patches a tone there so the four bursts can be counted.
* **METAL-6.** The six pitches were chosen by a search for a set with no near whole-number ratios (up to 6, at least 2.5 % away); they are not taken from any machine. The catalogue itself marks the six-oscillator count as unverified. The band-pass centres are checked on the filters' parts, and at the outputs only that HIGH sits higher than LOW.
* **HI-HAT.** The catalogue's "drops over 30 dB within 20 ms" cannot hold at the output, because the closed trigger also plays the closed hat. What is tested: the open envelope falls over 30 dB in 20 ms, and 150 ms later the output is over 30 dB under an unchoked open hat. Bleed -66 dB new, 20 dB worse worn out: assumed.
* **SPRING.** No SHAKE input (no motion sensor is confirmed). Two springs, 33 and 41 ms within 4 %; the dispersion is 20 all-pass sections fitted so an echo spreads over a few milliseconds below 4.5 kHz, not measured on a spring. The catalogue marks its own delay figures as unverified.
* **TAPE ECHO.** Outputs OUT (input and echoes) and ECHO. One WOW knob sets depth and rate together. No head bump. Flutter, dropout rate, depth and length, the motor's 0.25 s: assumed.
* **ENSEMBLE-3.** The catalogue's "no dip over 3 dB" does not hold for a single sine: two swept copies of one frequency pass through opposite phase (11.6 dB measured on the left output). It holds for a saw (2.2 dB at worst), which is what is tested, with the sine's dip asserted too. The rates (0.6 and 6 Hz) are the catalogue's unverified ones.
* **FREQ SHIFT.** The quarter-turn network is two chains of four second-order all-pass sections with a published coefficient set, run at the sample rate, not a model of six analog poles; a capacitor's error moves one section's coefficient. There are no multiplier balance parts, so the carrier does not leak (under -60 dB).
* **OPTO COMP.** The reduction is worked out in decibels from the level and the cell's two stages follow it; it is not a model of the cell as a divider. SIDE is normalled to IN. GR is half a volt per decibel.
* **SEQ-8.** Six knobs, so the eight steps are four pots read twice: steps 5 to 8 are steps 1 to 4 moved by ROW 2. This is a limit, not a fixed fault: a block has six knobs (`MAXK`), so eight separate step pots do not fit, and the wiper jump and wear of a pot are counted once per pot, not once per step. A real two-bank sequencer does the same with a switch. No GLIDE (use SLEW). Outputs CV, GATE and STEP1. The first clock after a reset moves to step 2.
* **CLOCK.** It runs while RUN is high (normalled to the key's gate) and starts on the beat. X2 halves each (swung) beat. Jitter 0.03 % new: assumed.
* **SHIFT REG.** Three stages (three outputs), no STAGES knob.
* **COMPARATOR, LOGIC.** COMPARATOR has a third knob, WINDOW. LOGIC's outputs are AND, OR and XOR; there is no NOT A jack and no MODE: INVERT turns them into NAND, NOR and XNOR, and XNOR with nothing in B is NOT A. The XOR of two squares also has a line at 550 Hz: it is the ideal product's own.
* **RAND VOLT.** Outputs FLUX (the smooth one), STEP and PULSE. The target distribution is even over +-5 V times SPREAD. Its own clock keeps quiet for 2 s after an edge on CLOCK.
* **ACCENT.** One accent adds 35 % of what is missing to three accents' worth; the catalogue marks the block as unverified. An aged capacitor stacks less (tested).
* **PROXIMITY.** The block does not read the depth sensors. Its HAND A and HAND B knobs are the hands; a patch points two role controls at them (HAND WAVE: Detune and Depth) and the ASSIGN sheet routes HAND L and HAND R there. Outputs A, B and NEAR; no VELOCITY. A full scale of 50 cm, the sensor's noise and the antenna curve are assumed, and the 15 ms is the block's own lag only: the sensor and the app's tick are not in it.

The preset bank has three presets (New, Aged, Warm) for each of the ten collections of the second tier, 81 in all. The Collection control now has 27 positions, so its stored positions were rewritten; a state saved before this with a collection other than the first opens on a different collection.

**Second-tier catalogue blocks (`blocks9.rs` to `blocks13.rs`, measured by `blocks9_tests.rs` to `blocks13_tests.rs`).** Of the catalogue's second tier (31 to 68), 35 are built, each with the catalogue's acceptance test as a passing test; where its figure could not be met honestly the test asserts what was measured and the list under the table says so. KEYER (45), FOOTAGES (46) and ARPEGGIO (68) are not built: each needs a polyphonic bus (a note per key held), which the app does not have, and a block that fakes it would be a lie. Every number is a measurement of the model on a desktop: none of these blocks has been heard by ear or run on the device.

| No. | Block | What the test asserts |
|---|---|---|
| 31 | NOISE-LFSR | 18 stages at 80 kHz repeat every 3.2 to 3.3 s; flat to 10 kHz |
| 32 | CHAOS REG | CHAOS 0 holds two tones; full CHAOS visits eight levels within 5 s; a 0.5 % change in a resistor changes the pattern |
| 33 | PHASE LOCK | follows 100 to 2000 Hz within 50 ms; x3 gives 3f within 0.5 %; a slow loop glides; gives up at the ends |
| 34 | KICK-VCO | the pitch falls from over 3x to 1x in 30 to 120 ms; the body's THD is 3 to 10 % |
| 35 | TOM-T | tunes 80 to 400 Hz; droops 3 to 8 % over the decay |
| 36 | COWBELL-2 | two fundamentals near 540 and 800 Hz; a fast (under 20 ms) and a slow (over 150 ms) segment |
| 37 | SWEEP DRUM | the sweep spans plus and minus three octaves; the decay runs 20 ms to 2 s |
| 38 | GRIT-12 | hard mode self-oscillates as a square (3rd harmonic near -9.5 dB), soft mode rounder; the cutoff drifts with the room |
| 39 | FIXED BANK | centres within 5 % of the table; adjacent crossovers between -3 and -6 dB |
| 40 | VOCODER-10 | carrier bleed under -50 dB with a silent modulator; a tone at a band's centre opens that band |
| 41 | RES EQ | plus and minus 12 dB at a band; with feedback up and nothing in, a band sings |
| 42 | LADDER-HP | 24 dB an octave; the cutoff voltage leaks into the signal at -40 dB |
| 43 | HPF-RES | 12 dB an octave; the resonance is held at the diodes' level, which moves with the room |
| 44 | TWIN PEAK | the halves cancel when alike; a few percent of gain or pitch spoils it |
| 47 | ANIMATOR | the pitch stays; four voices put sidebands round every harmonic |
| 48 | RECTIFIER | FULL has the fundamental over 30 dB down and the second harmonic on top; a cold diode has a wider dead zone |
| 49 | SINE SHAPE | a triangle at the best drive gives under 1 % THD |
| 50 | FUZZ-GE | the bias moves half a volt or more over 20 K; at the wrong bias small signals are gated |
| 51 | TRIODE | second over third by 10 dB at moderate drive; an aged bypass capacitor lifts the low shelf |
| 52 | IRON | more distortion at 40 Hz than at 1 kHz; LOAD damps the top |
| 53 | MIX-DISCR | clean at low level; three loud saws intermodulate above -20 dB |
| 54 | SWING VCA | over 5 % THD at mid gain; the envelope's DC is over 20 % of the signal's peak |
| 55 | FET LIMIT | attack under a millisecond; at 20:1 a 20 dB rise in gives under 2 dB out |
| 56 | VIBE-4 | the sweep's rise and fall differ by over 30 %; four notches, unevenly spaced; an old lamp is dimmer and rises slower |
| 57 | ROTARY | the horn ramps in about a second and the drum in about four and a half; the fast horn turns at 6 to 7 Hz; an old belt tops out lower |
| 58 | SPREAD | L plus R equals the input; the sides' correlation falls from 1 to under 0.3 across WIDTH |
| 59 | TRAPEZOID | the cycle is the sum of the segments within 5 %; at the manual end of OFF it waits for a trigger; old capacitors leak on long times |
| 60 | QUADRATURE | 90 degrees within 2; THD under 1 %; levels within 0.3 dB; one volt an octave |
| 61 | GATE DELAY | 1 ms to 5 s; repeats within 1 %; warm parts move the delay by milliseconds |
| 62 | CLOCK DIV | exact integer ratios from 1 Hz to 10 kHz in all four sets; RESET puts the counters back |
| 63 | SEQ SWITCH | forward, back and ping-pong order; crosstalk under -60 dB at 1 kHz; clicks under 5 mV |
| 64 | MIN-MAX | MAX and MIN within 10 mV when the inputs differ by over 100 mV; the error near the crossing grows with the heat |
| 65 | RIBBON | position within 2 %; the held voltage droops at the set leak; a worn track has errors and a dead spot |
| 66 | PRESSURE | monotonic; 10 to 90 % rise in under 20 ms; hysteresis under 5 %; a worn pad needs a harder press |
| 67 | TOUCHPLATE | each pitch within a millivolt; the gate threshold falls as SENS rises; humidity wanders the area slowly |

Where a block differs from its catalogue entry, plainly.

* **Jacks and names.** A block has at most four inputs, three outputs and six knobs, and a name of 10 characters. CLOCK DIV has three outputs, not five: the divisors are a set picked by MODE (binary 2, 4, 8, or odd 3, 5, 7) and RANGE (the same shifted up: 4, 8, 16 or 5, 7, 9). SEQ SWITCH is the catalogue's reverse form (one input to one of three outputs): four inputs, a clock and a reset do not fit. QUADRATURE has SIN, COS and INV (minus the sine); the 270 degree output is minus the cosine and is not there. TOUCH PLATE is TOUCHPLATE and has two plates, because every plate is a TOUCH knob and a TUNE knob in the six a block has. VIBE-4 has a LAMP output (the lamp's brightness, as a control voltage) besides OUT. MIX-DISCRETE is MIX-DISCR.
* **Sensors.** RIBBON, PRESSURE and TOUCHPLATE read no touch surface, as PROXIMITY reads no depth sensor: their POSITION, TOUCH, FORCE and TOUCH 1 and 2 knobs are the finger, and a patch can point role controls at them for the ASSIGN sheet. Their sensors' behaviour (the ribbon's dead spot and jump, the pad's sensitivity loss, skin and humidity) is modelled; the surfaces are not.
* **VIBE-4.** Four first-order stages give one notch, so each stage is second-order (four notches, as the test counts). The rise and fall are measured at a lamp rate of 2 Hz (at 1 Hz they differ by 24 %, under the catalogue's 30 %), and an old lamp's rise is 3 % slower, not much: its main change is that it is 16 % dimmer.
* **ROTARY.** SPEED is a knob plus a tenth of the SPEED input's volts per volt, so a gate (10 V) is fast and a CV is anywhere between. The ramps are 90 % at 1.1 s (horn) and 4.3 s (drum), the speeds 0.8 to 6.7 Hz and 0.65 to 5.8 Hz: figures from general knowledge, unverified, as in the catalogue.
* **SPREAD.** L plus R is exactly the input, but the allpass pair is in phase with the input at both ends of the spectrum, so the lows and the highs lean to one side and the middle band to the other.
* **QUADRATURE.** The phase error at 5 kHz is a few thousandths of a degree: the only loss in the loop is each op-amp's lag, and the amplitude control (gain 0.02 a sample) holds the level, so the catalogue's "2 degrees" is far from binding.
* **SINE SHAPE.** The catalogue asks for over 3 % THD at plus or minus 10 % off the best drive. With the pair's emitter degeneration that gives the best result (0.5 % at the right drive) the model gives 1.3 % at 10 % off, so the test asserts over twice the best value.
* **TRIODE.** An aged bypass capacitor lifts the shelf's corner but moves the level at 1 kHz by only 0.2 dB; the test asserts that.
* **RECTIFIER.** A matched pair leaves the fundamental over 30 dB down; unlike diodes leave it at about -66 dB, and the test asserts that a real unit leaves more than an ideal one.
* **FET LIMIT, IRON, MIX-DISCR.** The second harmonic the limiter adds, the iron's flux and series resistance and the mixer's headroom are fitted to the catalogue's targets, not derived.
* **PHASE LOCK, GRIT-12, CHAOS REG, KICK-VCO, FIXED BANK, VOCODER-10, RES EQ, LADDER-HP, HPF-RES, FUZZ-GE, SINE SHAPE, TRIODE, IRON, MIX-DISCR.** Assumed or fitted, not derived: the PLL's gains and boost (`PLL_G`, `PLL_B`, `PLL_BOOST` 20, start 3.5 V), GRIT-12's reference 0.85 and clip 6 V, CHAOS REG's 1.5 octaves and 0.6 V a bit, KICK-VCO's drive 0.8, FIXED BANK's ratio 1.7 and default Q knob 0.346, VOCODER-10's band ratio 1.544 and bleed 0.0005, RES EQ's Q 6 and feedback 1.2, LADDER-HP's feed 0.01, HPF-RES's clip gain 5, FUZZ-GE's 9 V supply, 10 kohm load, 0.45 mA collector current and 5 uA leakage, SINE SHAPE's degeneration 0.3, TRIODE's corner 204 Hz and 0.12 s of grid blocking, IRON's flux 0.012 and 0.3 ohm a volt, MIX-DISCR's headroom 12 V.
* **Budget.** The cost table (below) was re-run; SINE SHAPE (three Newton steps of a tanh each, 75 ns), VIBE-4 (64 ns), SPREAD, QUADRATURE, KICK-VCO and GATE DELAY were corrected from it. Whether the unit's real budget is the same is not known: nothing was run on the device.
* **Collections.** In no collection (they are on the ADD sheet): NOISE LFSR is in VOICE BOX but PHASE LOCK, SWEEP DRUM, FIXED BANK, LADDER-HP, HPF-RES, TWIN PEAK, RECTIFIER, FUZZ-GE, IRON, MIX-DISCR, FET LIMIT, SPREAD, GATE DELAY and SEQ SWITCH are not.


**M7. Presets and bank (1 week).** Native `PresetSource`, patch JSON schema (versioned, forward-compatible, includes wrapped blocks and wear overrides), 60 factory presets with at least 8 BENCH and 6 LAB, user save/load. Accept: every preset plays through the real engine via the harness; category rules (e.g. DRONE sustains >= 8 s; PERC decays < 1 s); patch JSON round-trips bit-identical; invalid/hostile JSON (unknown block, cycle without delay, 10 000 cables, a board past the complexity limit) is rejected with a message and never panics (fuzz test); no preset stores DRAMA, and loading any preset leaves it OFF.

**M8. DRAMA mode and the release gate (1 to 2 weeks).** Section 5.5: the four failure models, the toggle, SAFE RESET, the limiter. Accept: the four per-failure criteria of 5.5; DRAMA is OFF in a fresh app, after every preset load and after RANDOM / MUTATE; with DRAMA on and every failure forced, output never exceeds the -3 dBFS ceiling, never NaN, CPU within 5 % extra; SAFE RESET fades in 50 ms ± 5 ms and restores the pre-failure sound; deterministic per SERIAL; with DRAMA off, every collection at AGE 1 stays above -40 dBFS. **Release gate:** M0 to M8 acceptance all green on the sim; M2's target-hardware cost measurement done for ECO, NORMAL and HIGH, with the step-down thresholds set from it; docs (`docs/CIRCUITS.md`, user manual, presets, ports) current.

**M9. After the release (open).** Tutorials ("recap a dead synth"), more blocks, spring-lite, inductor/transformer, tube, MOSFET, vactrol, MIDI/CV export of the drift as a modulation source, USB patch sharing.


## 9. Proposed module layout

```
apps/circuits/manifest.toml                 id "circuits", category instrument, notes_in, audio_outputs, mod_inputs
assets/presets/circuits.json                factory bank (tools/gen_circuits.py)
assets/mi_icons/circuits.svg (+ PNGs)
tools/gen_circuits.py                       bank generator
tools/circuits_ref/                         offline SPICE referee + golden CSVs (dev only)
docs/CIRCUITS.md                            this file
src/apps/circuits/
  mod.rs               create(), App impl, page routing, shared state, ASSIGN/PlayColumn hooks
  params.rs            every public parameter (labels are stable preset keys), mod ports
  model/             (M1, built)
    mod.rs  rng.rs     SplitMix64 hash, draws; Env
    catalog.rs         PartSpec tables per kind and grade; age weights
    part.rs            Part, PartState, the effective value rule, wear curves
    expconv.rs         the exponential converter built from parts (M1)
    thermal.rs         thermal nodes, warm-up
    rails.rs           raw rail, regulator, sag, ripple, crosstalk term
    noise.rs           thermal and 1/f generators (per block, shared RNG)  (M2)
    failure.rs         DRAMA failure models and SAFE RESET (M8)
  blocks/
    mod.rs spec.rs     Block trait, BlockSpec registry, cost()
    osc.rs vcf.rs vca.rs env.rs lfo.rs mix.rs io.rs
    fx/ bucket.rs tape.rs fold.rs drive.rs reverb.rs   (reverb reuses src/synthesis)
  graph/
    patch.rs           data model + versioned JSON (serde)
    compile.rs         topological order, delay insertion, buffers; pending/retired handover
    voices.rs          voice cloning, allocation, voices_within(budget)
  discrete/            (M6)
    netlist.rs mna.rs kmethod.rs devices.rs islands.rs complexity.rs
  engine.rs            AudioProcessor impl: control-rate update, audio loop, atomics, overload policy
  presets.rs           PresetSource (M5) + collection templates
  skin.rs              flavour hero picture(s): board, scope
  ui/ mod.rs layout.rs patch_page.rs block_page.rs play_page.rs env_page.rs bench_page.rs browse.rs
  tests.rs  model_tests.rs  blocks_tests.rs  ui_tests.rs  preset_tests.rs  solver_tests.rs
src/flavour/modular.rs                      + CIRCUITS entry (and its slint hero in flavour_family_modular.slint)
src/presets/factory_data.rs                 + circuits bank registration
```

No edits outside this list except the registration points above (the factory data table, flavour entry, docs counts), following `Colossus`' pattern. No new Cargo dependency expected (serde already used for patches; verify at M0, and if a linear-algebra crate is wanted, prefer ~150 lines of fixed-size dense LU in `discrete/mna.rs` instead).

## 10. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Scope: four products in one (workshop, wear engine, simulator, failure mode) | Never ships | Wear engine (M1) + 14 blocks (M2) is already a complete instrument; PARTS mode is in the first release (owner decision 1) so it is built headless first (M5) and given its editor later (M6); each milestone is internally shippable and the release gate is M8 |
| Wear sounds like a gimmick (random detune and hiss) | Defeats the purpose | Model causes only; the parts list tells which part made which error; M1/M2 tests assert physical numbers (0.33%/K, 67 cents/mV) |
| Numbers wrong for real instruments | Credibility | State they are typical, calibrate by measuring against documented datasheet curves, expose per-grade tables as data (`catalog.rs`) so they can be tuned without code |
| CPU on the 800 MHz target | Glitches | Cost units and `voices_within`, control-rate wear, ECO quality fallback, overload shedding, per-block `block_costs` run on target hardware at M2 (not yet measured; the repo has only desktop numbers) |
| Solver instability / non-convergence | NaN, loud noise | Island splitting, damped Newton, bounded iteration, output limiter and NaN guard (reset island on non-finite), 1000-board fuzz test, complexity cap |
| Allocation or locking creeping into the audio path | Glitches | Counting allocator test on `process`/`update`; code review checklist; compile on UI thread and hand over |
| Patch topology does not fit the generic preset backend | Presets limited | Collection selector for M1 to M3, native `PresetSource` at M5 (precedent: Prophet, Tessera) |
| UI too dense for a 5 inch screen | Unusable patching | Cap block count (24) and cable count (64), 2x zoom, collections place pre-wired groups, normalled connections give sound with zero cables, auto-tidy |
| Randomness breaks repeatability | Flaky tests, patches that change | All draws seeded by (serial, part path); no global RNG; no wall-clock ageing at all (owner decision 2) |
| Dead or silent default after heavy wear | Bad first impression | Worst-case wear is clamped to still-playable (failures only in opt-in drama mode); a test asserts output level > -40 dBFS for all collections at AGE 1 |
| Naming and licence | Rule breach | Generic names only (section 1), no schematic copied: every block circuit is a textbook topology re-derived, recorded in `docs/NAMING_AND_LICENCES.md` terms; CI grep of UI strings against the banned-name list already used by the repo |
| The name "Circuits" is one letter from a well-known groovebox's name (`docs/NAMING_AND_LICENCES.md`, rule 4: same-category exact-name conflict) | A rename late in the work | It is a plural common noun and the app is a different kind of product (a synth workshop), so it is not an exact-name match; the owner chose the name. Re-check before the release gate (M8); the id and file names are one grep to rename |
| DRAMA is harsh or surprising | A bad first impression, or a loud squeal | Off by default, never in presets, limiter at -3 dBFS while on, SAFE RESET always visible, severity ramps with wear; M8 tests the ceiling and the reset time |
| HIGH is the default but the device cannot afford it | Glitches or a permanently stepped-down sound | Automatic step-down with a visible lamp (7.4); M2 measures the real cost of each level on the target before M3 sizes the UI; the sim defaults to HIGH |
| Hardware untested | Surprises on device | State it in every log entry; M2 target-cost measurement is a gate for M3 sizing |
| Thermal/age state saved with presets makes recall inconsistent | "Why does it sound different" | Presets store AGE/TEMP/SERIAL only; thermal state always restarts at the WARM-UP setting |

## 11. Release gate: what is built (2026-11-14, branch `circuits-finish`)

**Collections.** 39 starter collections (`collections.rs`, three presets each in `assets/presets/circuits.json`, 117 in all, generated by `tools/gen_circuits.py`: New, Aged, Warm). The twelve added here put the last fourteen second-tier blocks into a patch: PHASE LOCK, SWEEP DRUM, FIXED BANK, LADDER-HP, HPF-RES, TWIN PEAK, RECTIFIER, FUZZ-GE, IRON, MIX-DISCR, FET LIMIT, SPREAD, GATE DELAY and SEQ SWITCH are each in at least one of LOCKED SAW, SWEEP FLAM, STEP SWITCH, FUZZ IRON, BANK SPREAD, DISCRETE LIMIT, SUB RING, DIODE SALLEN, PHASE SWEEP, SAMPLE STEPS, GLIDE MIX and BALANCE FADE. A test (`finish_tests`) fails when a block is in no collection or a starter patch needs more than six canvas columns. SAMPLE STEPS is the one patch where KEYS is not in the first column: the key only opens an envelope (a normalled cable), so the layout puts KEYS next to it.

**M7, the patch library** (`library.rs`). A patch is saved to its own JSON file (schema 1, at most 256 KiB, a name of at most 24 letters): blocks, knob values, cables, pinned role controls, the unit (SERIAL, AGE, TEMP) and any per-part wear. A hostile or damaged file is refused with a sentence and never panics (`hostile_patch_files_are_refused_with_a_sentence_and_never_panic`: wrong or missing version, damaged and out-of-range files). The factory bank is `assets/presets/circuits_patches.json` (written by the ignored test `write_factory_patch_bank`, checked against the code by `the_factory_file_is_what_the_code_makes_and_reads_back_bit_identical`), in the categories LEADS, BASS, PADS, KEYS, FX, DRONE, PERC, LAB and BENCH, each also as a Fresh, Aged and Climate variant of the unit. RANDOM and MUTATE move none of loudness, tuning, AGE, TEMP or SERIAL (tested). SERVICE trims for the second-tier blocks are not built: the ENV page's SERVICE trims what it trimmed before.

**M8, DRAMA** (`drama.rs`). Off at install and after every load; one toggle on the ENV page with an amber DRAMA ON label, a SAFE RESET button next to it and L1 + R1 + K2 click on the hardware. Four failures, each driven by a part's `wear_eff` of 0.9 or more and chosen by SERIAL, never by the clock: a lifted capacitor's squeal (a tone between 200 Hz and 8 kHz that follows the note), the reservoir's hum (a sawtooth with an ESR spike at the mains harmonic), a drifting transistor (a seeded walk of at most 100 cents, 30 s time constant) and thermal runaway (a stage whose current doubles every 5 K heats through 80 K/W with a 4 s time constant, the sound swells and holds at the ceiling). Everything passes a limiter whose ceiling is -3 dBFS and which never gives NaN. The state is a fixed set of numbers: no allocation and no lock on the audio thread (`alloc_guard` test). With DRAMA off none of it runs and the output is silent of it (`drama_is_off_in_a_fresh_app_and_after_every_preset_load_and_silent_while_it_is_off`); a healthy unit sounds the same with it on or off; the failures cost under five percent of a core in a desktop test (`the_failures_cost_under_five_percent_of_a_core`), which says nothing about the device. Fitted constants are the `pub const` values at the head of `drama.rs` (`CEILING`, `KNEE`, `FAIL_FROM`, `FADE_S`, `SQUEAL_HZ`, `HUM_COUPLING`, `DRIFT_CENTS`, `DRIFT_TAU_S`, `DRIFT_SIGMA`, `RUN_RTH`, `RUN_V`, `RUN_I0`, `RUN_DOUBLE_K`, `RUN_TAU_S`, `RUN_I_LIMIT`): all are assumed, none was fitted to a measurement of a real part. Not built: the per-part FAIL button of section 5.5 (a failure starts only from wear), intermittent contacts as a separate failure (the squeal's lifted lead is the nearest), and a CPU figure for DRAMA on the device.

**BENCH.** A finger on the part that is already chosen takes hold of it, and a drag puts it in another lane of the schematic (a lane is 72 or 108 px high at life size; the hit area is the 48 px symbol box, at least 24 px either side of its centre on the screen at any zoom). Only the picture moves: the netlist, its values and its sound are not touched, and the order is not saved with the board (a new starter, or a part added or deleted, keeps the order of the others as far as it can). Under 75 % the 16 px words are drawn wherever they do not lie on a word already placed; the selected part always keeps its name. The 16 px type is not made smaller, so on a crowded board at 35 % some names stay out.

**SEQ-8 and PROXIMITY.** SEQ-8 still has four step pots read twice (section 4 note above): a block holds six knobs. PROXIMITY is routable through ASSIGN: HAND WAVE points its Detune and Depth role controls at HAND A and HAND B, and HAND L and HAND R are routed there on the ASSIGN sheet (tested by `assign_routes_a_stick_axis_to_the_cutoff_through_the_generic_menu_path` for the same path); the block reads no sensor itself.

**Cost table.** The tables in section 8 (the first 36 blocks, blocks 06 to 30, and the second tier) are the committed cost table; they were measured on a desktop that was not idle and are ratios only. No block was added after the last measurement.

**Not done, and not heard.** No sound of any collection, preset, failure or fade was listened to; every acceptance is a measurement of the model. Nothing was run on the device. The release gate here is the test list in `AGENTS.md`.

## Appendix: decisions (answered 2026-11-11)

1. PARTS mode in the first release: **yes** (section 0, milestones M5 to M7, release gate M8).
2. Wall-clock "break-in" ageing: **no**; only the AGE control and per-part wear (section 3.3).
3. Failure DRAMA: **yes**, opt-in, with a safe reset (section 5.5, M8).
4. Quality default: **HIGH** (section 7.3), with automatic step-down on overload (section 7.4).
