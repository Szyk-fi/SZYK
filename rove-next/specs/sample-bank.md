# Sample bank foundation

Trusted off-callback WAV decode accepts RIFF PCM16/24/32 or float32 mono/stereo, 8–192 kHz, strict RIFF/chunk lengths and padding, normalized finite samples only. Maximum 1,048,576 frames per asset (8 MiB decoded stereo), 4,194,304 frames per prepared bank (32 MiB), 16 assets/zones, 32 voices. Unknown chunks skipped; duplicate fmt/data rejected. No filesystem access in the audio crate.

The prepared SDK processor owns immutable buffers, validates zone ranges, and precomputes per-key pitch increments. Matching zones layer; released voices are stolen first, then oldest active. One-shot ignores note-off but responds to channel all-notes-off; Gate releases; SustainLoop wraps until release then advances through the remaining sample. Linear interpolation, linear pan and velocity amplitude are intentionally provisional. No anti-aliasing guarantee at transposed pitch, sample-end de-clicking or voice-steal de-clicking. Audio is additive; callers apply output protection. Note/render paths use fixed voice storage without heap changes; allocator tests cover representative paths.

Offline CLI from workspace:

    cargo run --locked -p rove-runtime -- sample inspect input.wav
    cargo run --locked -p rove-runtime -- sample audition input.wav 60 72 output.wav

The latter renders two seconds at 48 kHz, releases after one second and publishes a create-only WAV. No live session or store is touched. Input and output paths belong to the trusted operator, never to a cartridge.

This is not a complete Sampler application. See migration-status.md for gaps. In particular do not expose arbitrary paths or allow oversized assets inside a cartridge. A separate verified media store and exact asset binding are necessary for live deployment and checkpoint recovery.

## Shared media and versioned bank references

Trusted `media import STORE ID INPUT.wav` validates and publishes original WAV bytes create-only. `media list STORE` reports ID, 16-hex FNV-1a checksum, bytes, sample rate and frames. The store is bounded to 1024 assets and 512 MiB of WAV bytes, assuming one trusted writer; no hostile concurrent access or power-loss durability guarantee. Asset IDs are validated names, not paths. FNV-1a is a provisional noncryptographic corruption check, not an adversarial content identity or signature. Do not treat it as a sandbox boundary. `media bank-check STORE BANK.rovebank` resolves every expected checksum and prepares a fresh player subject to zone and decoded-memory budgets. Manifest format:

    ROVE-SAMPLE-BANK 1
    asset tone 0123456789abcdef
    zone tone 60 0 127 1 127 0 1 0 2 150 gate 0 0
    end

Zone fields: asset ID, root, low/high keys, low/high velocities, cents, gain, pan, attack/release milliseconds, mode (gate/oneshot/loop), start/end frame indices (zero for non-loop modes). Use the actual checksum returned by media import. Multiple zones may reference one loaded asset; prepared banks own immutable copies and survive later external file changes. Missing, changed or invalid media prevents bank preparation. The 8192-byte manifest is a standalone preparation contract, not yet a cartridge or host checkpoint format. Shared decoded caching across instances, cryptographic asset identity, removal/reference counting, physical capture and live deployment remain open.

## Live sample-backed cartridges

Enable the trusted media root explicitly with `ROVE_MEDIA_STORE=/path/to/media` for the runtime CLI. The Mac preview selects the sibling `media` directory of its chosen cartridge store, including isolated labs, for its runtime subprocesses. No cartridge supplies a filesystem path. The sample_bank engine is registered only with a configured media store. Its gain is a smoothed live parameter with a dedicated SDK modulation offset. A sample-backed ROVE-CARTRIDGE 4 embeds a ROVE-PRESET 3 containing the exact versioned bank text; user presets cannot substitute a bank. Older package and preset formats remain unchanged. The author source format accepts a `bank` section before optional UI:

    ROVE-AUTHOR 1
    id sampled_tone
    release 1
    title Sampled Tone
    icon synth
    engine sample_bank
    default gain=0.8
    bank
    ROVE-SAMPLE-BANK 1
    asset tone 0123456789abcdef
    zone tone 60 0 127 1 127 0 1 0 2 150 gate 0 0
    end

Use the actual imported checksum. `author export` and `author deploy` resolve media and perform independent audition before publishing. The existing persistent host can launch these cartridges and play them through its MIDI performance bus, mixer, and audio/modulation patches. Checkpoint restore and resume re-resolve media and reject missing or changed assets; a prepared running instance owns its immutable audio buffers. Each running sample bank remains capped at 32 MiB decoded; sixteen host instances imply a worst-case 512 MiB of sample data, excluding temporary decode buffers and other allocations. No aggregate measured system memory guarantee. The native session can install and launch exported packages, but the GUI App Maker does not yet edit bank manifests; use text authoring. No full legacy Sampler UI, live recording, streaming, or cryptographic identity yet.

## Native Sampler Studio

The persistent Home surface opens SAMPLER STUDIO. MEDIA imports a user-selected WAV under a new ID, refreshes the validated media catalog, and requests a checksum-bound waveform (up to 256 stereo min/max columns, no waveform payload in cartridge). ZONES edits up to 16 layers, note/velocity ranges, root, cents, gain, pan, attack/release and integer loop points; a highlighted loop region is drawn over the selected asset. RELEASE configures title, ID, release and gain. Audition runs in a separate process and plays a temporary WAV. Export and Test & Install run the existing author validation and immutable deployment; a private temporary source is removed on completion and library refresh occurs on closing Studio. No live-bank mutation or existing release overwrite. Draft is in memory only; reopening an existing bank for editing, source saving, drag handles, recording, streaming, and full legacy interface remain pending. The existing session may continue rendering while the editor is open; audition is separate desktop playback, not routed through the live mixer. Actual audio continuity and native usability require manual acceptance.
