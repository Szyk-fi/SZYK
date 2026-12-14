# Sample bank foundation

Trusted off-callback WAV decode accepts RIFF PCM16/24/32 or float32 mono/stereo, 8–192 kHz, strict RIFF/chunk lengths and padding, normalized finite samples only. Maximum 1,048,576 frames per asset (8 MiB decoded stereo), 4,194,304 frames per prepared bank (32 MiB), 16 assets/zones, 32 voices. Unknown chunks skipped; duplicate fmt/data rejected. No filesystem access in the audio crate.

The prepared SDK processor owns immutable buffers, validates zone ranges, and precomputes per-key pitch increments. Matching zones layer; released voices are stolen first, then oldest active. One-shot ignores note-off but responds to channel all-notes-off; Gate releases; SustainLoop wraps until release then advances through the remaining sample. Linear interpolation, linear pan and velocity amplitude are intentionally provisional. No anti-aliasing guarantee at transposed pitch, sample-end de-clicking or voice-steal de-clicking. Audio is additive; callers apply output protection. Note/render paths use fixed voice storage without heap changes; allocator tests cover representative paths.

Offline CLI from workspace:

    cargo run --locked -p rove-runtime -- sample inspect input.wav
    cargo run --locked -p rove-runtime -- sample audition input.wav 60 72 output.wav

The latter renders two seconds at 48 kHz, releases after one second and publishes a create-only WAV. No live session or store is touched. Input and output paths belong to the trusted operator, never to a cartridge.

This is not a complete Sampler application. See migration-status.md for gaps. In particular do not expose arbitrary paths or allow oversized assets inside a cartridge. A separate verified media store and exact asset binding are necessary for live deployment and checkpoint recovery.
