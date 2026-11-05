// Reference run for the Plaits Palette golden test (src/plaits_ffi.rs, `golden`). It drives the vendored pplaits::Voice (Lyle
// Mills / Rubato Audio's Plaits Palette firmware, MIT) directly, the way the firmware's plaits.cc calls Voice::Render (Patch and
// Modulations filled, Render on a block of kMaxBlockSize samples), WITHOUT vendor/bridge/plaits_palette_bridge.cc, so the test
// compares the Rust path with an independent build.
// Build + regenerate: tools/golden/plaits_palette_make.sh
// Input (stdin, floats are thousandths, note is in 1/100 semitone):
//   engine note harmonics timbre morph decay colour held period width blocks
//   (the trigger is 8 for the first `width` of every `period` samples; `held` patches LEVEL at 0.48 while the gate is high and
//   for 4800 samples after it)
// Output: the same line, then "|" min, max and FNV-1a of all samples (16-bit).
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include <vector>
#include "pstmlib/utils/random.h"
#include "pplaits/dsp/voice.h"
int main() {
  int engine, note, harm, timb, morph, decay, colour, held, period, width, blocks;
  while (scanf("%d %d %d %d %d %d %d %d %d %d %d", &engine, &note, &harm, &timb, &morph, &decay, &colour, &held, &period, &width, &blocks) == 11) {
    // Zeroed first, as the bridge's `new Handle()` value-initialises its voice (the engines' members are not all set by Init).
    alignas(plaits::Voice) static unsigned char store[sizeof(plaits::Voice)];
    memset(store, 0, sizeof(store));
    std::vector<uint8_t> scratch(32 * 1024);
    stmlib::Random::Seed(1);
    stmlib::BufferAllocator allocator(scratch.data(), scratch.size());
    plaits::Voice& voice = *new (store) plaits::Voice();
    voice.Init(&allocator);
    plaits::Patch patch;
    memset(&patch, 0, sizeof(patch));
    patch.note = note / 100.0f;
    patch.harmonics = harm / 1000.0f;
    patch.timbre = timb / 1000.0f;
    patch.morph = morph / 1000.0f;
    patch.engine = engine;
    patch.decay = decay / 1000.0f;
    patch.lpg_colour = colour / 1000.0f;
    uint64_t hash = 1469598103934665603ULL;
    int mn = 32767, mx = -32768;
    long t = 0, alive_until = -1;
    for (int b = 0; b < blocks; ++b, t += plaits::kMaxBlockSize) {
      bool gate = (t % period) < width;
      if (gate) alive_until = t + 4800;
      plaits::Modulations m;
      memset(&m, 0, sizeof(m));
      m.trigger = gate ? 8.0f : 0.0f;
      m.trigger_patched = true;
      m.level_patched = held != 0;
      m.level = held ? ((gate || t < alive_until) ? 0.48f : 0.0f) : 0.0f;
      if (!held) m.level = 1.0f;
      plaits::Voice::Frame frames[plaits::kMaxBlockSize];
      voice.Render(patch, m, frames, plaits::kMaxBlockSize);
      for (size_t i = 0; i < plaits::kMaxBlockSize; ++i) {
        int16_t s = frames[i].out;
        hash ^= static_cast<uint16_t>(s); hash *= 1099511628211ULL;
        if (s < mn) mn = s;
        if (s > mx) mx = s;
      }
    }
    printf("%d %d %d %d %d %d %d %d %d %d %d | %d %d %016llx\n", engine, note, harm, timb, morph, decay, colour, held, period, width, blocks, mn, mx, (unsigned long long)hash);
  }
  return 0;
}
