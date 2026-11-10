# Neural Amp capture library

The **LIBRARY** tab of the Neural Amp app lists every capture on the card, tells you what each one is and what it costs,
and loads it without a click. This page is for people who want to add their own captures.

## Where to put captures

Copy `.nam` files (Neural Amp Modeler captures, WaveNet or LSTM) or AIDA-X / RTNeural `.json` models into the card's
`nam/` folder. Sub-folders are fine, up to six levels deep, so `nam/Fender/clean/twin.nam` works. Cabinet impulse
responses (`.wav`) go in `nam/ir/` and show up in the CAB view. The older `amp/models/` folder is still read.

The first time the app runs it creates `nam/`, `nam/ir/` and `nam/README.txt` on the card. The README is
[`assets/amp/README-sd-nam.txt`](../assets/amp/README-sd-nam.txt); it says the same thing as this page.

## Captures are not included

Captures are recordings of somebody else's gear. Each one has its own author and its own licence; sites that share them
(TONE3000 and others) set their own terms. **No capture is bundled with the device or this repository** except two tiny
test models (the FACTORY group). The app has no network code and does not download anything: you copy files onto the card.

## What the library checks

The scan runs on a background thread (the audio thread never waits for it), reads every file, checks the JSON header and
builds the model once with the real core to see that it can run. Each file ends up as one of:

| Mark | Meaning |
| --- | --- |
| OK | Loads and runs. |
| HEAVY | Loads, with a warning: it needs more than 50 % of the real-time budget. |
| TOO HEAVY | Refused when you try to load it: it needs more than 80 % of the budget. |
| UNSUPPORTED | A good file the core does not run: ConvNet or Linear models, the newer A2 WaveNet features (per-layer kernel sizes, FiLM, grouped convolutions, a condition network), slimmable models, more than one channel, or a file over 32 MB. |
| CORRUPT | Not JSON, truncated, empty, no weights, or a weight count that does not match the architecture. |

A flagged file stays in the list (filter **ISSUES**) with the reason on the bottom line, and never stops the app. Files
that are not captures at all (a `settings.json`, hidden files, the `ir` folder) are ignored.

## Cost and the real-time budget

The cost of a capture is its multiply-adds per sample times its sample rate, as a share of one core of the target
processor: `macs x rate / (800 MHz x 2 MAC per cycle)`. A standard WaveNet is about 41 %. The cab, effects and the rest of
the system need the remainder, so a capture alone may use at most 80 % (refused above that) and is flagged HEAVY above 50 %.
The simulator is far faster than the target; the number is an estimate for the device, not a measurement of it.

## Browsing

Filter chips: ALL, AMP, PEDAL, PREAMP, DI, OTHER (from the file's `gear_type`), FAVS, RECENT and ISSUES. SORT cycles NAME,
GEAR, COST and RECENT. The search box (touch, or pad 16) opens a letter keyboard; every word typed must appear in the
name, make, model, tone type, file name or folder. The star at the left of a row marks a favourite. Tap a row to select
it and tap it again, or LOAD, to load it. Hardware: up/down picks, left/right changes the filter, knob 2 press loads,
joystick click toggles the favourite, pad 15 changes the sort and pad 16 opens the search.

Favourites, recents, the last filter and the last sort are kept in `nam/library.json` on the card. It is safe to delete.

## Loudness and swaps

With **Match** on, a capture that records its loudness (`metadata.loudness`) is brought to -18 dB, and one that records
the level it was made at (`metadata.input_level_dbu`) gets the difference between that and the device's input full scale,
limited to 12 dB each way. The device's full scale is **assumed** to be +12 dBu (`library::DEVICE_FS_DBU`); it has not been
measured on the hardware.

Loading another capture while the neural amp sounds is a crossfade: the new model is built off the audio thread, then runs
beside the old one on the live input for its receptive field so that its state is that of a model that has been playing,
and the two are crossfaded over 20 ms. Nothing is allocated or locked on the audio thread. If two captures together
would not fit the budget (their shares add to more than 95 %), the swap goes through a short silence instead.

## Testing

`cargo test --release --bin portamax-sim apps::amp_neural` covers the scan (good, corrupt and unsupported files), the
filters, search and sorts, persistence, the budget refusal, the swap (largest sample step across a swap against the steady
state of the two captures, and against a hard cut), allocation-free swaps, and the touch and hardware controls.
`tools/nam_demo_card.py OUT` writes a demo card for pictures (`PORTAMAX_SD_DIR=OUT PORTAMAX_AMP_VIEW=library
PORTAMAX_NAM_STATE=chip=amp,sort=cost,sel=2`).
