# The ROVE control contract

**Status: decided by Max on 2026-10-04, partly built.** Section 8 records each
decision. Built so far: the PS5 profile (section 11) and the L1 + joystick
set-a-dial gesture in play apps. Everything else is still to build (section 9).
Owner of the contract: Max; changes to it go through the Work log in
`AGENTS.md`.

## 1. Why this exists

The device has no dials. Every app was written when it did, and each one
solved "how do I change a value" its own way. The result is that the same
button press does different things in different apps, some things take
ten seconds that should take two, and some screens say one thing while the
buttons do another.

This contract says what each control means **everywhere**, so a person who
has learned one app can use the next without reading anything. An app is
allowed to *add* meaning to a control; it is not allowed to change what the
contract says it means.

### The principles (everything below follows from these)

1. **Same gesture, same result, in every app.** No exceptions without a
   written reason in section 7.
2. **Nothing needs a dial.** Every value is reachable with the pads, D-pad,
   stick, hands and shoulders.
3. **Quick to get near, slow to get exact.** Big moves take about two seconds;
   fine moves are one click.
4. **The screen always says what the controls will do right now.** The hint
   line is generated from the same table that defines the behaviour, so it
   cannot disagree with it.
5. **Nothing destructive happens on a single tap.**
6. **Home always works**, in every app, including full-screen ones.

## 2. The hardware the contract is written for

16 pressure-sensitive pads · D-pad with a centre SELECT button · joystick with
a click · L1 and R1 · two hand (depth) sensors · F1 to F4. A MIDI keyboard or
controller is optional and adds to this, never replaces it.

## 3. What is true today (the evidence)

Measured from the source on this branch (counts are from searching source
files, so treat them as approximate; the pattern, not the exact number, is
the point).

| Finding | Evidence |
|---|---|
| The same press moves values by very different amounts | Every app keeps a private multiplier (`sensitivity × 0.005` up to `× 0.2`, with 0.01, 0.02, 0.04 and 0.05 between) applied to ranges of very different size. Three apps checked, at the default sensitivity of 0.1: Synth's volume moves 0.5% of its range per press, Atlas's controls 1%, and Plaits' and Cascade's rate (range 0.5 to 30) about 0.07%, a spread of more than 10x |
| Even the best case is slow, and acceleration never engages | One press is 1% in Atlas; holding repeats at about ten a second (250 ms, then 100 ms), so a 0 to 100% sweep takes about ten seconds. The existing `accelerate()` (used in about 30 app files) grows with *several encoder ticks arriving in one frame*; a D-pad delivers at most one step per repeat, so for the D-pad it always returns 1 |
| The stick is a four-way button in most apps | Outside play apps the shell turns it into one step per repeat on its dominant axis once it passes 0.35 deflection. Pushing harder is no faster |
| The D-pad's meaning depends on where you are (PS5) | Home and menus: ◄ ► browse, ▲ ▼ edit. Play apps: ▲ ▼ browse, ◄ ► edit. The device's own D-pad is ▲ ▼ rows, ◄ ► value everywhere |
| L1 and R1 change meaning | Play apps: L1 peeks at Controls, R1 flips Play/Menu. Everything else: L1 was Home, R1 is SELECT (L1 is now PAGE, see 4.6) |
| F2 is four different things | A pad layer (play apps, Sequencer included), Pad Lock (instruments without a play view), a category (Home), nothing (other apps) |
| Button hints are hand-written per screen | Atlas's menu says "R1 OPEN" while R1 there returns to the Play view; other apps say "R1 SELECT · ◄ ► ADJUST" |
| Text is cut off where it matters | "STICK MORPH / COLO…", and status messages such as "Stick X now pushes SP…" |
| A destructive action takes one tap | Atlas's Revert reloads the sound and discards edits on a single SELECT; Store → overwrites a state the same way |
| Reset is not reachable everywhere | Hold SELECT resets on the device, but on the gamepad no button is bound to it by default, and F4 (Mixer) is unbound in play apps |
| Pad pressure is unused outside the play kit | No app reads it directly; only the shared kit does |

Shape of the app set: about 83 app source files; roughly 36 already share the
play kit; roughly 24 are full-screen (Retro, the Kids apps, and similar); the
rest are list-driven. That shape matters for the migration plan (section 9):
fixing the shared kit and the shared list fixes most apps at once.

