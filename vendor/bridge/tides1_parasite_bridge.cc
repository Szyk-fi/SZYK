// C ABI wrapper around the Tides PARASITE generator (Matthias Puech's Parasites, MIT, on Mutable
// Instruments' Tides (2013), (c) Emilie Gillet; vendored in vendor/alt/parasites/ptides with namespace
// `tides` renamed `ptides` by -D so it links beside the stock generator). It drives
// ptides::Generator in the order of the Parasite's own tides/tides.cc: the main loop sets the
// parameters and fills a block (harmonic feature mode takes the pitch through set_pitch_high_range,
// random feature mode takes the pulse width from the attenuverter), the DAC tick (48 kHz, divided by
// clock_divider()) reads the gate inputs and takes one sample. Nothing of the DSP is reimplemented;
// the 7-scale quantizer of CvScaler::pitch() is copied here from tides/cv_scaler.h (minus the ADC
// hysteresis filter, which smooths analog jitter this sim does not have).

#include <cstdint>
#include <cstring>

#include "pstmlib/utils/dsp.h"
#include "pstmlib/utils/random.h"
#include "ptides/generator.h"
#include "ptides/resources.h"

namespace {

const int kOctave = 12 * 128;
#define SE * 128
const uint16_t quantize_lut[7][12] = {
  {0, 1 SE, 2 SE, 3 SE, 4 SE, 5 SE, 6 SE, 7 SE, 8 SE, 9 SE, 10 SE, 11 SE},
  {0, 0, 2 SE, 2 SE, 4 SE, 5 SE, 5 SE, 7 SE, 7 SE, 9 SE, 9 SE, 11 SE},
  {0, 0, 2 SE, 3 SE, 3 SE, 5 SE, 5 SE, 7 SE, 8 SE, 8 SE, 10 SE, 10 SE},
  {0, 0, 2 SE, 2 SE, 4 SE, 4 SE, 6 SE, 6 SE, 8 SE, 8 SE, 10 SE, 10 SE},
  {0, 0, 3 SE, 3 SE, 3 SE, 5 SE, 5 SE, 7 SE, 7 SE, 10 SE, 10 SE, 10 SE},
  {0, 0, 0, 0, 7 SE, 7 SE, 7 SE, 7 SE, 10 SE, 10 SE, 10 SE, 10 SE},
  {0, 0, 0, 0, 0, 0, 7 SE, 7 SE, 7 SE, 7 SE, 7 SE, 7 SE},
};

struct Handle {
  tides::Generator generator;
  uint8_t previous_state;
  uint32_t dac_divider;
  tides::GeneratorSample held;
  bool configured = false;
  int mode = 0, range = 0, sync = 0, feature = 0;
};

}  // namespace

