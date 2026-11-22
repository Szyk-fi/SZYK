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

With these: 0.25 mN m brings the platter to 33 1/3 in about 0.3 s; 2 mN m in about 0.1 s; it holds 1, 45 and 300 rpm
within 1 % (tested in the model, both directions).

### 5a. The model's numbers can be set (`ModelParams`)

`Model` carries `ModelParams { inertia (kg m^2), torque_ceiling (mN m), hold_k (mN m per rad) }`. The default is exactly the constants above (`INERTIA`, `MAX_TORQUE_MNM`, `HOLD_K`), so nothing changes for an app that sets nothing (Scribble); `the_default_parameters_are_the_model_it_always_was` checks the model's output bit for bit against recorded values. `Sim::set_params`, `Bench::set_params` bring the numbers inside what makes sense (inertia 1e-8 to 1e-3, ceiling 0.1 to 8, hold 0.001 to 1). A light disc is stepped in sub-steps (up to 16 a millisecond) so the model stays stable; with the default there is exactly one step as before. Etch sets them from its MOTOR page (presets for the BO2008NBH2B at 7.6 V, 5 V and continuous, and a 2.7 and a 4.2 g cm2 platter) and puts the defaults back when it closes.

What is from the motor's drawing: stall 5.2 mN m at 657 mA (7.6 V), nominal 2.8 mN m, Kt 8.9 mN m/A, 11.5 ohm, 0.93 mV/rpm, rotor 2 g cm2. What is worked out: 3.9 mN m at 5 V. What is a guess: the platter's material (so 2.7 to 4.2 g cm2), bearing friction, and everything in section 5 that is not in this paragraph. None is measured.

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
