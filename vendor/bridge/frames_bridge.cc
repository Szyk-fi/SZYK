// C ABI wrapper around Mutable Instruments' Frames (from vendor/eurorack/frames, MIT-licensed,
// (c) Emilie Gillet): the keyframer and the poly LFO are the firmware's own classes. The user
// interface (frames/ui.cc) is bound to the board's switches, LEDs and ADC, so its event handlers --
// ADD / DELETE presses of each length, the gain sliders editing the keyframe under the FRAME knob,
// the easing and response edit modes, sequencer and poly LFO mode, the 5-press / 10-press secret
// handshakes -- are reproduced here statement for statement without the hardware, and the main
// loop of frames/frames.cc (frame = FRAME knob + modulation, poly LFO or keyframer, sequencer
// trigger detector, FR.STEP pulse) is `frames_render`. Nothing is re-implemented from memory.
//
// Built with -DTEST (storage/flash off), so Init() leaves the keyframer for us to set up exactly as
// Keyframer::Init does when no saved data exists: linear easing, response 0, no keyframes.

#include <algorithm>
#include <cstdint>

#include "frames/keyframer.h"
#include "frames/poly_lfo.h"

namespace {

using namespace frames;

const uint16_t kAdcThreshold = 1 << (16 - 10);
const int32_t kLongPressDuration = 800;
const int32_t kVeryLongPressDuration = 3000;
const uint16_t kKeyframeGridTolerance = 2048;

enum Mode { SPLASH, NORMAL, SAVE_CONFIRMATION, ERASE_CONFIRMATION, EDIT_RESPONSE, EDIT_EASING };

struct Core {
  Keyframer keyframer;
  PolyLfo poly_lfo;
  int mode;
  bool poly_lfo_mode;
  bool sequencer_mode;
  int secret_handshake_counter;
  int active_keyframe;
  bool active_keyframe_lock;
  int active_channel;
  uint16_t adc_value[4];   // gain sliders as the UI last saw them
  uint16_t adc_filtered[4];
  uint16_t frame_adc;      // FRAME knob
  uint16_t frame_adc_seen;
  uint32_t saved_flags;
  // main loop state
  bool trigger_detector_armed;
  uint8_t sequencer_step;
  int16_t previous_position;
  int16_t previous_nearest_keyframe;
  bool can_fire_trigger;
};

void FindNearestKeyframe(Core* c) {
  c->active_keyframe = c->keyframer.FindNearestKeyframe(c->frame_adc, kKeyframeGridTolerance);
}

void SyncWithPots(Core* c) {
  if (!c->keyframer.num_keyframes()) {
    for (uint8_t i = 0; i < kNumChannels; ++i) c->keyframer.set_immediate(i, c->adc_filtered[i]);
  }
}

}  // namespace

