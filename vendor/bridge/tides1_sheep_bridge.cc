// C ABI wrapper around SHEEP: Mutable Instruments' original Tides (2013) built with the WAVETABLE_HACK of
// tides/generator.h (the wavetable oscillator firmware; compiled under namespace `sheep` by -D so it links beside the
// stock generator, see tides1_sheep.defines). Otherwise identical to tides1_bridge.cc. Original comment follows:
// C ABI wrapper around Mutable Instruments' original Tides (2013) tidal
// modulator, from vendor/eurorack/tides (MIT-licensed, (c) Emilie Gillet).
// It runs tides::Generator exactly as tides/tides.cc does: the DAC tick
// (48 kHz; one in `clock_divider()` ticks in the LOW range) reads the gate
// inputs, takes one sample from Generator::Process(control), and the main
// loop hands the generator its parameters and lets it render the block that
// just freed up. Nothing of the DSP is reimplemented here.
//
// The 16-bit outputs are what the firmware sends its two DACs and its two
// gate pins (tides.cc: unipolar, bipolar, end-of-attack, end-of-release).

#include <cstdint>
#include <cstring>

#include "stmlib/utils/dsp.h"
#include "tides/generator.h"
#include "tides/resources.h"

namespace {

struct Handle {
  tides::Generator generator;
  uint8_t previous_state;
  uint32_t dac_divider;
  tides::GeneratorSample held;
  int16_t shape, slope, smoothness, pitch;
  bool configured = false;
  int mode = 0, range = 0, sync = 0;
};

}  // namespace

extern "C" {

void* tides1s_create() {
  Handle* h = new Handle();
  // The firmware's Generator is a global: zeroed storage, and Init() leaves some members alone.
  memset(static_cast<void*>(&h->generator), 0, sizeof(h->generator));
  h->generator.Init();
  h->previous_state = 0;
  h->dac_divider = 0;
  h->held.unipolar = 0;
  h->held.bipolar = 0;
  h->held.flags = 0;
  h->shape = h->slope = h->smoothness = 0;
  h->pitch = 60 << 7;
  return h;
}

void tides1s_destroy(void* handle) { delete static_cast<Handle*>(handle); }

// Ui::UpdateMode / UpdateRange / set_sync. mode: 0 AD, 1 looping, 2 AR.
// range: 0 high (audio), 1 medium, 2 low.
void tides1s_configure(void* handle, int mode, int range, int sync) {
  Handle* h = static_cast<Handle*>(handle);
  // Ui::Init calls UpdateMode/UpdateRange once and the buttons call them on a press: apply on the
  // first call and whenever a value changes (set_range clears the filters, set_mode(looping) starts it).
  if (!h->configured || h->mode != mode || h->range != range) {
    h->generator.set_range(static_cast<tides::GeneratorRange>(range));
    h->generator.set_mode(static_cast<tides::GeneratorMode>(mode));
  }
  if (!h->configured || h->sync != sync) h->generator.set_sync(sync != 0);
  h->configured = true;
  h->mode = mode;
  h->range = range;
  h->sync = sync;
}

// Runs `n` ticks of the 48 kHz DAC clock. `freeze`, `gate` and `clock` are
// the three digital inputs for the whole call, plus per-call edge handling
// exactly as GateInput::Read does it. `pitch` is cv_scaler.pitch() (1/128
// semitone, 60 << 7 = the knob at noon, 0 V); shape, slope and smoothness
// are the scaler's int16 values (-32768..32767). Writes `n` frames of
// (unipolar u16, bipolar i16, flags) to `out`.
void tides1s_run(
    void* handle,
    int pitch,
    int shape,
    int slope,
    int smoothness,
    int freeze,
    const uint8_t* gate,
    const uint8_t* clock,
    uint16_t* uni,
    int16_t* bi,
    uint8_t* flags,
    int n) {
  Handle* h = static_cast<Handle*>(handle);
  tides::Generator& g = h->generator;
  h->pitch = static_cast<int16_t>(pitch);
  h->shape = static_cast<int16_t>(shape);
  h->slope = static_cast<int16_t>(slope);
  h->smoothness = static_cast<int16_t>(smoothness);
  for (int i = 0; i < n; ++i) {
    // main(): while a block is writable, set the parameters and render.
    if (g.writable_block()) {
      g.set_pitch(h->pitch);
      g.set_shape(h->shape);
      g.set_slope(h->slope);
      g.set_smoothness(h->smoothness);
      g.Process();
    }
    // TIM1_UP_IRQHandler: divide the 48 kHz clock, read the gate inputs.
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

// CvScaler::pitch()'s attenuverter law (tides/cv_scaler.h): `raw` is the pot as the scaler sees it,
// 0..65535 over its half (mirrored); returns lut_attenuverter_curve interpolated, 0..65535.
int tides1s_attenuverter(int raw) {
  return static_cast<int>(stmlib::Interpolate88(tides::lut_attenuverter_curve, static_cast<uint16_t>(raw)));
}

int tides1s_clock_divider(void* handle) { return static_cast<int>(static_cast<Handle*>(handle)->generator.clock_divider()); }

}  // extern "C"
