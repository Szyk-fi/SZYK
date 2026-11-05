// C ABI wrapper around "Dead Man's Catch", Tim Churches' alternate Peaks firmware (github.com/timchurches/
// Mutated-Mutables, peaks/, MIT, (c) Emilie Gillet and Tim Churches; see vendor/alt/PATCHES.md). Same job as
// peaks_bridge.cc for the stock firmware, and driven the same way (peaks/peaks.cc): the gate input becomes
// rising/falling flags per sample, parameters are 16-bit pots, samples are 16-bit. No DSP of its own.
//
// The firmware's sources are the vendored copy under vendor/alt/dmc (namespace peaks renamed to dpeaks by
// -Dpeaks=dpeaks, stmlib to dstmlib), so it links beside the stock Peaks.

#include <cstdint>

#include "dpeaks/dstmlib/utils/random.h"
#include "dpeaks/processors.h"

namespace {

struct Handle {
  peaks::Processors processors[2];
  peaks::GateFlags gate[2];
  int function[2];
};

}  // namespace

extern "C" {

// Seeds the firmware's random generator (one per thread: see vendor/alt/PATCHES.md), for the reference test.
void dmcpeaks_seed(uint32_t seed) { stmlib::Random::Seed(seed); }

int dmcpeaks_function_count() { return static_cast<int>(peaks::PROCESSOR_FUNCTION_LAST); }

void* dmcpeaks_create() {
  Handle* h = new Handle();
  for (int i = 0; i < 2; ++i) {
    h->processors[i].Init(static_cast<uint8_t>(i));
    h->processors[i].set_control_mode(peaks::CONTROL_MODE_FULL);
    h->gate[i] = peaks::GATE_FLAG_LOW;
    h->function[i] = static_cast<int>(h->processors[i].function());
  }
  return h;
}

void dmcpeaks_destroy(void* handle) { delete static_cast<Handle*>(handle); }

void dmcpeaks_set(void* handle, int ch, int function, uint16_t p0, uint16_t p1, uint16_t p2, uint16_t p3) {
  Handle* h = static_cast<Handle*>(handle);
  peaks::Processors& p = h->processors[ch & 1];
  if (function < 0 || function >= static_cast<int>(peaks::PROCESSOR_FUNCTION_LAST)) return;
  if (function != h->function[ch & 1]) {
    p.set_function(static_cast<peaks::ProcessorFunction>(function));
    h->function[ch & 1] = static_cast<int>(p.function());
  }
  p.set_parameter(0, p0);
  p.set_parameter(1, p1);
  p.set_parameter(2, p2);
  p.set_parameter(3, p3);
}

int dmcpeaks_function(void* handle, int ch) {
  return static_cast<int>(static_cast<Handle*>(handle)->processors[ch & 1].function());
}

// Renders `n` samples of processor `ch` with the gate input held at `gate`. `n` must be a multiple of 8 (the firmware's
// block, peaks::kBlockSize): the firmware is only ever called with whole blocks, and two of its processors (Bytebeats
// and, through the same code, the Randomised drums) write a whole downsampling group per input sample and count the
// remaining room with an unsigned decrement, so a call with a block that is not a multiple of the group writes past the
// end of the buffer (found with AddressSanitizer on the unmodified source). Any tail shorter than 8 is left silent.
void dmcpeaks_render(void* handle, int ch, int gate, int16_t* out, int n) {
  Handle* h = static_cast<Handle*>(handle);
  peaks::Processors& p = h->processors[ch & 1];
  const int kBlock = 8;
  int done = 0;
  for (; done + kBlock <= n; done += kBlock) {
    peaks::GateFlags flags[kBlock];
    for (int i = 0; i < kBlock; ++i) {
      h->gate[ch & 1] = peaks::ExtractGateFlags(h->gate[ch & 1], gate != 0);
      flags[i] = h->gate[ch & 1];
    }
    p.Process(flags, out + done, kBlock);
  }
  for (int i = done; i < n; ++i) out[i] = 0;
}

}  // extern "C"
