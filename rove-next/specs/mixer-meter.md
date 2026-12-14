# Mixer and metering primitives

Fixed-capacity stereo strips, linear gain 0..4 and stereo balance -1..1. Unity at center. Mute overrides solo; if any solo is set only unmuted solo strips contribute. Fader, balance and mute/solo changes ramp over a configured sample count. Invalid settings are rejected atomically. No automatic gain normalization; explicit output protection is required. This is a sample-domain building block, not yet the full graph mixer or UI.

Meter accumulates per-channel sample peaks and mean-square, stereo cross-power, clipped frames (absolute value >= 1) and nonfinite frames. A snapshot resets the window. Derive RMS, dBFS and correlation on the control side. No true peak, LUFS or live telemetry transport yet. Tests verify exact sums, channel balance, solo/mute, smoothing, finite input handling and analytic measurements.
