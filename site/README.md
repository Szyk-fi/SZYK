# ROVE / SZYK website

Static website for szyk.fi, hosted at Zoner (it used to be the `szyk/rove-site` Vercel project). The device shell
and the selected 25 apps remain. The 800×480 display preserves the native
640×360 app artwork through uniform scaling, with no axis stretching.

The browser now uses the original Rust/C++ app implementations and sound engines
through WebAssembly, sharing the real AudioBus, NoteBus, ModBus and clock.
Norns runs the original Lua scripts with the original Rust audio engine; O&C
runs the three original firmware variants in isolated Wasm images. Browser
presentation and filesystem/audio adapters replace platform dependencies.
See [native/README.md](native/README.md) for provenance, builds and limitations.

Use **MENU** for the complete native app menus, **DIALS** for quick parameter
edits, and **CONNECT** for note routes and access to native audio/modulation
settings. Pads support held multi-touch; dials support finger/mouse drags. R1
opens the menu. **FILE** imports local audio, DX7 SysEx, Teletype text scenes or
Lua. Factory DX7 voices/Teletype scenes and an original drum loop rendered by
native Pulsar are mounted into the shared filesystem. Imports and native saved
files persist locally in IndexedDB; CONNECT can download a backup archive.

The public product features include radio sampling, field recording and
high-fidelity audio playback as device design targets. The browser cannot
receive RF or drive physical MIDI/CV/expansion hardware. The Radio app uses local
files, and microphone/line capture needs explicit browser permission.

## Preview and checks

```sh
python3 -m http.server 8765
# open http://127.0.0.1:8765/#play
node tools/qa/native-test.mjs
```

The browser acceptance runner is `tools/qa/native-browser.html`. QA tools and
`native/` are excluded from the upload (see `.deployignore`). The corresponding-source
archive is linked on the page. The server rules (clean URLs, cache and security headers)
live in `.htaccess`. Upload with `SZYK_REMOTE_DIR=<web root> site/deploy.sh --dry-run`, then without
`--dry-run`. It needs a `szyk-zoner` entry (host, user, key) in `~/.ssh/config`; no password is stored in the repo.

## Existing launch items

The Indiegogo URL is a placeholder. Hardware docs currently describe two card
slots while the page says four; that product decision still needs aligning.
The camera is drawn but not used by an app. No final hardware audio specs,
radio hardware module or RF-browser functionality are claimed.

- **Spec table sources:** processor, NPU and RAM are the STM32N657 datasheet figures (800 MHz needs overdrive; 600 MHz nominal); DAC figures are the TI PCM5122 datasheet; the clocking and card-based inputs come from `docs/IO_CARDS.md`. The converter, RAM, connectivity, storage and lighting rows come from the parts list Max pasted on 16 Oct (RAM is the latest assignment, 2 x 64 MB, exact part not frozen; DAC rates are from AKM's AK4191EQ product brief, ADC figures (32-bit, 768 kHz, 121 dB DR) from the AK5572EN product page; the 48/96/192 kHz system rates are from docs/IO_CARDS.md). Bluetooth stays from `docs/IO_CARDS.md`; its version is unspecified. The parts list also mentions a 20-button 4x5 control matrix and an unfrozen display, which do not match the 4x4 deck and 800x480 screen shown on the page, so check those. Confirm all of these against the final schematic.

## Sample pack and Dexed bank

`node tools/make_sample_pack.mjs` writes the 100-sample ROVE pack into `samples/Samples/ROVE Pack` (for the desktop
app) and `site/assets/samples` (for the browser demo). The site copy is gitignored but is deployed from disk, so run
the generator before uploading to the host. `python3 tools/make_dx7_bank.py` writes the Dexed factory bank.
