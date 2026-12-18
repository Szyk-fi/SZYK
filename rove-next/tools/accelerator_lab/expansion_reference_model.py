#!/usr/bin/env python3
"""Independent closed-form and recurrence check for native reference renders.
Not a Rust execution. The shelf model intentionally uses full-precision
trigonometry and gain; the Rust implementation uses pinned LUTs.
"""
import argparse
import csv
import math
import pathlib
import re
import struct


def load(path, count):
    with open(path, newline="", encoding="utf-8") as handle:
        rows = list(csv.reader(handle))
    if len(rows) != 32 or any(len(row) != count + 1 or int(row[0]) != i
                              for i, row in enumerate(rows)):
        raise ValueError(f"unexpected renderer layout: {path}")
    return [[float(v) for v in row[1:]] for row in rows]


class Shelf:
    def __init__(self, high, values=None):
        if values is None:
            a = 10 ** (6 / 40)
            w = 2 * math.pi * 0.1
            c, s = math.cos(w), math.sin(w)
        else:
            a, c, s = values
        k = math.sqrt(a) * s * math.sqrt(2)
        p, m = a + 1, a - 1
        if high:
            a0 = p - m*c + k
            self.b = [a*(p+m*c+k)/a0, -2*a*(m+p*c)/a0, a*(p+m*c-k)/a0]
            self.a = [2*(m-p*c)/a0, (p-m*c-k)/a0]
        else:
            a0 = p + m*c + k
            self.b = [a*(p-m*c+k)/a0, 2*a*(m-p*c)/a0, a*(p-m*c-k)/a0]
            self.a = [-2*(m+p*c)/a0, (p+m*c-k)/a0]
        self.x = [0, 0]
        self.y = [0, 0]

    def tick(self, value):
        out = self.b[0]*value + self.b[1]*self.x[0] + self.b[2]*self.x[1]
        out -= self.a[0]*self.y[0] + self.a[1]*self.y[1]
        self.x = [value, self.x[0]]
        self.y = [out, self.y[0]]
        return out


