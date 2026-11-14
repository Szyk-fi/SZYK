# Runnel: a tracker

Runnel is a tracker for the Rove: a vertical grid where each column is a track and each row is a sixteenth note. A cell holds
a note, an instrument slot, a volume and one effect command. Patterns of 16, 32 or 64 rows are chained into a song order and
played by the project clock.

**Name.** A runnel is a small channel that water runs down; the song runs down eight of them. The name is in no other
app (searched in `src`, `apps`, `docs`, `assets`, `examples`, `attic` and AGENTS.md) and is not a music product I know of.
The id is `runnel`.

This page is a first draft written with the engine; it is completed with the screens.

## What exists in this commit

- `model.rs`: the project (8 tracks, 32 patterns of 16, 32 or 64 rows, an order list of up to 64, 8 instrument slots per track).
- `engine.rs`: the audio. Drums are the Analog Drums voices, BASS is the Acid Lab bass, KEYS, LEAD and PLUCK are Cairn's
  six-voice poly, SPACE is the shared room, the master is Acid Lab's limiter.
- Six effect commands on the six ticks of a row: SLIDE, ARPEGGIO, RETRIGGER, CHANCE, CUT, DELAY.
- `songs.rs`: three starter songs and a blank one. `files.rs`: slots and WAV export (Cairn's writer).
