#!/usr/bin/env python3
"""Builds the showcase page from the offline Slint renders.

Inputs (made by the simulator, see docs/SHOWCASE.md):
  work/showcase/stills2/<app>-console.png   one picture of the real Slint console per app
  work/showcase/ROVE-showcase.mp4           the film, with sound
Outputs: site/showcase.html and site/assets/showcase/*.
"""
from pathlib import Path
import html, shutil, subprocess
from PIL import Image

root = Path(__file__).resolve().parents[2]
site = root / "site"
stills = root / "work/showcase/stills2"
film = root / "work/showcase/ROVE-showcase.mp4"
out = site / "assets/showcase"
out.mkdir(parents=True, exist_ok=True)

# (file slug, name, one honest line, group)
APPS = [
    ("plaits", "Plaits", "The Mutable Instruments Plaits voice, 24 engines, with a live oscilloscope. Its engine LED colours follow the bank.", "Instruments"),
    ("voltage", "Voltage", "A subtractive analog synth with live oscillator, filter and envelope views.", "Instruments"),
    ("dexed", "Dexed", "Six-operator FM from the DX7 engine, with a factory bank of original voices.", "Instruments"),
    ("anemone", "Anemone", "Generative orbits that play notes. Pick a scale and it plays itself.", "Instruments"),
    ("wisp", "Wisp", "An XY touch synth: pitch left to right, tone bottom to top, locked to a scale.", "Instruments"),
    ("chordsmith", "Chordsmith", "Whole chords from single pads, in any key and mode.", "Instruments"),
    ("nebula", "Nebula", "Particles fall through gravity wells and play a generative voice.", "Instruments"),
    ("constellation", "Constellation", "A harmonic orrery: voices on orbits, drawn from the engine's own geometry.", "Instruments"),
    ("dream", "Dream", "Four moods, one generator: touch Calm, Tension, Chaos or Release.", "Instruments"),
    ("orbit", "Orbit", "Sixteen voices on four rings, each ring dividing time differently.", "Instruments"),
    ("vistas", "Vistas", "A cinematic chord generator that composes in moods.", "Instruments"),
    ("pulsar", "Pulsar", "A generative drum machine: 30 genres, eight lanes and an editable step grid.", "Sequencing"),
    ("turing-machine", "Turing Machine", "A looping shift register that evolves melodies as you loosen it.", "Sequencing"),
    ("teletype", "Teletype", "The Teletype scripting language for patterns and control voltage.", "Sequencing"),
    ("oandc", "O&C", "The Ornaments & Crimes eurorack firmware, running as the module's own code.", "Sequencing"),
    ("norns", "Norns", "Original Norns Lua scripts, with the native audio engine.", "Sequencing"),
    ("chop", "Chop", "A sampler: slice, play and loop. Shown with the ROVE sample pack loaded onto its pads.", "Samples"),
    ("sorter", "Sorter", "Sorts a whole library by how it sounds, and lets you walk the map.", "Samples"),
    ("timbre-map", "Timbre Map", "A neural map of instrument timbres: slide across it and morph.", "Samples"),
    ("clouds", "Clouds", "The Mutable Instruments Clouds granular processor.", "Effects"),
    ("beads", "Beads", "Granular texture from the Mutable Instruments Beads engine.", "Effects"),
    ("umbra", "Umbra", "A 24-algorithm glitch and texture multi-effect.", "Effects"),
    ("vector-filter", "Vector Filter", "A resonant filter you play in three dimensions.", "Effects"),
    ("scope", "Scope", "Live analysis of any app's audio.", "Effects"),
]
GROUPS = ["Instruments", "Sequencing", "Samples", "Effects"]


def webp(src: Path, dst: Path, q=88):
    Image.open(src).convert("RGB").save(dst, "WEBP", quality=q, method=6)


figs = {g: [] for g in GROUPS}
for slug, name, line, group in APPS:
    src = stills / f"{slug}-console.png"
    if not src.exists():
        print("missing", src)
        continue
    dst = out / f"{slug}.webp"
    webp(src, dst)
    thumb = out / f"{slug}-screen.webp"
    webp(stills / f"{slug}.png", thumb, 90)
    figs[group].append(
        f'''      <figure class="shot">
        <button type="button" class="shot__open" data-src="assets/showcase/{slug}.webp" data-title="{html.escape(name)}" aria-label="Enlarge {html.escape(name)}">
          <img src="assets/showcase/{slug}-screen.webp" width="800" height="480" loading="lazy" decoding="async" alt="The ROVE console running {html.escape(name)}: {html.escape(line)}">
        </button>
        <figcaption><b>{html.escape(name)}</b><span>{html.escape(line)}</span></figcaption>
      </figure>'''
    )

