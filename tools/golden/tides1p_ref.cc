// Reference run for the Tides PARASITE golden test (src/apps/tides1.rs). It drives the vendored
// ptides::Generator (Matthias Puech's Parasites, MIT) directly in the order the Parasite's own
// tides/tides.cc does (main loop: set pitch/pulse width/shape/slope/smoothness and FillBuffer when a block is
// free; the 48 kHz DAC interrupt: read the gates and take a sample), WITHOUT the vendor/bridge wrapper,
// so the test compares the Rust app's path to an independent build. Build + regenerate:
//   tools/golden/tides1p_make.sh
// Input (stdin): feature mode range sync pitch fm pulse_width shape slope smooth period width ticks
// Output: the same line + count of end-of-attack ticks, min/max bipolar, FNV-1a of all samples.
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include "ptides/generator.h"
#include "pstmlib/utils/random.h"
using namespace tides;
int main() {
  int feature, mode, range, sync, pitch, fm, pw, shape, slope, smooth, period, width, ticks;
  while (scanf("%d %d %d %d %d %d %d %d %d %d %d %d %d", &feature, &mode, &range, &sync, &pitch, &fm, &pw, &shape, &slope, &smooth, &period, &width, &ticks) == 13) {
    // `Generator generator;` is a global in the firmware: zero-initialised storage, Init() leaves some members alone.
    alignas(Generator) static unsigned char storage[sizeof(Generator)];
    memset(storage, 0, sizeof(storage));
    stmlib::Random::Seed(1);  // the Random generator is a global: every case starts from the same state
    Generator& g = *new (storage) Generator();
    g.Init();
    g.feature_mode_ = static_cast<Generator::FeatureMode>(feature);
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
        if (g.feature_mode_ == Generator::FEAT_MODE_HARMONIC) g.set_pitch_high_range(pitch, fm);
        else g.set_pitch(pitch, fm);
        if (g.feature_mode_ == Generator::FEAT_MODE_RANDOM) g.set_pulse_width(pw);
        g.set_shape(shape); g.set_slope(slope); g.set_smoothness(smooth);
        g.FillBuffer();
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
    printf("%d %d %d %d %d %d %d %d %d %d %d %d %d | %d %d %d %016llx\n", feature, mode, range, sync, pitch, fm, pw, shape, slope, smooth, period, width, ticks, eoa, mn, mx, (unsigned long long)h);
  }
}
