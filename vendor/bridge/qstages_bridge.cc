// C ABI wrapper around qiemem's alternate Stages firmware (github.com/qiemem/eurorack, stages/, MIT, (c) Emilie Gillet,
// with joeSeggiola's and Bryan Head's changes; see vendor/alt/PATCHES.md). Same job as stages_bridge.cc for the stock
// firmware: a "group" of up to eight segments is configured and given each segment's slider and pot, then rendered.
// What it adds on top of the stock bridge is the per-segment state the firmware keeps in its settings (polarity,
// frequency range, quantiser scale, reset-on-gate) and the slider/CV pre-processing that chain_state.h does before
// the generator sees a value (range windows, bipolar scaling, attenuation, quantisation), written out here because
// chain_state.cc itself is bound to the module's hardware. No DSP of its own.

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <new>

#include "qstages/modes.h"
#include "qstages/quantizer.h"
#include "qstages/quantizer_scales.h"
#include "qstages/segment_generator.h"
#include "stmlib/dsp/hysteresis_quantizer.h"
#include "qstages/qstmlib/utils/random.h"
#include "stmlib/utils/gate_flags.h"

namespace {

const int kBlock = 8;
const int kMax = 8;

struct Handle {
  stages::SegmentGenerator generator;
  stmlib::GateFlags previous_gate;
  stmlib::HysteresisQuantizer2 step_quantizer[stages::kMaxNumSegments + kMax];
  stages::Quantizer quantizer[kMax];
  int n;
  int type[kMax];
  int loop[kMax];
  int bipolar[kMax];
  int range[kMax];
  int scale[kMax];
};

float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

// chain_state.h's IOBuffer::Block::cv_slider_alt
float CvSliderAlt(float cv, float slider, float slider_min, float slider_range, float cv_min, float cv_range) {
  return Clamp((cv_range * cv + cv_min) + (slider_range * slider + slider_min), -1.0f, 1.999995f);
}

}  // namespace

extern "C" {

// Seeds the firmware's random generator (one per thread: see vendor/alt/PATCHES.md), for the reference test.
void qstages_seed(uint32_t seed) { stmlib::Random::Seed(seed); }

int qstages_block_size() { return kBlock; }
float qstages_sample_rate() { return stages::kSampleRate; }
int qstages_scale_count() { return 4; }

// advanced: 0 = segment generator mode, 1 = advanced segment generator (adds the Random segment type).
void* qstages_create(int advanced) {
  Handle* h = new (calloc(1, sizeof(Handle))) Handle();
  stages::MultiMode mode = advanced ? stages::MULTI_MODE_STAGES_ADVANCED : stages::MULTI_MODE_STAGES;
  h->generator.Init(mode, h->step_quantizer);
  for (int i = 0; i < kMax; ++i) {
    h->quantizer[i].Init();
    h->quantizer[i].Configure(stages::scales[0]);
  }
  h->previous_gate = stmlib::GATE_FLAG_LOW;
  return h;
}

// Switches between the two modes without re-creating the generator; the caller configures the group again afterwards.
void qstages_set_mode(void* handle, int advanced) {
  static_cast<Handle*>(handle)->generator.SetMode(advanced ? stages::MULTI_MODE_STAGES_ADVANCED : stages::MULTI_MODE_STAGES);
}

void qstages_destroy(void* handle) {
  Handle* h = static_cast<Handle*>(handle);
  h->~Handle();
  free(h);
}

// types 0 ramp, 1 step, 2 hold, 3 random (advanced only); loops/bipolar/reset 0/1; range 0 default, 1 slow, 2 fast,
// 3 audio; scale 0 off, 1 semitones, 2 ionian, 3 pentatonic. n is 1..8.
void qstages_configure(void* handle, int has_trigger, const int* types, const int* loops, const int* bipolar, const int* range,
                       const int* scale, const int* reset, int n) {
  Handle* h = static_cast<Handle*>(handle);
  if (n < 1) n = 1;
  if (n > kMax) n = kMax;
  stages::segment::Configuration config[kMax];
  for (int i = 0; i < n; ++i) {
    config[i].type = static_cast<stages::segment::Type>(types[i] & 3);
    config[i].loop = loops[i] != 0;
    config[i].bipolar = bipolar[i] != 0;
    config[i].range = static_cast<stages::segment::FreqRange>(range[i] & 3);
    config[i].quant_scale = scale[i] & 3;
    config[i].reset_on_gate = reset[i] != 0;
    if (h->scale[i] != (scale[i] & 3) || h->n == 0) h->quantizer[i].Configure(stages::scales[scale[i] & 3]);
    h->type[i] = types[i] & 3;
    h->loop[i] = loops[i];
    h->bipolar[i] = bipolar[i];
    h->range[i] = range[i] & 3;
    h->scale[i] = scale[i] & 3;
  }
  h->n = n;
  h->generator.Configure(has_trigger != 0, config, n);
}

// slider and cv in the module's units (slider 0..1, cv -1..1 for -8..+8 V full scale), pot 0..1.
void qstages_set_segment(void* handle, int index, float slider, float pot, float cv) {
  Handle* h = static_cast<Handle*>(handle);
  if (index < 0 || index >= kMax) return;
  float primary = Clamp(cv + slider, -1.0f, 1.999995f);
  const bool preprocess = index != 0 || h->generator.needs_cv_preprocessing();
  if (preprocess) {
    switch (h->type[index]) {
      case stages::segment::TYPE_RAMP:
        if (h->n == 1 && h->loop[index]) {
          primary = Clamp(cv + slider, -1.0f, 1.999995f);
        } else if (h->range[index] == 2) {
          primary = CvSliderAlt(cv, slider, 1.0f, 0.98f, 0.0f, 1.0f);
        } else if (h->range[index] == 1) {
          primary = CvSliderAlt(cv, slider, 0.0f, 0.6667f, 0.0f, 1.0f);
        }
        break;
      case stages::segment::TYPE_TURING:
        break;
      default: {
        const bool bipolar = h->bipolar[index] != 0;
        const bool quantize = h->scale[index] > 0;
        const bool att = index == 0 && h->generator.needs_attenuation();
        const float raw = CvSliderAlt(cv, slider, (bipolar ? -1.0f : 0.0f) * (quantize ? 0.25f : 1.0f),
                                      (bipolar ? 2.0f : 1.0f) * (quantize ? 0.25f : 1.0f), 0.0f,
                                      att ? (bipolar ? 2.0f * pot - 1.0f : pot) : 1.0f);
        primary = quantize ? h->quantizer[index].Process(raw) : raw;
        break;
      }
    }
  }
  h->generator.set_segment_parameters(index, primary, pot, cv, slider);
}

// One block of up to 8 samples; same contract as stages_process. `changed` receives the discrete-change bitmask.
int qstages_process(void* handle, int gate, float* value, float* phase, int* segment, int n) {
  Handle* h = static_cast<Handle*>(handle);
  if (n > kBlock) n = kBlock;
  stmlib::GateFlags flags[kBlock];
  for (int i = 0; i < n; ++i) {
    h->previous_gate = stmlib::ExtractGateFlags(h->previous_gate, gate != 0);
    flags[i] = h->previous_gate;
  }
  stages::SegmentGenerator::Output out[kBlock];
  bool idle = h->generator.Process(flags, out, n);
  for (int i = 0; i < n; ++i) {
    value[i] = out[i].value;
    phase[i] = out[i].phase;
    segment[i] = out[i].segment;
  }
  return idle ? 1 : 0;
}

}  // extern "C"
