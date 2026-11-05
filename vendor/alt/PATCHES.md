# Alternate firmware sources (vendor/alt)

Community firmwares for Mutable Instruments modules whose licence allows it (MIT; see docs/MI_ALT_FIRMWARE.md).
Used as published, with these mechanical changes only, so a re-sync can redo them:

## parasites/ (Matthias Puech's "Parasites", https://github.com/mqtthiqs/parasites, commit in `UPSTREAM_COMMIT.txt`)

- Licence: MIT. The repository has no LICENSE file; every source file carries the MIT notice "(c) Emilie Gillet" and the
  project page (mqtthiqs.github.io/parasites) says "licenced under the MIT Licence". Source headers are kept.
- What is vendored: `pclouds/` (clouds/dsp + resources + drivers/debug_pin.h), `ptides/` (tides/generator.*, resources.*),
  `pstmlib/` (the Parasites' fork of stmlib at the commit in `pstmlib/UPSTREAM_COMMIT.txt`: dsp, utils, algorithms, fft).
  The Parasite needs *its own* stmlib (it uses `Crossfade106`, `Interpolate626`, `Random::GetGeometric`... that the stock
  stmlib lacks), so it is a separate copy rather than a patch of `vendor/eurorack/stmlib`.
- Change 1 (include paths): `#include "clouds/..."`, `"tides/..."`, `"stmlib/..."` became `"pclouds/..."`,
  `"ptides/..."`, `"pstmlib/..."` (sed over the copied files), so a Parasite file can never pick up the stock
  header of the same name.
- Change 2 (namespaces): not edited in the files. The bridges are built with `-Dclouds=pclouds -Dtides=ptides
  -Dstmlib=pstmlib` (`vendor/bridge/*_parasite.defines`), which renames the C++ namespaces at compile time, so the Parasite
  and the stock engine link into one binary without clashing symbols (`pclouds::`, `ptides::`, `pstmlib::`).
- Change 3: `-Wno-c++11-narrowing` (the Parasite assigns floats to bools in brace initialisers; clang 17+ rejects it).
  Behaviour is the usual non-zero-is-true.
- Change 4 (`pstmlib/utils/random.{h,cc}`): `rng_state_` is `thread_local`. In the firmware it is one global on a single core; in
  the sim several instances and threads (and the tests) would draw from one shared sequence. Per thread it is the same
  generator, deterministic from a seed. Tests that depend on its numbers seed it.

## Sheep (no copy: `vendor/bridge/tides1_sheep.{sources,defines}`)

Sheep is the stock `vendor/eurorack/tides` source built with its own `WAVETABLE_HACK` switch. It is compiled a second time
with `-Dtides=sheep -Dstmlib=sstmlib` so it links beside the stock generator.

## Golden references and the compiler

`tools/golden/tides1p_make.sh` and `tides1s_make.sh` build independent C++ references (no bridge) and rewrite
`tests/golden/tides1p.out` / `tides1s.out`. They compile with **-O3 like the bridge**: the Tides generators contain
optimisation-dependent behaviour (the Sheep and Parasite results differ between -O1 and -O3 from the same source), so a
reference only compares sample for sample when built with the same optimisation level as the library.

## Parasite golden scope
The Tides Parasite golden covers the function (0) and random (2) feature cases, 7 in all. The harmonic feature (1) cases are excluded: their sample hash differed between the C++ reference, a standalone driver and the bridge, and was flaky under test load, while end-of-attack, min and max agreed. The cause was not found (zero-initialising the stack did not help; it looks like layout-dependent behaviour in the vendored harmonic code). The harmonic mode is covered by behavioural tests only (it differs from stock and is not silent).

## dmc/ (Dead Man's Catch, Tim Churches' Peaks firmware, https://github.com/timchurches/Mutated-Mutables `peaks/`, commit b9b222e26b1f75ffc48111ea06c8d8eb71c884f5, 2020-04-11)

- Licence: MIT. Every vendored file (`dpeaks/**`: drums, modulations, number_station, pulse_processor, processors, resources) carries the MIT notice "(c) Emilie Gillet" (and Tim Churches where he changed it); the repository has no LICENSE file. The same repository's `braids/envelope.h` is GPL-3.0 (see docs/MI_ALT_FIRMWARE.md, Bees-in-the-Trees): nothing from `braids/` is vendored. Names: the app row says "Dead Man's Catch", never "Mutable Instruments Dead Man's Catch".
- What is vendored: the DSP only (no drivers, UI, calibration, bootloader, tests, hardware). Used as published, with these mechanical changes:
- Change 1 (include paths): `#include "peaks/..."` became `"dpeaks/..."` (sed over the copy).
- Change 2 (namespaces): not edited in the files; the bridge is built with `-Dpeaks=dpeaks -Dstmlib=dstmlib` (`vendor/bridge/peaks_dmc.defines`) so it links beside the stock Peaks.
- Change 3 (`dpeaks/dstmlib/utils/random.{h,cc}`): a copy of the stock stmlib `Random` with `rng_state_` made `thread_local` (the same change as the Parasites' fork, for the same reason: the sim runs several instances and threads, and the reference test needs a deterministic sequence). The DMC sources include this copy instead of `stmlib/utils/random.h`.
- Change 4: `-Wno-c++11-narrowing`, as for the Parasites.
- The firmware is built on the Peaks of 2015-2016, not the final stock Peaks: DMC's `Processors` has 26 functions in its own order (`dpeaks::PROCESSOR_FUNCTION_*`), so the app keeps a separate function list for it.
- Upstream defect worked around in the bridge, source untouched: `ByteBeats::Process` (and the randomised drums' shared code path) writes `kDownsample` samples per input sample and counts the room left with an unsigned `size-- > 0`, so a call whose `size` is not a multiple of the downsampling group writes past the end of the buffer (AddressSanitizer: stack-buffer-overflow on the unmodified source). The firmware only ever calls it with blocks of 8; `dmcpeaks_render` does the same (whole blocks of 8 with per-sample gate flags), where the stock Peaks bridge calls `Process` one sample at a time.
- Golden: `tools/golden/peaks_dmc_ref.cc` + `peaks_dmc_make.sh` (independent program, -O3, same sources) rewrite `tests/golden/peaks_dmc.out`; 14 cases over 14 of the 26 functions and both processors.

## mini_elements/ (Rings Mini-Elements, Lyle Mills' Rings firmware, https://github.com/lylepmills/eurorack `rings/`, commit in `UPSTREAM_COMMIT.txt`)

- Licence: MIT. Every vendored file (`mrings/dsp/**`, `mrings/resources.*`) carries the MIT notice "(c) Emilie Gillet"; the only GPL header in the same directory is `rings/test/rings_test.cc`, which is not vendored.
- Vendored: `rings/dsp/` (all of it, including Mini-Elements' `exciter`, `tube`, `oscillator.h`, `fx/diffuser.h`) and `rings/resources.{cc,h}`. The stock `stmlib` the repository carries is identical to the vendored one, so the shared `vendor/eurorack/stmlib` is used (only `units.cc` and the `Random` copy below are compiled a second time under `-Dstmlib=mstmlib`).
- Change 1 (include paths): `"rings/..."` became `"mrings/..."`. Change 2 (namespaces): `-Drings=mrings -Dstmlib=mstmlib` in `vendor/bridge/rings_mini.defines`. Change 3: `-Wno-c++11-narrowing`. Change 4 (`mrings/mstmlib/utils/random.{h,cc}`): a copy of the stock `Random` with `rng_state_` made `thread_local` (as for the Parasites and Dead Man's Catch); the Mini-Elements sources include this copy.
- This firmware runs the engine at 32 kHz (its `dsp.h` sets `kSampleRate = 32000`, the stock Rings is 48 kHz), so the app runs it through its own `RateBridge`.

## qstages/ (qiemem's Stages firmware, https://github.com/qiemem/eurorack `stages/`, commit in `UPSTREAM_COMMIT.txt`)

- Licence: MIT. Checked file by file (2026-11-05): every vendored DSP file carries the MIT notice "(c) Emilie Gillet"; `modes.h` (a seven-value enum by joeSeggiola/qiemem) has no notice of its own, the repository's README states "Code (STM32F projects): MIT" and the file is in the same STM32 tree; the GPL headers in the same directory are in `stages/test/` only (not vendored). Names: the app row says "qiemem", never "Mutable Instruments".
- Vendored: `segment_generator.{cc,h}`, `modes.h`, `quantizer.{cc,h}`, `quantizer_scales.h`, `oscillator.h`, `variable_shape_oscillator.h`, `braids_quantizer.{cc,h}`, `resources.{cc,h}`, `envelope_utils.h`, `delay_line_16_bits.h`, and qiemem's own `tides2/ramp/{ramp_extractor.{cc,h},ratio.h}` (they differ from the stock Tides 2 copy; vendored here as `qstages/ramp/`). Not vendored: everything bound to the module (`stages.cc`, `chain_state.*`, `ui.*`, `settings.*`, `cv_reader.*`, `drivers/`, `envelope*.*`, `factory_test.*`, `io_buffer.h`).
- Change 1 (include paths): `"stages/..."` became `"qstages/..."`, `"tides2/ramp/..."` became `"qstages/ramp/..."`, `"stmlib/utils/random.h"` became `"qstages/qstmlib/utils/random.h"` (sed over the copy). The pinned stmlib (7937b83) is identical to the shared `vendor/eurorack/stmlib` except `dsp/atan.h`, which Stages does not use, so the shared one serves; `plaits/dsp/oscillator/oscillator.h` is also identical to the shared copy.
- Change 2 (namespaces): `-Dstages=qstages -Dstmlib=qstmlib -Dtides=qtides -Dplaits=qplaits` (`vendor/bridge/qstages.defines`), so it links beside the stock Stages.
- Change 3 (`qstages/qstmlib/utils/random.{h,cc}`): a copy of the stock `Random` with `rng_state_` `thread_local`, as for the Parasites and Dead Man's Catch.
- Not edited otherwise. The bridge (`vendor/bridge/qstages_bridge.cc`) re-implements `ChainState::cv_slider` (the slider/CV windowing, bipolar scaling, attenuation and quantisation done before the generator sees a value); the reference program does the same arithmetic independently for the cases it covers.
- Golden: `tools/golden/qstages_ref.cc` + `qstages_make.sh` rewrite `tests/golden/qstages.out`; 14 cases (ADSR group, free/tap/audio/bipolar LFOs, decay, random LFO, Turing, rise-and-fall, attenuverter, sample and hold, probabilistic gate, sequencer, pulse); the cases keep the gate constant per block of 8 and use settings where the bridge's pre-processing is the identity or the reference reproduces it (no quantiser scale and no slow/fast envelope range; those are covered by behavioural tests only).

## kammerl/ (Julius Kammerl's Clouds, https://github.com/jkammerl/eurorack `clouds/`, 2017, commit in `UPSTREAM_COMMIT.txt`)

- Licence: MIT. Checked file by file (2026-11-05): every DSP file has the MIT notice; `kammerl_player.h` and `spectral_coulds_transformation.h` carry "(c) Julius Kammerl" with the MIT text; `kammerl_player.cc` has no notice (the implementation of that header, same author); no GPL header in `clouds/dsp`. The fork has no separate LICENSE file; its README keeps upstream's "Code (STM32F projects): MIT".
- Vendored: `clouds/dsp/**`, `clouds/resources.{cc,h}`, `clouds/drivers/debug_pin.h` as `kclouds/`, and the 2017 stmlib the fork pins (commit 27b3904, `kstmlib/`: dsp, utils, algorithms, fft, LICENSE). This Clouds is older than the stock one and its API differs everywhere, so it cannot use the shared stmlib. `kstmlib/utils/murmurhash3.h` (public domain) and `crc32.h` (free-use notice) were removed as unused.
- Change 1 (include paths): `"clouds/..."` became `"kclouds/..."`, `"stmlib/..."` became `"kstmlib/..."`. Change 2: `-Dclouds=kclouds -Dstmlib=kstmlib` (`vendor/bridge/clouds_kammerl.defines`). Change 3 (`kstmlib/utils/random.{h,cc}`): `rng_state_` is `thread_local`. Change 4: `-Wno-c++11-narrowing`.
- The bridge (`vendor/bridge/clouds_kammerl_bridge.cc`) does what `clouds/cv_scaler.cc` does from the panel to the Kammerl parameters: dry/wet -> probability, stereo spread -> clock divider, feedback -> pitch mode, reverb -> distortion, texture -> slice modulation, density -> size modulation, pitch (centred) -> Kammerl pitch; slice selection (the texture CV) is held at 0.
- Golden: `tools/golden/clouds_kammerl_ref.cc` + `clouds_kammerl_make.sh` rewrite `tests/golden/clouds_kammerl.out`; 8 cases over the five modes (input: a fixed integer sawtooth; trigger high for the first 4 of every 16 blocks of 32).

## palette/ (Plaits Palette, Lyle Mills / Rubato Audio's Plaits fork, https://github.com/lylepmills/eurorack `plaits/`, commit in `UPSTREAM_COMMIT.txt`)

- Licence: MIT; the per-file table and the statement that covers the eight files with no licence text are in `palette/NOTICE.md` (not repeated here).
- Vendored: the include closure of the default recipe (127 files: `plaits/dsp/**` as committed, including the generated `dsp/engine_config.h`, `build_config.h`, `section_marks.h`, `user_data.h`, `user_data_region.h`, `resources.{cc,h}`) as `pplaits/`. The other 165 files of `plaits/dsp` (engines of other recipes) and everything bound to the module are not vendored. Upstream's `generate_engine_config.py` was not run; the committed `engine_config.h` is used. The fork's stmlib is byte-identical to the shared `vendor/eurorack/stmlib`, so that copy is used.
- Change 1 (include paths): `"plaits/..."` became `"pplaits/..."` and `"stmlib/utils/random.h"` became `"pstmlib/utils/random.h"` (sed over the copy). Change 2 (namespaces): `-Dplaits=pplaits -Dstmlib=pstmlib` (`vendor/bridge/plaits_palette.defines`), so it links beside the stock Plaits. Change 3 (`pstmlib/utils/random.{h,cc}`): a copy of the stock `Random` with `rng_state_` `thread_local`, as for the other forks. Change 4: `-Wno-c++11-narrowing`.
- Change 5 (`pplaits/dsp/physical_modelling/resonator.cc`, lines 171-172): two hexadecimal floating-point literals replaced by the same values in decimal (they are rejected under `-std=c++14` by GCC). No other source edit.
- The bridge (`vendor/bridge/plaits_palette_bridge.cc`) zeroes `Patch` and `Modulations` (all firmware options at factory values), sets `trigger_patched`, clamps the engine to the compiled table and renders in chunks of `kMaxBlockSize` (24). Build flag limitation: only the default recipe's engine set is compiled; the macros that select other recipes are not defined.
- Golden: `tools/golden/plaits_palette_ref.cc` + `plaits_palette_make.sh` (independent program, -O3, same sources; Voice storage zero-filled to mimic `new Handle()`) rewrite `tests/golden/plaits_palette.out`; 54 cases (24 engines plucked, 24 held, 6 knob extremes).