## 4. The contract

Five contexts exist. Every control is defined once, then only the *exceptions*
per context are listed.

* **Home**: the launcher.
* **List**: an app that is a menu of rows.
* **Play**: the play view of a play-kit app (pads are an instrument).
* **Menu**: a play app's full menu (R1 from Play).
* **Full-screen**: an app that owns the whole display (Retro, Kids).

### 4.1 Moving and choosing

| Control | Means, everywhere | Per context |
|---|---|---|
| **D-pad ▲ ▼** | Move through things: rows, apps, sounds. **▲ moves up (`Input::navigation_steps` = -1, the previous row, a smaller index) and ▼ moves down (+1, the next row, a larger index)**; checked for every installed menu by `dpad_audit` and in the sheets of the play apps by their own `down_moves_*` tests | Home: apps. List/Menu: rows. Play: previous/next of the app's browse control (sound, engine, algorithm) |
| **SELECT, tap** | Go into / choose / next | Home and List: open or run the row, or expand a group. Play: next dial. Menu: run an action row |
| **SELECT, hold ½ s** | Reset the focused value. A ring fills while held, so it is never a surprise | Everywhere there is a focused value |
| **R1** | Go one level deeper, or back: the Enter/Back toggle between two levels | Home and List: open. Play: open the Menu. Menu: back to Play |
| **L1** | Look, and set | **Peek** means seeing every control laid out as pads (the Controls layer) for as long as L1 is held, without leaving what you are playing. In Play and Menu, hold L1 and move the joystick to set the selected dial (4.2). Elsewhere (to build): peek at what the focused row will do (value, range, what it affects) |
| **F1** | Home | From Home itself: Settings |
| **F4** | Mixer | Everywhere. Must never be unbound on any input device |

*Change from today:* L1 stops being Home in list apps (F1 and the PS button
already are), so L1 means one thing everywhere.

### 4.2 Changing a value (the adjust model)

One model, three speeds, in every app:

| Speed | Gesture | What happens |
|---|---|---|
| **Nudge** | D-pad ◄ ► tap | One detent. The detent is defined per parameter and defaults to 1% of its range, on its natural scale (linear, logarithmic, or dB). A choice moves one item. This replaces every app's private multiplier; the Settings "sensitivity" scales all of them together |
| **Sweep** | D-pad ◄ ► hold | After 250 ms, repeats every 100 ms. At 0.75 s each repeat moves 5 detents; at 1.75 s, 20. A full-range sweep takes about 2 seconds. Letting go or reversing returns to one detent |
| **Set** (play mode) | Hold **L1** and move the joystick | Jump straight to a value. Built |

**Set by joystick (play mode).** With a dial selected, hold **L1** and move the
joystick: pushed fully left is 0%, fully right is 100%, straight up or down is
50%. The dial follows the stick while it is pushed beyond a small dead zone; let
go and the value **stays**, it never snaps back to the middle. While L1 is held
the stick belongs to this, so it does not also push its routed controls (and
does not jump them when L1 comes up). The selected dial is the one highlighted
on the Play view; holding L1 also shows the Controls layer, and tapping a
control's pad during the hold picks that control instead. A choice (a preset, a
voice count) refuses, since sweeping it would flood the app; use the D-pad.

**Stick scrubbing (List apps only).** Where the stick is free (it is an
instrument in play apps), left/right scrubs the focused value at a speed
proportional to how far it is pushed: just past the dead zone is one detent a
repeat; fully pushed is a full sweep in about 1.5 seconds. Up/down moves rows.

The existing `accelerate()` exponent stays only for real encoders on a MIDI
controller, where several ticks genuinely arrive per frame; the D-pad and
stick use the schedule above.

**Reset** is hold-SELECT (4.1). There is no undo in this contract; if wanted
later it needs its own gesture, since L1 plus SELECT is better kept for moving
the selection while L1 is held.

### 4.3 Playing

