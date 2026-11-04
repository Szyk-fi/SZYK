// C ABI wrapper around Mutable Instruments' Yarns (from vendor/eurorack/yarns, MIT-licensed,
// (c) Emilie Gillet; the root README calls the AVR projects GPL, but every Yarns firmware source
// file carries the MIT notice -- only yarns/scale_editor/music/scala/scala.py, a desktop helper that
// is not compiled here, is GPL): the multi, its parts and voices, the MIDI handler (note allocation,
// arpeggiator, step sequencer, tuning, clock), the settings table and the 4-line menus per layout are
// the firmware's own code. yarns/yarns.cc's interrupt handlers and main loop -- SysTick (8 kHz:
// MIDI in, `multi.Refresh()`, `GetCvGate`), the DAC timer (`RefreshInternalClock`, audio) and
// `ProcessInput / ProcessInternalClockEvents / RenderAudio` -- are `yarns_run` below, in the same
// order. The display, encoder and switches (ui.cc) are the host's menu; flash storage is a RAM stand-in.
//
// Yarns is global state in the firmware (one `multi`), so there is one instance per process.

#include <cstdint>
#include <cstdio>
#include <cstring>

#include "yarns/midi_handler.h"
#include "yarns/multi.h"
#include "yarns/settings.h"
#include "yarns/storage_manager.h"
#include "yarns/voice.h"

namespace yarns {

// ---- host stand-in for yarns/storage_manager.cc: the same code, RAM instead of flash ----
void StorageManager::SaveMulti(uint8_t slot) {
  stream_buffer_.Rewind();
  multi.Serialize(&stream_buffer_);
  slot_size_[1 + slot] = static_cast<uint16_t>(stream_buffer_.position());
  std::memcpy(slot_data_[1 + slot], stream_buffer_.bytes(), stream_buffer_.position());
}

bool StorageManager::LoadMulti(uint8_t slot) {
  stream_buffer_.Rewind();
  multi.Serialize(&stream_buffer_);
  uint32_t expected_size = stream_buffer_.position();
  if (slot_size_[1 + slot] != expected_size) return false;
  std::memcpy(stream_buffer_.mutable_bytes(), slot_data_[1 + slot], expected_size);
  DeserializeMulti();
  return true;
}

void StorageManager::SaveCalibration() {
  stream_buffer_.Rewind();
  multi.SerializeCalibration(&stream_buffer_);
  slot_size_[0] = static_cast<uint16_t>(stream_buffer_.position());
  std::memcpy(slot_data_[0], stream_buffer_.bytes(), stream_buffer_.position());
}

bool StorageManager::LoadCalibration() {
  stream_buffer_.Rewind();
  multi.SerializeCalibration(&stream_buffer_);
  uint32_t expected_size = stream_buffer_.position();
  if (slot_size_[0] != expected_size) return false;
  std::memcpy(stream_buffer_.mutable_bytes(), slot_data_[0], expected_size);
  stream_buffer_.Rewind();
  multi.DeserializeCalibration(&stream_buffer_);
  return true;
}

void StorageManager::SysExSendMulti() {
  stream_buffer_.Rewind();
  multi.Serialize(&stream_buffer_);
  midi_handler.SysExSendPackets(stream_buffer_.bytes(), stream_buffer_.position());
}

void StorageManager::DeserializeMulti() {
  stream_buffer_.Rewind();
  multi.Deserialize(&stream_buffer_);
}

StorageManager storage_manager;

}  // namespace yarns

using namespace yarns;

namespace {
bool initialised = false;
uint8_t audio_source[4];
bool has_audio_sources = false;
}  // namespace

