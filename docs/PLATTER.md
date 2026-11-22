# The platter

The Rove's joystick is being replaced by a small motorised direct-drive platter: a thumb-sized disc where the stick
was, with a dot on it (#CC2C00). It behaves like a turntable platter: it spins by itself, it can be held and turned,
and it can push back. It reads its own position. The motor is a Constar BO2008NBH2B and must hold any speed from 1 to
300 rpm.

This page is the contract between the platter's firmware driver and the apps. The code is `src/platter.rs`.

**Nothing here has been measured on a real motor.** The simulator runs a model with estimated constants. Section 5
lists the estimates and section 6 what must be measured before the numbers mean anything.

## 1. What an app is told: `Reading`

| Field | Meaning |
|---|---|
| `angle` | radians, clockwise positive, **unwrapped** (it keeps counting over whole turns), `f64` |
| `velocity` | radians per second, `f32` |
| `touched` | a hand is on the platter |
| `present` | false where there is no platter (a SNAP, a host that runs none); the rest is then zero |
| `stamp_us` | the driver's clock when the reading was taken, microseconds |

An app gets it in `Input::platter` once a frame. An app that needs the platter at audio rate (Scribble does) reads
`platter::Port::shared().reading()` on its audio thread: the readings are atomics behind a sequence count, so reading
never waits and never allocates. `platter::Follower` turns those readings into an angle and a speed for every sample
(it keeps its own estimate of the driver's clock, extends the newest reading along its velocity by at most 60 ms, and
follows that with a critically damped filter of about 3 ms, so there is no step at a reading and none at a change of
direction).

## 2. What an app asks for: `Motor`

A small plain struct the app returns from `App::platter()` every frame. `None` means the app does not use the
platter: the motor is off and the simulator's shell shows the stick.

| Field | Meaning |
|---|---|
| `rpm` | the speed to hold, signed, clockwise positive. 0 = no speed is held. Otherwise 1 to 300 (a smaller number that is not 0 becomes 1) |
| `torque` | the torque limit in mN m, 0 to 8: how hard the motor may push **for everything it does**. A low limit is a slipmat: a finger wins and the platter picks its speed up slowly |
| `haptic` | `Free`; `Detents { count, strength }` (notches a turn, the first at angle 0, peak torque into a notch); `Spring { centre, strength }` (mN m per radian from the centre); `Stops { lo, hi, strength }` (walls at two angles) |
| `drag` | drag against the motion, mN m per rad/s, 0 to 4 |
| `hold` | an angle to go to and stay at, instead of a speed |
| `hold_rate` | rad/s, added for Etch: the held angle keeps running on at this rate after the command (for up to 0.1 s, so a command that stops coming does not run away), and the hold's damping is taken against it. A screen that sends a new `hold` 30 times a second with the curve's value and slope there gives a platter that moves smoothly along the curve instead of in steps. 0 (the default) is the old behaviour exactly; limited to 40 rad/s |

`Motor::sane()` brings any command inside these limits; the port applies it to every command. With `torque` 0 the
motor does nothing at all (`Motor::OFF`).

Who has the motor: the app on screen, if it uses the platter. If it does not, an app left running in the background
that uses the platter keeps it. Otherwise the motor is off.

## 3. What the firmware driver must do

1. Publish a `Reading` to the port at **1 kHz or faster** (`Port::publish`; one writer). The simulator assumes 1 kHz.
   Slower still works (the follower extends each reading along its velocity) but a scratch then lags by up to one
   interval.
2. Position: **at least 14 bits a turn** (16384 counts; 0.38 mrad). At 33 1/3 rpm one count is 5 audio samples of a
   sound in Scribble's SCRATCH, so fewer counts would be heard as roughness at slow speeds. This is an assumption
   about an encoder that has not been chosen.
3. Velocity: an estimate that is smooth at 1 rpm (0.1 rad/s is 0.27 counts per millisecond, so it cannot be a plain
   difference of two readings: it needs a tracking filter or an observer). The simulator hands apps the model's true
   velocity, which a real estimator will not match exactly.
4. `touched`: the simulator knows when its hand is on. On hardware this needs either a touch-sensing disc or an
   estimate from the motor current (a load the speed loop did not expect). **Not decided.** Scribble uses it only for
   what it shows and for SLIP in SCRATCH; the sound always follows the angle.
5. Take the motor command from `Port::motor()` every control cycle and run: a speed loop that holds 1 to 300 rpm
   inside the torque limit (the model's is PI with a 20 ms time constant; the integral part is what holds 1 rpm
   against bearing friction), a position loop for `hold`, and the haptic torques of section 2 added to it, all
   clamped to the torque limit.
6. `stamp_us` must come from one clock that only goes forward.

## 4. The simulator

* `platter::Model` is the disc, the motor and a hand, advanced in ticks of exactly 1 ms. `platter::Sim` wraps it and
  carries part-ticks over, so the same commands at the same times give bit-for-bit the same motion whatever the
  frame times (tested).
* `platter::Bench` is the simulator's one platter: a thread steps the model in real time and publishes to the shared
  port. Both front ends start it (`examples/slint_home_live.rs`, `src/os.rs`).
* **Driving it.** In the Slint shell, when the app on screen uses the platter, a disc with the dot is drawn where the
  stick was. Drag it with the mouse to hold and turn it (let go while moving and it keeps turning: a flick); the
  scroll wheel over it pushes it (one notch = a twelfth of a turn per second); after a click on it the left and right
  arrow keys turn it at half a turn a second while held. In the framebuffer runtime `-` and `=` do the same.
  The mouse is read once per screen frame (33 ms), so the simulated hand reaches each new place over one frame: a
  mouse scratch lags by about that much. A real hand on a real platter has no such lag.
* An app can also run its own `Sim` where there is no platter (Scribble does, in tests and in hosts that start no
  bench), so its behaviour is the same and its tests are exact.
* **Apps that only know the stick are left alone.** The stick is still drawn and still works for every other app;
  nothing maps the platter onto stick axes (a spinning disc has no rest position to spring back to, so any such
  mapping would be a guess per app). Scribble's DIAL mode is how another app gets a wheel: eight wheels that are
  sources on the mod bus and can be sent to any input ([SCRIBBLE.md](SCRIBBLE.md)).

## 5. What is estimated (in `src/platter.rs`, all named constants)

These are the constants of the old model (`ModelParams::sim_estimate()`); the default model is section 5b.

| Constant | Value | Why this value |
|---|---|---|
| `INERTIA` | 2.0e-5 kg m^2 | a 30 mm disc with a weighted rim; not weighed |
| `MAX_TORQUE_MNM` | 8 mN m | from the motor's size class; **no data sheet figure was used** |
| `COULOMB_MNM` | 0.02 mN m | dry bearing friction, a guess |
| `VISCOUS` | 2.0e-6 N m s/rad | a guess; with the above a flick of 10 rad/s coasts for several seconds |
| `COUNTS_PER_REV` | 16384 | a 14-bit magnetic encoder |
| `TICK_HZ` | 1000 | the driver's assumed rate |
| speed loop | 20 ms, PI | chosen so the loop is well inside what a 1 kHz update can do |
| hand | 0.5 N m/rad, at most 50 mN m | how firmly a finger couples to the disc; only the simulator uses it |

With the old model (`sim_estimate`, no feel layer): 0.25 mN m brings the platter to 33 1/3 in about 0.3 s; 2 mN m in about 0.1 s; it holds 1, 45 and 300 rpm
within 1 % (tested in the model, both directions).

### 5a. The model's numbers can be set (`ModelParams`)

`Model` carries `ModelParams { inertia (kg m^2), torque_ceiling (mN m), hold_k (mN m per rad), virt_inertia (kg m^2), start_s, brake_s, coast_s }`. **The default is now `ModelParams::technics()`** (section 5b): the real disc (4.2 g cm2 = 4.2e-7 kg m^2, the BO2008 rotor and the 23 x 1 mm steel disc), the BO2008's stall torque as the ceiling (5.2 mN m) and the SL-1200 feel layer. The old numbers are `ModelParams::sim_estimate()` (inertia 2.0e-5, ceiling 8 mN m, no feel layer: the model as it was); the platter's old bit-for-bit test runs on it (`the_sim_estimate_preset_is_the_model_it_always_was`) and the new default has its own recorded numbers (`the_default_model_is_bit_for_bit_repeatable_and_these_are_its_numbers`). `Sim::set_params` and `Bench::set_params` bring the numbers inside what makes sense (inertia 1e-8 to 1e-3, ceiling 0.1 to 8, hold 0.001 to 1, virtual inertia 0 or 1e-4 to 1, start 0.05 to 10 s, brake 0.05 to 20 s, coast 0.5 to 600 s). A light disc is stepped in sub-steps (up to 16 a millisecond; the clutch gain counts when the layer is on) so the model stays stable. Etch sets them from its MOTOR and PLATTER FEEL pages and puts the defaults back when it closes.

What is from the motor's drawing: stall 5.2 mN m at 657 mA (7.6 V), nominal 2.8 mN m, Kt 8.9 mN m/A, 11.5 ohm, 0.93 mV/rpm, rotor 2 g cm2. What is worked out: 3.9 mN m at 5 V. What is a guess: the platter's material (so 2.7 to 4.2 g cm2), bearing friction, and everything in section 5 that is not in this paragraph. None is measured.

### 5b. The Technics SL-1200 feel (the default)

The owner's answer: the default platter model is as close to a Technics SL-1200 as the real BO2008 motor allows. The motor is a 20 mm motor with 5.2 mN m of stall torque. The SL-1200 starts with 147 mN m. A model that is only the real motor can never feel like it, so the default adds a **feel layer**, and the three things below are kept apart on purpose.

**The SL-1200 figures** (what was looked up, and what was not found):

| Figure | Value | Source |
|---|---|---|
| Starting torque | 1.5 kg cm (MK2), 0.18 N m = 1.8 kg cm (MK7) | MK2 service manual (manualmachine.com copy of the Technics SL-1200MK2 manual); Panasonic SL-1200MK7 specifications PDF (help.na.panasonic.com, SL1200MK7_Specifications_US_1.pdf); petervis.com (MK2: 1.5 kg.cm, 0.7 s) |
| Build-up time | 0.7 s from standstill to 33 1/3 rpm | the same three |
| Electronic brake | to 0 % within 1.0 s | MK2 service manual |
| Platter | 33.2 cm die-cast aluminium, about 2 kg (MK7: 332 mm, about 1.8 kg with slipmat and slipsheet) | MK2 manual; MK7 specifications |
| Speed accuracy | wow and flutter 0.025 % WRMS; pitch +-8 % (MK2), +-16 % (MK7 option, +-8 % also quoted) | MK2 manual; MK7 specifications |
| Not found in any source | slipmat friction, how much a hand slows the platter, the coast time with the power off, the pitch fader's feel | **20 s coast is this document's estimate, not a data sheet figure** |

Chosen: starting torque 1.5 kg cm = 0.147 N m, 0.7 s to 33 1/3 rpm, brake 1.0 s. The virtual platter's inertia follows from them: J = T t / w = 0.147 x 0.7 / 3.49 = 0.0295 kg m^2 (295 kg cm2). A solid 2 kg, 332 mm disc has 0.0276, within 7 %, which is a check on the figures. Rim force, for a feel against a hand: the Technics stalls at about 1 N at a 150 mm radius (147 mN m); the Rove's 3.9 to 5.2 mN m is about 0.26 to 0.35 N at 15 mm. That is an estimate, not measured.

**What is real physics:** the real disc (BO2008 rotor 2 g cm2 plus the 23 x 1 mm steel disc, 4.2 g cm2), its bearing friction (a guess), the 5.2 mN m torque ceiling and the stall: a hand that holds the disc is pushed on with at most the ceiling, as with the real motor.

**What the controller renders:** a *virtual platter* of the SL-1200's inertia (`virt_inertia`), driven by a speed loop (PI, 20 ms) that cannot give more than the SL-1200's starting torque, so 33 1/3 rpm is reached in `start_s` (0.7 s); braked by a constant torque so a full brake stops it in `brake_s` (1.0 s; the app's `drag` of 0.3 is a full brake, less drag is a weaker brake by the square root of its share, so Scribble's BRAKE, drag 0.01, runs the platter down in about 5.5 s and not in half a minute); slowed by a coast with time constant `coast_s` (20 s, an estimate). The real disc follows it through a slip clutch: a gain on the speed difference that reaches the torque limit at one 33 1/3 rpm of difference and gives no more than `min(torque, ceiling)`, with an anti-overshoot clamp and an integral held to the disc's own friction (so a hand that holds the disc cannot wind it up; before this was fixed, letting go of a hand-held disc threw it down by 11 rpm for a tick or two, which a CRANK test caught). In steady running the clutch holds the real disc to the virtual speed (error under 0.0005 %); under a hand the motor pushes back at its limit and the virtual platter does not notice, then the speed comes straight back.

**What the motor cannot do:**
* Give the SL-1200's 147 mN m: the Rove tops out at 5.2 mN m, 3.5 % of it. A hand can stall the real disc with a finger where it cannot stall a Technics. The layer makes the *speeds* behave like the Technics; it cannot make the *push* feel like it.
* Coast like a heavy platter with the power off: a light disc stops by itself (with the motor off it is the light disc; `Motor::OFF` bypasses the layer).
* Be heavy under a position command: a position command (`hold`, which Etch playback uses) is bypassed by the layer, because a heavy virtual platter would need J x acceleration of torque. At 92 BPM the 24 Etch patterns would need 326 to 11 745 mN m of the virtual platter (CRAB and TRANSFORMER lowest, HYDROPLANE highest), against 5.2: every one of them is impossible for a heavy virtual platter (the lowest, CRAB and TRANSFORMER, still needs 63 times the ceiling). The real 4.2 g cm2 disc needs 0.00 to 0.17 mN m (`print_the_torque_each_library_pattern_would_ask_at_92_bpm`). So Etch playback sees the real disc only, and tracks as before. Haptic profiles (detents, spring, stops) are likewise the real disc's.

**What is measured** (the model, `print_the_feel_numbers`; 33 1/3 rpm is 3.49 rad/s; nothing here is measured on a real motor):

| Case | 50 % | 90 % | 99 % to 33 1/3 rpm | Back to 99 % after a 1 s hand hold | Stop with drag 0.3, to under 1 % | Coast, 10 s |
|---|---|---|---|---|---|---|
| OLD model, Scribble's 0.24 mN m | 0.160 s | 0.290 s | 0.336 s | 0.330 s | 0.344 s | keeps 0 % |
| OLD model, 8 mN m | 0.013 s | 0.033 s | 0.042 s | 0.010 s | 0.234 s | keeps 0 % |
| TECHNICS, Scribble's 0.24 mN m | 0.359 s | 0.644 s | 0.713 s | 0.017 s | 0.968 s | keeps 60.5 % (e^-0.5) |
| TECHNICS, Etch's 5.2 mN m | 0.354 s | 0.641 s | 0.712 s | 0.000 s | 0.965 s | keeps 60.5 % (e^-0.5) |

The start-up is the SL-1200's 0.7 s whatever the ceiling (the layer's speed does not depend on the torque; the clutch only has to follow it), the stop is its 1 s, a hand that holds the disc for a second is pushed against at the limit (0.24 and 5.2 mN m) and the speed is back within a tick or two. A hand stall of the real disc is the same as before: the motor's limit.

