# Remote play (phone as the device)

The real app keeps running on the Mac. A phone browser on the same Wi-Fi shows
the 800x480 screen, plays the final mix and sends touch input back. Off by
default; nothing listens until you ask.

```bash
PORTAMAX_REMOTE=1 cargo run        # or: cargo run -- --remote
PORTAMAX_REMOTE=9000 cargo run     # another port (default 8480)
```

It prints `Remote play: open http://<mac-lan-ip>:8480/ ...`. Open that on the
phone, turn it sideways, tap **Tap to play** (browsers only start audio from a
tap; it also asks for fullscreen). On iPhone, Safari has no fullscreen API:
Share → Add to Home Screen gives a fullscreen app.

There is **no password**; anyone on the LAN who can reach the port can play the
device. Use it on a network you trust. Up to 4 phones can connect at once.

## What the page does

| Control | Sends | Becomes |
|---|---|---|
| 4x4 pads (multi-touch) | `pad <0-15> <1/0>` | `ControllerState::remote_grid` (held) |
| F1-F4 | `top <0-3>` | `set_top` |
| Knob 1 / 2: drag up/down to turn, tap to push | `knob <1/2> <delta>`, `press <1/2>` | `add_knob1/2_delta`, `set_knob1/2_press` |
| D-pad (auto-repeats while held) | `nav up/down/left/right` | `add_nav_delta`, `add_nav_x` |
| HOME | `home` | `set_home` |

These are the same `ControllerState` slots the MIDI and gamepad drivers fill, so
`Input::poll` and every app see a phone exactly like any other controller.
A dropped connection releases the pads it was holding.

## Wire protocol (`src/remote.rs`)

One port: `GET /` is the page (`assets/remote/index.html`), `/ws` is a WebSocket.

- Server → phone, text on connect: `hello <audio sample rate>`.
- Server → phone, binary, first byte = kind:
  - `1`: a baseline JPEG of the 800x480 panel (quality 72, at most 30 fps,
    only when the picture changed).
  - `2`: PCM: `u32` LE sample rate, `u8` channels (always 2), interleaved
    `i16` LE samples (~15 ms per packet).
- Phone → server: the text commands in the table above; `ping` every 5 s keeps
  the connection alive (silence for 20 s drops it).

## How it stays out of the way

- **Video**: `Os::run` hands the presented panel to `remote::publish_frame`
  (a `try_lock` copy, and only while a phone is connected). A separate thread
  converts and JPEG-encodes it. The slow path never runs on the UI thread.
- **Audio**: `MixBus` calls an `OutputTap` with the final mix, after master
  gain and the limiter. The tap writes into an `AtomicU32` SPSC ring with no
  lock, allocation or I/O, and does nothing when no phone is connected. If the
  sender falls behind, whole blocks are dropped instead of waiting. The page
  schedules packets back to back behind a ~90 ms jitter buffer, re-primes after
  an underrun and drops packets that would put playback more than 0.4 s behind.
- **Slow phone**: each phone has a small bounded queue; when it is full, new
  media for that phone is dropped (latency stays bounded).
- **Dependencies**: the HTTP/WebSocket server is `std` only (including SHA-1 and
  base64 for the handshake, tested against RFC 6455/3174 vectors). The one new
  crate is `jpeg-encoder` (pure Rust, no dependencies of its own).

## Limits

- Latency is Wi-Fi + one 30 fps encode + the jitter buffer (typically 100-200 ms),
  fine to play pads by, not a replacement for the hardware.
- The Slint prototypes (`examples/`) are not streamed, only the main binary's screen.
- Pads send fixed pressure (the simulator default); there is no touch-force or
  joystick/depth-sensor input from the phone yet.