extern "C" {

void* tides1p_create() {
  Handle* h = new Handle();
  // The firmware's Generator is a global: zeroed storage, and Init() leaves some members alone.
  memset(static_cast<void*>(&h->generator), 0, sizeof(h->generator));
  h->generator.Init();
  h->generator.feature_mode_ = tides::Generator::FEAT_MODE_FUNCTION;
  h->previous_state = 0;
  h->dac_divider = 0;
  h->held.unipolar = 0;
  h->held.bipolar = 0;
  h->held.flags = 0;
  return h;
}

// The firmware's random generator is one global (stmlib::Random); a test seeds it so a run is repeatable.
void tides1p_seed(unsigned seed) { stmlib::Random::Seed(seed); }

void tides1p_destroy(void* handle) { delete static_cast<Handle*>(handle); }

// Ui::UpdateMode / UpdateRange / the feature switch. mode: 0 AD, 1 looping, 2 AR. range: 0 high,
// 1 medium, 2 low. feature: 0 function, 1 harmonic (Two-bumps), 2 random (Two-drunks).
void tides1p_configure(void* handle, int mode, int range, int sync, int feature) {
  Handle* h = static_cast<Handle*>(handle);
  bool feature_changed = !h->configured || h->feature != feature;
  if (feature_changed) {
    h->generator.feature_mode_ = static_cast<tides::Generator::FeatureMode>(feature);
  }
  // Ui applies the mode and the range on start-up and on every press (and after a feature change).
  if (feature_changed || h->mode != mode || h->range != range) {
    h->generator.set_range(static_cast<tides::GeneratorRange>(range));
    h->generator.set_mode(static_cast<tides::GeneratorMode>(mode));
  }
  if (!h->configured || h->sync != sync) h->generator.set_sync(sync != 0);
  h->configured = true;
  h->mode = mode;
  h->range = range;
  h->sync = sync;
  h->feature = feature;
}

// CvScaler::pitch() after the ADC: `pitch` is the pitch word (1/128 semitone, 60 << 7 = 0 V), `scale`
// 0 off or 1..7 the scales of quantize_lut.
int tides1p_quantize(int pitch, int scale) {
  if (scale < 1 || scale > 7) return pitch;
  if (pitch < 0) pitch = 0;
  uint16_t semi = static_cast<uint16_t>(pitch) >> 7;
  uint16_t octaves = semi / 12;
  semi -= octaves * 12;
  return octaves * kOctave + quantize_lut[scale - 1][semi];
}

// `n` ticks of the 48 kHz DAC clock; pitch and fm are the pitch word and the FM term kept apart (the
// Parasite's generator adds them itself, and syncs its ratio to the pitch alone), `pulse_width` the raw
// attenuverter (random feature mode only).
void tides1p_run(
    void* handle, int pitch, int fm, int pulse_width, int shape, int slope, int smoothness, int freeze,
    const uint8_t* gate, const uint8_t* clock, uint16_t* uni, int16_t* bi, uint8_t* flags, int n) {
  Handle* h = static_cast<Handle*>(handle);
  tides::Generator& g = h->generator;
  for (int i = 0; i < n; ++i) {
    if (g.writable_block()) {
      if (g.feature_mode_ == tides::Generator::FEAT_MODE_HARMONIC) {
        g.set_pitch_high_range(static_cast<int16_t>(pitch), static_cast<int16_t>(fm));
      } else {
        g.set_pitch(static_cast<int16_t>(pitch), static_cast<int16_t>(fm));
      }
      if (g.feature_mode_ == tides::Generator::FEAT_MODE_RANDOM) {
        g.set_pulse_width(static_cast<uint16_t>(pulse_width));
      }
      g.set_shape(static_cast<int16_t>(shape));
      g.set_slope(static_cast<int16_t>(slope));
      g.set_smoothness(static_cast<int16_t>(smoothness));
      g.FillBuffer();
    }
    ++h->dac_divider;
    if (h->dac_divider >= g.clock_divider()) {
      h->dac_divider = 0;
      uint8_t state = 0;
      if (freeze) state |= tides::CONTROL_FREEZE;
      if (gate[i]) state |= tides::CONTROL_GATE;
      if (clock[i]) state |= tides::CONTROL_CLOCK;
      if (!(h->previous_state & tides::CONTROL_CLOCK) && (state & tides::CONTROL_CLOCK)) state |= tides::CONTROL_CLOCK_RISING;
      if (!(h->previous_state & tides::CONTROL_GATE) && (state & tides::CONTROL_GATE)) state |= tides::CONTROL_GATE_RISING;
      if ((h->previous_state & tides::CONTROL_GATE) && !(state & tides::CONTROL_GATE)) state |= tides::CONTROL_GATE_FALLING;
      h->previous_state = state;
      h->held = g.Process(state);
    }
    uni[i] = h->held.unipolar;
    bi[i] = h->held.bipolar;
    flags[i] = h->held.flags;
  }
}

int tides1p_clock_divider(void* handle) { return static_cast<int>(static_cast<Handle*>(handle)->generator.clock_divider()); }

}  // extern "C"
