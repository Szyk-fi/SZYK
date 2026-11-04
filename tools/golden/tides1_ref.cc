// Reference run for the Tides (2013) golden test (src/apps/tides1.rs). It drives the vendored
// tides::Generator directly in the order tides/tides.cc does (main loop renders a freed block, the
// 48 kHz DAC interrupt reads the gates and takes a sample), WITHOUT the vendor/bridge wrapper, so the
// test compares the Rust app's path to an independent build. Build + regenerate:
//   tools/golden/make_golden.sh
// Input (stdin): one case per line: mode range sync pitch shape slope smooth period width ticks
// Output: the same line + count of end-of-attack ticks, min/max bipolar, FNV-1a of all samples.
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include "tides/generator.h"
using namespace tides;
int main() {
  int mode, range, sync, pitch, shape, slope, smooth, period, width, ticks;
  while (scanf("%d %d %d %d %d %d %d %d %d %d", &mode, &range, &sync, &pitch, &shape, &slope, &smooth, &period, &width, &ticks) == 10) {
    // In the firmware `Generator generator;` is a global: static storage is zero-initialised, and Init()
    // leaves some members alone. Reproduce that (a stack object would start with garbage).
    alignas(Generator) static unsigned char storage[sizeof(Generator)];
    memset(storage, 0, sizeof(storage));
    Generator& g = *new (storage) Generator();
    g.Init();
    g.set_range(static_cast<GeneratorRange>(range));
    g.set_mode(static_cast<GeneratorMode>(mode));
    g.set_sync(sync != 0);
    uint8_t prev = 0;
    uint32_t div = 0;
    GeneratorSample held = {0, 0, 0};
    uint64_t h = 1469598103934665603ULL;
    int eoa = 0, mn = 32767, mx = -32768;
    for (int i = 0; i < ticks; ++i) {
      if (g.writable_block()) {
        g.set_pitch(pitch); g.set_shape(shape); g.set_slope(slope); g.set_smoothness(smooth);
        g.Process();
      }
      if (++div >= g.clock_divider()) {
        div = 0;
        bool on = period > 0 && (i % period) < width;
        uint8_t s = 0;
        if (on) s |= CONTROL_GATE | CONTROL_CLOCK;
        if (!(prev & CONTROL_CLOCK) && (s & CONTROL_CLOCK)) s |= CONTROL_CLOCK_RISING;
        if (!(prev & CONTROL_GATE) && (s & CONTROL_GATE)) s |= CONTROL_GATE_RISING;
        if ((prev & CONTROL_GATE) && !(s & CONTROL_GATE)) s |= CONTROL_GATE_FALLING;
        prev = s;
        held = g.Process(s);
      }
      uint32_t v[3] = {held.unipolar, (uint16_t)held.bipolar, held.flags};
      for (int k = 0; k < 3; ++k) { h ^= v[k] & 0xffff; h *= 1099511628211ULL; }
      if (held.flags & FLAG_END_OF_ATTACK) ++eoa;
      if (held.bipolar < mn) mn = held.bipolar;
      if (held.bipolar > mx) mx = held.bipolar;
    }
    printf("%d %d %d %d %d %d %d %d %d %d | %d %d %d %016llx\n", mode, range, sync, pitch, shape, slope, smooth, period, width, ticks, eoa, mn, mx, (unsigned long long)h);
  }
}
