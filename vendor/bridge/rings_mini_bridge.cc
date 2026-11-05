// C ABI wrapper around Lyle Mills' alternate Rings firmware, "Mini-Elements" (github.com/lylepmills/eurorack,
// rings/, MIT, (c) Emilie Gillet; see vendor/alt/PATCHES.md), so Rust drives it as it drives the stock Rings
// (rings_bridge.cc). No DSP of its own: it fills mrings::Patch and mrings::PerformanceState the way that firmware's
// CvScaler does (rings/cv_scaler.cc), then calls mrings::Part::Process (or StringSynthPart for the easter egg),
// exactly as its rings.cc does.
//
// Left out: the module's calibration and normalisation probing, the frequency-lock toggle (here the frequency lock is
// implied by the Mini-Elements modes, where the locked FREQUENCY pot is the exciter's Timbre) and the "FM input
// repurposed" option. This firmware runs at 32 kHz (its rings/dsp/dsp.h), blocks of 24 samples.

#include <cstdint>
#include <cstring>

#include "mrings/mstmlib/utils/random.h"
#include "mrings/dsp/dsp.h"
#include "mrings/dsp/part.h"
#include "mrings/dsp/patch.h"
#include "mrings/dsp/performance_state.h"
#include "mrings/dsp/string_synth_part.h"

namespace {

struct Handle {
  rings::Part part;
  rings::StringSynthPart string_synth;
  uint16_t reverb_buffer[32768];
  int polyphony;
  int fx;
};

// CvScaler::NumChords.
int num_chords(int table, bool easter_egg, int polyphony) {
  if (table == rings::CHORD_TABLE_BRYAN) return rings::kNumBryanChords;
  if (table == rings::CHORD_TABLE_JON) return rings::kNumJonChords;
  if (easter_egg) return rings::kNumJoeEasterEggChords;
  if (polyphony == 1) return 15;
  if (polyphony == 2) return 21;
  if (polyphony == 3) return 16;
  return rings::kMaxNumJoeChords;
}

}  // namespace

extern "C" {

// Seeds the firmware's random generator (one per thread, see vendor/alt/PATCHES.md), for the reference test.
void mrings_seed(uint32_t seed) { stmlib::Random::Seed(seed); }

int mrings_block_size() { return static_cast<int>(rings::kMaxBlockSize); }
float mrings_sample_rate() { return rings::kSampleRate; }

void* mrings_create() {
  Handle* h = new Handle();
  std::memset(h->reverb_buffer, 0, sizeof(h->reverb_buffer));
  h->part.Init(h->reverb_buffer);
  h->string_synth.Init(h->reverb_buffer);
  h->polyphony = 1;
  h->fx = 0;
  h->part.set_polyphony(1);
  h->part.set_model(rings::RESONATOR_MODEL_MODAL);
  h->string_synth.set_polyphony(1);
  h->string_synth.set_fx(rings::FX_FORMANT);
  return h;
}

void mrings_destroy(void* handle) { delete static_cast<Handle*>(handle); }

// model 0..5: rings::ResonatorModel, 6: the easter egg string synth with `fx`. mode: 0 Rings, 1 Rings + waveform,
// 2 Mini-Elements, 3 Mini-Elements + exciter (rings::PerformanceMode; the easter egg mode follows from model 6).
// waveform_exciter 0..2 (square / bow, impulse train / blow, saw / strike), hold 0/1 (hold on strum), chord_table
// 0..2 (classic, Jon, Joe), timbre 0..1 (the locked FREQUENCY pot, the exciter's Timbre in Mini-Elements modes).
void mrings_render(void* handle, int model, int fx, int polyphony, float structure, float brightness, float damping,
                   float position, float note, float fm, int strum, int strum_gate, int internal_exciter, int mode,
                   int waveform_exciter, int hold, int chord_table, float timbre, const float* in, float* out,
                   float* aux, int n) {
  Handle* h = static_cast<Handle*>(handle);
  if (polyphony != h->polyphony) {
    h->polyphony = polyphony;
    h->part.set_polyphony(polyphony);
    h->string_synth.set_polyphony(polyphony);
  }
  if (model >= 0 && model < rings::RESONATOR_MODEL_LAST) {
    h->part.set_model(static_cast<rings::ResonatorModel>(model));
  }
  if (fx != h->fx && fx >= 0 && fx < rings::FX_LAST) {
    h->fx = fx;
    h->string_synth.set_fx(static_cast<rings::FxType>(fx));
  }
  const bool easter_egg = model == 6;

  rings::Patch patch;
  patch.structure = structure;
  patch.brightness = brightness;
  patch.damping = damping;
  patch.position = position;

  rings::PerformanceState performance;
  std::memset(&performance, 0, sizeof(performance));
  performance.strum = strum != 0;
  performance.strum_gate = strum_gate != 0;
  performance.internal_exciter = internal_exciter != 0;
  performance.internal_strum = false;
  performance.internal_note = false;
  performance.mode = easter_egg ? rings::MODE_EASTER_EGG : static_cast<rings::PerformanceMode>(mode < 0 ? 0 : (mode > 3 ? 3 : mode));
  performance.chord_table = static_cast<rings::ChordTable>(chord_table < 0 ? 0 : (chord_table > 2 ? 2 : chord_table));
  performance.waveform_exciter = static_cast<uint8_t>(waveform_exciter < 0 ? 0 : (waveform_exciter > 2 ? 2 : waveform_exciter));
  performance.strum_hold_option = hold ? 1 : 0;
  performance.fm_input_option = 0;
  performance.tonic = 0.0f;
  performance.note = note;
  performance.fm = fm;
  performance.frequency_locked = performance.MiniElements() ? 1 : 0;
  performance.locked_frequency_pot_value = timbre;
  const int chords = num_chords(chord_table, easter_egg, polyphony);
  int chord = static_cast<int>(structure * static_cast<float>(chords - 1) + 0.5f);
  performance.chord = chord < 0 ? 0 : (chord > chords - 1 ? chords - 1 : chord);

  float input[rings::kMaxBlockSize];
  size_t size = n > static_cast<int>(rings::kMaxBlockSize) ? rings::kMaxBlockSize : static_cast<size_t>(n);
  for (size_t i = 0; i < size; ++i) input[i] = in ? in[i] : 0.0f;

  if (easter_egg) {
    h->string_synth.Process(performance, patch, input, out, aux, size);
  } else {
    h->part.Process(performance, patch, input, out, aux, size);
  }
}

}  // extern "C"