| Source | Means, everywhere | Notes |
|---|---|---|
| **Pads** | The app's instrument, on its native layer | F2 steps layers; the badge on screen always names the layer |
| **Pad pressure** | One routed control, firmest pad wins | Per-note pressure is a later extension, never a different gesture |
| **Stick** | Two routed controls, springing back | Click keeps the pushed sound |
| **Hands** | One routed control each, closer = more | Never navigation inside a play app |
| **Routing** | Rebindable by wiggling (grab a control, move the source) | Same gesture in every app that has a Controls layer; saved per app |

### 4.4 The F row

| Button | Means |
|---|---|
| **F1** | Home |
| **F2** | The pad mode of this app: the next pad layer, grid mode or Pad Lock. One meaning per app, shown in the bar. Home: next category |
| **F3** | This app's transport (Play/Stop/Record). A dash when it has none. Home: Recent |
| **F4** | Mixer |

The bottom bar always shows all four labels as they apply *right now*.

### 4.5 Never on a single tap

Any action that discards or overwrites work (Revert, Store over an existing
state, Delete, Clear, Overwrite, Load over unsaved edits) requires **hold
SELECT** with the same filling ring as reset. A tap shows "hold to confirm".
Saving, storing into an empty slot, and anything undoable stay one tap.

### 4.6 The wide canvas (the pan rule)

An app whose picture is wider than the screen is a **wide app** (`docs/WIDE_CANVAS.md`). The shell pans it; the app stays a window onto the canvas. The rules that keep it inside this contract:

* **The platter pans the view** (relative, a quarter turn per panel by default, momentum, detents). Priority, highest first: a finger on the on-screen slider, the hold-modifier (not wired), the **platter-mode tile** set to PAN, an app that keeps the platter (`platter()`), then the wide app without one. An app that keeps the platter keeps it until the player sets the tile to PAN.
* **D-pad left / right still change a value** (4.2). A wide app hops a panel only when the D-pad turned nothing (the focused dial is at its end). Nothing the D-pad did before is lost.
* **No hardware button is free for the platter**, so the choice is on screen: **Home (F1) is never a modifier** ("Home always works", 4.4), F2 to F4 have jobs (4.4), L1 and R1 are used (4.1). An app that keeps the platter shows a **platter-mode tile** at the right end of the bottom bar (128 x 48 px, two lines: `PLATTER` and `APP USES` or `PANS VIEW`, the accent colour when it pans). A tap flips it; the state is kept per app for the session. The side-scroll controls (D-pad hop, the edge strips, the slider and a finger on the background) work in both modes. An app without a platter has no tile (the platter always pans it).
* **The bottom bar scrolls by finger**: drag the thumb (or press anywhere on the track and move: the thumb goes to the finger); a flick on it carries on with the same momentum as the platter and settles on a panel; a finger that stopped before it lifted does not flick.
* **Touch**: a press that lands on a control belongs to it for the whole gesture, whatever the view does; a press on nothing pans. The header and the slider do not scroll.
* **Pan settings** are four extra rows after the app's own controls with stable labels (`Pan: Turns per panel`, `Pan: Direction`, `Pan: Momentum`, `Pan: Detents`), defaults 1/4 turn, natural, on, on. An app that also offers its old picture puts one `Layout` row (Wide / Classic) directly before them (Colossus, Acid Lab, Pomplemouse, Dread, Pedalboard); the pan rows stay the last four.

* **Studio** is a wide app (`docs/STUDIO.md`, "The wide canvas"): SOURCE, LOOPS, FX, MOD and ARRANGE, LOOPS first. The focused dial is the slider touched last; D-pad left / right turn it and hop a panel only at its end or with none focused (this rule). UP / DOWN pick the track, SELECT launches the cursor's clip, L1 + left / right is the tempo. Its project functions are behind a long press on the project's name; its classic views stay reachable (CLASSIC VIEW, R1 past FILE returns). The pan rows are the last four rows of its Controls page.

## 5. What the screen must show

These are the rules that make it *readable*; they are checked, not hoped for.

1. **A hint line that cannot be wrong.** One line, generated from the control
   table above for the current context: for example `▲▼ browse · ◄► change ·
   SELECT next dial · R1 menu`. It is produced by the shell/kit from the same
   data that routes the buttons. No screen writes its own hint text.
2. **The focused value is always on screen with its unit and its range
   position.** The player never has to guess what the next press will do.
