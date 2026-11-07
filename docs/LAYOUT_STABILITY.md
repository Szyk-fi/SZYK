# Layout stability of the play screen

Rule: **while you cycle the knobs, page, or change a value, nothing on the play screen moves.** Only the highlight, the
values and the content of a page change. Every control has a fixed slot.

Three things used to break it, all fixed at the source:

1. **A bank of two dials.** An app with an odd number of knob pages showed its last page as two dials where every other page
   showed four, so the dials of the screen re-flowed (Elements, Field, Master, Memories, Peaks, Radio, Sample Hunter, Scope,
   Shelves, Black Hole). `PlayKit::column` now always shows a whole bank: the last page of an odd count takes page 1 as its
   neighbour. An app with a single pair of dials stays a pair.
2. **A list that scrolls on every click.** The side list of an instrument screen (Arp, Chordsmith, Color Motion, Crowd, Face,
   Gesture, Keyboard, Projects, Retro, Prophet) kept the selection on its last row and moved all rows up by one on every
   step. `App::slint_windowed_rows` now moves one page at a time, like the full-width menu: row n is always in the same slot
   of its page. The old window also kept one scroll position for all apps; that is gone.
3. (Not a bug, listed so it is not "fixed" later.) A knob page that changes the *labels* of the dials re-centres each label
   over its dial. That is the content of the page, not a layout move.

## The checks

* `cargo test --release --bin portamax-sim layout_stability_audit` and `play_kit::tests::the_bank_keeps_four_dials_on_every_page`:
  every installed app, 24 presses of knob 1 (the pair's other dial, then the next pair): the number of dials never changes.
* `PORTAMAX_VERIFY=layout_stability cargo run --release --example slint_home_live -- --render-display DIR` (also part of the
  full render run): the same walk with the shell's own models, plus the list beside the knobs, which moves at most once per
  page and never changes its length while only the selection moves.
* Audit mode, for looking at pictures: `PORTAMAX_LAYOUT_REPORT=1 PORTAMAX_LAYOUT_DIR=dir` draws every app at 800x480, cycles the
  selection, the value and the knob focus, and writes the frames, a diff picture of every transition (changed 20 px cells in
  red, cells that change by themselves in blue) and `report.txt` (`MOVE` lines: blocks of the picture that are the previous
  frame shifted along one axis). The audit is evidence for a human; the asserts are the model checks above.
