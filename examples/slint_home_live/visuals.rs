//! Flavours and the per-app instrument visuals.
use super::*;

/// Hands the shell the active app's flavour (or switches flavouring off for an app without one). Cheap to call
/// every tick: it writes only when the look changes.
pub(crate) fn apply_flavour(ui: &LiveHomeScreen, name: &str) {
    let cur = ui.get_live_flavour();
    match flavour::lookup_by_name(name) {
        Some(d) => {
            let mut want = flavour_to_slint(d);
            // The owner's colour for this app (or the shared one, when apps follow it) over the design's own highlight.
            want.accent = flavour_color(theme::accent_for(name, d.accent));
            if !cur.on || cur.family != want.family || cur.bg != want.bg || cur.accent != want.accent || cur.panel != want.panel || cur.dial != want.dial {
                ui.set_live_flavour(want);
            }
        }
        None => {
            if cur.on {
                let mut off = cur;
                off.on = false;
                ui.set_live_flavour(off);
            }
        }
    }
}

pub(crate) fn apply_instrument_visual(ui: &LiveHomeScreen, extra: app::SlintExtra) {
    ui.global::<ShowcaseStyle>().set_enabled(matches!(ui.get_active_app_name().as_str(),"Beads"|"Anemone"|"Wisp"|"Umbra"|"Chop"|"Chordsmith"|"Clouds"|"Constellation"|"Dexed"|"Dream"|"Nebula"|"Norns"|"O&C"|"O&C 2"|"O&C 3"|"O&C 4"|"Orbit"|"Plaits"|"Pulsar"|"Radio"|"Scope"|"Sorter"|"Timbre Map"|"Teletype"|"Turing Machine"|"Vector Filter"|"Vistas"|"Voltage"));
            match extra {
                app::SlintExtra::Studio(s)=>{
                    ui.set_active_kind(46);ui.set_studio_kind(s.kind);ui.set_studio_title(s.title.into());ui.set_studio_subtitle(s.subtitle.into());ui.set_studio_detail(s.detail.into());
                    let strings=|v:Vec<String>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
                    let floats=|v:Vec<f32>|->slint::ModelRc<f32>{Rc::new(slint::VecModel::from(v)).into()};
                    ui.set_studio_labels(strings(s.labels));ui.set_studio_values(strings(s.values));ui.set_studio_levels(floats(s.levels));ui.set_studio_wave(floats(s.wave));ui.set_studio_points(floats(s.points));ui.set_studio_progress(s.progress);ui.set_studio_peak(s.peak);
                },
                app::SlintExtra::Plaits(p) => {
                    ui.set_active_kind(1);
                    ui.set_plaits_engine_name(p.engine_name.into());
                    ui.set_plaits_engine_bank(p.engine_bank as i32);
                    ui.set_plaits_engine_led(p.engine_led as i32);
                    ui.set_plaits_analyzer_kind(p.analyzer_kind as i32);
                    ui.set_plaits_analyzer_name(p.analyzer_name.into());
                    set_model!(ui, get_plaits_spectrum, set_plaits_spectrum, p.spectrum);
                    set_model!(ui, get_plaits_waveform_mid_x, set_plaits_waveform_mid_x, p.waveform.mid_x);
                    set_model!(ui, get_plaits_waveform_mid_y, set_plaits_waveform_mid_y, p.waveform.mid_y);
                    set_model!(ui, get_plaits_waveform_length, set_plaits_waveform_length, p.waveform.length);
                    set_model!(ui, get_plaits_waveform_angle, set_plaits_waveform_angle, p.waveform.angle_deg);
                    ui.set_plaits_peak_level(p.peak_level);
                    ui.set_plaits_rms_level(p.rms_level);
                    ui.set_plaits_pitch_name(p.pitch_name.into());
                }
                app::SlintExtra::Voltage(v) => {
                    ui.set_active_kind(2);
                    ui.set_voltage_preset(v.preset.into());
                    set_model!(ui, get_voltage_oscillator_mid_x, set_voltage_oscillator_mid_x, v.oscillator.mid_x);
                    set_model!(ui, get_voltage_oscillator_mid_y, set_voltage_oscillator_mid_y, v.oscillator.mid_y);
                    set_model!(ui, get_voltage_oscillator_length, set_voltage_oscillator_length, v.oscillator.length);
                    set_model!(ui, get_voltage_oscillator_angle, set_voltage_oscillator_angle, v.oscillator.angle_deg);
                    set_model!(ui, get_voltage_filter_mid_x, set_voltage_filter_mid_x, v.filter.mid_x);
                    set_model!(ui, get_voltage_filter_mid_y, set_voltage_filter_mid_y, v.filter.mid_y);
                    set_model!(ui, get_voltage_filter_length, set_voltage_filter_length, v.filter.length);
                    set_model!(ui, get_voltage_filter_angle, set_voltage_filter_angle, v.filter.angle_deg);
                    ui.set_voltage_filter_cutoff_frac(v.filter_cutoff_frac);
                    ui.set_voltage_filter_has_swept(v.filter_swept_frac.is_some());
                    ui.set_voltage_filter_swept_frac(v.filter_swept_frac.unwrap_or(0.0));
                    set_model!(ui, get_voltage_amp_env_mid_x, set_voltage_amp_env_mid_x, v.amp_env.mid_x);
                    set_model!(ui, get_voltage_amp_env_mid_y, set_voltage_amp_env_mid_y, v.amp_env.mid_y);
                    set_model!(ui, get_voltage_amp_env_length, set_voltage_amp_env_length, v.amp_env.length);
                    set_model!(ui, get_voltage_amp_env_angle, set_voltage_amp_env_angle, v.amp_env.angle_deg);
                    set_model!(ui, get_voltage_lfo_mid_x, set_voltage_lfo_mid_x, v.lfo.mid_x);
                    set_model!(ui, get_voltage_lfo_mid_y, set_voltage_lfo_mid_y, v.lfo.mid_y);
                    set_model!(ui, get_voltage_lfo_length, set_voltage_lfo_length, v.lfo.length);
                    set_model!(ui, get_voltage_lfo_angle, set_voltage_lfo_angle, v.lfo.angle_deg);
                }
                app::SlintExtra::Analyzer(a) => {
                    ui.set_active_kind(3);
                    ui.set_analyzer_kind(a.analyzer_kind as i32);
                    ui.set_analyzer_name(a.analyzer_name.into());
                    set_model!(ui, get_analyzer_spectrum, set_analyzer_spectrum, a.spectrum);
                    set_model!(ui, get_analyzer_waveform_mid_x, set_analyzer_waveform_mid_x, a.waveform.mid_x);
                    set_model!(ui, get_analyzer_waveform_mid_y, set_analyzer_waveform_mid_y, a.waveform.mid_y);
                    set_model!(ui, get_analyzer_waveform_length, set_analyzer_waveform_length, a.waveform.length);
                    set_model!(ui, get_analyzer_waveform_angle, set_analyzer_waveform_angle, a.waveform.angle_deg);
                    ui.set_analyzer_peak_level(a.peak_level);
                    ui.set_analyzer_rms_level(a.rms_level);
                    ui.set_analyzer_pitch_name(a.pitch_name.into());
                }
                app::SlintExtra::Cascade(c) => {
                    ui.set_active_kind(4);
                    ui.set_cascade_algorithm_name(c.algorithm_name.into());
                    set_model!(ui, get_cascade_carriers, set_cascade_carriers, c.carriers);
                    set_model!(ui, get_cascade_connection_mid_x, set_cascade_connection_mid_x, c.connection_lines.mid_x);
                    set_model!(ui, get_cascade_connection_mid_y, set_cascade_connection_mid_y, c.connection_lines.mid_y);
                    set_model!(ui, get_cascade_connection_length, set_cascade_connection_length, c.connection_lines.length);
                    set_model!(ui, get_cascade_connection_angle, set_cascade_connection_angle, c.connection_lines.angle_deg);
                    ui.set_cascade_feedback_op(c.feedback_op as i32);
                }
                app::SlintExtra::Bloom(b) => {
                    ui.set_active_kind(29);
                    ui.set_bloom_running(b.running);
                    ui.set_bloom_shape_index(b.shape_index as i32);
                    ui.set_bloom_pattern_name(b.pattern_name.into());
                    let outer_x: Vec<f32> = b.outer.iter().map(|(x, _, _, _)| *x).collect();
                    let outer_y: Vec<f32> = b.outer.iter().map(|(_, y, _, _)| *y).collect();
                    let outer_active: Vec<bool> = b.outer.iter().map(|(_, _, a, _)| *a).collect();
                    let outer_lit: Vec<bool> = b.outer.iter().map(|(_, _, _, l)| *l).collect();
                    set_model!(ui, get_bloom_outer_x, set_bloom_outer_x, outer_x);
                    set_model!(ui, get_bloom_outer_y, set_bloom_outer_y, outer_y);
                    set_model!(ui, get_bloom_outer_active, set_bloom_outer_active, outer_active);
                    set_model!(ui, get_bloom_outer_lit, set_bloom_outer_lit, outer_lit.clone());
                    let inner_x: Vec<f32> = b.inner.iter().map(|(x, _, _, _)| *x).collect();
                    let inner_y: Vec<f32> = b.inner.iter().map(|(_, y, _, _)| *y).collect();
                    let inner_lit: Vec<bool> = b.inner.iter().map(|(_, _, l, _)| *l).collect();
                    let inner_frac: Vec<f32> = b.inner.iter().map(|(_, _, _, f)| *f).collect();
                    set_model!(ui, get_bloom_inner_x, set_bloom_inner_x, inner_x);
                    set_model!(ui, get_bloom_inner_y, set_bloom_inner_y, inner_y);
                    set_model!(ui, get_bloom_inner_lit, set_bloom_inner_lit, inner_lit);
                    set_model!(ui, get_bloom_inner_frac, set_bloom_inner_frac, inner_frac);

                    // The connecting spiral -- Anemone's own dots are
                    // never a closed ring (each is on its own ring),
                    // so no closing segment, unlike the shared `Shape`
                    // arm below which also handles Madness's ring.
                    let mut line_mid_x = Vec::new();
                    let mut line_mid_y = Vec::new();
                    let mut line_len = Vec::new();
                    let mut line_angle = Vec::new();
                    for w in b.inner.windows(2) {
                        let (x0, y0) = (w[0].0, w[0].1);
                        let (x1, y1) = (w[1].0, w[1].1);
                        let dx = x1 - x0;
                        let dy = y1 - y0;
                        line_mid_x.push((x0 + x1) / 2.0);
                        line_mid_y.push((y0 + y1) / 2.0);
                        line_len.push((dx * dx + dy * dy).sqrt());
                        line_angle.push(dy.atan2(dx).to_degrees());
                    }
                    set_model!(ui, get_bloom_line_mid_x, set_bloom_line_mid_x, line_mid_x);
                    set_model!(ui, get_bloom_line_mid_y, set_bloom_line_mid_y, line_mid_y);
                    set_model!(ui, get_bloom_line_length, set_bloom_line_length, line_len);
                    set_model!(ui, get_bloom_line_angle, set_bloom_line_angle, line_angle);

                    let outer_flash_angle: Vec<f32> = b.outer.iter().map(|(x, y, _, _)| y.atan2(*x).to_degrees()).collect();
                    set_model!(ui, get_bloom_outer_flash_angle, set_bloom_outer_flash_angle, outer_flash_angle);
                    set_model!(ui, get_bloom_outer_flash_active, set_bloom_outer_flash_active, outer_lit);
                }
                app::SlintExtra::Shape(s) => {
                    ui.set_active_kind(5);
                    ui.set_shape_running(s.running);
                    ui.set_shape_closed(s.closed);
                    let outer_x: Vec<f32> = s.outer.iter().map(|(x, _, _, _)| *x).collect();
                    let outer_y: Vec<f32> = s.outer.iter().map(|(_, y, _, _)| *y).collect();
                    let outer_active: Vec<bool> = s.outer.iter().map(|(_, _, a, _)| *a).collect();
                    let outer_lit: Vec<bool> = s.outer.iter().map(|(_, _, _, l)| *l).collect();
                    set_model!(ui, get_shape_outer_x, set_shape_outer_x, outer_x);
                    set_model!(ui, get_shape_outer_y, set_shape_outer_y, outer_y);
                    set_model!(ui, get_shape_outer_active, set_shape_outer_active, outer_active);
                    set_model!(ui, get_shape_outer_lit, set_shape_outer_lit, outer_lit.clone());
                    let inner_x: Vec<f32> = s.inner.iter().map(|(x, _, _)| *x).collect();
                    let inner_y: Vec<f32> = s.inner.iter().map(|(_, y, _)| *y).collect();
                    let inner_lit: Vec<bool> = s.inner.iter().map(|(_, _, l)| *l).collect();
                    set_model!(ui, get_shape_inner_x, set_shape_inner_x, inner_x);
                    set_model!(ui, get_shape_inner_y, set_shape_inner_y, inner_y);
                    set_model!(ui, get_shape_inner_lit, set_shape_inner_lit, inner_lit);

                    // The connecting web -- consecutive inner dots,
                    // plus the closing segment for Madness's ring (see
                    // `s.closed`). Same "fraction of radius, angle in
                    // degrees" derivation every other rotated
                    // line-segment visual in this file uses, just
                    // computed from the already-normalized -1..1
                    // `s.inner` points instead of a fixed pixel panel.
                    let mut line_mid_x = Vec::new();
                    let mut line_mid_y = Vec::new();
                    let mut line_len = Vec::new();
                    let mut line_angle = Vec::new();
                    let mut push_segment = |(x0, y0): (f32, f32), (x1, y1): (f32, f32)| {
                        let dx = x1 - x0;
                        let dy = y1 - y0;
                        line_mid_x.push((x0 + x1) / 2.0);
                        line_mid_y.push((y0 + y1) / 2.0);
                        line_len.push((dx * dx + dy * dy).sqrt());
                        line_angle.push(dy.atan2(dx).to_degrees());
                    };
                    for w in s.inner.windows(2) {
                        push_segment((w[0].0, w[0].1), (w[1].0, w[1].1));
                    }
                    if s.closed && s.inner.len() >= 2 {
                        let last = s.inner[s.inner.len() - 1];
                        let first = s.inner[0];
                        push_segment((last.0, last.1), (first.0, first.1));
                    }
                    set_model!(ui, get_shape_inner_line_mid_x, set_shape_inner_line_mid_x, line_mid_x);
                    set_model!(ui, get_shape_inner_line_mid_y, set_shape_inner_line_mid_y, line_mid_y);
                    set_model!(ui, get_shape_inner_line_length, set_shape_inner_line_length, line_len);
                    set_model!(ui, get_shape_inner_line_angle, set_shape_inner_line_angle, line_angle);

                    // One flash line per lit outer dot, center to that
                    // dot -- always length 1.0 (outer dots sit exactly
                    // on the boundary ring), just the angle varies.
                    let outer_flash_angle: Vec<f32> = s.outer.iter().map(|(x, y, _, _)| y.atan2(*x).to_degrees()).collect();
                    set_model!(ui, get_shape_outer_flash_angle, set_shape_outer_flash_angle, outer_flash_angle);
                    set_model!(ui, get_shape_outer_flash_active, set_shape_outer_flash_active, outer_lit);
                }
                app::SlintExtra::Nebula(n) => {
                    ui.set_active_kind(6);
                    let well_x: Vec<f32> = n.wells.iter().map(|(x, _, _, _)| *x).collect();
                    let well_y: Vec<f32> = n.wells.iter().map(|(_, y, _, _)| *y).collect();
                    let well_active: Vec<bool> = n.wells.iter().map(|(_, _, a, _)| *a).collect();
                    let well_lit: Vec<bool> = n.wells.iter().map(|(_, _, _, l)| *l).collect();
                    set_model!(ui, get_nebula_well_x, set_nebula_well_x, well_x);
                    set_model!(ui, get_nebula_well_y, set_nebula_well_y, well_y);
                    set_model!(ui, get_nebula_well_active, set_nebula_well_active, well_active);
                    set_model!(ui, get_nebula_well_lit, set_nebula_well_lit, well_lit);
                    let px: Vec<f32> = n.particles.iter().map(|(x, _, _)| *x).collect();
                    let py: Vec<f32> = n.particles.iter().map(|(_, y, _)| *y).collect();
                    let pb: Vec<f32> = n.particles.iter().map(|(_, _, b)| *b).collect();
                    set_model!(ui, get_nebula_particle_x, set_nebula_particle_x, px);
                    set_model!(ui, get_nebula_particle_y, set_nebula_particle_y, py);
                    set_model!(ui, get_nebula_particle_brightness, set_nebula_particle_brightness, pb);
                }
                app::SlintExtra::Pams(p) => {
                    ui.set_active_kind(8);
                    ui.set_pams_channel_index(p.channel_index as i32);
                    set_model!(ui, get_pams_history, set_pams_history, p.history);
                    ui.set_pams_value(p.value);
                }
                app::SlintExtra::Orbit(o) => {
                    ui.set_active_kind(9);
                    ui.set_orbit_x(o.x);
                    ui.set_orbit_y(o.y);
                    ui.set_orbit_value(o.value);
                }
                app::SlintExtra::Prism(p) => {
                    ui.set_active_kind(10);
                    let tx: Vec<f32> = p.ticks.iter().map(|(x, _)| *x).collect();
                    let th: Vec<f32> = p.ticks.iter().map(|(_, h)| *h).collect();
                    set_model!(ui, get_prism_tick_x, set_prism_tick_x, tx);
                    set_model!(ui, get_prism_tick_height, set_prism_tick_height, th);
                    ui.set_prism_caption(p.caption.into());
                }
                app::SlintExtra::Nautilus(n) => {
                    ui.set_active_kind(11);
                    ui.set_nautilus_delay_mode_name(n.delay_mode_name.into());
                    ui.set_nautilus_delay_mode_index(n.delay_mode_index as i32);
                    ui.set_nautilus_feedback_mode_name(n.feedback_mode_name.into());
                    ui.set_nautilus_feedback_mode_index(n.feedback_mode_index as i32);
                    ui.set_nautilus_chroma_name(n.chroma_name.into());
                    ui.set_nautilus_chroma_index(n.chroma_index as i32);
                    ui.set_nautilus_frozen(n.frozen);
                    ui.set_nautilus_feedback_amount(n.feedback_amount);
                    set_model!(ui, get_nautilus_line_level, set_nautilus_line_level, n.line_level.to_vec());
                    set_model!(ui, get_nautilus_line_pulse, set_nautilus_line_pulse, n.line_pulse.to_vec());
                    set_model!(ui, get_nautilus_line_active, set_nautilus_line_active, n.line_active.to_vec());
                }
                app::SlintExtra::Sequencer(s) => {
                    ui.set_active_kind(12);
                    ui.set_sequencer_header(s.header.into());
                    let active: Vec<bool> = s.steps.iter().map(|(a, _, _, _, _)| *a).collect();
                    let trimmed: Vec<bool> = s.steps.iter().map(|(_, t, _, _, _)| *t).collect();
                    let playhead: Vec<bool> = s.steps.iter().map(|(_, _, p, _, _)| *p).collect();
                    let focused: Vec<bool> = s.steps.iter().map(|(_, _, _, f, _)| *f).collect();
                    let labels: Vec<slint::SharedString> = s.steps.iter().map(|(_, _, _, _, l)| l.as_str().into()).collect();
                    set_model!(ui, get_sequencer_step_active, set_sequencer_step_active, active);
                    set_model!(ui, get_sequencer_step_trimmed, set_sequencer_step_trimmed, trimmed);
                    set_model!(ui, get_sequencer_step_playhead, set_sequencer_step_playhead, playhead);
                    set_model!(ui, get_sequencer_step_focused, set_sequencer_step_focused, focused);
                    set_model!(ui, get_sequencer_step_label, set_sequencer_step_label, labels);
                    ui.set_sequencer_current_pattern(s.current_pattern as i32);
                    ui.set_sequencer_num_patterns(s.num_patterns as i32);
                    ui.set_sequencer_song_mode(s.song_mode);
                    ui.set_sequencer_song_pos(s.song_pos as i32);
                    ui.set_sequencer_song_length(s.song_length as i32);
                    let song_pattern: Vec<i32> = s.song_slots.iter().map(|(p, _)| *p as i32).collect();
                    let song_repeats: Vec<i32> = s.song_slots.iter().map(|(_, r)| *r as i32).collect();
                    set_model!(ui, get_sequencer_song_slot_pattern, set_sequencer_song_slot_pattern, song_pattern);
                    set_model!(ui, get_sequencer_song_slot_repeats, set_sequencer_song_slot_repeats, song_repeats);
                    ui.set_sequencer_pad_perform(s.pad_perform);
                    ui.set_sequencer_last_touched_pad(s.last_touched_pad as i32);
                    set_model!(ui, get_sequencer_pad_loaded, set_sequencer_pad_loaded, s.pad_loaded);
                }
                app::SlintExtra::Clouds(c) => {
                    ui.set_active_kind(13);
                    ui.set_clouds_mode(c.playback_mode as i32);
                    ui.set_clouds_mode_name(c.playback_mode_name.into());
                    ui.set_clouds_frozen(c.frozen);
                    set_model!(ui, get_clouds_waveform_mid_x, set_clouds_waveform_mid_x, c.waveform.mid_x);
                    set_model!(ui, get_clouds_waveform_mid_y, set_clouds_waveform_mid_y, c.waveform.mid_y);
                    set_model!(ui, get_clouds_waveform_length, set_clouds_waveform_length, c.waveform.length);
                    set_model!(ui, get_clouds_waveform_angle, set_clouds_waveform_angle, c.waveform.angle_deg);
                }
                app::SlintExtra::Sylph(y) => {
                    ui.set_active_kind(90);
                    ui.set_sylph_title(y.title.into());
                    ui.set_sylph_lyrics(slint::ModelRc::new(slint::VecModel::from(y.lyrics.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
                    ui.set_sylph_cur(y.cur);
                    set_model!(ui, get_sylph_note_x, set_sylph_note_x, y.note_x);
                    set_model!(ui, get_sylph_note_y, set_sylph_note_y, y.note_y);
                    set_model!(ui, get_sylph_note_w, set_sylph_note_w, y.note_w);
                    ui.set_sylph_cur_note(y.cur_note);
                    ui.set_sylph_playhead(y.playhead);
                    ui.set_sylph_f1(y.f1);
                    ui.set_sylph_f2(y.f2);
                    ui.set_sylph_level(y.level);
                    ui.set_sylph_ph(y.phoneme.into());
                    ui.set_sylph_pitch(y.pitch.into());
                    ui.set_sylph_line(y.line.into());
                }
                app::SlintExtra::Beads(b) => {
                    ui.set_active_kind(14);
                    ui.set_beads_mode_name(b.mode_name.into());
                    ui.set_beads_frozen(b.frozen);
                    ui.set_beads_delay_mode(b.is_delay_mode);
                    set_model!(ui, get_beads_waveform_mid_x, set_beads_waveform_mid_x, b.waveform.mid_x);
                    set_model!(ui, get_beads_waveform_mid_y, set_beads_waveform_mid_y, b.waveform.mid_y);
                    set_model!(ui, get_beads_waveform_length, set_beads_waveform_length, b.waveform.length);
                    set_model!(ui, get_beads_waveform_angle, set_beads_waveform_angle, b.waveform.angle_deg);
                    let grain_x: Vec<f32> = b.grain_dots.iter().map(|(x, _)| *x).collect();
                    let grain_brightness: Vec<f32> = b.grain_dots.iter().map(|(_, e)| *e).collect();
                    set_model!(ui, get_beads_grain_x, set_beads_grain_x, grain_x);
                    set_model!(ui, get_beads_grain_brightness, set_beads_grain_brightness, grain_brightness);
                }
                app::SlintExtra::BlackHole(h) => {
                    ui.set_active_kind(15);
                    ui.set_black_hole_algorithm_name(h.algorithm_name.into());
                    ui.set_black_hole_category_name(h.category_name.into());
                    ui.set_black_hole_category_index(h.category_index as i32);
                    ui.set_black_hole_clip(h.clip);
                    set_model!(ui, get_black_hole_waveform_mid_x, set_black_hole_waveform_mid_x, h.waveform.mid_x);
                    set_model!(ui, get_black_hole_waveform_mid_y, set_black_hole_waveform_mid_y, h.waveform.mid_y);
                    set_model!(ui, get_black_hole_waveform_length, set_black_hole_waveform_length, h.waveform.length);
                    set_model!(ui, get_black_hole_waveform_angle, set_black_hole_waveform_angle, h.waveform.angle_deg);
                    let labels: Vec<slint::SharedString> = h.param_labels.iter().map(|s| s.as_str().into()).collect();
                    set_model!(ui, get_black_hole_param_labels, set_black_hole_param_labels, labels);
                    set_model!(ui, get_black_hole_param_values, set_black_hole_param_values, h.param_values.to_vec());
                    set_model!(ui, get_black_hole_param_bold, set_black_hole_param_bold, h.param_bold.to_vec());
                }
                app::SlintExtra::QueenOfPentacles(q) => {
                    ui.set_active_kind(16);
                    ui.set_qop_map_name(q.map_name.into());
                    ui.set_qop_r(q.r);
                    ui.set_qop_frozen(q.frozen);
                    set_model!(ui, get_qop_trajectory_mid_x, set_qop_trajectory_mid_x, q.trajectory.mid_x);
                    set_model!(ui, get_qop_trajectory_mid_y, set_qop_trajectory_mid_y, q.trajectory.mid_y);
                    set_model!(ui, get_qop_trajectory_length, set_qop_trajectory_length, q.trajectory.length);
                    set_model!(ui, get_qop_trajectory_angle, set_qop_trajectory_angle, q.trajectory.angle_deg);
                    ui.set_qop_cv(q.cv);
                    ui.set_qop_smooth_cv(q.smooth_cv);
                    ui.set_qop_gate(q.gate);
                    ui.set_qop_gate_mode_name(q.gate_mode_name.into());
                    ui.set_qop_delta(q.delta);
                    ui.set_qop_threshold(q.threshold);
                }
                app::SlintExtra::NaturalGate(n) => {
                    ui.set_active_kind(17);
                    set_model!(ui, get_ng_ch1_trace_mid_x, set_ng_ch1_trace_mid_x, n.ch1_trace.mid_x);
                    set_model!(ui, get_ng_ch1_trace_mid_y, set_ng_ch1_trace_mid_y, n.ch1_trace.mid_y);
                    set_model!(ui, get_ng_ch1_trace_length, set_ng_ch1_trace_length, n.ch1_trace.length);
                    set_model!(ui, get_ng_ch1_trace_angle, set_ng_ch1_trace_angle, n.ch1_trace.angle_deg);
                    ui.set_ng_ch1_now(n.ch1_now);
                    ui.set_ng_ch1_open(n.ch1_open);
                    ui.set_ng_ch1_hit(n.ch1_hit);
                    set_model!(ui, get_ng_ch2_trace_mid_x, set_ng_ch2_trace_mid_x, n.ch2_trace.mid_x);
                    set_model!(ui, get_ng_ch2_trace_mid_y, set_ng_ch2_trace_mid_y, n.ch2_trace.mid_y);
                    set_model!(ui, get_ng_ch2_trace_length, set_ng_ch2_trace_length, n.ch2_trace.length);
                    set_model!(ui, get_ng_ch2_trace_angle, set_ng_ch2_trace_angle, n.ch2_trace.angle_deg);
                    ui.set_ng_ch2_now(n.ch2_now);
                    ui.set_ng_ch2_open(n.ch2_open);
                    ui.set_ng_ch2_hit(n.ch2_hit);
                }
                app::SlintExtra::TuringMachine(t) => {
                    ui.set_active_kind(18);
                    set_model!(ui, get_tm_bits, set_tm_bits, t.bits.to_vec());
                    ui.set_tm_active_len(t.active_len as i32);
                    ui.set_tm_write_index(t.write_index as i32);
                    ui.set_tm_pulse(t.pulse);
                    ui.set_tm_cv(t.cv);
                    ui.set_tm_keep_probability(t.keep_probability);
                    ui.set_tm_inverted_feedback(t.inverted_feedback);
                    ui.set_tm_double_locked(t.double_locked);
                }
                app::SlintExtra::Rainmaker(r) => {
                    ui.set_active_kind(19);
                    ui.set_rm_groove_name(r.groove_name.into());
                    ui.set_rm_groove_amount(r.groove_amount);
                    ui.set_rm_grid_label(r.grid_label.into());
                    ui.set_rm_beats_spanned(r.beats_spanned.max(1.0));
                    let tap_time: Vec<f32> = r.taps.iter().map(|(t, _, _, _)| *t).collect();
                    let tap_level: Vec<f32> = r.taps.iter().map(|(_, l, _, _)| *l).collect();
                    let tap_pan: Vec<f32> = r.taps.iter().map(|(_, _, p, _)| *p).collect();
                    let tap_muted: Vec<bool> = r.taps.iter().map(|(_, _, _, m)| *m).collect();
                    set_model!(ui, get_rm_tap_time, set_rm_tap_time, tap_time);
                    set_model!(ui, get_rm_tap_level, set_rm_tap_level, tap_level);
                    set_model!(ui, get_rm_tap_pan, set_rm_tap_pan, tap_pan);
                    set_model!(ui, get_rm_tap_muted, set_rm_tap_muted, tap_muted);
                }
                app::SlintExtra::Starlab(s) => {
                    ui.set_active_kind(20);
                    ui.set_starlab_texture_name(s.texture_name.into());
                    ui.set_starlab_texture_index(s.texture_index as i32);
                    ui.set_starlab_infinite(s.infinite);
                    ui.set_starlab_karplus(s.karplus_mode);
                    ui.set_starlab_lfo_phase(s.lfo_phase);
                    ui.set_starlab_tank_energy(s.tank_energy);
                    set_model!(ui, get_starlab_waveform_mid_x, set_starlab_waveform_mid_x, s.waveform.mid_x);
                    set_model!(ui, get_starlab_waveform_mid_y, set_starlab_waveform_mid_y, s.waveform.mid_y);
                    set_model!(ui, get_starlab_waveform_length, set_starlab_waveform_length, s.waveform.length);
                    set_model!(ui, get_starlab_waveform_angle, set_starlab_waveform_angle, s.waveform.angle_deg);
                }
                app::SlintExtra::Warps(w) => {
                    ui.set_active_kind(21);
                    let name = match w.next_algorithm_name {
                        Some(next) if w.crossfade_frac > 0.02 => format!("{} -> {} ({:.0}%)", w.algorithm_name, next, w.crossfade_frac * 100.0),
                        _ => w.algorithm_name,
                    };
                    ui.set_warps_algorithm_name(name.into());
                    ui.set_warps_is_vocoder(w.is_vocoder);
                    ui.set_warps_vocoder_frozen(w.vocoder_frozen);
                    ui.set_warps_osc_enabled(w.osc_enabled);
                    ui.set_warps_osc_waveform_name(w.osc_waveform_name.into());
                    set_model!(ui, get_warps_carrier_mid_x, set_warps_carrier_mid_x, w.carrier_trace.mid_x);
                    set_model!(ui, get_warps_carrier_mid_y, set_warps_carrier_mid_y, w.carrier_trace.mid_y);
                    set_model!(ui, get_warps_carrier_length, set_warps_carrier_length, w.carrier_trace.length);
                    set_model!(ui, get_warps_carrier_angle, set_warps_carrier_angle, w.carrier_trace.angle_deg);
                    set_model!(ui, get_warps_modulator_mid_x, set_warps_modulator_mid_x, w.modulator_trace.mid_x);
                    set_model!(ui, get_warps_modulator_mid_y, set_warps_modulator_mid_y, w.modulator_trace.mid_y);
                    set_model!(ui, get_warps_modulator_length, set_warps_modulator_length, w.modulator_trace.length);
                    set_model!(ui, get_warps_modulator_angle, set_warps_modulator_angle, w.modulator_trace.angle_deg);
                    set_model!(ui, get_warps_output_mid_x, set_warps_output_mid_x, w.output_trace.mid_x);
                    set_model!(ui, get_warps_output_mid_y, set_warps_output_mid_y, w.output_trace.mid_y);
                    set_model!(ui, get_warps_output_length, set_warps_output_length, w.output_trace.length);
                    set_model!(ui, get_warps_output_angle, set_warps_output_angle, w.output_trace.angle_deg);
                    set_model!(ui, get_warps_vocoder_bands, set_warps_vocoder_bands, w.vocoder_band_levels.to_vec());
                }
                app::SlintExtra::Mixer(m) => {
                    ui.set_active_kind(22);
                    ui.set_mixer_master(m.master);
                    ui.set_mixer_master_db(m.master_db.into());
                    let fader: Vec<f32> = m.channels.iter().map(|(_, f, _)| (*f / 1.5).clamp(0.0, 1.0)).collect();
                    let live: Vec<f32> = m.channels.iter().map(|(_, _, l)| l.clamp(0.0, 1.0)).collect();
                    let names: Vec<slint::SharedString> = m.channels.iter().map(|(n, _, _)| n.to_uppercase().into()).collect();
                    let dbs: Vec<slint::SharedString> = m.dbs.iter().map(|d| d.as_str().into()).collect();
                    if !model_matches(&ui.get_mixer_names(), &names) {
                        set_model!(ui, get_mixer_names, set_mixer_names, names);
                    }
                    set_model!(ui, get_mixer_fader, set_mixer_fader, fader);
                    set_model!(ui, get_mixer_live, set_mixer_live, live);
                    set_model!(ui, get_mixer_dbs, set_mixer_dbs, dbs);
                    set_model!(ui, get_mixer_muted, set_mixer_muted, m.muted);
                    set_model!(ui, get_mixer_solo, set_mixer_solo, m.solo);
                    set_model!(ui, get_mixer_armed, set_mixer_armed, m.armed);
                    set_model!(ui, get_mixer_monitor, set_mixer_monitor, m.monitor.iter().map(|t| slint::SharedString::from(t.as_str())).collect::<Vec<_>>());
                    set_model!(ui, get_mixer_hear, set_mixer_hear, m.hear.iter().map(|t| slint::SharedString::from(t.as_str())).collect::<Vec<_>>());
                    ui.set_mixer_studio_recording(m.studio_recording);
                    ui.set_mixer_selected(m.selected);
                }
                app::SlintExtra::CvOut(c) => {
                    ui.set_active_kind(23);
                    ui.set_cv_out_midi_channel(c.midi_channel as i32);
                    set_model!(ui, get_cv_out_levels, set_cv_out_levels, c.levels.to_vec());
                    set_model!(ui, get_cv_out_numbers, set_cv_out_numbers, c.numbers.iter().map(|n| *n as i32).collect::<Vec<_>>());
                }
                app::SlintExtra::Magnito(m) => {
                    ui.set_active_kind(24);
                    set_model!(ui, get_magnito_loop_mid_x, set_magnito_loop_mid_x, m.loop_trace.mid_x);
                    set_model!(ui, get_magnito_loop_mid_y, set_magnito_loop_mid_y, m.loop_trace.mid_y);
                    set_model!(ui, get_magnito_loop_length, set_magnito_loop_length, m.loop_trace.length);
                    set_model!(ui, get_magnito_loop_angle, set_magnito_loop_angle, m.loop_trace.angle_deg);
                    ui.set_magnito_bias(m.bias);
                    ui.set_magnito_unlimited(m.unlimited);
                    set_model!(ui, get_magnito_wobble_mid_x, set_magnito_wobble_mid_x, m.wobble_trace.mid_x);
                    set_model!(ui, get_magnito_wobble_mid_y, set_magnito_wobble_mid_y, m.wobble_trace.mid_y);
                    set_model!(ui, get_magnito_wobble_length, set_magnito_wobble_length, m.wobble_trace.length);
                    set_model!(ui, get_magnito_wobble_angle, set_magnito_wobble_angle, m.wobble_trace.angle_deg);
                    ui.set_magnito_wow_flutter_depth(m.wow_flutter_depth);
                    ui.set_magnito_hiss_level(m.hiss_level);
                    ui.set_magnito_wear(m.wear);
                    ui.set_magnito_dropout(m.dropout_active);
                    ui.set_magnito_output_peak(m.output_peak);
                }
                app::SlintExtra::Theme(t) => {
                    ui.set_active_kind(25);
                    ui.set_settings_section(t.section as i32);ui.set_settings_detail(t.detail.into());ui.set_settings_value(t.value.into());ui.set_settings_help(t.help.into());
                    ui.set_settings_output(t.output.into());ui.set_settings_input(t.input.into());ui.set_settings_count(t.device_count as i32);
                    ui.set_theme_editing_bg(t.editing_background);
                    ui.set_theme_hex(if t.editing_background {
                        format!("#{:02X}{:02X}{:02X}", t.background_rgb.0, t.background_rgb.1, t.background_rgb.2)
                    } else {
                        format!("#{:02X}{:02X}{:02X}", t.accent_rgb.0, t.accent_rgb.1, t.accent_rgb.2)
                    }.into());
                    ui.set_theme_marker_x(t.marker_x);
                    ui.set_theme_marker_y(t.marker_y);
                }
                app::SlintExtra::Tonestack(t) => {
                    ui.set_active_kind(26);
                    ui.set_tonestack_voicing_name(t.voicing_name.into());
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&t.waveform, 260.0, 90.0, true);
                    set_model!(ui, get_tonestack_waveform_mid_x, set_tonestack_waveform_mid_x, mid_x);
                    set_model!(ui, get_tonestack_waveform_mid_y, set_tonestack_waveform_mid_y, mid_y);
                    set_model!(ui, get_tonestack_waveform_length, set_tonestack_waveform_length, length);
                    set_model!(ui, get_tonestack_waveform_angle, set_tonestack_waveform_angle, angle_deg);
                    ui.set_tonestack_output_peak(t.output_peak);
                    ui.set_tonestack_gate_closed(t.gate_closed);
                }
                app::SlintExtra::SampleDrum(s) => {
                    ui.set_active_kind(27);
                    ui.set_sample_drum_channel(s.channel as i32);
                    ui.set_sample_drum_sample_name(s.sample_name.into());
                    ui.set_sample_drum_num_slices(s.num_slices as i32);
                    ui.set_sample_drum_step_index(s.step_index as i32);
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&s.waveform, 260.0, 110.0, true);
                    set_model!(ui, get_sample_drum_waveform_mid_x, set_sample_drum_waveform_mid_x, mid_x);
                    set_model!(ui, get_sample_drum_waveform_mid_y, set_sample_drum_waveform_mid_y, mid_y);
                    set_model!(ui, get_sample_drum_waveform_length, set_sample_drum_waveform_length, length);
                    set_model!(ui, get_sample_drum_waveform_angle, set_sample_drum_waveform_angle, angle_deg);
                    set_model!(ui, get_sample_drum_source_waveform, set_sample_drum_source_waveform, s.source_waveform);
                    let (lowers, uppers): (Vec<f32>, Vec<f32>) = s.slice_bounds.into_iter().unzip();
                    set_model!(ui, get_sample_drum_slice_lowers, set_sample_drum_slice_lowers, lowers);
                    set_model!(ui, get_sample_drum_slice_uppers, set_sample_drum_slice_uppers, uppers);
                }
                app::SlintExtra::Visualizer(v) => {
                    ui.set_active_kind(28);
                    ui.set_visualizer_mode_kind(v.mode_kind as i32);
                    ui.set_visualizer_mode_name(v.mode_name.into());
                    set_model!(ui, get_visualizer_spectrum, set_visualizer_spectrum, v.spectrum);
                    set_model!(ui, get_visualizer_waveform_mid_x, set_visualizer_waveform_mid_x, v.waveform.mid_x);
                    set_model!(ui, get_visualizer_waveform_mid_y, set_visualizer_waveform_mid_y, v.waveform.mid_y);
                    set_model!(ui, get_visualizer_waveform_length, set_visualizer_waveform_length, v.waveform.length);
                    set_model!(ui, get_visualizer_waveform_angle, set_visualizer_waveform_angle, v.waveform.angle_deg);
                    ui.set_visualizer_peak_level(v.peak_level);
                    ui.set_visualizer_rms_level(v.rms_level);
                    ui.set_visualizer_pitch_name(v.pitch_name.into());
                    ui.set_visualizer_scene_kind(v.scene_kind as i32);
                    ui.set_visualizer_scene_name(v.scene_name.into());
                    ui.set_visualizer_bass_level(v.bass_level);
                    ui.set_visualizer_treble_level(v.treble_level);
                    ui.set_visualizer_beat_pulse(v.beat_pulse);
                    ui.set_visualizer_car_x(v.car_x);
                    ui.set_visualizer_cat_paw_left(v.cat_paw_left);
                    ui.set_visualizer_monitor_on(v.monitor_on);
                }
                app::SlintExtra::Collection(c) => {
                    set_model!(ui, get_collection_visual_lines, set_collection_visual_lines, c.visual_lines);
                    set_model!(ui, get_collection_terrain, set_collection_terrain, c.terrain);
                    ui.set_active_kind(31); ui.set_collection_kind(c.kind);
                    set_model!(ui, get_collection_controls, set_collection_controls, c.controls);
                    set_model!(ui, get_collection_buffer, set_collection_buffer, c.buffer);
                    set_model!(ui, get_collection_tracks, set_collection_tracks, c.tracks);
                    set_model!(ui, get_collection_voice_phases, set_collection_voice_phases, c.voice_phases);
                    set_model!(ui, get_collection_notes, set_collection_notes, c.notes);
                    set_model!(ui, get_collection_genes, set_collection_genes, c.genes);
                    let library_files:Vec<slint::SharedString>=c.library_files.into_iter().map(slint::SharedString::from).collect();if !model_matches(&ui.get_collection_library_files(),&library_files){set_model!(ui, get_collection_library_files, set_collection_library_files, library_files);}
                    if !model_matches(&ui.get_collection_library_ids(),&c.library_ids){set_model!(ui, get_collection_library_ids, set_collection_library_ids, c.library_ids);}ui.set_collection_library_selected(c.library_selected);ui.set_collection_has_library(c.has_library);ui.set_collection_library_previewing(c.library_previewing);
                    set_model!(ui, get_collection_files, set_collection_files, c.files.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_collection_source_names, set_collection_source_names, c.source_names.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    ui.set_collection_reference(c.reference.into());
                    ui.set_collection_instrument(c.instrument.into());
                    ui.set_collection_frozen(c.frozen);
                    ui.set_collection_alternate(c.alternate);

                    ui.set_collection_status(c.status.into()); ui.set_collection_source(c.source.into()); ui.set_collection_hint(c.hint.into());
                    set_model!(ui, get_collection_wave, set_collection_wave, c.wave);
                    set_model!(ui, get_collection_spectrum, set_collection_spectrum, c.spectrum);
                    set_model!(ui, get_collection_levels, set_collection_levels, c.levels);
                    set_model!(ui, get_collection_pads, set_collection_pads, c.pads);
                    ui.set_collection_peak(c.peak); ui.set_collection_rms(c.rms);
                    ui.set_collection_phase(c.phase); ui.set_collection_duration(c.duration);
                    ui.set_collection_step(c.step); ui.set_collection_recording(c.recording); ui.set_collection_playing(c.playing);
                }
                app::SlintExtra::Forge(f) => {
                    ui.set_active_kind(34);
                    set_model!(ui, get_forge_wave, set_forge_wave, f.wave);set_model!(ui, get_forge_starts, set_forge_starts, f.starts);set_model!(ui, get_forge_ends, set_forge_ends, f.ends);set_model!(ui, get_forge_levels, set_forge_levels, f.levels);set_model!(ui, get_forge_labels, set_forge_labels, f.labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    ui.set_forge_name(f.name.into());ui.set_forge_status(f.status.into());ui.set_forge_mode(f.mode.into());ui.set_forge_source(f.source.into());ui.set_forge_chunk(f.selected);ui.set_forge_busy(f.busy);ui.set_forge_recording(f.recording);ui.set_forge_duration(f.duration);
                }
                app::SlintExtra::VectorFilter(f) => {
                    ui.set_active_kind(33);set_model!(ui, get_filter_xyz, set_filter_xyz, f.xyz);set_model!(ui, get_filter_wave, set_filter_wave, f.wave);ui.set_filter_source(f.source.into());ui.set_filter_mode(f.mode.into());ui.set_filter_enabled(f.enabled);
                }
                app::SlintExtra::Portal(p) => {
                    ui.set_active_kind(32);
                    set_model!(ui, get_portal_sources, set_portal_sources, p.sources.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_portal_targets, set_portal_targets, p.targets.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_portal_amounts, set_portal_amounts, p.amounts);set_model!(ui, get_portal_levels, set_portal_levels, p.levels);set_model!(ui, get_portal_enabled, set_portal_enabled, p.enabled);
                    ui.set_portal_cable(p.selected);ui.set_portal_active(p.active);ui.set_portal_status(p.status.into());
                }
                app::SlintExtra::Atlas(a) => {
                    ui.set_active_kind(42);
                    ui.set_atlas_name(a.name.into());
                    ui.set_atlas_category(a.category.into());
                    ui.set_atlas_description(a.description.into());
                    ui.set_atlas_index(a.index.into());
                    set_model!(ui, get_atlas_macro_names, set_atlas_macro_names, a.macro_names.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_atlas_macro_values, set_atlas_macro_values, a.macro_values);
                    set_model!(ui, get_atlas_macro_used, set_atlas_macro_used, a.macro_used);
                    ui.set_atlas_morph(a.morph);
                    ui.set_atlas_states(a.states as i32);
                    ui.set_atlas_morph_label(a.morph_label.into());
                    ui.set_atlas_spectrum_view(a.spectrum_view);
                    set_model!(ui, get_atlas_spectrum, set_atlas_spectrum, a.spectrum);
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&a.scope, 290.0, 40.0, true);
                    set_model!(ui, get_atlas_scope_mid_x, set_atlas_scope_mid_x, mid_x);
                    set_model!(ui, get_atlas_scope_mid_y, set_atlas_scope_mid_y, mid_y);
                    set_model!(ui, get_atlas_scope_length, set_atlas_scope_length, length);
                    set_model!(ui, get_atlas_scope_angle, set_atlas_scope_angle, angle_deg);
                    ui.set_atlas_voices(a.voices.into());
                    ui.set_atlas_load(a.load);
                    ui.set_atlas_depth(a.depth.into());
                    ui.set_atlas_status(a.status.into());
                }
                app::SlintExtra::Grid(g) => {
                    ui.set_active_kind(41);
                    ui.set_grid_caption(g.caption.into());
                    ui.set_grid_title(g.title.into());
                    let cols = g.col_x.len().max(1);
                    ui.set_grid_cols(cols as i32);
                    ui.set_grid_rows(g.cells.len().div_ceil(cols) as i32);
                    set_model!(ui, get_grid_col_x, set_grid_col_x, g.col_x);
                    set_model!(ui, get_grid_cells, set_grid_cells, g.cells.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    ui.set_grid_highlight(g.highlight);
                    ui.set_grid_footer(g.footer.into());
                    ui.set_grid_meter(g.meter);
                }
                app::SlintExtra::Norns(n) => {
                    ui.set_active_kind(40);
                    ui.set_norns_title(n.title.into());
                    ui.set_norns_mode(n.mode.into());
                    ui.set_norns_status(n.status.into());
                    ui.set_norns_peak(n.peak);
                    if let Some(image) = rgba_frame_to_slint_image(&n.frame_rgba, 128, 64) {
                        ui.set_norns_frame(image);
                    }
                }
                app::SlintExtra::Retro(r) => {
                    ui.set_active_kind(30);
                    ui.set_retro_console_name(r.console_name.into());
                    set_model!(ui, get_retro_consoles, set_retro_consoles, r.consoles.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    ui.set_retro_loaded_name(r.loaded_name.into());ui.set_retro_rom_count(r.rom_count);ui.set_retro_has_frame(!r.frame_rgba.is_empty());
                    ui.set_retro_rom_name(r.rom_name.into());
                    ui.set_retro_running(r.running);
                    ui.set_retro_menu_visible(r.menu_visible);
                    ui.set_retro_status(r.status.into());
                    ui.set_retro_touch_visible(r.touch_visible);
                    set_model!(ui, get_retro_touch_codes, set_retro_touch_codes, r.touch_codes);
                    set_model!(ui, get_retro_touch_labels, set_retro_touch_labels, r.touch_labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_retro_touch_rects, set_retro_touch_rects, r.touch_rects);
                    set_model!(ui, get_retro_touch_down, set_retro_touch_down, r.touch_down);
                    if let Some(image) = rgba_frame_to_slint_image(&r.frame_rgba, r.frame_w, r.frame_h) {
                        ui.set_retro_frame(image);
                    }
                }
                app::SlintExtra::Oracle(o) => {
                    ui.set_active_kind(35);
                    ui.set_oracle_patch_name(o.patch_name.into());
                    ui.set_oracle_kind_label(o.kind_label.into());
                    ui.set_oracle_mode(o.mode as i32);
                    ui.set_oracle_node_h(o.nodes.first().map_or(12.0, |n| n.h));
                    set_model!(ui, get_oracle_node_x, set_oracle_node_x, o.nodes.iter().map(|n| n.x).collect::<Vec<_>>());
                    set_model!(ui, get_oracle_node_y, set_oracle_node_y, o.nodes.iter().map(|n| n.y).collect::<Vec<_>>());
                    set_model!(ui, get_oracle_node_w, set_oracle_node_w, o.nodes.iter().map(|n| n.w).collect::<Vec<_>>());
                    set_model!(ui, get_oracle_node_activity, set_oracle_node_activity, o.nodes.iter().map(|n| n.activity).collect::<Vec<_>>());
                    set_model!(ui, get_oracle_node_voice, set_oracle_node_voice, o.nodes.iter().map(|n| n.voice).collect::<Vec<_>>());
                    set_model!(ui, get_oracle_node_label, set_oracle_node_label, o.nodes.iter().map(|n| slint::SharedString::from(n.label.as_str())).collect::<Vec<_>>());
                    set_model!(ui, get_oracle_edge_mid_x, set_oracle_edge_mid_x, o.edges.mid_x);
                    set_model!(ui, get_oracle_edge_mid_y, set_oracle_edge_mid_y, o.edges.mid_y);
                    set_model!(ui, get_oracle_edge_length, set_oracle_edge_length, o.edges.length);
                    set_model!(ui, get_oracle_edge_angle, set_oracle_edge_angle, o.edges.angle_deg);
                    ui.set_oracle_forward_edges(o.forward_edges as i32);
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&o.scope, 290.0, 28.0, true);
                    set_model!(ui, get_oracle_scope_mid_x, set_oracle_scope_mid_x, mid_x);
                    set_model!(ui, get_oracle_scope_mid_y, set_oracle_scope_mid_y, mid_y);
                    set_model!(ui, get_oracle_scope_length, set_oracle_scope_length, length);
                    set_model!(ui, get_oracle_scope_angle, set_oracle_scope_angle, angle_deg);
                    set_model!(ui, get_oracle_snaps, set_oracle_snaps, o.snaps.iter().map(|s| *s as i32).collect::<Vec<_>>());
                    ui.set_oracle_morph_on(o.morph.is_some());
                    ui.set_oracle_morph(o.morph.unwrap_or(0.0));
                    ui.set_oracle_info(o.info.into());
                    ui.set_oracle_status(o.status.into());
                    ui.set_oracle_unstable(o.unstable);
                    ui.set_oracle_explain(o.explain.into());
                    ui.set_oracle_thinking(o.thinking.into());
                    ui.set_oracle_mic_level(o.mic_level);
                }
                app::SlintExtra::Pulsar(p) => {
                    ui.set_active_kind(36);
                    ui.set_pulsar_genre(p.genre_name.into());
                    ui.set_pulsar_bpm(p.bpm);
                    ui.set_pulsar_slot(p.slot as i32);
                    ui.set_pulsar_playing_slot(p.playing_slot.map_or(-1, |s| s as i32));
                    set_model!(ui, get_pulsar_slot_filled, set_pulsar_slot_filled, p.slot_filled.to_vec());
                    ui.set_pulsar_in_fill(p.in_fill);
                    ui.set_pulsar_bar(p.bar as i32);
                    ui.set_pulsar_bars(p.bars as i32);
                    ui.set_pulsar_pad_mode(p.pad_mode.into());
                    ui.set_pulsar_record(p.record);
                    set_model!(ui, get_pulsar_lane_names, set_pulsar_lane_names, p.lane_names.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>());
                    ui.set_pulsar_lane(p.lane as i32);
                    set_model!(ui, get_pulsar_lane_locked, set_pulsar_lane_locked, p.lane_locked.to_vec());
                    set_model!(ui, get_pulsar_lane_muted, set_pulsar_lane_muted, p.lane_muted.to_vec());
                    set_model!(ui, get_pulsar_lane_flash, set_pulsar_lane_flash, p.lane_flash.to_vec());
                    set_model!(ui, get_pulsar_cell_vel, set_pulsar_cell_vel, p.cell_vel);
                    set_model!(ui, get_pulsar_cell_mark, set_pulsar_cell_mark, p.cell_mark);
                    ui.set_pulsar_playhead(p.playhead.map_or(-1, |c| c as i32));
                    let (cl, cc) = p.cursor.map_or((-1, -1), |(l, c)| (l as i32, c as i32));
                    ui.set_pulsar_cursor_lane(cl);
                    ui.set_pulsar_cursor_col(cc);
                    ui.set_pulsar_swing(p.swing_pct);
                    ui.set_pulsar_peak(p.peak);
                    ui.set_pulsar_status(p.status.into());
                }
                app::SlintExtra::Controller(c) => {
                    ui.set_active_kind(if c.controls.is_some() { 48 } else { 39 });
                    if let Some(v) = &c.controls {
                        let cells: Vec<CtlCell> = v.cells.iter().map(|x| CtlCell { label: x.label.as_str().into(), bound: x.bound.as_str().into(), x: x.x, y: x.y, w: x.w, h: x.h, sel: x.sel, dim: x.dim }).collect();
                        set_model!(ui, get_ctl_cells, set_ctl_cells, cells);
                        ui.set_ctl_detail(v.detail.as_str().into());
                        ui.set_ctl_unbound(v.unbound.as_str().into());
                        ui.set_ctl_legend(v.legend.as_str().into());
                    }
                    ui.set_ctl_name(c.name.into());
                    ui.set_ctl_connected(c.connected);
                    ui.set_ctl_map(c.map.to_uppercase().into());
                    ui.set_ctl_learning(c.learning.into());
                    set_model!(ui, get_ctl_buttons, set_ctl_buttons, c.buttons);
                    set_model!(ui, get_ctl_axes, set_ctl_axes, c.axes);
                    ui.set_ctl_status(c.status.into());
                }
                app::SlintExtra::Tinkertone(t) => {
                    ui.set_active_kind(37);
                    set_model!(ui, get_tt_keys_held, set_tt_keys_held, t.keys_held);
                    ui.set_tt_window(t.window as i32);
                    ui.set_tt_bass_layer(t.bass_layer);
                    ui.set_tt_bass_held(t.bass_held);
                    ui.set_tt_bass_sounding(t.bass_sounding);
                    ui.set_tt_preset(t.preset as i32);
                    set_model!(ui, get_tt_preset_tones, set_tt_preset_tones, t.preset_tones.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    ui.set_tt_vibrato(t.vibrato);
                    ui.set_tt_sustain(t.sustain);
                    ui.set_tt_rhythm(apps::tinkertone::RHYTHM_NAMES[t.rhythm.min(5)].into());
                    ui.set_tt_tempo(t.tempo);
                    ui.set_tt_playing(t.playing);
                    ui.set_tt_synchro(t.synchro);
                    ui.set_tt_fill(t.fill);
                    ui.set_tt_bass_mode(t.bass_mode.into());
                    ui.set_tt_line_rec(t.line_rec);
                    set_model!(ui, get_tt_line, set_tt_line, t.line);
                    ui.set_tt_line_pos(t.line_pos);
                    ui.set_tt_chord(t.chord.into());
                    ui.set_tt_step(t.step as i32);
                    ui.set_tt_steps(t.steps as i32);
                    ui.set_tt_steps_per_beat(t.steps_per_beat as i32);
                    ui.set_tt_bar(t.bar as i32);
                    set_model!(ui, get_tt_drum_flash, set_tt_drum_flash, t.drum_flash);
                    ui.set_tt_volume(t.volume);
                    ui.set_tt_accomp(t.accomp);
                    ui.set_tt_peak(t.peak);
                }
                app::SlintExtra::Rev2(r) => {
                    ui.set_active_kind(44);
                    ui.set_r2_program(r.name.into()); ui.set_r2_source(r.source.into()); ui.set_r2_status(r.status.into());
                    ui.set_r2_section(r.section as i32); ui.set_r2_layer(r.layer as i32); ui.set_r2_page(r.page as i32);
                    ui.set_r2_sequence_page(r.sequence_page as i32); ui.set_r2_velocity_track(r.velocity_track as i32);
                    ui.set_r2_pages(r.pages as i32); ui.set_r2_selected(r.selected as i32);
                    ui.set_r2_dirty(r.dirty); ui.set_r2_comparing(r.comparing); ui.set_r2_peak(r.peak);
                    set_model!(ui, get_r2_sections, set_r2_sections, r.sections.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_r2_labels, set_r2_labels, r.labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_r2_values, set_r2_values, r.values.into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
                    set_model!(ui, get_r2_norms, set_r2_norms, r.norms);
                    set_model!(ui, get_r2_keys, set_r2_keys, r.keys);
                }
                app::SlintExtra::Daw(d) => {
                    ui.set_active_kind(49);
                    let paint = |p: app::Paint| DawPaint { k: p.k as i32, rgb: slint::Color::from_rgb_u8((p.rgb >> 16) as u8, (p.rgb >> 8) as u8, p.rgb as u8), a: p.a };
                    let want: Vec<DawCell> = d.cells.into_iter().map(|c| DawCell { x: c.x, y: c.y, w: c.w, h: c.h, fill: paint(c.fill), line: paint(c.line), text: c.text.into(), ink: paint(c.ink), size: c.size, align: c.align as i32, radius: c.radius, pic: daw_picture(c.fill) }).collect();
                    set_model!(ui, get_daw_cells, set_daw_cells, want);
                }
                app::SlintExtra::Seq(q) => {
                    ui.set_active_kind(50);
                    let want: Vec<SeqItem> = q.items.into_iter().map(|c| SeqItem { kind: c.kind as i32, x: c.x, y: c.y, w: c.w, h: c.h, tone: c.tone as i32, text: c.text.into(), v: c.v, v2: c.v2, on: c.on, sel: c.sel, rgb: slint::Color::from_rgb_u8((c.rgb >> 16) as u8, (c.rgb >> 8) as u8, c.rgb as u8), has_rgb: c.rgb != 0 }).collect();
                    set_model!(ui, get_seq_items, set_seq_items, want);
                }
                app::SlintExtra::Chop(ch) => {
                    ui.set_active_kind(45);
                    ui.set_ch_ending(ch.ending);ui.set_ch_queued_pad(ch.queued_pad);ui.set_ch_sync(ch.sync);ui.set_ch_fit_samples(ch.fit_samples);ui.set_ch_grid(ch.grid);ui.set_ch_sample_beats(ch.sample_beats);ui.set_ch_backing_beats(ch.backing_beats);ui.set_ch_beat_position(ch.beat_position);
                    let library_files:Vec<slint::SharedString>=ch.library_files.into_iter().map(slint::SharedString::from).collect();if !model_matches(&ui.get_ch_library_files(),&library_files){set_model!(ui, get_ch_library_files, set_ch_library_files, library_files);}
                    if !model_matches(&ui.get_ch_library_ids(),&ch.library_ids){set_model!(ui, get_ch_library_ids, set_ch_library_ids, ch.library_ids);}ui.set_ch_library_selected(ch.library_selected);ui.set_ch_erase(ch.erase.into());ui.set_ch_loaded_backing(ch.loaded_backing);ui.set_ch_backing_name(ch.backing_name.into());
                    ui.set_ch_view(ch.view as i32);ui.set_ch_pad(ch.pad as i32);ui.set_ch_bank(ch.bank as i32);ui.set_ch_banks(ch.banks as i32);ui.set_ch_count(ch.count as i32);
                    ui.set_ch_filename(ch.filename.into());ui.set_ch_status(ch.status.into());
                    let strings=|v:Vec<String>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
                    ui.set_ch_names(strings(ch.names));set_model!(ui, get_ch_loaded, set_ch_loaded, ch.loaded);
                    set_model!(ui, get_ch_heads, set_ch_heads, ch.heads);set_model!(ui, get_ch_wave, set_ch_wave, ch.wave);set_model!(ui, get_ch_markers, set_ch_markers, ch.markers);
                    set_model!(ui, get_ch_zoom_wave, set_ch_zoom_wave, ch.zoom_wave);ui.set_ch_wave_zoom(ch.wave_zoom);ui.set_ch_wave_start(ch.wave_start);ui.set_ch_source_seconds(ch.source_seconds);
                    ui.set_ch_seconds(ch.seconds);ui.set_ch_previewing(ch.previewing);ui.set_ch_preview_head(ch.preview_head);
                    ui.set_ch_beat(ch.beat);ui.set_ch_bpm(ch.bpm);ui.set_ch_beat_pattern(ch.beat_pattern.into());
                    ui.set_ch_armed(ch.armed);ui.set_ch_recording(ch.recording);ui.set_ch_looping(ch.looping);ui.set_ch_loop_head(ch.loop_head);
                    let rows:Vec<slint::SharedString>=ch.rows.into_iter().map(slint::SharedString::from).collect();
                    if !model_matches(&ui.get_ch_rows(),&rows){set_model!(ui, get_ch_rows, set_ch_rows, rows);}
                    ui.set_ch_values(strings(ch.values));ui.set_ch_selected(ch.selected as i32);
                }
                app::SlintExtra::Sorter(sx) => {
                    ui.set_active_kind(51);
                    ui.set_srt(sorter_state(&ui, sx));
                }
                app::SlintExtra::VfMenu(vx) => {
                    ui.set_active_kind(53);
                    ui.set_vfm(vfm_state(vx));
                }
                app::SlintExtra::Tessera(tx) => {
                    ui.set_active_kind(54);
                    ui.set_tsp(tessera_state(tx));
                }
                app::SlintExtra::Szyk(sx) => {
                    ui.set_active_kind(55);
                    ui.set_szk(sx.kind as i32);
                    ui.set_szp(szyk_state(sx));
                }
                app::SlintExtra::Projects(px) => {
                    ui.set_active_kind(52);
                    ui.set_prj(projects_state(px));
                }
                app::SlintExtra::None => ui.set_active_kind(0),
                app::SlintExtra::Rove(r) => {
                    ui.set_active_kind(47);
                    let (stroke, fill, accent, dim) = rove_graph(&r);
                    let strings=|v:Vec<String>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
                    ui.set_rove_kicker(r.kicker.into());
                    ui.set_rove_title(r.title.into());
                    ui.set_rove_layer(r.layer.into());
                    ui.set_rove_trace_path(stroke.into());
                    ui.set_rove_accent_path(accent.into());
                    ui.set_rove_dim_path(dim.into());
                    ui.set_rove_fill_alpha(if r.graph == 9 { 0.16 } else { 0.85 });
                    ui.set_rove_picture_height(if r.picture_height == 0 { 160 } else { r.picture_height as i32 });
                    ui.set_rove_tall(r.tall);
                    ui.set_rove_picture_width(if r.picture_width == 0 { 760 } else { r.picture_width as i32 });
                    ui.set_rove_split(r.split);
                    ui.set_rove_action(r.action.into());
                    ui.set_rove_surface(r.surface);
                    match &r.screen {
                        Some((rgba, w, h)) if *w > 0 && *h > 0 && rgba.len() >= (*w * *h * 4) as usize => {
                            let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(*w, *h);
                            buf.make_mut_bytes().copy_from_slice(&rgba[..(*w * *h * 4) as usize]);
                            ui.set_rove_screen(slint::Image::from_rgba8(buf));
                            ui.set_rove_screen_shown(true);
                        }
                        _ => ui.set_rove_screen_shown(false),
                    }
                    ui.set_rove_fill_path(fill.into());
                    set_model!(ui, get_rove_leds, set_rove_leds, r.leds.iter().map(|c| slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, *c as u8)).collect::<Vec<_>>());
                    ui.set_rove_led_active(r.led_active);
                    set_model!(ui, get_rove_led_labels, set_rove_led_labels, r.led_labels.iter().map(|t| slint::SharedString::from(t.as_str())).collect::<Vec<_>>());
                    ui.set_rove_tag_left(r.tag_left.into());
                    ui.set_rove_tag_right(r.tag_right.into());
                    // Same model while the labels are the same: a drag on a dial survives the frame.
                    let labels: Vec<slint::SharedString> = r.dials.iter().map(|d| d.label.to_uppercase().into()).collect();
                    if !model_matches(&ui.get_rove_dial_labels(), &labels) {
                        set_model!(ui, get_rove_dial_labels, set_rove_dial_labels, labels);
                    }
                    let (dial_values, dial_subs): (Vec<String>, Vec<String>) = r.dials.iter().map(|d| split_unit(&d.value)).unzip();
                    ui.set_rove_dial_values(strings(dial_values));
                    ui.set_rove_dial_subs(strings(dial_subs));
                    set_model!(ui, get_rove_dial_norms, set_rove_dial_norms, r.dials.iter().map(|d| d.norm).collect::<Vec<_>>());
                    set_model!(ui, get_rove_dial_focus, set_rove_dial_focus, r.dials.iter().map(|d| d.knob as i32).collect::<Vec<_>>());
                    ui.set_rove_footer(r.footer.into());
                    ui.set_rove_level(r.level);
                    ui.set_rove_level_text(r.level_text.into());
                }
                app::SlintExtra::Screen(sc) => {
                    ui.set_active_kind(43);
                    ui.set_frame_width(sc.width as f32); ui.set_frame_height(sc.height as f32);
                    if let Some(image) = rgba_frame_to_slint_image(&sc.frame_rgba, sc.width, sc.height) {
                        ui.set_screen_frame(image);
                    }
                }
            }
}

