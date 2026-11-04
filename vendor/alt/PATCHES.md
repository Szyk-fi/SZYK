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