for slug in ("home", "boot-szyk", "boot-rove"):
    if (stills / f"{slug}-console.png").exists():
        webp(stills / f"{slug}-console.png", out / f"{slug}.webp")

shutil.copy(film, out / "ROVE-showcase.mp4")
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-ss", "12", "-i", str(film), "-frames:v", "1", "-vf", "scale=1600:-1", "-q:v", "3", str(out / "poster.jpg")], check=True)

# (slug, title, one line). Music is original, played on the real apps by a script.
SONGS = [
    ("boombap", "Boom bap", "90 BPM, A minor. Chop plays a dusty kit and 808 bass from the ROVE pack, loose like an MPC: snares a hair early, kicks a hair late, swung hats. Wurlitzer-style keys, horn hits and a plucked line."),
    ("funk", "Funk", "100 BPM, E dorian. A clavinet comping in sixteenths, a mono bass line, short synth horn hits and Pulsar's funk groove."),
    ("synthpop", "Synthpop", "128 BPM, D major. Electro drums, an FM bass, held chords played by the arpeggiator through a low-pass filter, and a wavetable hook."),
    ("jungle", "Jungle", "165 BPM, F minor. Chopped breaks, a half-time sub, FM strings and a phase-distortion lead."),
    ("deephouse", "Deep house", "120 BPM, C minor. Off-beat brass stabs, a plucked FM bass and a waveshaped hook."),
    ("ambient", "Ambient", "60 BPM, C major. No drums: a warm pad, a choir drone, a slow melody and a bed of vinyl crackle."),
]
songs = ""
for slug, title, line in SONGS:
    src = root / f"work/showcase/tr/{slug}/{slug}.mp4"
    if not src.exists():
        print("missing", src); continue
    shutil.copy(src, out / f"{slug}.mp4")
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-ss", "30", "-i", str(src), "-frames:v", "1", "-vf", "scale=960:-1", "-q:v", "4", str(out / f"{slug}-poster.jpg")], check=True)
    size = (out / f"{slug}.mp4").stat().st_size / 1e6
    songs += f'''      <figure class="song">
        <video controls preload="none" playsinline poster="assets/showcase/{slug}-poster.jpg" aria-label="{html.escape(title)}, played on the ROVE apps">
          <source src="assets/showcase/{slug}.mp4" type="video/mp4">
          <a href="assets/showcase/{slug}.mp4">Download the video (MP4, {size:.0f} MB).</a>
        </video>
        <figcaption><b>{html.escape(title)}</b><span>{html.escape(line)}</span></figcaption>
      </figure>
'''

sections = "\n".join(
    f'''    <h3 class="shots__h">{g}</h3>
    <div class="shots">
{chr(10).join(figs[g])}
    </div>'''
    for g in GROUPS
)

page = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>The real interface | ROVE by SZYK</title>
<meta name="description" content="Pictures and a film of the real ROVE interface. Every screen and every sound comes from the simulator running the same app engines as the device.">
<meta name="theme-color" content="#0C0D0E">
<meta name="indiegogo-url" content="https://www.indiegogo.com/">
<meta property="og:title" content="The real ROVE interface">
<meta property="og:description" content="A film and a gallery from the real ROVE simulator: the actual interface and the actual app engines.">
<meta property="og:image" content="assets/showcase/poster.jpg">
<meta property="og:type" content="website">
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;700&family=Space+Grotesk:wght@400;500;600;700&display=swap">
<link rel="stylesheet" href="styles.css?v=1792300000">
</head>
<body>
<a class="skip" href="#main">Skip to content</a>

<header class="site-header dark">
  <div class="wrap">
    <a class="brand" href="index.html" aria-label="SZYK, home"><img src="assets/szyk-logo-light.svg" alt="SZYK" width="111" height="26"></a>
    <nav class="nav" aria-label="Main">
      <a href="index.html#play">Try it</a>
      <a href="index.html#why">Why ROVE</a>
      <a href="index.html#build">Build your own</a>
      <a href="index.html#specs">Specs</a>
      <a href="showcase.html" aria-current="page">Showcase</a>
      <a class="btn btn--sm" data-igg href="https://www.indiegogo.com/">Back it on Indiegogo</a>
    </nav>
  </div>
</header>

<main id="main">

<section class="hero dark show-hero" id="top">
  <div class="wrap">
    <p class="eyebrow">Showcase</p>
    <h1>The real interface.</h1>
    <p class="lede">None of this is a mock-up. Every picture and every sound on this page comes from the ROVE simulator: the same interface and the same app engines the device runs, played by a script and drawn off-screen.</p>
  </div>
</section>