3. **Nothing the player must read to act is ever truncated.** Values, units,
   the focused row's label and status messages wrap to two lines or scroll;
   only a long unfocused label may end in an ellipsis.
4. **Density is allowed, clutter is not.** The screen may be as dense as it is
   today as long as the hierarchy is clear: what you are changing is the
   largest and brightest thing, supporting values are smaller, and nothing
   overlaps. There is no minimum point size; the test is that someone new can
   read each label and value in a screenshot without squinting or guessing.
5. **One layout skeleton.** Title and layer badge top-left; the thing you are
   changing (dials or rows) on the left; a live monitor on the right; hint line
   above the F bar; the F bar at the bottom. Apps fill the regions; they do
   not move them. Full-screen apps are exempt but keep the hint line and F bar
   available on demand (hold F1).
6. **Same visual language for state**: focused = lit centre or highlight bar;
   held or playing = filled; gliding = yellow; unavailable = dim. The same
   pad colours (Off, Blue, Yellow, Green, Red) in every app; they already exist.

## 6. Every app must be able to answer these

An app conforms when, using only the hardware above, a new player can:

1. See what every button does now (hint line).
2. Move to any value and change it by one detent, by a sweep, and by a jump.
3. Put any value back where it started (hold SELECT).
4. Get Home from anywhere (F1), and to the Mixer (F4).
5. Not lose work to a stray tap (4.5).
6. Read every label and value they need without guessing.

## 7. Exceptions (the only ones)

| App(s) | Exception | Why |
|---|---|---|
| Retro and games | D-pad, face buttons and shoulders belong to the game; R1 flips to the menu as today | The game is the instrument. F1 and F4 still work, and hold-F1 shows the hint line |
| Kids apps | Their own large-target UI; the contract's gestures still apply to anything they expose as a value | Children's UI is deliberately different. Home still works |
| Oracle, Norns and other script/AI apps | Text entry and scripts may define their own gestures inside their pane | The pane is not a value; the frame around it follows the contract |

Anything else that wants an exception writes it here first.

## 8. Decisions

Made by Max on 2026-10-04.

| # | Question | Decision |
|---|---|---|
| 1 | D-pad axes | ▲ ▼ browse, ◄ ► change a value, **everywhere**, the PS5 included |
| 2 | Adjust numbers (detent 1%, repeat 100 ms, x5 at 0.75 s, x20 at 1.75 s) | Fine for now |
| 3 | Pads as a slider | Not wanted for now. SELECT, the D-pad's centre button, is the select |
| 4 | Confirm destructive actions by holding SELECT | **Still open** |
| 5 | L1 | Peek is kept ("could be good"), and L1 + joystick sets a dial in play mode (new, 4.2) |
| 6 | Undo | Dropped (not asked for; see 4.2) |
| 7 | Minimum text size | None. A denser screen is fine if it is laid out well and readable (5.4) |
| 8 | One hint line above the F bar in every app | Yes |
| 9 | PS5 layout | Changed and built (section 11) |

Still to decide: #4; and whether the joystick should also scrub values in
list apps (4.2, "Stick scrubbing") and set a dial there with L1 held (today L1
is Home in list apps).

## 9. How it would be built, and checked

Fix the shared parts once, then walk the apps.

1. **Shared kit and shell** (one pass): the adjust model with time-based
   acceleration and a per-parameter detent (retiring the private multipliers
   and the `accelerate()` call sites in about 30 files as each app is walked); stick scrubbing in lists; hold-ring and
   confirm-by-hold; the generated hint line; text wrap/scroll; the
   L1 and gamepad changes; F4 never unbound. Roughly 36 play-kit apps pick most
   of this up with no per-app work.
2. **The shared list** (`ParamList`): the same adjust model for every
   list-driven app, plus the detent declaration. This is where the 0.005 to
   0.2 multipliers go away.