extern "C" {

void* frames_create() {
  Core* c = new Core();
  c->keyframer.Init();
  for (uint8_t i = 0; i < kNumChannels; ++i) {
    c->keyframer.mutable_settings(i)->easing_curve = EASING_CURVE_LINEAR;
    c->keyframer.mutable_settings(i)->response = 0;
  }
  c->keyframer.Clear();
  c->keyframer.Calibrate(32767);  // dc_offset_frame_modulation_ = 32767 (Keyframer::Init's default)
  c->poly_lfo.Init();
  c->mode = NORMAL;
  c->poly_lfo_mode = false;
  c->sequencer_mode = false;
  c->secret_handshake_counter = 0;
  c->active_keyframe = -1;
  c->active_keyframe_lock = false;
  c->active_channel = -1;
  c->trigger_detector_armed = false;
  c->sequencer_step = 0;
  c->previous_position = -2;
  c->previous_nearest_keyframe = -2;
  c->can_fire_trigger = false;
  FindNearestKeyframe(c);
  return c;
}

void frames_destroy(void* h) { delete static_cast<Core*>(h); }

// Ui::OnPotChanged for the four gain sliders (0..3), after Poll()'s 10-bit change threshold.
void frames_slider(void* h, int ch, int value) {
  Core* c = static_cast<Core*>(h);
  c->adc_filtered[ch] = static_cast<uint16_t>(value);
  int32_t current = c->adc_value[ch];
  if (value < current + kAdcThreshold && value > current - kAdcThreshold) return;
  c->adc_value[ch] = static_cast<uint16_t>(value);
  if (c->poly_lfo_mode) {
    switch (ch) {
      case 0: c->poly_lfo.set_shape(value); break;
      case 1: c->poly_lfo.set_shape_spread(value); break;
      case 2: c->poly_lfo.set_spread(value); break;
      case 3: c->poly_lfo.set_coupling(value); break;
    }
    return;
  }
  if (c->mode == NORMAL || c->mode == SPLASH) {
    if (c->active_keyframe != -1) {
      c->keyframer.mutable_keyframe(c->active_keyframe)->values[ch] = static_cast<uint16_t>(value);
    } else {
      c->keyframer.set_immediate(ch, static_cast<uint16_t>(value));
    }
  } else if (c->mode == EDIT_RESPONSE) {
    c->active_channel = ch;
    c->keyframer.mutable_settings(ch)->response = value >> 8;
  } else if (c->mode == EDIT_EASING) {
    c->active_channel = ch;
    c->keyframer.mutable_settings(ch)->easing_curve = static_cast<EasingCurve>(value * 6 >> 16);
  }
}

// The FRAME knob (ui.frame()) and Ui::OnPotChanged's kFrameAdcChannel case.
void frames_frame_knob(void* h, int value) {
  Core* c = static_cast<Core*>(h);
  c->frame_adc = static_cast<uint16_t>(value);
  int32_t current = c->frame_adc_seen;
  if (value < current + kAdcThreshold && value > current - kAdcThreshold) return;
  c->frame_adc_seen = static_cast<uint16_t>(value);
  if (!c->poly_lfo_mode && !c->active_keyframe_lock) FindNearestKeyframe(c);
}

// Ui::OnSwitchReleased. which: 0 ADD, 1 DELETE; `duration` in ms.
void frames_switch(void* h, int which, int duration) {
  Core* c = static_cast<Core*>(h);
  if (c->active_keyframe_lock) {
    c->active_keyframe_lock = false;
    FindNearestKeyframe(c);
    return;
  }
  uint16_t frame = c->frame_adc;
  if (which == 0) {
    if (duration > kVeryLongPressDuration) {
      uint32_t flags = 0;
      flags |= c->poly_lfo_mode ? 1 : 0;
      flags |= c->sequencer_mode ? 2 : 0;
      c->keyframer.Save(flags);
      c->saved_flags = flags;
      c->mode = SAVE_CONFIRMATION;
    } else if (duration > kLongPressDuration) {
      if (!c->poly_lfo_mode) {
        c->mode = EDIT_EASING;
        c->active_channel = -1;
      }
    } else {
      if (c->mode == NORMAL && !c->poly_lfo_mode) {
        if (c->active_keyframe == -1) {
          uint16_t values[4] = {c->adc_value[0], c->adc_value[1], c->adc_value[2], c->adc_value[3]};
          c->keyframer.AddKeyframe(frame, values);
        } else {
          ++c->secret_handshake_counter;
          if (c->secret_handshake_counter >= 5) c->sequencer_mode = !c->sequencer_mode;
        }
        FindNearestKeyframe(c);
      } else {
        c->mode = NORMAL;
      }
    }
  } else {
    if (frame < 128) {
      --c->secret_handshake_counter;
      if (c->secret_handshake_counter <= -10) {
        c->poly_lfo_mode = !c->poly_lfo_mode;
        c->secret_handshake_counter = 0;
      }
    }
    if (duration > kVeryLongPressDuration) {
      c->keyframer.Clear();
      FindNearestKeyframe(c);
      SyncWithPots(c);
      c->poly_lfo_mode = false;
      c->mode = ERASE_CONFIRMATION;
    } else if (duration > kLongPressDuration) {
      if (!c->poly_lfo_mode) {
        c->mode = EDIT_RESPONSE;
        c->active_channel = -1;
      }
    } else {
      if (c->mode == NORMAL && !c->poly_lfo_mode) {
        if (c->active_keyframe != -1) {
          c->keyframer.RemoveKeyframe(c->keyframer.keyframe(c->active_keyframe).timestamp);
        }
        FindNearestKeyframe(c);
        SyncWithPots(c);
      } else {
        c->mode = NORMAL;
      }
    }
  }
}

// Ui::DoEvents' idle branch (500 ms without events): leave the confirmation screens.
void frames_idle(void* h) {
  Core* c = static_cast<Core*>(h);
  if (c->mode == SPLASH || c->mode == SAVE_CONFIRMATION || c->mode == ERASE_CONFIRMATION) c->mode = NORMAL;
  c->secret_handshake_counter = 0;
}

// Direct mode selection (a convenience on top of the panel's secret handshakes).
void frames_set_modes(void* h, int poly_lfo, int sequencer) {
  Core* c = static_cast<Core*>(h);
  c->poly_lfo_mode = poly_lfo != 0;
  c->sequencer_mode = sequencer != 0;
}

// The main loop of frames.cc plus the trigger logic of its timer interrupt. `frame_modulation` is the
// MODULATION-attenuated FRAME CV as the ADC reports it (0..65535, 32767 = 0 V). Fills the four DAC
// codes (12-bit, what the V2164 control receives), the four levels (16-bit gain, what the LEDs show)
// and the colour; returns 1 when the FR.STEP trigger fires.
int frames_render(void* h, int frame_modulation, uint16_t* dac, uint16_t* level, uint8_t* color) {
  Core* c = static_cast<Core*>(h);
  int32_t frame = c->frame_adc;
  int32_t frame_mod = (frame_modulation - c->keyframer.dc_offset_frame_modulation()) << 1;
  frame += frame_mod;
  if (c->poly_lfo_mode) {
    c->poly_lfo.Render(frame);
    for (int i = 0; i < 4; ++i) {
      dac[i] = c->poly_lfo.dac_code(i);
      level[i] = static_cast<uint16_t>(c->poly_lfo.level(i)) << 8;
    }
    for (int i = 0; i < 3; ++i) color[i] = c->poly_lfo.color()[i];
    return 0;
  }
  if (frame < 0) frame = 0; else if (frame > 65535) frame = 65535;
  if (c->sequencer_mode) {
    if (frame_mod < 21845) c->trigger_detector_armed = true;
    if (frame_mod > 43690 && c->trigger_detector_armed) {
      c->trigger_detector_armed = false;
      ++c->sequencer_step;
    }
    if (c->sequencer_step >= c->keyframer.num_keyframes()) c->sequencer_step = 0;
    frame = c->keyframer.keyframe(c->sequencer_step).timestamp;
  }
  c->keyframer.Evaluate(frame);
  for (int i = 0; i < 4; ++i) {
    dac[i] = c->keyframer.dac_code(i);
    level[i] = c->keyframer.level(i);
  }
  for (int i = 0; i < 3; ++i) color[i] = c->keyframer.color()[i];
  // TIM1_UP_IRQHandler's keyframe-crossing trigger.
  int fire = 0;
  int16_t position = c->keyframer.position();
  if (c->previous_position != position) {
    c->previous_position = position;
    if (c->can_fire_trigger) {
      fire = 1;
      c->can_fire_trigger = false;
    }
  }
  int16_t nearest = c->keyframer.nearest_keyframe();
  if (c->previous_nearest_keyframe != nearest) {
    c->previous_nearest_keyframe = nearest;
    c->can_fire_trigger = true;
  }
  return fire;
}

// State for the UI. mode: 0 splash, 1 normal, 2 saved, 3 erased, 4 edit response, 5 edit easing.
int frames_mode(void* h) { return static_cast<Core*>(h)->mode; }
int frames_active_keyframe(void* h) { return static_cast<Core*>(h)->active_keyframe; }
int frames_num_keyframes(void* h) { return static_cast<Core*>(h)->keyframer.num_keyframes(); }
int frames_poly_lfo_mode(void* h) { return static_cast<Core*>(h)->poly_lfo_mode; }
int frames_sequencer_mode(void* h) { return static_cast<Core*>(h)->sequencer_mode; }
int frames_easing(void* h, int ch) { return static_cast<Core*>(h)->keyframer.mutable_settings(ch)->easing_curve; }
int frames_response(void* h, int ch) { return static_cast<Core*>(h)->keyframer.mutable_settings(ch)->response; }
int frames_keyframe_timestamp(void* h, int i) { return static_cast<Core*>(h)->keyframer.keyframe(i).timestamp; }
int frames_active_channel(void* h) { return static_cast<Core*>(h)->active_channel; }

// Keyframer::ConvertToDacCode (static): gain 16-bit, response 0..255 -> 12-bit V2164 control code.
int frames_dac_code(int gain, int response) { return Keyframer::ConvertToDacCode(static_cast<uint16_t>(gain), static_cast<uint8_t>(response)); }

}  // extern "C"
