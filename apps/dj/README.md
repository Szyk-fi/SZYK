# ROVE DJ — desktop companion

The full DJ controller sketches from the earlier design conversation were
inline browser prototypes; there was no retrievable original standalone
source file to install. This revision is a new, working two-deck companion
foundation, not a byte-for-byte recovery of those prototypes.

## Launch

Run the latest simulator and open Utilities > DJ > DJ workstation.
Press SELECT to launch the companion using the OS default HTML opener.

On macOS, the same page opens without the simulator:

```sh
open apps/dj/ROVE_DJ.html
```

Load a local track per deck, press Play on each deck, and move the
crossfader. The overview waveforms are computed from decoded audio,
not simulated. Click a waveform to seek. Enter both tracks' original
BPM values and press Match Other to adjust a deck's playback speed to
the other deck's effective tempo. Beat alignment is manual. Set or
recall four cues per deck. Loop In then Loop Out records a media-time
loop. EQ, deck gain, master gain and equal-power/linear/cut fader curves
control the real Web Audio signal chain. Output and deck meters use
actual time-domain RMS. Portrait and landscape layouts share controls.

This is a desktop browser companion, not a native ROVE audio engine.
Audio reaches the browser's own output, not the ROVE mixer, PSYCHE bus
or physical headphone cue. The ROVE transport does not control it.
There is no physical motor/platter tracking, reverse playback,
sample-accurate scratching/looping, automatic BPM/beatgrid analysis,
stem separation, or four-deck performance in this revision. Native
hardware and full DJ prototype feature migration remain outstanding.
Waveform decoding is skipped above 80 MB to reduce memory usage;
playback support depends on browser codecs.

## Verification

The exact committed HTML JavaScript passed syntax parsing and eleven
isolated checks for crossfader endpoints, equal-power center, linear/cut
curves, manual tempo match, invalid tempo, seek bounds and time display.
The manifest and factory signature match the automatic app discovery
contract. Native Rust compilation, actual browser audio playback and
UI interactions were not executed here. A browser integration test
is provided for a local Playwright environment.

Do not treat the browser output as a native mixer source; the launcher
declares no ports. Close the browser tab or press Stop Both Decks
to stop playback independently of the simulator.
