// C ABI wrapper around the Plaits Palette voice (Lyle Mills / Rubato Audio's firmware, MIT; vendored at vendor/alt/palette, built
// beside the stock Plaits under -Dplaits=pplaits -Dstmlib=pstmlib). Like plaits_bridge.cc it contains no synthesis code: it
// fills the fork's Patch and Modulations the way the module's firmware does with every option at its factory value (all the
// alternate-firmware option fields zero: trigger response, MODEL/LEVEL CV, aux output, hold on trigger, attenuverter mode...),
// so the voice sounds as the Palette module does out of the box, and renders in kMaxBlockSize chunks.
//
// What the module's panel gives the firmware and this bridge does not: the fourth synthesis macro (the frequency knob while it
// is locked) stays at its centre value, which is every engine's stock sound; the sync input, the FM input, stereo and the sub-
// oscillator on AUX are off; custom user-data banks are not loaded (the default recipe has none).
//
// The engine count and the order are the recipe's (dsp/engine_config.h): index 0..7 are VA VCF, Phase Distortion, Glisson, GENDY,
// Scanned, Pulsar, String Machine, Chiptune; 8..23 are the sixteen original engines in their original order.

#include <cstdint>
#include <cstring>
#include <vector>

#include "pplaits/dsp/voice.h"
#include "pstmlib/utils/random.h"

namespace {

struct Handle {
  plaits::Voice voice;
  // The engines share one scratch buffer, one at a time (Voice::Init gives each the same region and Render re-initialises the
  // engine it switches to). The module's firmware has 16 KB for this; 32 KB is room to spare, and it is allocated here, once,
  // never while rendering.
  std::vector<uint8_t> scratch;
};

}  // namespace

extern "C" {

void* pplaits_voice_create() {
  Handle* h = new Handle();
  h->scratch.resize(32 * 1024);
  stmlib::BufferAllocator allocator(h->scratch.data(), h->scratch.size());
  h->voice.Init(&allocator);
  return h;
}

void pplaits_voice_destroy(void* handle) {
  delete static_cast<Handle*>(handle);
}

// Seeds the (per-thread) random generator the engines draw from: the golden test needs a known start.
void pplaits_seed(uint32_t seed) {
  stmlib::Random::Seed(seed);
}

// How many engines the compiled recipe has.
int pplaits_engine_count() {
  return plaits::kMaxEngines;
}

// Renders `size` mono samples (the "out" channel) at 48 kHz, any length, in kMaxBlockSize chunks. `engine` is clamped to the
// recipe's range. `level_patched` makes the low-pass gate follow `level` (a held note); otherwise `level` is ignored and each
// trigger is a pluck, as on the module with nothing patched to LEVEL.
void pplaits_voice_render(
    void* handle, int engine, float note, float harmonics, float timbre,
    float morph, float decay, float lpg_colour, float trigger, float level,
    int level_patched, float* out, int size) {
  Handle* h = static_cast<Handle*>(handle);

  plaits::Patch patch;
  std::memset(&patch, 0, sizeof(patch));
  patch.note = note;
  patch.harmonics = harmonics;
  patch.timbre = timbre;
  patch.morph = morph;
  patch.engine = engine < 0 ? 0 : (engine >= plaits::kMaxEngines ? plaits::kMaxEngines - 1 : engine);
  patch.decay = decay;
  patch.lpg_colour = lpg_colour;

  plaits::Modulations modulations;
  std::memset(&modulations, 0, sizeof(modulations));
  modulations.trigger = trigger;
  modulations.level = level;
  modulations.trigger_patched = true;
  modulations.level_patched = level_patched != 0;

  int remaining = size;
  float* dst = out;
  while (remaining > 0) {
    int chunk = remaining > static_cast<int>(plaits::kMaxBlockSize)
        ? static_cast<int>(plaits::kMaxBlockSize)
        : remaining;
    plaits::Voice::Frame frames[plaits::kMaxBlockSize];
    h->voice.Render(patch, modulations, frames, chunk);
    for (int i = 0; i < chunk; i++) {
      dst[i] = frames[i].out / 32768.0f;
    }
    dst += chunk;
    remaining -= chunk;
  }
}

}  // extern "C"