extern "C" {

// Init() of yarns.cc: settings, multi (calibration reset), the MIDI handler. The multi starts from
// the factory state (no saved program is loaded).
void yarns_init() {
  settings.Init();
  multi.Init(true);
  midi_handler.Init();
  std::memset(audio_source, 0xff, sizeof(audio_source));
  has_audio_sources = false;
  initialised = true;
}

// Bytes from the MIDI input, as SysTick pushes them.
void yarns_midi_in(const uint8_t* bytes, int n) {
  for (int i = 0; i < n; ++i) midi_handler.PushByte(bytes[i]);
}

// Drains the MIDI output (thru, arpeggiator and sequencer notes, clock).
int yarns_midi_out(uint8_t* out, int max) {
  int n = 0;
  while (n < max && midi_handler.mutable_high_priority_output_buffer()->readable()) {
    out[n++] = midi_handler.mutable_high_priority_output_buffer()->ImmediateRead();
  }
  while (n < max && midi_handler.mutable_output_buffer()->readable()) {
    out[n++] = midi_handler.mutable_output_buffer()->ImmediateRead();
  }
  return n;
}

// `ticks` SysTick periods of 1/8000 s. Per tick: the six DAC-timer clock refreshes that fit in it
// (48 kHz), the main loop's ProcessInput / ProcessInternalClockEvents / RenderAudio, then SysTick's
// multi.Refresh() and GetCvGate. cv and gate receive 4 values per tick.
void yarns_run(int ticks, uint16_t* cv, uint8_t* gate) {
  for (int t = 0; t < ticks; ++t) {
    for (int k = 0; k < 6; ++k) multi.RefreshInternalClock();
    midi_handler.ProcessInput();
    multi.ProcessInternalClockEvents();
    multi.RenderAudio();
    multi.Refresh();
    uint16_t c[4];
    bool g[4];
    multi.GetCvGate(c, g);
    has_audio_sources = multi.GetAudioSource(audio_source);
    for (int i = 0; i < 4; ++i) {
      cv[t * 4 + i] = c[i];
      gate[t * 4 + i] = g[i];
    }
  }
}

// One audio sample per output at 48 kHz (TIM1_UP_IRQHandler), or 0 for an output with no oscillator.
// Returns the bit mask of outputs that carry audio.
int yarns_audio(int16_t* out4) {
  int mask = 0;
  for (int i = 0; i < 4; ++i) {
    out4[i] = 0;
    if (audio_source[i] != 0xff) {
      out4[i] = static_cast<int16_t>(multi.mutable_voice(audio_source[i])->ReadSample() - 32768);
      mask |= 1 << i;
    }
  }
  return mask;
}

// ---- the settings table and the menus (settings.cc) ----
int yarns_setting_count() { return SETTING_LAST; }

void yarns_setting_info(int i, char* name, int name_len, char* short_name, int* domain, int* min_value, int* max_value, int* unit) {
  const Setting& s = settings.setting(i);
  std::strncpy(name, s.name, name_len - 1);
  name[name_len - 1] = 0;
  short_name[0] = s.short_name[0];
  short_name[1] = s.short_name[1];
  short_name[2] = 0;
  *domain = s.domain;
  *min_value = s.min_value;
  *max_value = s.max_value;
  *unit = s.unit;
}

// The menu of the current layout: setting indices, terminated by SETTING_LAST. Returns how many.
int yarns_menu(int* out, int max) {
  const SettingIndex* menu = settings.menu();
  int n = 0;
  while (menu[n] != SETTING_LAST && n < max) {
    out[n] = menu[n];
    ++n;
  }
  return n;
}

int yarns_setting_get(int i) {
  const Setting& s = settings.setting(i);
  int v = settings.Get(s);
  if (s.unit == SETTING_UNIT_INT8) v = static_cast<int8_t>(v);
  return v;
}
void yarns_setting_set(int i, int v) { settings.Set(settings.setting(i), static_cast<uint8_t>(v)); }
void yarns_setting_increment(int i, int d) { settings.Increment(settings.setting(i), d); }

// The two-character-per-cell text Ui::PrintSetting would put on the display.
void yarns_setting_print(int i, char* buffer, int len) {
  // Enumerations print the table entry whole (up to 18 characters: the firmware's display just shows the
  // first cells), and a stored value outside a table (a setting shared by two menu entries, like the arp
  // range and the rhythmic generator flag) would index past it: print "??" for that, as the firmware's
  // default branch does.
  char tmp[48] = {0};
  const Setting& s = settings.setting(i);
  if (s.unit == SETTING_UNIT_ENUMERATION && settings.Get(s) > s.max_value) {
    std::strcpy(tmp, "??");
  } else {
    settings.Print(s, tmp);
    // The firmware's two-digit display shows 120 BPM as "20" (PrintInteger); the menu has room for the number.
    const int v = settings.Get(s);
    if ((s.unit == SETTING_UNIT_UINT8 || s.unit == SETTING_UNIT_TEMPO) && v >= 100) std::snprintf(tmp, sizeof(tmp), "%d", v);
  }
  std::strncpy(buffer, tmp, len - 1);
  buffer[len - 1] = 0;
}

// ---- transport and the panel's buttons (what ui.cc calls) ----
void yarns_start_stop() {
  if (multi.latched()) {
    multi.Unlatch();
  } else if (!multi.running()) {
    multi.Start(false);
  } else {
    multi.Stop();
  }
}
void yarns_latch() {
  if (!multi.latched() && multi.running()) multi.Latch();
}
int yarns_running() { return multi.running(); }
int yarns_latched() { return multi.latched(); }
int yarns_recording() { return multi.recording(); }
void yarns_record(int on, int part) {
  if (on) multi.StartRecording(part); else multi.StopRecording(part);
}
void yarns_record_step(int part, int kind) {  // kind: 0 rest, 1 tie
  multi.mutable_part(part)->RecordStep(kind ? SEQUENCER_STEP_TIE : SEQUENCER_STEP_REST);
}
int yarns_num_active_parts() { return multi.num_active_parts(); }
int yarns_layout() { return multi.layout(); }
int yarns_tempo() { return multi.tempo(); }
void yarns_reset() { multi.Init(false); }  // the load/save menu's I (init)

// The stored multi program slots (L / S of the load/save menu).
void yarns_save(int slot) { storage_manager.SaveMulti(slot); }
int yarns_load(int slot) { return storage_manager.LoadMulti(slot); }

// The MIDI SysEx dump, for the tests.
int yarns_voice_dac_code(int voice) { return multi.voice(voice).note_dac_code(); }

}  // extern "C"
