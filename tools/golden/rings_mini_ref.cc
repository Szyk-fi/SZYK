// Reference run for the Rings Mini-Elements golden test (src/apps/rings.rs). It drives the vendored mrings::Part and
// StringSynthPart (Lyle Mills' Rings firmware, MIT) directly in the order the firmware's rings.cc FillBuffer does
// (PerformanceState and Patch filled, Process on a block of kMaxBlockSize samples), WITHOUT vendor/bridge/
// rings_mini_bridge.cc, so the test compares the Rust app's path with an independent build.
// Build + regenerate: tools/golden/rings_mini_make.sh
// Input (stdin, floats are thousandths, note is in 1/100 semitone):
//   model fx poly structure brightness damping position note fm mode wave hold table timbre period width blocks
//   (a strum, and the strum gate, from a gate high for the first `width` of every `period` samples; internal exciter)
// Output: the same line, then "|" min, max and FNV-1a of all samples (out and aux, as 16-bit).
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include "mrings/mstmlib/utils/random.h"
#include "mrings/dsp/part.h"
#include "mrings/dsp/patch.h"
#include "mrings/dsp/performance_state.h"
#include "mrings/dsp/string_synth_part.h"
using namespace rings;
static uint16_t reverb_buffer[32768];
int main() {
  int model, fx, poly, st, br, da, po, note, fm, mode, wave, hold, table, timbre, period, width, blocks;
  while (scanf("%d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d", &model, &fx, &poly, &st, &br, &da, &po, &note, &fm, &mode, &wave, &hold, &table, &timbre, &period, &width, &blocks) == 17) {
    alignas(Part) static unsigned char pstore[sizeof(Part)];
    alignas(StringSynthPart) static unsigned char sstore[sizeof(StringSynthPart)];
    memset(pstore, 0, sizeof(pstore)); memset(sstore, 0, sizeof(sstore)); memset(reverb_buffer, 0, sizeof(reverb_buffer));
    stmlib::Random::Seed(1);
    Part& part = *new (pstore) Part();
    StringSynthPart& synth = *new (sstore) StringSynthPart();
    part.Init(reverb_buffer);
    synth.Init(reverb_buffer);
    part.set_polyphony(poly);
    part.set_model(static_cast<ResonatorModel>(model < 6 ? model : 0));
    synth.set_polyphony(poly);
    synth.set_fx(static_cast<FxType>(fx));
    bool egg = model == 6;
    Patch patch;
    patch.structure = st / 1000.0f; patch.brightness = br / 1000.0f; patch.damping = da / 1000.0f; patch.position = po / 1000.0f;
    uint64_t hash = 1469598103934665603ULL;
    int mn = 32767, mx = -32768;
    long t = 0;
    for (int b = 0; b < blocks; ++b, t += kMaxBlockSize) {
      PerformanceState ps;
      memset(&ps, 0, sizeof(ps));
      ps.strum = (t % period) == 0;
      ps.strum_gate = (t % period) < width;
      ps.internal_exciter = true;
      ps.mode = egg ? MODE_EASTER_EGG : static_cast<PerformanceMode>(mode);
      ps.chord_table = static_cast<ChordTable>(table);
      ps.waveform_exciter = wave;
      ps.strum_hold_option = hold;
      ps.tonic = 0.0f;
      ps.note = note / 100.0f;
      ps.fm = fm / 1000.0f;
      ps.frequency_locked = ps.MiniElements() ? 1 : 0;
      ps.locked_frequency_pot_value = timbre / 1000.0f;
      int chords = table == CHORD_TABLE_BRYAN ? kNumBryanChords : table == CHORD_TABLE_JON ? kNumJonChords
          : egg ? kNumJoeEasterEggChords : poly == 1 ? 15 : poly == 2 ? 21 : poly == 3 ? 16 : kMaxNumJoeChords;
      int chord = static_cast<int>(patch.structure * (chords - 1) + 0.5f);
      ps.chord = chord < 0 ? 0 : (chord > chords - 1 ? chords - 1 : chord);
      float in[kMaxBlockSize], out[kMaxBlockSize], aux[kMaxBlockSize];
      memset(in, 0, sizeof(in));
      if (egg) synth.Process(ps, patch, in, out, aux, kMaxBlockSize); else part.Process(ps, patch, in, out, aux, kMaxBlockSize);
      for (size_t i = 0; i < kMaxBlockSize; ++i) {
        for (float v : {out[i], aux[i]}) {
          long x = lrintf(v * 32768.0f);
          int16_t s = x > 32767 ? 32767 : (x < -32768 ? -32768 : x);
          hash ^= static_cast<uint16_t>(s); hash *= 1099511628211ULL;
          if (s < mn) mn = s;
          if (s > mx) mx = s;
        }
      }
    }
    printf("%d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d | %d %d %016llx\n", model, fx, poly, st, br, da, po, note, fm, mode, wave, hold, table, timbre, period, width, blocks, mn, mx, (unsigned long long)hash);
  }
  return 0;
}
