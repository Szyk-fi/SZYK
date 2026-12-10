"""Convert an offline soundtrack to timestamped LIQUID LIGHT modulation packets."""
import array
import math
import subprocess
import sys
from pathlib import Path

RATE = 48000
FPS = 60
SAMPLES = RATE // FPS

def generate_audio_tape(ffmpeg, source, frames, scratch, bpm, amount, user_tape=None):
    raw = scratch / "sound.f32"
    subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-n", "-i", str(source),
                    "-map", "0:a:0", "-vn", "-af", "asetpts=PTS-STARTPTS,apad",
                    "-ac", "1", "-ar", str(RATE), "-t", f"{frames/FPS:.9f}",
                    "-f", "f32le", str(raw)], check=True)
    # This is an envelope follower, not a beat detector or stem separator.
    coeff = [1 - math.exp(-2 * math.pi * hz / RATE) for hz in (80, 250, 2500)]
    filters = [0.0] * 3
    envelope = [0.0] * 4
    events = [(0, 0, f"modamount {amount:.6f}")]
    with raw.open("rb") as stream:
        for frame in range(frames):
            data = array.array("f")
            packet = stream.read(SAMPLES * 4)
            if len(packet) % 4:
                raise RuntimeError("Truncated audio sample")
            data.frombytes(packet)
            if sys.byteorder != "little":
                data.byteswap()
            data.extend([0.0] * (SAMPLES - len(data)))
            energy = [0.0] * 4
            for sample in data:
                sample = min(1.0, max(-1.0, sample)) if math.isfinite(sample) else 0.0
                for j in range(3):
                    filters[j] += coeff[j] * (sample - filters[j])
                bands = (filters[0], filters[1] - filters[0],
                         filters[2] - filters[1], sample - filters[2])
                for j, band in enumerate(bands):
                    energy[j] += band * band
            for j, gain in enumerate((5, 6, 7, 9)):
                target = min(1.0, math.sqrt(energy[j] / SAMPLES) * gain)
                rate = .7 if target > envelope[j] else .18
                envelope[j] += rate * (target - envelope[j])
            values = " ".join(f"{x:.6f}" for x in envelope)
            events.append((frame, 0, f"audio {values} {bpm:.6f} 0 0"))
    if user_tape:
        with user_tape.open(encoding="utf-8") as stream:
            if stream.readline().rstrip("\n") != "LLT1 60":
                raise RuntimeError("Invalid user tape header")
            previous = 0
            for line in stream:
                index, command = line.rstrip("\n").split("\t", 1)
                if not index.isascii() or not index.isdigit() or len(index) > 6:
                    raise RuntimeError("Invalid user tape frame")
                frame = int(index)
                if frame < previous or frame > 360000 or len(command) > 512 or not command.strip():
                    raise RuntimeError("Invalid user tape event")
                if command.split()[0] == "audio":
                    raise RuntimeError("Tape already contains audio modulation; omit --audio-react")
                events.append((frame, 1, command))
                previous = frame
                if len(events) > 500000:
                    raise RuntimeError("Too many merged events")
    events.sort(key=lambda e: (e[0], e[1]))
    tape = scratch / "merged.llt"
    with tape.open("w", encoding="utf-8") as out:
        out.write("LLT1 60\n")
        for frame, _, command in events:
            out.write(f"{frame}\t{command}\n")
    return tape