<section class="section dark show-film" aria-labelledby="film-h">
  <div class="wrap">
    <h2 id="film-h">A song, played on the apps.</h2>
    <p class="lede">An 82 BPM lo-fi piece in C minor. Pulsar plays the drums, Voltage the bass, Dexed the electric piano, Plaits the tune and Anemone the bells, each one played from its own pads and mixed by the real engine.</p>
    <figure class="film">
      <video controls preload="metadata" playsinline poster="assets/showcase/poster.jpg" aria-describedby="film-d">
        <source src="assets/showcase/ROVE-showcase.mp4" type="video/mp4">
        Your browser can't play this video. <a href="assets/showcase/ROVE-showcase.mp4">Download it (MP4, 5 MB).</a>
      </video>
      <figcaption id="film-d">1 min 25 s, with sound. It opens on the SZYK and ROVE boot screens, then the console picks up one app at a time: Pulsar's lo-fi shuffle, a Voltage sub bass, Dexed's Dream EP chords, a Plaits string lead, Anemone's generative bells and the Mixer, before everything fades out.</figcaption>
    </figure>
    <p class="show-note">The film is rendered, not recorded: the apps run faster than real time into a mix, and the console is drawn frame by frame, so nothing depends on a screen or a sound card. The notes and the pad presses are written out as a score, and every sound is the engine's own.</p>
  </div>
</section>

<section class="section dark show-songs" aria-labelledby="songs-h">
  <div class="wrap">
    <h2 id="songs-h">More songs, in other styles.</h2>
    <p class="lede">The same apps, set up and played differently each time. Each one is an original piece, scored as notes and pad presses and rendered by the real engines. Detune is switched off on every voice, so the melodies stay in tune.</p>
    <div class="songs">
{songs}    </div>
  </div>
</section>

<section class="section light show-gallery" aria-labelledby="gal-h">
  <div class="wrap">
    <h2 id="gal-h">Twenty-four apps, as they run.</h2>
    <p class="lede lede--l">Each picture is the whole console with the app playing, so waveforms, orbits and step grids are live. Select one to enlarge it.</p>
{sections}
  </div>
</section>

<section class="section dark show-home" aria-labelledby="home-h">
  <div class="wrap">
    <h2 id="home-h">Switch on, pick an app.</h2>
    <div class="shots shots--two">
      <figure class="shot"><button type="button" class="shot__open" data-src="assets/showcase/boot-rove.webp" data-title="Boot screen" aria-label="Enlarge the boot screen"><img src="assets/showcase/boot-rove.webp" width="1460" height="656" loading="lazy" decoding="async" alt="The ROVE boot screen on the console"></button><figcaption><b>Boot</b><span>SZYK, then ROVE, then the launcher.</span></figcaption></figure>
      <figure class="shot"><button type="button" class="shot__open" data-src="assets/showcase/home.webp" data-title="Launcher" aria-label="Enlarge the launcher"><img src="assets/showcase/home.webp" width="1460" height="656" loading="lazy" decoding="async" alt="The ROVE launcher listing installed apps, with Plaits selected"></button><figcaption><b>Launcher</b><span>Every installed app by workspace, with what it does.</span></figcaption></figure>
    </div>
  </div>
</section>

<section class="cta dark section">
  <div class="wrap">
    <div>
      <h2>Make the next one.</h2>
      <p>ROVE is open source. Apps are small, and you can write your own, or ask an AI to.</p>
    </div>
    <a class="btn" data-igg href="https://www.indiegogo.com/">Back it on Indiegogo</a>
  </div>
</section>

</main>

<footer class="site-footer dark">
  <div class="wrap">
    <div><img src="assets/szyk-logo-light.svg" alt="SZYK" width="146" height="34"></div>
    <div>
      <p>ROVE is made by SZYK.</p>
      <p>Everything on this page was produced by the ROVE simulator. The music is an original piece written for it, and the samples used are original, synthesised for the project. Product and company names belong to their owners.</p>
    </div>
  </div>
</footer>

<dialog class="lightbox" id="lightbox" aria-label="Enlarged picture">
  <form method="dialog"><button class="lightbox__close btn btn--sm" aria-label="Close">Close</button></form>
  <img alt="" id="lightbox-img">
</dialog>
<script>
(() => {{
  const dlg = document.getElementById('lightbox'), img = document.getElementById('lightbox-img');
  document.querySelectorAll('.shot__open').forEach((b) => b.addEventListener('click', () => {{
    img.src = b.dataset.src; img.alt = b.dataset.title + ', enlarged'; dlg.showModal();
  }}));
  dlg.addEventListener('click', (e) => {{ if (e.target === dlg) dlg.close(); }});
  const igg = document.querySelector('meta[name="indiegogo-url"]');
  if (igg) document.querySelectorAll('[data-igg]').forEach((a) => (a.href = igg.content));
}})();
</script>
</body>
</html>
'''
(site / "showcase.html").write_text(page)
print("wrote showcase.html,", sum(len(v) for v in figs.values()), "pictures")
