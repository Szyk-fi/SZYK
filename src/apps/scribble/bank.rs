//! Scribble's factory presets: a name, the mode it is for, a word for its character, what it is, and the settings
//! that differ from the defaults. `assets/presets/scribble.json` is written from this table by a test
//! (`PORTAMAX_WRITE_SCRIBBLE_BANK=1 cargo test --release --lib apps::scribble::tests::the_factory_bank`).

use super::model::*;

pub const CATEGORIES: [&str; 7] = ["Scratch", "Reel", "Crank", "Bow", "Grain", "Step", "Dial"];

pub type Preset = (&'static str, &'static str, &'static str, &'static str, &'static [(usize, i32)]);

pub const PRESETS: &[Preset] = &[
    ("Slipmat", "Scratch", "loose", "33 with a light motor: a finger stops the platter and it takes a third of a second to come back. The fader shuts in the last quarter of the hand's reach.", &[(P_MODE, M_SCRATCH), (S_SPEED, 0), (P_TORQUE, 3), (S_CURVE, 1)]),
    ("Forty-Five", "Scratch", "bright", "The same sound a third faster and higher, as a 33 played at 45.", &[(P_MODE, M_SCRATCH), (S_SPEED, 1), (P_TORQUE, 3)]),
    ("Hard Cut", "Scratch", "sharp", "A strong motor that is back at speed at once and a fader that is a switch: for cuts and chirps.", &[(P_MODE, M_SCRATCH), (S_SPEED, 0), (P_TORQUE, 30), (S_CURVE, 2), (S_FADE, 1)]),
    ("Heavy Deck", "Scratch", "slow", "The weakest motor: the platter leans into its speed and every touch drags the pitch. The fader is a long smooth fade.", &[(P_MODE, M_SCRATCH), (S_SPEED, 0), (P_TORQUE, 1), (S_CURVE, 0), (S_FADE, 8)]),
    ("By Hand", "Scratch", "free", "FREE: the motor is off and the platter is yours. Nothing sounds until you turn it.", &[(P_MODE, M_SCRATCH), (S_SPEED, 2)]),
    ("Tape Stop", "Reel", "smooth", "Another app's sound on the tape. Hold the platter and it winds down over half a second; let go and it plays a quarter faster until it has caught up.", &[(P_MODE, M_REEL), (R_CATCH, 0), (R_RATE, 25), (R_FALL, 500)]),
    ("Snap Back", "Reel", "tight", "Hold or throw the platter, and the moment it is back at speed the sound is back at the present: for stops and spin-backs in time.", &[(P_MODE, M_REEL), (R_CATCH, 1), (R_FALL, 150), (P_TORQUE, 20)]),
    ("Fall Behind", "Reel", "echo", "STAY: whatever the platter loses stays lost, so the sound you hear is the sound from a moment ago.", &[(P_MODE, M_REEL), (R_CATCH, 2), (R_FALL, 300)]),
    ("Lullaby", "Crank", "gentle", "A music box in A minor pentatonic: turn the platter and the tune plays at the speed you turn it. The pads add and take out pins.", &[(P_MODE, M_CRANK), (C_TUNE, 0), (C_MOTOR, 0), (C_DECAY, 60)]),
    ("Clockwork", "Crank", "steady", "A running figure with the motor keeping the pace you last turned at: wind it up and let go.", &[(P_MODE, M_CRANK), (C_TUNE, 1), (C_MOTOR, 1), (C_DECAY, 30), (C_TONE, 80)]),
    ("Blank Drum", "Crank", "empty", "No pins. AUTO turns the drum once every two bars of the tempo while the transport runs; each pad sets a pin as it passes.", &[(P_MODE, M_CRANK), (C_TUNE, 4), (C_MOTOR, 2)]),
    ("Low String", "Bow", "dark", "A bowed string: hold a pad and turn the platter. Slow is quiet, fast is loud, and the platter drags as the note sings.", &[(P_MODE, M_BOW), (B_BODY, 0), (B_GRIP, 1), (B_DRAG, 50), (B_SPACE, 25)]),
    ("Glass", "Bow", "clear", "A rubbed glass an octave up with a long room: turn slowly and evenly.", &[(P_MODE, M_BOW), (B_BODY, 1), (B_GRIP, 0), (B_OCT, 1), (B_SPACE, 55), (B_DRAG, 30)]),
    ("Singing Bowl", "Bow", "slow", "A bowl with its two close modes beating against each other. A firm grip and the full drag: it resists as it rings.", &[(P_MODE, M_BOW), (B_BODY, 2), (B_GRIP, 1), (B_SPACE, 40), (B_DRAG, 100)]),
    ("Frozen", "Grain", "still", "Touch the platter and the sound stops where it is and goes on sounding. Turn it slowly to move through the sound.", &[(P_MODE, M_GRAIN), (G_SIZE, 120), (G_DENS, 20), (G_SPREAD, 15)]),
    ("Dust", "Grain", "sparse", "Short grains, few of them, scattered wide: the sound in pieces.", &[(P_MODE, M_GRAIN), (G_SIZE, 30), (G_DENS, 12), (G_SPREAD, 60)]),
    ("Slow Drift", "Grain", "moving", "Long grains and the motor at 1 rpm: with HOLD on, the whole sound passes in a minute.", &[(P_MODE, M_GRAIN), (G_SIZE, 300), (G_DENS, 16), (G_SPREAD, 25), (G_MOTOR, 1)]),
    ("Sixteen", "Step", "plain", "An empty bar of sixteen steps. Stopped, turn the platter a click at a time and place notes with the pads; running, the platter is the playhead.", &[(P_MODE, M_STEP), (ST_LEN, 0), (ST_DETENT, 60)]),
    ("Two Bars", "Step", "long", "Thirty-two steps, one turn every two bars, light clicks and short notes.", &[(P_MODE, M_STEP), (ST_LEN, 1), (ST_DETENT, 35), (ST_GATE, 40)]),
    ("Bend Wheel", "Dial", "sprung", "A wheel that springs back to its middle, a quarter turn for its whole range: send it to a pitch or a filter and let go.", &[(P_MODE, M_DIAL), (D_FEEL, 2), (D_TURN, 0), (D_STRENGTH, 70)]),
    ("Twelve Clicks", "Dial", "stepped", "A wheel that clicks through twelve values in half a turn.", &[(P_MODE, M_DIAL), (D_FEEL, 1), (D_TURN, 1), (D_STEPS, 12)]),
    ("End To End", "Dial", "plain", "A wheel with a wall at each end, one turn from 0 to 100.", &[(P_MODE, M_DIAL), (D_FEEL, 3), (D_TURN, 2)]),
];