3. **App walk**: convert the remaining and bespoke apps in groups (instruments,
   effects, sequencing, library, utilities), a how-to guide for each as it
   goes (Atlas's is the template and its screenshot harness the method).
4. **A contract test suite** drives every installed app through the six
   questions in section 6 using real `Input` (as the Atlas harness does) and
   fails if: a ◄ ► press moves a value by something other than its detent; hold
   does not accelerate; hold-SELECT does not reset; a destructive row acts on
   a tap; F1 or F4 does nothing; the hint line differs from the routed
   controls; or a value, unit or focused label is truncated. New apps
   (including the testers' agent-built ones) must pass it before integration,
   and `template.rs` and `CLAUDE.md` get updated to teach it.
5. **Visual review** from the same harness for every app, before and after,
   so readability changes are seen, not assumed.

What I would not touch: the audio engine, presets, or app behaviour beyond
controls and layout.

## 10. Not decided here

Per-note pad pressure inside the synthesis engine; a gesture looper;
touchscreen gestures (the device might have a touchscreen; if it does, taps and
drags would be added to set-by-joystick and scrubbing, not replace them).

## 11. The PS5 profile (built)

This is set up for the test controller, whose left stick is broken: the left
stick is unused, the **right stick is the device's joystick**, and **L2 and R2
are unbound**. The
layout is the same in every context, so the controller never changes meaning
between Home, a list and a play app.

| DualSense | Does |
|---|---|
| D-pad ▲ ▼ | Browse (rows, apps, sounds) |
| D-pad ◄ ► | Lower / raise the value |
| Touchpad click | SELECT: tap to select, hold half a second to reset |
| PS button | Home |
| Right stick | The joystick. In a list: Y moves rows (up is down the list, as asked originally), X changes the value |
| R3 (play apps) | Joystick click: keep the pushed sound |
| L1 / R1 (play apps) | Peek and set a dial / Play-Menu flip |
| Options, Create (play apps) | F2, F3 |
| Square, Circle, Cross, Triangle | Pads 1, 5, 9, 13 (the left column), for quick tests |
| Outside play apps | L1 unbound (Home is the PS button, Start and F1), R1 F4 (Mixer), R3 F2, L3 F3, and Options/Create plus the D-pad and shoulders still double as Retro's pad |

Retro's A/B/X/Y are no longer on the face buttons (they are the test pads now);
re-learn them in the Controller app if needed. The map your Controller app had
saved was moved aside to `saves/controller_map.json.bak-2026-10-04` so these
defaults apply; to get it back, rename it to `controller_map.json`.

## 12. Overlap audit and quick scrolling (2 Nov 2026)

One job, one control. What was found and what changed:

| Overlap | Where | Change |
|---|---|---|
| Home on L1, F1, the PS button and Start | Lists, on the device and the gamepad | **L1 is no longer Home.** F1, the PS button and Start stay |
| Pad layer on the "PADS" chip and on F2 | Rove screen header and the bottom bar, both touch | **The chip is gone.** F2's slot already names the layer ("PADS: THROWS") |
| Select on R1 and the D-pad centre | Lists | Left as is: R1 is Enter/Back (4.1) and also flips Play and Menu |
| Menu on the on-screen MENU chip and R1 | Rove screen | Kept: the chip is the touch route to R1; there is no other touch route |
| MIDI target on F2 and the MIDI chip in the header | Apps with no pad layers | Same function from two places: F2 in the bar, the chip on the header. Left, and flagged |

**4.6 Moving through long menus.**

| Control | Does |
|---|---|
| Hold D-pad up or down | One row, then two a press after about 0.6 s, four after 1.5 s, eight after 3 s. Letting go starts over |
| Stick up or down (lists) | The further it is pushed, the faster it repeats: about 5 a second at the edge of the dead zone, 16 fully pushed |
| **L1** (lists) | Next page: five rows. In a play app's menu L1 does nothing |
| Tap a segment of the page strip | Go to that page |

The hint lines say so: `↑↓ ROW (HOLD: FASTER) · L1 PAGE · ◀▶ VALUE · SELECT OPEN`.

**4.7 There are no knobs, so the second dial is L1 + D-pad.** Some apps read two dials (`Input::knob1`, `Input::knob2`), a habit
from encoder hardware. The console reaches them with what it has: D-pad left / right is the first (`Input::dial2`, L1 not held),
**L1 held + D-pad left / right** is the second (`Input::dial1`; a connected MIDI controller's first encoder gives it too).
SELECT is the old "press knob 1", **L1 + SELECT** the old "press knob 2" (reset, learn, load). Apps that have a second dial
(Looper level, Cairn tempo, Vocoder sibilance, Theremin range, the demo synth's cutoff, Circuits pages, Sorter zoom) read
`dial1()` and `dial2()`. Nothing the player reads may say "knob": `glass_controls_audit` scans every string of every app, the
Slint panels, the manifests, the manual and the run-time text, with a short allowlist for hardware that really has them (Push 2).

## 13. Highlight colour sheet (COLOUR)

A shell-level sheet like ASSIGN and the preset sheet (docs/THEME.md): it opens over any app, so an app has nothing to
implement. **Open:** hold the app's name in the title bar for 0.5 s (touch), or hold **L1** and press **K1**
(hardware; ASSIGN keeps L1 + stick click). **While open** the sheet takes the keys and the app does not see them:
D-pad up/down changes row (FOLLOW, SWATCH, HUE, LIGHT; up is up), left/right and K1 / K2 turns step the focused row, a
K2 press toggles FOLLOW on its row and closes anywhere else, K1 press and R1 close. Touch: every row is 48 px tall,
swatches 48 x 48, text 14 px or more. Home closes it. One consequence for apps: while L1 is held, a K1 press belongs to
the shell. An app that reads L1 + K1 itself loses that combination; none does today (`dpad_audit` and the app tests
pass), and this is flagged for the owner.

## 14. Podcast

Podcast reads the dial, the pads and the shoulders itself and is on the ASSIGN exclusion list: K1 nudges the selected channel's level by 0.5 dB (3 dB with L1), K2 selects the channel, K1 press is REC / STOP (two presses), K2 press is MARK, the D-pad left / right nudges 0.5 dB, R1 is the next panel, keys 1-8 play pads, 9-12 pick the bank, 13 MARK, 14 PAUSE, 15 REC, 16 stops all pads. Every control is also on a 48 px touch target (`docs/PODCAST.md`).

**The platter (the first wide app that keeps it).** Podcast answers `App::platter`, so the shell does not pan with it (the platter-mode tile, 4.6, shows `PLATTER / APP USES`; the view is panned with R1, the edge strips, the bar and the background finger only; with the tile on `PANS VIEW` the app sees no hand). The platter **rides the focused control**, relatively (like the dial, never to the finger's absolute angle): the level of the selected channel by default (60 dB x FADER SPEED a turn, 21 dB at the default 35 %; K2, a tap on a channel or a finger on a fader focuses a level), or the slider touched last (its whole range x FADER SPEED a turn); yes / no and pick controls are not ridden. **L1 held = five times finer.** The value follows with a 35 ms slew (and the engine glides 30 ms more). A grab, a release or a change of focus never jumps the value; the ends clamp without winding up. Haptics: a spring detent at 0 dB (within 0.8 dB, 8 mN m / rad, torque limit 2.5 mN m; letting go inside it lands on exactly 0 dB) and walls at the range ends elsewhere (`ride.rs`; the numbers are estimates, never felt on a real motor). The keyboard overlay turns the motor off. Tests: `podcast::extra_tests` (steps to dB, no jump, slew, clamps, detent, ownership with `platter_owner_with`).

**Cleanup and export controls (SHOW / CLEANUP).** CLEANUP has an ENGINE pair (`CLASSIC (SPECTRAL)` / `RNNOISE (LEARNED)`) per channel; EXPORT MP3, the five rate buttons (128 K, 192 K, 256 K, 320 K, VBR), WITH STEMS and the SHOW / EPISODE name buttons (on-screen keyboard, 24 characters) are on SHOW; all are 48 px touch targets, and the MP3 button doubles as CANCEL while a job runs.

**Record quality (RECORD).** A seventh panel. Presets VOICE SMALL / STANDARD / HIGH / CUSTOM (`Act::RecPreset`; CUSTOM only reports), DEPTH (three buttons), RATE (three), ALL STEMS / MASTER ONLY, STEMS MONO / STEREO, MASTER STEREO / MONO (all `Act::Choice` on `G_REC_*` parameters), and an estimate line. Every button is a 48 px touch target and a stop of the D-pad / dial order like any other; none needs a gesture. R1 reaches the panel as the last of the seven.