def check(c_path, cpp_path):
    c = load(c_path, 13)
    cpp = load(cpp_path, 4)
    errors = [0.0] * 17
    ring = [0.0] * 8
    slices = [(0, 3), (3, 5), (5, 8)]
    sliced = [j / 8 for j in range(8)]
    position = end = 0
    gate = 0.0
    low, high = Shelf(False), Shelf(True)
    wave0, wave1 = [0, 1, 0, -1], [1, 0, -1, 0]
    profile = [value for value, n in zip(
        [.25,.5,.75,1,1.25,1.5,1.75,2], [4,2,4,8,8,4,2,4])
        for _ in range(n)]
    held = 0.0
    peak = 0.5

    for i, (expected_c, expected_cpp) in enumerate(zip(c, cpp)):
        x = ((i % 9) - 4) * .125
        p = i % 8
        reverse = ring[p]
        ring[7-p] = x
        if i in (0, 7, 14):
            position, end = slices[i // 7]
        sl = 0
        if position < end:
            sl = sliced[position]
            position += 1
        phase = (i % 8) * 0.5
        a, t = int(phase), phase % 1
        b = (a + 1) % 4
        m = (i % 5) * 0.25
        v0 = wave0[a] + (wave0[b] - wave0[a]) * t
        v1 = wave1[a] + (wave1[b] - wave1[a]) * t
        morphed = v0 * (1-m) + v1 * m
        angle = (i % 9) * math.pi / 16
        gate_input = int(i % 8 < 4)
        pole = 0.5 if gate_input else 0.75
        gate = gate * pole + gate_input * (1-pole)
        theta = 2 * math.pi * i / 32
        sine = math.sin(theta)
        harmonic = sum(a * math.sin(theta * h) for h, a in
                       enumerate((1, .5, .25), 1)) / 1.75
        line = i / 15 if i < 16 else 1 - 2 * (i-16) / 15
        actual_c = [reverse, sl, morphed, x*math.cos(angle), x*math.sin(angle), gate,
                    low.tick(x), high.tick(x), sine, i/16-1, harmonic, line, profile[i]]
        if (i + 1) % 7 == 0:
            held = x
        dec = math.floor(int(held * 65536) / 64) * 64 / 65536
        folded = (x + .25) * -3
        fold = math.floor((folded + 1) / 2)
        folded = (-1 if fold % 2 else 1) * (folded - 2*fold)
        pre = x * 4
        diff = abs(pre) - peak
        peak += (0.05 if diff > 0 else .00002) * diff
        z = pre / max(peak, 1) * 0.7
        lim = z*(27+z*z)/(27+9*z*z)
        tremolo = x*(.625 + .375*math.sin(2*math.pi*i/8))
        actual_cpp = [dec, folded, lim, tremolo]
        for j, (actual, expected) in enumerate(zip(actual_c + actual_cpp, expected_c + expected_cpp)):
            error = abs(actual - expected)
            errors[j] = max(error, errors[j])
            if error > 1e-5:
                raise ValueError(f"row {i}, column {j}: {actual} vs {expected}")
    print(f"{32*len(errors)} comparisons passed; maximum |error| = {max(errors):.6g}")
    print("Maximum errors per column:", ", ".join(f"{e:.3g}" for e in errors))


def f32(x):
    return struct.unpack("f", struct.pack("f", x))[0]


def check_lut(c_path, tables):
    def read(name):
        text = (tables / name).read_text(encoding="utf-8")
        return [struct.unpack("f", struct.pack("I", int(x.replace("_", ""), 16)))[0]
                for x in re.findall(r"0x[0-9a-f_]+", text)]
    sine, high, low = (read(name) for name in ("sine_data.rs", "high_data.rs", "low_data.rs"))

    def lookup(phase):
        x = f32(f32(phase)*512)
        i = int(x)
        return f32(sine[i] + f32(f32(sine[i+1]-sine[i])*f32(x-i)))

    pitch = f32(f32(6*f32(0.99657845)) + 128)
    a = f32(high[int(pitch)] * low[int(f32(pitch-int(pitch))*256)])
    values = (a, lookup(f32(f32(0.1)+0.25)), lookup(0.1))
    shelves = [Shelf(False, values), Shelf(True, values)]
    maximum = [0.0, 0.0]
    for i, row in enumerate(load(c_path, 13)):
        for j, shelf in enumerate(shelves):
            error = abs(shelf.tick(((i % 9)-4)*0.125) - row[6+j])
            maximum[j] = max(maximum[j], error)
    if max(maximum) > 0.002:
        raise ValueError(f"LUT shelf mismatch: {maximum}")
    print("Pinned sine/pitch LUT shelf max absolute errors:", maximum)


def check_saturation_bound():
    # Corrected cascade as implemented by ROVE (not parity with upstream's
    # last-stage-only output). Exercise all three sample-rate endpoints.
    sections = [
        [2.60687e-5, 2.98697e-5, 2.60687e-5, -1.31885, 0.437162],
        [1, -0.800256, 1, -1.38301, .496576],
        [1, -1.42083, 1, -1.48787, .594413],
        [1, -1.6374, 1, -1.60688, .707142],
        [1, -1.7261, 1, -1.7253, .822156],
        [1, -1.75999, 1, -1.84111, .938811],
    ]

    def bank(coefs):
        return [[*c, 0.0, 0.0] for c in coefs]

    def process(x, steps):
        for c in steps:
            y = c[0]*x + c[5]
            c[5] = c[1]*x - c[3]*y + c[6]
            c[6] = c[2]*x - c[4]*y
            x = f32(y)
        return x

    for rate in (8000, 48000, 192000):
        f = rate*16
        w = 10*math.pi
        b = f/(f+w)
        up, down = bank(sections), bank(sections)
        dc = bank([[b, -b, 0, (w-f)/(w+f), 0]]*2)
        maximum = 0.0
        for i in range(1024):
            for j in range(8):
                x = 128*(1 if i % 2 == 0 else -1) if j == 0 else 0
                x = process(x, up) + 1
                x = process(x/(1+abs(x)), dc)
                x = process(x, down)
            maximum = max(maximum, abs(x))
        if not math.isfinite(maximum) or maximum > 16:
            raise ValueError(f"unbounded corrected saturation: {rate}: {maximum}")
        print(f"{rate} Hz corrected cascade model peak: {maximum:.6f}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("c_csv")
    parser.add_argument("cpp_csv")
    parser.add_argument("--lut-dir", type=pathlib.Path,
                        help="Directory holding the pinned sine_data.rs, high_data.rs, low_data.rs")
    args = parser.parse_args()
    check(args.c_csv, args.cpp_csv)
    if args.lut_dir:
        check_lut(args.c_csv, args.lut_dir)
    check_saturation_bound()