**Presets on Etch's PLATTER FEEL page:** TECHNICS SL-1200 (the default), SIM ESTIMATE (OLD) (the old model whole), and every number is a setting (feel layer on or off, virtual inertia, start, brake, coast). The MOTOR page keeps BO2008 AT 7.6 V (default), 5 V, CONTINUOUS and the old estimate, and LIGHT and STEEL DISC.

**Scribble** sets no model, so it gets the new default. Its tests that measured the old light model's timing were updated deliberately (see AGENTS.md); its modes that hold the platter or turn it by hand behave as above.

## 6. What must be measured on the real motor

* The torque it can really give, continuously and for a second, and the torque ripple (cogging): a motor with strong
  cogging has detents of its own that every haptic profile and the 1 rpm requirement must be designed round.
* Whether it holds 1 rpm smoothly at all (this depends on cogging, the encoder and the drive: FOC with a good angle
  sensor does; six-step drive does not).
* The inertia of disc and rotor, the bearing friction, and so the real spin-up and coast-down times.
* The top speed under the supply the Rove gives it, and the current at stall (thermal limit when a hand holds it
  against the motor: every "the motor pushes back" profile is a stall).
* Encoder resolution, noise and latency; the velocity estimate at 1 rpm.
* Whether a hand on the disc can be detected, and how fast.
* Acoustic noise of the motor into the microphones and the speaker cavity.

## 7. Tests

`cargo test --release --lib -- platter::` (13 tests): spin-up times and the 1 to 300 rpm range, a command outside the
limits is brought inside, a hand stops it and letting go returns it to speed, the hand turns it both ways, detents
settle on a detent (7, 16 and 32 a turn) and the hand carries it to the next, a spring returns it to its centre, end
stops hold it in, a flick coasts and dies away and drag stops it sooner, `hold` goes to an angle and stays, `hold_rate` follows a moving target (Etch), the same
commands give the same motion bit for bit, the port carries readings and commands, the follower gives every sample a
position with no jump, the shell's hand drags, pushes and lets go.
