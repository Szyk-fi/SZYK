# The showcase film and stills

The site's `showcase.html` is built from renders of the real Slint console, made offline by the simulator.

```sh
# 1. The picture and the mix (about 7 minutes). Writes work/showcase/film/showcase-silent.mp4 and showcase.wav
cargo run --example slint_home_live -- --render-showcase work/showcase/film
#    SHOWCASE_AUDIO_ONLY=1 skips the picture while tuning the music; SHOWCASE_SOLO=<App> mutes the rest.

# 2. One picture per app (screen and console). Only the ROVE sample pack is visible to Sorter and Chop.
cargo run --example slint_home_live -- --render-stills work/showcase/stills2

# 3. Master, caption and mux into work/showcase/ROVE-showcase.mp4, then build the page
python3 site/tools/make_showcase.py
```

The film is a scripted performance (`examples/slint_common/showcase.rs`): C minor, 82 BPM. Pulsar (Lo-Fi), Voltage
("After Hours Sub"), Dexed ("Dream EP"), Plaits (String engine) and Anemone play from their own pads, mixed through
the real `MixBus`, and every frame is the real `LiveHomeScreen` drawn with the software renderer. The audio is
mastered with ffmpeg (EQ, gentle compression, -16 LUFS) and captions are overlaid at the mux step. The 1920x1080
canvas, captions and mastering chain live in the commands in AGENTS.md's 2026-10-17 showcase entry.
