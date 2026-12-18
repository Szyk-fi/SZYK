#!/usr/bin/env python3
"""Compare the ROVE recurrences to the pinned C renderer, without importing Rust."""
import csv
import math
import struct
import sys


def f32(x):
    return struct.unpack("f", struct.pack("f", x))[0]


def triangle(p, pos):
    if pos in (0, 1):
        return pos
    return p / pos if p < pos else (1 - p) / (1 - pos)


class Rephasor:
    def __init__(self, sync):
        self.sync = sync
        self.phase = self.external = self.external_previous = 0.0
        self.cphase = self.cprevious = self.ir = self.ic = 0.0
        self.c = 1.0

    @staticmethod
    def advance(phase, increment):
        result = f32(phase + increment)
        return 0.0 if result > 1.0 else result

    def tick(self, external, scale):
        if external > self.external:
            self.ir = f32(external - self.external)
        gain = self.c if self.sync else 1.0
        phase = self.advance(self.phase, f32(f32(scale * self.ir) * gain))
        if self.sync:
            if phase > self.phase:
                self.ic = f32(phase - self.phase)
            corrected = self.advance(self.cphase, f32(f32(1 / scale) * self.ic))
            if self.cprevious:
                self.c = f32(self.external_previous / self.cprevious)
            if not 0.5 <= self.c <= 2:
                self.c = 1
            self.cprevious, self.cphase = self.cphase, corrected
            self.external_previous = self.external
        self.external, self.phase = external, phase
        return phase


def compare(path):
    previous = None
    latched = 0.0
    reverse = False
    rng = 12345
    playback = None
    table = [0, 0.75, -0.5, 1, -0.25]
    sync, free = Rephasor(True), Rephasor(False)
    maxima = [0.0] * 12

    def draw():
        nonlocal rng
        rng = (rng * 1103515245 + 12345) & 0x7fffffff
        return f32(rng) / 2147483648

    with open(path, newline="", encoding="utf-8") as handle:
        rows = list(csv.reader(handle))
    if len(rows) != 32:
        raise ValueError("unexpected row count")
    for i, row in enumerate(rows):
        if len(row) != 13 or int(row[0]) != i:
            raise ValueError("unexpected row layout")
        p, pos = (i % 9) / 8, ((i // 3) % 5) / 4
        warp = ((i % 5) - 2) * 0.5
        scale = 1.5 if i < 16 else 0.75
        if previous is None or p < previous:
            latched = pos
        reverse ^= previous is not None and p < previous
        middle = (warp + 1) / 2
        warped = (0.5 / middle * p if p < middle else
                  0.5 / (1 - middle) * (p - middle) + 0.5 if middle < 1 else 0)
        pulse = p < 1 and (previous is None or int(p * 4) != int(previous * 4))
        one = p < 1 and (previous is None or p < previous)
        bit = 2 * ((0x456789ab >> min(int(p * 31), 30)) & 1) - 1
        sparse = 2 * draw() - 1 if draw() < 0.375 else 0
        if i in (2, 15):
            playback = 0.0
        sample = 0.0
        if playback is not None and playback < 4:
            index = int(playback)
            sample = table[index] + (table[index + 1] - table[index]) * (playback - index)
            playback += 0.5
        # The test abscissae are exact table knots; compute the target from
        # the quadratic curve independently of ROVE's bisection algorithm.
        x = (i % 17) / 16
        t = 2 * x / (0.5 + math.sqrt(0.25 + 2 * x))
        bezier = 1.5 * (1 - t) * t + t * t
        actual = [triangle(p, pos), triangle(p, latched),
                  1 - p if reverse else p, warped, pulse, one, bit, sparse,
                  sync.tick(p, scale), free.tick(p, scale), sample, bezier]
        for j, (value, wanted) in enumerate(zip(actual, map(float, row[1:]))):
            error = abs(value - wanted)
            maxima[j] = max(maxima[j], error)
            if error > 2e-6:
                raise ValueError(f"row {i}, column {j}: {value} vs {wanted}")
        previous = p
    print(f"{len(rows) * len(maxima)} reference comparisons passed")
    print("Maximum absolute errors:", ", ".join(f"{e:.3g}" for e in maxima))


if __name__ == "__main__":
    compare(sys.argv[1])
