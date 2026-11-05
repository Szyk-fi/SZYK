// Reference run for the Dead Man's Catch golden test (src/apps/peaks.rs). It drives the vendored dpeaks::Processors
// (Tim Churches' Peaks firmware, MIT) directly in the order the firmware's peaks/peaks.cc does (a block of 8 gate flags
// per Process call, 16-bit parameters, 16-bit samples) WITHOUT vendor/bridge/peaks_dmc_bridge.cc, so the test compares
// the Rust app's path with an independent build. Build + regenerate: tools/golden/peaks_dmc_make.sh
// Input (stdin): channel function p0 p1 p2 p3 period width blocks     (gate high for the first `width` of every `period` samples)
// Output: the same line, then "|" and min, max and the FNV-1a hash of every sample.
#include <cstdint>
#include <cstdio>
#include <new>
#include "dpeaks/dstmlib/utils/random.h"
#include "dpeaks/processors.h"
int main() {
  int ch, function, p0, p1, p2, p3, period, width, blocks;
  while (scanf("%d %d %d %d %d %d %d %d %d", &ch, &function, &p0, &p1, &p2, &p3, &period, &width, &blocks) == 9) {
    // The firmware's `Processors processors[2]` is a zero-initialised global, both initialised at start-up in order (the
    // two Init calls share the random generator, so the second one starts where the first stopped).
    alignas(peaks::Processors) static unsigned char storage[2][sizeof(peaks::Processors)];
    for (auto& s : storage) for (unsigned i = 0; i < sizeof(s); ++i) s[i] = 0;
    stmlib::Random::Seed(1);  // a global in the firmware: every case starts from the same state
    peaks::Processors* both[2] = {new (storage[0]) peaks::Processors(), new (storage[1]) peaks::Processors()};
    for (int i = 0; i < 2; ++i) {
      both[i]->Init(static_cast<uint8_t>(i));
      both[i]->set_control_mode(peaks::CONTROL_MODE_FULL);
    }
    peaks::Processors& p = *both[ch & 1];
    p.set_function(static_cast<peaks::ProcessorFunction>(function));
    p.set_parameter(0, p0); p.set_parameter(1, p1); p.set_parameter(2, p2); p.set_parameter(3, p3);
    peaks::GateFlags previous = peaks::GATE_FLAG_LOW;
    uint64_t hash = 1469598103934665603ULL;
    int mn = 32767, mx = -32768;
    long t = 0;
    for (int b = 0; b < blocks; ++b) {
      peaks::GateFlags flags[8];
      int16_t out[8];
      for (int i = 0; i < 8; ++i, ++t) {
        previous = peaks::ExtractGateFlags(previous, period > 0 && (t % period) < width);
        flags[i] = previous;
      }
      p.Process(flags, out, 8);
      for (int i = 0; i < 8; ++i) {
        hash ^= static_cast<uint16_t>(out[i]);
        hash *= 1099511628211ULL;
        if (out[i] < mn) mn = out[i];
        if (out[i] > mx) mx = out[i];
      }
    }
    printf("%d %d %d %d %d %d %d %d %d | %d %d %016llx\n", ch, function, p0, p1, p2, p3, period, width, blocks, mn, mx, (unsigned long long)hash);
  }
  return 0;
}
