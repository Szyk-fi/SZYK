//! Independent desktop editor for the same App Maker that runs on ROVE.
//! Run: cargo run --release --example app_maker_desktop
use portamax_sim::{app::{App, Input}, apps::{app_maker::AppMakerApp, maker_cartridge::{self, Template, UiDesign, Audition, AuditionSlot, EffectKind}}, audio, audio_devices::AudioHost, util::{self, AtomicF32}};
use slint::{ComponentHandle, Model, Timer, TimerMode, VecModel};
use std::{cell::RefCell, rc::Rc, sync::{Arc, mpsc}, time::Duration};

#[path = "app_maker_desktop/workspace.rs"]
mod workspace;
#[path = "app_maker_desktop/reference.rs"]
mod reference;
#[path = "app_maker_desktop/midi.rs"]
mod midi;

slint::slint! {
    import { Button, LineEdit, TextEdit, ScrollView, ComboBox, Slider, Switch } from "std-widgets.slint";

    export struct MakerRow { label: string, setting: string }
    export struct ItemRow { label: string, help: string, options: [string], current: int }
    export struct SavedRow { header: bool, text: string, about: string, index: int }
    export struct DetailRow { label: string, min: float, max: float, on: bool, value: float, text: string }
    export component MakerWindow inherits Window {
        title: "ROVE / App Maker — Sandbox";
        min-width: 860px; min-height: 640px;
        background: #080b10;
        in property <[MakerRow]> rows;
        in property <[ItemRow]> items;
        in property <[DetailRow]> details;
        in property <int> ticked;
        in-out property <string> app-name;
        in property <[string]> test-names;
        in property <[SavedRow]> saved;
        in-out property <int> test-index;
        in property <[string]> skill-names;
        in-out property <int> skill-index;
        in-out property <bool> skill-on;
        callback set-choice(int, int);
        callback set-detail(int, bool, float);
        callback set-name(string);
        callback random-name();
        callback pick-test(int);
        callback pick-skill(int);
        in property <string> status;
        in property <string> summary;
        in property <string> skill-note;
        in property <string> research-status;
        in property <string> audio-status;
        in property <string> midi-status: "MIDI: none";
        in property <string> validation-report: "Generate an instrument to run its offline checks.";
        in property <bool> validating;
        in property <bool> scanning-models;
        in property <string> model-status: "Discover installed models from Ollama.";
        in property <float> level;
        in property <bool> busy;
        in property <bool> researching;
        in-out property <string> brief;
        in-out property <string> topic;
        in-out property <string> host;
        in-out property <string> model;
        callback edit-row(int, int, bool);
        callback save-settings();
        in property <string> library-status: "Sandbox: no writes to the main ROVE app.";
        in property <bool> library-busy;
        callback save-library();
        callback open-library();
        callback import-library(bool);
        callback deploy-revision();
        callback recover-deployment();
        callback reopen-library();
        callback save-revision();
        callback search-library();
        in-out property <bool> catalog-open;
        in-out property <string> catalog-query;
        in property <string> catalog-result: "Search for saved applications and revisions.";
        callback research();
        callback validate-patch();
        callback scan-models();
        callback next-model();
        callback pad(int, bool);
        in-out property <bool> template-mode;
        in-out property <string> template-category: "effect";
        in-out property <string> template-json;
        in property <string> template-status: "Choose a cartridge category.";
        in-out property <string> sample-path;
        callback choose-sample();
        in-out property <string> reference-path;
        in property <string> reference-report: "Use a PNG or JPEG artwork to derive a palette locally.";
        callback choose-reference();
        callback apply-reference();
        in property <bool> template-busy;
        callback choose-template(string);
        callback next-effect(int);
        callback generate-template();
        callback check-template();
        callback test-effect();
        callback install-template();
        in-out property <bool> layout-mode;
        in-out property <string> layout-json;
        in property <image> layout-preview;
        in-out property <int> layout-page: 0;
        in property <int> layout-page-count: 1;
        callback layout-page-step(int);
        callback generate-layout();
        callback preview-layout();
        in property <bool> audition-active;
        in property <image> audition-frame;
        in property <float> audition-peak;
        in property <string> audition-info: "Preview is stopped.";
        callback audition-start();
        callback audition-stop();
        callback audition-apply();
        callback audition-transport();
        callback audition-touch(float,float);

        VerticalLayout {
            padding: 18px; spacing: 12px;
            HorizontalLayout {
                Text { text: "ROVE  /  APP MAKER"; color: #e5e9f1; font-size: 24px; font-weight: 700; }
                Text { text: root.busy ? "MODEL WORKING" : "WORKSPACE READY"; color: #e0b65a; horizontal-alignment: right; vertical-alignment: center; }
            }
            HorizontalLayout {
                spacing: 8px;
                Button { text: "INSTRUMENT WORKSHOP"; primary: !root.template-mode; enabled: !root.template-busy && !root.library-busy; clicked => { root.audition-stop(); root.template-mode = false; } }
                Button { text: "CARTRIDGE WORKSHOP"; primary: root.template-mode; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.template-mode = true; } }
                Text { text: root.template-mode ? "Effects, FX chains, sequencers, samplers and visualizers, described as data." : "Synth instruments: pick what you care about, leave the rest on Auto, press MAKE APP."; color: #aab5c5; font-size: 12px; vertical-alignment: center; horizontal-stretch: 1; wrap: word-wrap; }
            }
            HorizontalLayout {
                spacing: 6px;
                Text { text: "APP LIBRARY"; color: #e0b65a; font-weight: 700; vertical-alignment: center; }
                Button { text: "SAVE TO APP LIBRARY"; enabled: !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.save-library(); } }
                Button { text: root.catalog-open ? "CLOSE CATALOG" : "APP CATALOG"; enabled: !root.library-busy; clicked => { root.catalog-open = !root.catalog-open; if root.catalog-open { root.search-library(); } } }
                Button { text: "SAVE AS REVISION"; enabled: !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.save-revision(); } }
                Button { text: "REOPEN SAVED APP"; enabled: !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.reopen-library(); } }
                Button { text: "IMPORT SAVED APP"; enabled: !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.import-library(false); } }
                Text { text: root.library-status; color: #aab5c5; wrap: word-wrap; horizontal-stretch: 1; vertical-alignment: center; font-size: 12px; }
            }
            if root.catalog-open: VerticalLayout {
                spacing: 4px;
                HorizontalLayout {
                    LineEdit { text <=> root.catalog-query; placeholder-text: "Search name, category, app ID or revision"; enabled: !root.library-busy; }
                    Button { text: "SEARCH / REFRESH"; enabled: !root.library-busy; clicked => { root.search-library(); } }
                    Button { text: "OPEN FOLDER"; enabled: !root.library-busy; clicked => { root.open-library(); } }
                    Button { text: "CHECK TARGET"; enabled: !root.library-busy && !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active; clicked => { root.import-library(true); } }
                    Button { text: "UPGRADE / ROLLBACK"; enabled: !root.library-busy && !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active; clicked => { root.deploy-revision(); } }
                    Button { text: "RECOVER DEPLOYMENT"; enabled: !root.library-busy && !root.busy && !root.researching && !root.validating && !root.template-busy && !root.audition-active; clicked => { root.recover-deployment(); } }
                }
                TextEdit { text: root.catalog-result; read-only: true; height: 130px; }
            }
            if root.template-mode: HorizontalLayout {
                spacing: 16px;
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 14px; spacing: 10px;
                        Text { text: "TYPED CARTRIDGE / " + root.template-category; color: #e0b65a; font-size: 18px; font-weight: 700; }
                        HorizontalLayout {
                            Button { text: "EFFECT"; primary: root.template-category == "effect"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-template("effect"); } }
                            Button { text: "FX CHAIN"; primary: root.template-category == "effect_chain"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-template("effect_chain"); } }
                            Button { text: "SEQUENCER"; primary: root.template-category == "sequencer"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-template("sequencer"); } }
                            Button { text: "SAMPLER"; primary: root.template-category == "sampler"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-template("sampler"); } }
                            Button { text: "VISUALIZER"; primary: root.template-category == "visualizer"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-template("visualizer"); } }
                        }
                        if root.template-category == "effect": HorizontalLayout {
                            Button { text: "‹ PREVIOUS EFFECT"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.next-effect(-1); } }
                            Button { text: "NEXT EFFECT ›"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.next-effect(1); } }
                        }
                        Text { text: "Creative brief"; color: #aab5c5; }
                        TextEdit { text <=> root.brief; read-only: root.audition-active; vertical-stretch: 1; }
                        Text { text: root.template-category == "sampler" ? "Choose your own WAV. The cartridge stores a copy and maps it chromatically to 16 pads." : root.template-category == "visualizer" ? "Choose waveform, amplitude bars or rings, color and sensitivity. Visuals react to a real ROVE audio source." : "Effects: 12 algorithms, including filters, modulation, delay, dynamics, bitcrushing and reverb. Browse FX or generate from a brief. Sequencer: 16 MIDI steps, -1 for rests."; color: #aab5c5; wrap: word-wrap; }
                        if root.template-category == "sampler": HorizontalLayout {
                            LineEdit { text <=> root.sample-path; placeholder-text: "Absolute WAV file path"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; }
                            Button { text: "CHOOSE WAV"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-sample(); } }
                        }
                        Text { text: "VISUAL REFERENCE"; color: #e0b65a; font-weight: 700; }
                        HorizontalLayout {
                            LineEdit { text <=> root.reference-path; placeholder-text: "PNG / JPEG reference path"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; }
                            Button { text: "CHOOSE IMAGE"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.choose-reference(); } }
                        }
                        Button { text: "APPLY IMAGE PALETTE"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.apply-reference(); } }
                        Text { text: root.reference-report; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        Button { text: root.template-busy ? "GENERATING..." : "GENERATE WITH OLLAMA"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.generate-template(); } }
                        TextEdit { text: root.template-status; read-only: true; vertical-stretch: 1; }
                    }
                }
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 14px; spacing: 10px;
                        HorizontalLayout {
                            Button { text: "ENGINE CONFIG"; enabled: !root.template-busy; clicked => { root.layout-mode = false; } }
                            Button { text: "INTERFACE DESIGN"; enabled: !root.template-busy && root.template-category != "visualizer"; clicked => { root.layout-mode = true; root.preview-layout(); } }
                        }
                        if !root.layout-mode && !root.audition-active: TextEdit { text <=> root.template-json; read-only: root.template-busy; vertical-stretch: 1; }
                        if root.layout-mode && !root.audition-active: VerticalLayout {
                            spacing: 6px;
                            HorizontalLayout {
                                Button { text: "‹"; enabled: !root.template-busy && root.layout-page > 0; clicked => { root.layout-page-step(-1); } }
                                Text { text: "BANK " + (root.layout-page + 1) + " / " + root.layout-page-count; color: #aab5c5; horizontal-alignment: center; vertical-alignment: center; }
                                Button { text: "›"; enabled: !root.template-busy && root.layout-page + 1 < root.layout-page-count; clicked => { root.layout-page-step(1); } }
                            }
                            Text { text: "LAYOUT PREVIEW / NOT LIVE AUDIO"; color: #aab5c5; font-size: 11px; }
                            Image { source: root.layout-preview; image-fit: contain; vertical-stretch: 1; min-height: 120px; }
                            TextEdit { text <=> root.layout-json; read-only: root.template-busy; vertical-stretch: 1; min-height: 100px; }
                            HorizontalLayout {
                                Button { text: "GENERATE UI"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.generate-layout(); } }
                                Button { text: "REFRESH PREVIEW"; enabled: !root.template-busy; clicked => { root.preview-layout(); } }
                            }
                        }
                        HorizontalLayout {
                            Button { text: "CHECK CONFIG"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.check-template(); } }
                            if root.template-category == "effect" || root.template-category == "effect_chain": Button { text: "TEST DSP"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.test-effect(); } }
                            Button { text: "SAVE TO SANDBOX"; enabled: !root.template-busy && !root.audition-active && !root.library-busy; clicked => { root.install-template(); } }
                        }
                        HorizontalLayout {
                            Button { text: root.audition-active ? "STOP AUDITION" : "AUDITION CARTRIDGE"; enabled: !root.template-busy && !root.library-busy; clicked => { if root.audition-active { root.audition-stop(); } else { root.audition-start(); } } }
                            if root.audition-active && root.template-category == "sequencer": Button { text: "PLAY / STOP"; clicked => { root.audition-transport(); } }
                            if root.audition-active && root.template-category != "visualizer": Button { text: "KEEP EDITS"; clicked => { root.audition-apply(); } }
                        }
                        if root.audition-active: VerticalLayout {
                            spacing: 6px;
                            Rectangle {
                                vertical-stretch: 1; min-height: 120px; background: black;
                                Image { source: root.audition-frame; image-fit: contain; width: 100%; height: 100%; }
                                TouchArea {
                                    property <float> sc: min(self.width / 640px,self.height / 360px);
                                    property <float> fx: (self.mouse-x - (self.width - 640px * sc)/2)/1px/max(sc,0.001);
                                    property <float> fy: (self.mouse-y - (self.height - 360px * sc)/2)/1px/max(sc,0.001);
                                    pointer-event(e) => {
                                        if e.kind == PointerEventKind.down { root.audition-touch(fx,fy); }
                                        else if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel { root.audition-touch(-1,-1); }
                                    }
                                    moved => { if self.pressed { root.audition-touch(fx,fy); } }
                                }
                            }
                            Rectangle { height: 8px; background: #263341;
                                Rectangle { width: parent.width * root.audition-peak; height: parent.height; background: #e0b65a; }
                            }
                        }
                        Text { text: root.audition-info; color: #aab5c5; wrap: word-wrap; }
                        Text { text: "Audition uses an isolated snapshot. KEEP EDITS copies validated parameter changes into engine JSON; routing and transport remain temporary."; color: #aab5c5; wrap: word-wrap; }
                    }
                }
            }
            if !root.template-mode: HorizontalLayout {
                spacing: 16px;
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 12px; spacing: 8px;
                        Text { text: "01   MAKE AN INSTRUMENT"; color: #e0b65a; font-weight: 700; }
                        HorizontalLayout {
                            spacing: 6px;
                            Button { text: "MAKE APP"; primary: true; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.edit-row(0, 0, true); } }
                            Button { text: root.busy ? "OLLAMA THINKING..." : "ASK OLLAMA"; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.edit-row(1, 0, true); } }
                            Button { text: "SAVE TO SANDBOX"; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.edit-row(2, 0, true); } }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            Button { text: "SHOW RUN COMMANDS"; enabled: !root.busy && !root.library-busy; clicked => { root.edit-row(4, 0, true); } }
                            Button { text: "RESET ALL TO AUTO"; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.edit-row(5, 0, true); } }
                        }
                        Text { text: "MAKE APP fills every Auto choice at random and puts the result on the pads. ASK OLLAMA fills them from your brief instead. SAVE TO SANDBOX keeps it. " + root.ticked + " set by you, the rest random."; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        Text { text: "SAVED INSTRUMENTS  (click one to load it on the pads)"; color: #e0b65a; font-size: 12px; font-weight: 700; }
                        Rectangle {
                            height: root.saved.length == 0 ? 44px : 140px; background: #0d1218; border-radius: 4px;
                            if root.saved.length == 0: Text { text: "Nothing saved yet. MAKE APP, then SAVE TO SANDBOX."; color: #8998ac; font-size: 12px; }
                            ScrollView {
                                VerticalLayout {
                                    padding: 4px; spacing: 2px;
                                    for row in root.saved: Rectangle {
                                        height: row.header ? 22px : 30px; border-radius: 3px;
                                        background: row.header ? transparent : row.index == root.test-index ? #3a4b2a : pick.has-hover ? #24323f : #18212a;
                                        HorizontalLayout {
                                            padding-left: row.header ? 2px : 10px; padding-right: 6px; spacing: 8px;
                                            Text { text: row.text; color: row.header ? #e0b65a : #e1e6ee; font-size: row.header ? 11px : 13px; font-weight: row.header ? 700 : 400; vertical-alignment: center; }
                                            Text { text: row.about; color: #8998ac; font-size: 11px; vertical-alignment: center; horizontal-stretch: 1; horizontal-alignment: right; overflow: elide; }
                                        }
                                        pick := TouchArea { enabled: !row.header && !root.busy && !root.library-busy; clicked => { root.pick-test(row.index); root.test-index = row.index; root.edit-row(3, 0, true); } }
                                    }
                                }
                            }
                        }
                        Text { text: "Loading one also loads its checklist: change a choice, MAKE APP, and SAVE TO SANDBOX saves over it while the name stays the same."; color: #8998ac; wrap: word-wrap; font-size: 11px; }
                        ScrollView {
                            vertical-stretch: 1;
                            VerticalLayout {
                                spacing: 4px;
                                Text { text: "CHECKLIST"; color: #e0b65a; font-size: 12px; font-weight: 700; }
                                Rectangle {
                                    height: 40px; background: #202c37; border-radius: 4px;
                                    HorizontalLayout {
                                        padding: 4px; spacing: 6px;
                                        Text { text: "Name"; color: #e1e6ee; font-size: 13px; width: 120px; vertical-alignment: center; }
                                        LineEdit { text <=> root.app-name; placeholder-text: "Auto (a random name)"; horizontal-stretch: 1; enabled: !root.busy; edited(t) => { root.set-name(t); } }
                                        Button { text: "RANDOM"; enabled: !root.busy; clicked => { root.random-name(); } }
                                    }
                                }
                                for item[i] in root.items: Rectangle {
                                    height: 46px; background: item.current > 0 ? #24323f : #18212a; border-radius: 4px;
                                    HorizontalLayout {
                                        padding: 4px; spacing: 6px;
                                        VerticalLayout {
                                            width: 170px; alignment: center;
                                            Text { text: item.label; color: item.current > 0 ? #e0b65a : #e1e6ee; font-size: 13px; overflow: elide; }
                                            Text { text: item.help; color: #8998ac; font-size: 10px; overflow: elide; }
                                        }
                                        ComboBox { horizontal-stretch: 1; model: item.options; current-index <=> item.current; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; selected => { root.set-choice(i, self.current-index); } }
                                    }
                                }
                                Text { text: "FINE DETAILS  (switch one on to set it yourself)"; color: #e0b65a; font-size: 12px; font-weight: 700; }
                                for d[i] in root.details: Rectangle {
                                    height: 40px; background: d.on ? #24323f : #18212a; border-radius: 4px;
                                    HorizontalLayout {
                                        padding: 4px; spacing: 6px;
                                        Text { text: d.label; color: d.on ? #e0b65a : #e1e6ee; font-size: 13px; width: 120px; vertical-alignment: center; }
                                        Switch { checked <=> d.on; enabled: !root.busy; toggled => { root.set-detail(i, self.checked, d.value); } }
                                        Slider { horizontal-stretch: 1; minimum: d.min; maximum: d.max; value <=> d.value; enabled: d.on && !root.busy; changed(v) => { root.set-detail(i, true, v); } }
                                        Text { text: d.text; color: #aab5c5; font-size: 12px; width: 70px; horizontal-alignment: right; vertical-alignment: center; }
                                    }
                                }
                            }
                        }
                    }
                }
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 12px; spacing: 8px;
                        Text { text: "02   CREATIVE BRIEF"; color: #e0b65a; font-weight: 700; }
                        Text { text: "Describe the instrument in your own words. ASK OLLAMA reads this; MAKE APP does not need it."; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        TextEdit { text <=> root.brief; vertical-stretch: 1; min-height: 70px; placeholder-text: "e.g. a dark, slowly evolving pad for film scenes"; }
                        Text { text: "OLLAMA  (address and model; FIND MODELS lists what is installed, SAVE keeps brief and model)"; color: #aab5c5; font-size: 12px; wrap: word-wrap; }
                        HorizontalLayout {
                            spacing: 6px;
                            LineEdit { text <=> root.host; placeholder-text: "http://127.0.0.1:11434"; horizontal-stretch: 1; }
                            LineEdit { text <=> root.model; placeholder-text: "Ollama model name"; horizontal-stretch: 1; }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            Button { text: root.scanning-models ? "SCANNING..." : "FIND MODELS"; enabled: !root.scanning-models; clicked => { root.scan-models(); } }
                            Button { text: "NEXT MODEL"; enabled: !root.scanning-models && !root.busy; clicked => { root.next-model(); } }
                            Button { text: "SAVE"; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.save-settings(); } }
                        }
                        Text { text: root.model-status; color: #aab5c5; wrap: word-wrap; font-size: 11px; }
                        Text { text: "03   SKILLS"; color: #e0b65a; font-weight: 700; }
                        Text { text: "A skill is a note about a topic that ASK OLLAMA reads; skills with votes also steer MAKE APP. Learn one in two steps:"; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        HorizontalLayout {
                            spacing: 6px;
                            LineEdit { text <=> root.topic; placeholder-text: "Topic, e.g. granular synthesis"; horizontal-stretch: 1; }
                            Button { text: root.researching ? "COLLECTING..." : "1  COLLECT"; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.research(); } }
                            Button { text: "2  LEARN"; enabled: !root.busy && !root.researching && !root.validating && !root.library-busy; clicked => { root.edit-row(6, 0, true); } }
                        }
                        Text { text: root.research-status; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        HorizontalLayout {
                            spacing: 6px;
                            ComboBox { horizontal-stretch: 1; model: root.skill-names.length > 0 ? root.skill-names : ["(no skills yet)"]; current-index <=> root.skill-index; enabled: root.skill-names.length > 0 && !root.busy; selected => { root.pick-skill(self.current-index); } }
                            Switch { text: root.skill-on ? "In use" : "Off"; checked <=> root.skill-on; enabled: root.skill-names.length > 0 && !root.busy; toggled => { root.edit-row(8, 0, true); } }
                        }
                        Text { text: "For bigger skills from many sources, use tools/app_maker_skills/skills.py (see the manual)."; color: #8998ac; wrap: word-wrap; font-size: 11px; }
                        TextEdit { text: root.skill-note; read-only: true; vertical-stretch: 1; min-height: 60px; }
                    }
                }
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 12px; spacing: 8px;
                        Text { text: "04   LIVE AUDITION"; color: #e0b65a; font-weight: 700; }
                        Text { text: root.audio-status; color: #aab5c5; font-size: 12px; wrap: word-wrap; }
                        Rectangle {
                            height: 8px; background: #263341; border-radius: 3px;
                            Rectangle { x: 0px; width: parent.width * root.level; height: parent.height; background: #e0b65a; border-radius: 3px; }
                        }
                        TextEdit { text: root.summary; read-only: true; vertical-stretch: 1; }
                        Button { text: root.validating ? "VALIDATING..." : "VALIDATE INSTRUMENT"; enabled: !root.validating && !root.busy && !root.researching; clicked => { root.validate-patch(); } }
                        TextEdit { text: root.validation-report; read-only: true; vertical-stretch: 1; }
                        VerticalLayout {
                            spacing: 5px;
                            for r in 4: HorizontalLayout {
                                spacing: 5px;
                                for c in 4: Rectangle {
                                    height: 48px; border-radius: 5px;
                                    background: hit.pressed ? #e0b65a : #233a49;
                                    Text { text: "" + (r*4+c+1); color: hit.pressed ? #10151b : #dbe5ed; horizontal-alignment: center; vertical-alignment: center; }
                                    hit := TouchArea { changed pressed => { root.pad(r*4+c, self.pressed); } }
                                }
                            }
                        }
                        Text { text: "Hold a pad, or play the lit 4x4 pads on a Push 2 (a MIDI keyboard plays from C2 up)."; color: #8998ac; wrap: word-wrap; font-size: 12px; }
                        Text { text: root.midi-status; color: #aab5c5; wrap: word-wrap; font-size: 11px; }
                    }
                }
            }
            Rectangle {
                height: 52px; border-radius: 5px; background: #19212c;
                Text { x: 12px; width: parent.width - 24px; height: parent.height; text: root.status; color: #e4e9ef; wrap: word-wrap; vertical-alignment: center; }
            }
        }
    }
}

type ResearchResult = Result<String, String>;

fn input(row: Option<usize>, delta: i32, press: bool, held: [bool;16]) -> Input {
    Input { controller_row: row, knob2: delta, knob1_press: press, grid: held, ..Default::default() }
}
fn apply_settings(app: &mut AppMakerApp, ui: &MakerWindow) -> Result<(), String> {
    app.desktop_set_endpoint(ui.get_host().as_str(), ui.get_model().as_str())?;
    app.desktop_save_text(false, ui.get_brief().as_str())?;
    app.desktop_persist_endpoint()
}
fn open_working_copy(ui:&MakerWindow,app:&mut AppMakerApp,dir:&std::path::Path)->Result<(),String>{
    let root=portamax_sim::manifest::sd_apps_dir().canonicalize().map_err(|e|e.to_string())?;
    let dir=dir.canonicalize().map_err(|e|e.to_string())?;
    if dir.parent()!=Some(root.as_path()){return Err("Working copy is outside the sandbox".into());}
    if dir.join("patch.json").is_file(){
        app.desktop_open_working_copy(&dir)?;
        ui.set_template_mode(false);
        return Ok(());
    }
    let raw=std::fs::read_to_string(dir.join("template.json")).map_err(|e|e.to_string())?;
    let t=maker_cartridge::parse(&raw)?;
    let category=t.category();
    let design=if category=="visualizer"{String::new()}else{
        let d=match std::fs::read_to_string(dir.join("ui.json")){
            Ok(s)=>UiDesign::parse(category,&s)?,
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>UiDesign::example(category)?,
            Err(e)=>return Err(e.to_string()),
        };
        serde_json::to_string_pretty(&d).map_err(|e|e.to_string())?
    };
    let sample=if category=="sampler"{
        let path=dir.join("sample.wav");
        maker_cartridge::sample_info(&path)?;
        path.to_string_lossy().to_string()
    }else{String::new()};
    ui.set_template_category(category.into());
    ui.set_template_json(raw.into());
    ui.set_layout_json(design.into());
    ui.set_sample_path(sample.into());
    ui.set_layout_mode(false);ui.set_layout_page(0);ui.set_template_mode(true);
    ui.set_template_status(format!("Opened sandbox copy. {}\nSaving typed edits creates a separate cartridge.",t.summary()).into());
    if category!="visualizer"{let _=refresh_layout_preview(ui);}
    Ok(())
}
fn analyze_reference(path:&std::path::Path)->Result<reference::Palette,String>{
    let metadata=std::fs::metadata(path).map_err(|e|e.to_string())?;
    if !metadata.is_file()||metadata.len()>24*1024*1024{return Err("Select a regular PNG or JPEG file of at most 24 MiB".into());}
    let mut reader=image::ImageReader::open(path).map_err(|e|e.to_string())?.with_guessed_format().map_err(|e|e.to_string())?;
    if !matches!(reader.format(),Some(image::ImageFormat::Png|image::ImageFormat::Jpeg)){return Err("Only PNG and JPEG reference images are supported".into());}
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(4096);limits.max_image_height=Some(4096);limits.max_alloc=Some(128*1024*1024);
    reader.limits(limits);
    let im=reader.decode().map_err(|e|e.to_string())?.to_rgba8();
    let (w,h)=im.dimensions();if w==0||h==0{return Err("Empty image".into());}
    let nx=w.min(96);let ny=h.min(96);
    let mut samples=Vec::with_capacity((nx*ny)as usize);
    for y in 0..ny{for x in 0..nx{
        samples.push(im.get_pixel((2*x+1)*w/(2*nx),(2*y+1)*h/(2*ny)).0);
    }}
    reference::analyze(samples)
}
fn apply_palette(ui:&MakerWindow,palette:&reference::Palette)->Result<(),String>{
    let mut t=maker_cartridge::parse(ui.get_template_json().as_str())?;
    if t.category()!=ui.get_template_category().as_str(){return Err("Template category mismatch".into());}
    if let Template::Visualizer{color,..}=&mut t{
        *color=palette.accent;t.validate()?;
        ui.set_template_json(serde_json::to_string_pretty(&t).map_err(|e|e.to_string())?.into());
    }else{
        let mut d=current_design(ui,t.category())?.ok_or("Missing layout")?;
        d.accent=palette.accent;d.validate(t.category())?;
        ui.set_layout_json(serde_json::to_string_pretty(&d).map_err(|e|e.to_string())?.into());
        ui.set_layout_mode(true);
        refresh_layout_preview(ui)?;
    }
    Ok(())
}
fn current_design(ui:&MakerWindow,category:&str)->Result<Option<UiDesign>,String>{
    if category=="visualizer"{return Ok(None);}
    UiDesign::parse(category,ui.get_layout_json().as_str()).map(Some)
}
fn refresh_layout_preview(ui:&MakerWindow)->Result<(),String>{
    let t=maker_cartridge::parse(ui.get_template_json().as_str())?;
    if t.category()!=ui.get_template_category().as_str(){return Err("Category mismatch".into());}
    let Some(d)=current_design(ui,t.category())?else{return Err("Visualizer uses its own canvas".into());};
    let count=d.page_count();let page=(ui.get_layout_page().max(0)as usize).min(count-1);
    ui.set_layout_page_count(count as i32);ui.set_layout_page(page as i32);
    let frame=maker_cartridge::preview_design_page(&t,&d,page)?;
    let pixels=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&frame.frame_rgba,frame.width,frame.height);
    ui.set_layout_preview(slint::Image::from_rgba8(pixels));Ok(())
}
fn make_items(app: &AppMakerApp) -> Vec<ItemRow> {
    app.desktop_items().into_iter().map(|(label, help, options, current)| ItemRow {
        label: label.into(), help: help.into(),
        options: Rc::new(VecModel::from(options.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into(),
        current: current as i32,
    }).collect()
}
fn make_details(app: &AppMakerApp) -> Vec<DetailRow> {
    app.desktop_details().into_iter().map(|(label, min, max, start, value, text)| DetailRow {
        label: label.into(), min, max, on: value.is_some(), value: value.unwrap_or(start), text: text.into(),
    }).collect()
}
fn string_model(v: Vec<String>) -> slint::ModelRc<slint::SharedString> {
    Rc::new(VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()
}
/// The saved-app and skill dropdowns read folders, so they refresh after actions, not every frame.
fn sync_lists(app: &mut AppMakerApp, ui: &MakerWindow) {
    let mut rows = Vec::new();
    let mut last = String::new();
    for (category, name, about, index) in app.desktop_saved() {
        if category != last { rows.push(SavedRow { header: true, text: category.to_uppercase().into(), about: "".into(), index: -1 }); last = category; }
        rows.push(SavedRow { header: false, text: name.into(), about: about.into(), index: index as i32 });
    }
    let current = ui.get_saved();
    if current.row_count() != rows.len() || rows.iter().enumerate().any(|(i, r)| current.row_data(i).as_ref() != Some(r)) {
        ui.set_saved(Rc::new(VecModel::from(rows)).into());
    }
    let (tests, ti) = app.desktop_tests();
    if ui.get_test_names().row_count() != tests.len() || (0..tests.len()).any(|i| ui.get_test_names().row_data(i).map(|s| s.to_string()) != Some(tests[i].clone())) {
        ui.set_test_names(string_model(tests));
    }
    ui.set_test_index(ti as i32);
    let (skills, si, on) = app.desktop_skills();
    if ui.get_skill_names().row_count() != skills.len() || (0..skills.len()).any(|i| ui.get_skill_names().row_data(i).map(|s| s.to_string()) != Some(skills[i].clone())) {
        ui.set_skill_names(string_model(skills));
    }
    ui.set_skill_index(si as i32); ui.set_skill_on(on);
}
fn make_rows(app: &AppMakerApp) -> Vec<MakerRow> {
    app.slint_rows().into_iter().map(|(label, setting, _)| MakerRow { label: if label=="INSTALL"{"SAVE TO SANDBOX".into()}else{label.into()}, setting: setting.into() }).collect()
}
fn main() -> Result<(), slint::PlatformError> {
    let workspace=match workspace::initialize(){Ok(w)=>w,Err(e)=>{eprintln!("Cannot start isolated App Maker: {e}");std::process::exit(1);}};
    println!("App Maker sandbox: {}",workspace.root.display());
    if std::env::var_os("SLINT_BACKEND").is_none() {
        std::env::set_var("SLINT_BACKEND", "winit-software");
    }
    let mut maker = AppMakerApp::desktop();
    maker.on_enter();
    let engine = audio::new_engine(Arc::new(AtomicF32::new(0.65)));
    if let Some(processor) = maker.audio_processor() { engine.add(processor); }
    let audition_slot=Rc::new(AuditionSlot::default());
    engine.add(audition_slot.audio_processor());
    // Open the output on its own thread and keep it there. A hung audio device (seen with a Scarlett
    // 18i20 when coreaudiod stopped answering) blocks inside CoreAudio forever; on the main thread that
    // froze the app before its window appeared. Now the window opens and shows "opening" meanwhile.
    let (audio_tx, audio_rx) = mpsc::channel::<String>();
    let _ = std::thread::Builder::new().name("app-maker-audio".into()).spawn(move || {
        let (host, state) = AudioHost::open_resilient(engine);
        let _ = audio_tx.send(state.current_output());
        // The stream lives as long as the host, so this thread holds it for the life of the app.
        let _keep = host;
        loop { std::thread::park(); }
    });
    let ui = MakerWindow::new()?;
    ui.window().set_size(slint::LogicalSize::new(1180.,800.));
    ui.set_library_status(format!("Sandbox only | Library: {}",workspace.library.display()).into());
    ui.set_audio_status("Output: opening the audio device...".into());
    ui.set_brief(maker.desktop_text(false).into());
    ui.set_topic(maker.desktop_text(true).into());
    let (host, model) = maker.desktop_endpoint();
    ui.set_host(host.into()); ui.set_model(model.into());
    ui.set_research_status("Type a topic, press 1 COLLECT (reads a few Wikipedia pages), then 2 LEARN (Ollama turns them into a skill note).".into());
    ui.set_skill_note(maker.desktop_skill_preview().into());
    if let Ok(t) = Template::example("effect") { ui.set_template_json(serde_json::to_string_pretty(&t).unwrap_or_default().into()); }
    if let Ok(d)=UiDesign::example("effect"){ui.set_layout_json(serde_json::to_string_pretty(&d).unwrap_or_default().into());}
    let _=refresh_layout_preview(&ui);
    let model = Rc::new(VecModel::from(make_rows(&maker)));
    ui.set_rows(model.clone().into());
    let items_model = Rc::new(VecModel::from(make_items(&maker)));
    ui.set_items(items_model.clone().into());
    let details_model = Rc::new(VecModel::from(make_details(&maker)));
    ui.set_details(details_model.clone().into());
    ui.set_app_name(maker.desktop_name().into());
    ui.set_ticked(maker.desktop_ticked() as i32);
    sync_lists(&mut maker, &ui);
    let app = Rc::new(RefCell::new(maker));
    let held = Rc::new(RefCell::new([false;16]));
    let worker: Rc<RefCell<Option<mpsc::Receiver<ResearchResult>>>> = Rc::default();
    let validator: Rc<RefCell<Option<mpsc::Receiver<String>>>> = Rc::default();
    let model_scan: Rc<RefCell<Option<mpsc::Receiver<Result<Vec<String>, String>>>>> = Rc::default();
    let installed_models: Rc<RefCell<Vec<String>>> = Rc::default();
    let template_job: Rc<RefCell<Option<mpsc::Receiver<Result<String,String>>>>> = Rc::default();
    let install_job: Rc<RefCell<Option<mpsc::Receiver<Result<std::path::PathBuf,String>>>>> = Rc::default();
    let layout_job: Rc<RefCell<Option<mpsc::Receiver<Result<String,String>>>>> = Rc::default();
    let reference_job:Rc<RefCell<Option<mpsc::Receiver<Result<reference::Palette,String>>>>>=Rc::default();
    let effect_test:Rc<RefCell<Option<mpsc::Receiver<Result<String,String>>>>>=Rc::default();
    let audition:Rc<RefCell<Option<Audition>>>=Rc::default();
    let library_job:Rc<RefCell<Option<mpsc::Receiver<Result<String,String>>>>>=Rc::default();
    let reopen_job:Rc<RefCell<Option<mpsc::Receiver<Result<std::path::PathBuf,String>>>>>=Rc::default();
    let catalog_job:Rc<RefCell<Option<mpsc::Receiver<Result<String,String>>>>>=Rc::default();

    {
        let held = held.clone();
        ui.on_pad(move |i, down| { if (0..16).contains(&i) { held.borrow_mut()[i as usize] = down; } });
    }
    {
        let app = app.clone(); let held = held.clone(); let weak = ui.as_weak();
        let worker = worker.clone(); let validator = validator.clone();
        ui.on_edit_row(move |row, delta, press| {
            let Some(ui) = weak.upgrade() else { return };
            let mut app = app.borrow_mut();
            if app.desktop_busy() || worker.borrow().is_some() || validator.borrow().is_some() || row < 0 || row as usize >= app.slint_rows().len() { return; }
            // ASK OLLAMA and LEARN SKILL use the visible endpoint, not stale settings.
            if (row == 1 || row == 6) && press {
                if let Err(e) = apply_settings(&mut app, &ui) {
                    ui.set_research_status(format!("Settings: {e}").into()); return;
                }
            }
            if press && matches!(row, 0 | 1 | 2 | 3 | 5) { ui.set_validation_report("Run validation for the current generated instrument.".into()); }
            app.tick(&input(Some(row as usize), delta, press, *held.borrow()));
        });
    }
    {
        let app = app.clone(); let weak = ui.as_weak();
        ui.on_save_settings(move || {
            let Some(ui) = weak.upgrade() else { return };
            let result = apply_settings(&mut app.borrow_mut(), &ui);
            ui.set_research_status(match result { Ok(()) => "Brief and model settings saved.".into(), Err(e) => format!("Settings: {e}").into() });
        });
    }
    {
        let app = app.clone(); let worker = worker.clone(); let weak = ui.as_weak();
        ui.on_research(move || {
            let Some(ui) = weak.upgrade() else { return };
            if worker.borrow().is_some() || app.borrow().desktop_busy() { return; }
            let topic = ui.get_topic().trim().to_string();
            if topic.is_empty() || topic.chars().count() > 120 {
                ui.set_research_status("Enter a topic of 1–120 characters.".into()); return;
            }
            let (tx, rx) = mpsc::channel();
            let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_research.py");
            let dest = util::saves_dir().join("app_maker");
            match std::thread::Builder::new().name("app-maker-research".into()).spawn(move || {
                let result = std::process::Command::new("python3").arg(script).arg("--output").arg(dest).arg("--").arg(topic).output()
                    .map_err(|e| e.to_string()).and_then(|o| {
                        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) }
                        else { Err(String::from_utf8_lossy(&o.stderr).chars().take(1000).collect()) }
                    });
                let _ = tx.send(result);
            }) {
                Ok(_) => { *worker.borrow_mut() = Some(rx); ui.set_researching(true); ui.set_research_status("Collecting references (network access required)...".into()); }
                Err(e) => ui.set_research_status(format!("Could not start research: {e}").into()),
            }
        });
    }

    {
        let app = app.clone(); let validator = validator.clone(); let weak = ui.as_weak();
        let worker = worker.clone();
        ui.on_validate_patch(move || {
            let Some(ui) = weak.upgrade() else { return };
            if validator.borrow().is_some() || worker.borrow().is_some() || app.borrow().desktop_busy() { return; }
            let Some(patch) = app.borrow().desktop_validation_patch() else {
                ui.set_validation_report("Generate an instrument first.".into()); return;
            };
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new().name("app-maker-validation".into()).spawn(move || {
                let _ = tx.send(AppMakerApp::desktop_validate_patch(&patch));
            }) {
                Ok(_) => { *validator.borrow_mut() = Some(rx); ui.set_validating(true); ui.set_validation_report("Rendering offline at 48 kHz...".into()); }
                Err(e) => ui.set_validation_report(format!("Cannot start validator: {e}").into()),
            }
        });
    }
    {
        let scan = model_scan.clone(); let weak = ui.as_weak();
        ui.on_scan_models(move || {
            let Some(ui) = weak.upgrade() else { return };
            if scan.borrow().is_some() { return; }
            let host = ui.get_host().trim().to_string();
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new().name("app-maker-models".into()).spawn(move || {
                let _ = tx.send(AppMakerApp::desktop_installed_models(&host));
            }) {
                Ok(_) => { *scan.borrow_mut() = Some(rx); ui.set_scanning_models(true); ui.set_model_status("Connecting to Ollama...".into()); }
                Err(e) => ui.set_model_status(format!("Cannot start scan: {e}").into()),
            }
        });
    }
    {
        let models = installed_models.clone(); let weak = ui.as_weak();
        ui.on_next_model(move || {
            let Some(ui) = weak.upgrade() else { return };
            let models = models.borrow();
            if models.is_empty() { ui.set_model_status("Find installed models first.".into()); return; }
            let current = ui.get_model();
            let next = models.iter().position(|m| m == current.as_str()).map(|i| (i+1)%models.len()).unwrap_or(0);
            ui.set_model(models[next].as_str().into());
            ui.set_model_status(format!("Model {}/{} selected; save to keep it.", next+1, models.len()).into());
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_choose_template(move |cat| {
            let Some(ui) = weak.upgrade() else { return };
            match Template::example(cat.as_str()) {
                Ok(t) => {
                    ui.set_layout_mode(false);
                    ui.set_layout_page(0);
                    ui.set_layout_json(UiDesign::example(cat.as_str()).ok().and_then(|d|serde_json::to_string_pretty(&d).ok()).unwrap_or_default().into());
                    ui.set_template_category(cat);
                    ui.set_template_json(serde_json::to_string_pretty(&t).unwrap_or_default().into());
                    ui.set_template_status(t.summary().into());
                    if t.category()!="visualizer"{let _=refresh_layout_preview(&ui);}
                }
                Err(e) => ui.set_template_status(e.into()),
            }
        });
    }
    {
        let weak=ui.as_weak();
        ui.on_next_effect(move|delta|{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_template_busy()||ui.get_audition_active(){return;}
            let t=match maker_cartridge::parse(ui.get_template_json().as_str()){
                Ok(Template::Effect{name,kind,amount,mix})=>{
                    let index=EffectKind::ALL.iter().position(|k|*k==kind).unwrap_or(0);
                    let next=(index as i32+delta).rem_euclid(EffectKind::ALL.len()as i32)as usize;
                    Template::Effect{name,kind:EffectKind::ALL[next],amount,mix}
                }
                Ok(_)=>{ui.set_template_status("Choose an effect configuration first.".into());return;}
                Err(e)=>{ui.set_template_status(format!("Config: {e}").into());return;}
            };
            match serde_json::to_string_pretty(&t){
                Ok(json)=>{ui.set_template_json(json.into());ui.set_template_status(t.summary().into());let _=refresh_layout_preview(&ui);}
                Err(e)=>ui.set_template_status(e.to_string().into()),
            }
        });
    }
    {
        let weak = ui.as_weak(); let app = app.clone(); let job = template_job.clone();
        let worker = worker.clone(); let validator = validator.clone();
        ui.on_generate_template(move || {
            let Some(ui) = weak.upgrade() else { return };
            if job.borrow().is_some() || worker.borrow().is_some() || validator.borrow().is_some() || app.borrow().desktop_busy() { return; }
            let mut app = app.borrow_mut();
            if let Err(e) = apply_settings(&mut app, &ui) { ui.set_template_status(e.into()); return; }
            let (host, model) = app.desktop_endpoint();
            let brief = ui.get_brief().to_string();
            let knowledge = app.desktop_template_knowledge(&brief);
            let category = ui.get_template_category().to_string();
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new().name("app-maker-template".into()).spawn(move || {
                let _ = tx.send(AppMakerApp::desktop_generate_template(host, model, &category, &brief, &knowledge));
            }) {
                Ok(_) => { *job.borrow_mut() = Some(rx); ui.set_template_busy(true); ui.set_template_status("Generating a typed configuration...".into()); }
                Err(e) => ui.set_template_status(format!("Cannot start generation: {e}").into()),
            }
        });
    }
    {
        let weak=ui.as_weak();
        ui.on_preview_layout(move||{
            let Some(ui)=weak.upgrade()else{return;};
            ui.set_template_status(match refresh_layout_preview(&ui){Ok(())=>"Layout valid. Preview refreshed.".into(),Err(e)=>format!("Layout: {e}").into()});
        });
    }
    {
        let weak=ui.as_weak();
        ui.on_layout_page_step(move|delta|{
            let Some(ui)=weak.upgrade()else{return;};
            ui.set_layout_page((ui.get_layout_page()+delta).clamp(0,(ui.get_layout_page_count()-1).max(0)));
            if let Err(e)=refresh_layout_preview(&ui){ui.set_template_status(format!("Preview: {e}").into());}
        });
    }
    {
        let weak=ui.as_weak();let app=app.clone();let job=layout_job.clone();
        ui.on_generate_layout(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_template_busy()||job.borrow().is_some()||app.borrow().desktop_busy(){return;}
            let mut app=app.borrow_mut();
            if let Err(e)=apply_settings(&mut app,&ui){ui.set_template_status(e.into());return;}
            let category=ui.get_template_category().to_string();
            let (host,model)=app.desktop_endpoint();let brief=ui.get_brief().to_string();let knowledge=app.desktop_template_knowledge(&brief);
            let (tx,rx)=mpsc::channel();
            match std::thread::Builder::new().name("app-maker-layout".into()).spawn(move||{
                let _=tx.send(AppMakerApp::desktop_generate_layout(host,model,&category,&brief,&knowledge));
            }){
                Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_template_busy(true);ui.set_template_status("Designing performance interface...".into());}
                Err(e)=>ui.set_template_status(format!("Cannot start layout generator: {e}").into()),
            }
        });
    }
    {
        let weak=ui.as_weak();
        ui.on_choose_reference(move||{
            let Some(ui)=weak.upgrade()else{return;};
            #[cfg(target_os="macos")]
            {
                let out=std::process::Command::new("/usr/bin/osascript").args(["-e","POSIX path of (choose file with prompt \"Choose a PNG or JPEG artwork reference\")"]).output();
                if let Ok(o)=out{if o.status.success(){ui.set_reference_path(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n']).into());}}
            }
            #[cfg(not(target_os="macos"))]
            ui.set_reference_report("Enter an absolute PNG or JPEG file path.".into());
        });
    }
    {
        let weak=ui.as_weak();let job=reference_job.clone();
        ui.on_apply_reference(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_template_busy()||ui.get_audition_active()||ui.get_library_busy()||job.borrow().is_some(){return;}
            let path=std::path::PathBuf::from(ui.get_reference_path().as_str());
            if !path.is_absolute(){ui.set_reference_report("Choose an absolute image path first.".into());return;}
            let (tx,rx)=mpsc::channel();
            match std::thread::Builder::new().name("app-maker-reference".into()).spawn(move||{let _=tx.send(analyze_reference(&path));}){
                Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_template_busy(true);ui.set_reference_report("Analyzing reference locally...".into());}
                Err(e)=>ui.set_reference_report(format!("Reference worker: {e}").into()),
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_choose_sample(move || {
            let Some(ui) = weak.upgrade() else { return };
            #[cfg(target_os = "macos")]
            {
                let out = std::process::Command::new("/usr/bin/osascript").args(["-e", "POSIX path of (choose file with prompt \"Choose a WAV sample\")"]).output();
                if let Ok(o) = out { if o.status.success() { ui.set_sample_path(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n']).into()); } }
            }
            #[cfg(not(target_os = "macos"))]
            ui.set_template_status("Enter the full path to your WAV file.".into());
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_check_template(move || {
            let Some(ui) = weak.upgrade() else { return };
            let report = match maker_cartridge::parse(ui.get_template_json().as_str()) {
                Ok(t) if t.category() == ui.get_template_category().as_str() => match current_design(&ui,t.category()){Ok(_)=>format!("CONFIG PASS\n{}{}",t.summary(),if t.category()=="sampler"{"\nWAV contents are validated on install."}else{""}),Err(e)=>format!("LAYOUT FAIL: {e}")},
                Ok(_) => "Config category does not match the selected category.".into(),
                Err(e) => format!("CONFIG FAIL: {e}"),
            };
            ui.set_template_status(report.into());
        });
    }
    {
        let weak=ui.as_weak();let job=effect_test.clone();
        ui.on_test_effect(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_template_busy()||ui.get_audition_active()||job.borrow().is_some(){return;}
            let t=match maker_cartridge::parse(ui.get_template_json().as_str()){
                Ok(t) if matches!(&t,Template::Effect{..}|Template::EffectChain{..})=>t,
                Ok(_)=>{ui.set_template_status("Choose an effect first.".into());return;}
                Err(e)=>{ui.set_template_status(format!("Config: {e}").into());return;}
            };
            let (tx,rx)=mpsc::channel();
            match std::thread::Builder::new().name("app-maker-effect-test".into()).spawn(move||{let _=tx.send(maker_cartridge::validate_effect(&t));}){
                Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_template_busy(true);ui.set_template_status("Rendering a deterministic 48 kHz DSP check...".into());}
                Err(e)=>ui.set_template_status(format!("Cannot start DSP test: {e}").into()),
            }
        });
    }
    {
        let weak = ui.as_weak(); let job = install_job.clone();
        ui.on_install_template(move || {
            let Some(ui) = weak.upgrade() else { return };
            if job.borrow().is_some() || ui.get_template_busy() { return; }
            let t = match maker_cartridge::parse(ui.get_template_json().as_str()) {
                Ok(t) if t.category() == ui.get_template_category().as_str() => t,
                Ok(_) => { ui.set_template_status("Category mismatch".into()); return; }
                Err(e) => { ui.set_template_status(format!("Config: {e}").into()); return; }
            };
            let design=match current_design(&ui,t.category()){Ok(d)=>d,Err(e)=>{ui.set_template_status(format!("Layout: {e}").into());return;}};
            let asset = std::path::PathBuf::from(ui.get_sample_path().as_str());
            let (tx,rx)=mpsc::channel();
            match std::thread::Builder::new().name("app-maker-install".into()).spawn(move || {
                let path=portamax_sim::manifest::sd_apps_dir();
                let result=maker_cartridge::install_designed(&path,&t,if t.category()=="sampler"{Some(asset.as_path())}else{None},design.as_ref());
                let _=tx.send(result);
            }) {
                Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_template_busy(true);ui.set_template_status("Validating and installing cartridge...".into());}
                Err(e)=>ui.set_template_status(format!("Cannot start installer: {e}").into()),
            }
        });
    }
    {
        let weak=ui.as_weak();let audition=audition.clone();let slot=audition_slot.clone();let held=held.clone();
        ui.on_audition_start(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_template_busy()||audition.borrow().is_some(){return;}
            let result=(||->Result<_,String>{
                let t=maker_cartridge::parse(ui.get_template_json().as_str())?;
                if t.category()!=ui.get_template_category().as_str(){return Err("Category mismatch".into());}
                let d=current_design(&ui,t.category())?;
                let asset=std::path::PathBuf::from(ui.get_sample_path().as_str());
                Audition::prepare(&t,d.as_ref(),if t.category()=="sampler"{Some(asset.as_path())}else{None})
            })();
            match result{
                Ok((a,dsp))=>{
                    held.borrow_mut().fill(false);
                    ui.set_audition_info(a.description().into());
                    *audition.borrow_mut()=Some(a);
                    slot.start(dsp);ui.set_audition_active(true);
                }
                Err(e)=>ui.set_audition_info(format!("Cannot audition: {e}").into()),
            }
        });
    }
    {
        let weak=ui.as_weak();let audition=audition.clone();let slot=audition_slot.clone();
        ui.on_audition_stop(move||{
            slot.stop();
            if let Some(mut a)=audition.borrow_mut().take(){a.silence();}
            if let Some(ui)=weak.upgrade(){ui.set_audition_active(false);ui.set_audition_peak(0.);ui.set_audition_info("Preview stopped.".into());}
        });
    }
    {
        let weak=ui.as_weak();let audition=audition.clone();let slot=audition_slot.clone();
        ui.on_audition_apply(move||{
            let Some(ui)=weak.upgrade()else{return;};
            let result=match audition.borrow().as_ref(){
                Some(a)=>a.snapshot().and_then(|t|serde_json::to_string_pretty(&t).map_err(|e|e.to_string())),
                None=>return,
            };
            match result{
                Ok(json)=>{
                    slot.stop();
                    if let Some(mut a)=audition.borrow_mut().take(){a.silence();}
                    ui.set_template_json(json.into());ui.set_audition_active(false);ui.set_audition_peak(0.);
                    ui.set_audition_info("Edits retained in engine configuration. Install to save a cartridge.".into());
                    if ui.get_template_category().as_str()!="visualizer"{let _=refresh_layout_preview(&ui);}
                }
                Err(e)=>ui.set_audition_info(format!("Cannot retain edits: {e}").into()),
            }
        });
    }
    {
        let audition=audition.clone();
        ui.on_audition_transport(move||{if let Some(a)=audition.borrow_mut().as_mut(){a.transport();}});
    }
    {
        let audition=audition.clone();
        ui.on_audition_touch(move|x,y|{if let Some(a)=audition.borrow_mut().as_mut(){a.touch(x,y);}});
    }
    {
        let path=workspace.library.clone();let weak=ui.as_weak();
        ui.on_open_library(move||{
            let Some(ui)=weak.upgrade()else{return;};
            let cmd=if cfg!(target_os="macos"){"open"}else{"xdg-open"};
            if let Err(e)=std::process::Command::new(cmd).arg(&path).spawn(){ui.set_library_status(format!("Library: {} ({e})",path.display()).into());}
        });
    }
    {
        let weak=ui.as_weak();let job=library_job.clone();let apps=workspace.apps.clone();
        ui.on_save_library(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if job.borrow().is_some()||ui.get_template_busy()||ui.get_busy()||ui.get_audition_active(){return;}
            #[cfg(target_os="macos")]
            {
                let script="on run argv\nPOSIX path of (choose folder with prompt \"Choose a tested sandbox cartridge\" default location (POSIX file (item 1 of argv)))\nend run";
                let out=std::process::Command::new("/usr/bin/osascript").args(["-e",script,"--"]).arg(&apps).output();
                let path=match out{Ok(o) if o.status.success()=>std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])),Ok(_)=>return,Err(e)=>{ui.set_library_status(format!("Folder chooser: {e}").into());return;}};
                let (tx,rx)=mpsc::channel();let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_library.py");
                match std::thread::Builder::new().name("app-library-save".into()).spawn(move||{
                    let result=std::process::Command::new("python3").arg(script).arg("save").arg("--app").arg(path).output().map_err(|e|e.to_string()).and_then(|o|if o.status.success(){Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())}else{Err(String::from_utf8_lossy(&o.stderr).trim().to_string())});
                    let _=tx.send(result);
                }){
                    Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_library_status("Saving a new library revision...".into());}
                    Err(e)=>ui.set_library_status(format!("Library worker: {e}").into()),
                }
            }
            #[cfg(not(target_os="macos"))]
            ui.set_library_status(format!("Use python3 tools/app_maker_library.py save --app <folder> inside {}",apps.display()).into());
        });
    }
    {
        let weak=ui.as_weak();let job=library_job.clone();let library=workspace.library.clone();
        ui.on_import_library(move|check_only|{
            let Some(ui)=weak.upgrade()else{return;};
            if job.borrow().is_some()||ui.get_template_busy()||ui.get_busy()||ui.get_audition_active(){return;}
            #[cfg(target_os="macos")]
            {
                let chooser="on run argv\nPOSIX path of (choose folder with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))\nend run";
                let choose=|prompt:&str,start:&std::path::Path|->Option<std::path::PathBuf>{
                    let o=std::process::Command::new("/usr/bin/osascript").args(["-e",chooser,"--",prompt]).arg(start).output().ok()?;
                    if !o.status.success(){return None;}
                    Some(std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])))
                };
                let Some(package)=choose("Choose a saved app revision (v0001, v0002, ...)",&library)else{return;};
                let start=std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(||library.clone());
                let Some(build)=choose("Choose the existing ROVE build folder containing Cargo.toml",&start)else{return;};
                let (tx,rx)=mpsc::channel();let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_library.py");
                match std::thread::Builder::new().name("app-library-import".into()).spawn(move||{
                    let result=(||->Result<String,String>{
                        let call=|action:&str|{
                            std::process::Command::new("python3").arg(&script).arg(action).arg("--package").arg(&package).arg("--build").arg(&build).output().map_err(|e|e.to_string()).and_then(|o|if o.status.success(){Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())}else{Err(String::from_utf8_lossy(&o.stderr).trim().to_string())})
                        };
                        let raw=call("check")?;
                        let v:serde_json::Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;
                        let status=v["status"].as_str().unwrap_or("unknown");
                        let warning=v["warning"].as_str().unwrap_or("Binary compatibility unverified");
                        let features=v["requirements"]["features"].as_array().map(|a|a.iter().filter_map(|x|x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                        let report=format!("{}: {}\nRequired: {}\n{}",v["id"].as_str().unwrap_or("?"),status,features,warning);
                        if check_only{return Ok(format!("Preflight only (no files changed).\n{report}"));}
                        let message=format!("Copy {} into {}?\n\n{report}\n\nExisting app IDs will not be overwritten. Target binary must support this cartridge.",package.display(),build.join("saves/apps").display());
                        let confirm="on run argv\ndisplay dialog (item 1 of argv) buttons {\"Cancel\", \"Import\"} default button \"Cancel\" cancel button \"Cancel\" with icon caution\nend run";
                        if !std::process::Command::new("/usr/bin/osascript").args(["-e",confirm,"--",&message]).output().is_ok_and(|o|o.status.success()){return Ok("Import cancelled. No cartridge copied.".into());}
                        call("import")
                    })();
                    let _=tx.send(result);
                }){
                    Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_library_status("Checking package dependencies and target compatibility...".into());}
                    Err(e)=>ui.set_library_status(format!("Import worker: {e}").into()),
                }
            }
            #[cfg(not(target_os="macos"))]
            ui.set_library_status(format!("Use python3 tools/app_maker_library.py import --package <revision> --build <target>. Library: {}",library.display()).into());
        });
    }
    {
        let weak=ui.as_weak();let job=reopen_job.clone();let library=workspace.library.clone();
        ui.on_reopen_library(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if job.borrow().is_some()||ui.get_library_busy()||ui.get_template_busy()||ui.get_busy()||ui.get_audition_active(){return;}
            #[cfg(target_os="macos")]
            {
                let chooser="on run argv\nPOSIX path of (choose folder with prompt \"Choose a saved revision to reopen in the sandbox\" default location (POSIX file (item 1 of argv)))\nend run";
                let out=std::process::Command::new("/usr/bin/osascript").args(["-e",chooser,"--"]).arg(&library).output();
                let package=match out{
                    Ok(o) if o.status.success()=>std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])),
                    Ok(_)=>return,
                    Err(e)=>{ui.set_library_status(format!("Folder chooser: {e}").into());return;}
                };
                let (tx,rx)=mpsc::channel();let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_library.py");
                match std::thread::Builder::new().name("app-library-reopen".into()).spawn(move||{
                    let result=std::process::Command::new("python3").arg(script).arg("checkout").arg("--package").arg(package).output().map_err(|e|e.to_string()).and_then(|o|if o.status.success(){Ok(std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])))}else{Err(String::from_utf8_lossy(&o.stderr).trim().to_string())});
                    let _=tx.send(result);
                }){
                    Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_library_status("Creating an independent working copy...".into());}
                    Err(e)=>ui.set_library_status(format!("Reopen worker: {e}").into()),
                }
            }
            #[cfg(not(target_os="macos"))]
            ui.set_library_status(format!("Use python3 tools/app_maker_library.py checkout --package <revision>. Library: {}",library.display()).into());
        });
    }
    {
        let weak=ui.as_weak();let job=library_job.clone();let apps=workspace.apps.clone();let library=workspace.library.clone();
        ui.on_save_revision(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_library_busy()||ui.get_template_busy()||ui.get_busy()||ui.get_audition_active(){return;}
            #[cfg(target_os="macos")]
            {
                let chooser="on run argv\nPOSIX path of (choose folder with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))\nend run";
                let choose=|prompt:&str,start:&std::path::Path|->Option<std::path::PathBuf>{
                    let o=std::process::Command::new("/usr/bin/osascript").args(["-e",chooser,"--",prompt]).arg(start).output().ok()?;
                    if !o.status.success(){return None;}
                    Some(std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])))
                };
                let Some(source)=choose("Choose the edited sandbox cartridge",&apps)else{return;};
                let Some(parent)=choose("Choose its parent library revision",&library)else{return;};
                let (tx,rx)=mpsc::channel();let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_library.py");
                match std::thread::Builder::new().name("app-library-revision".into()).spawn(move||{
                    let result=std::process::Command::new("python3").arg(script).arg("save").arg("--app").arg(source).arg("--parent").arg(parent).output().map_err(|e|e.to_string()).and_then(|o|if o.status.success(){Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())}else{Err(String::from_utf8_lossy(&o.stderr).trim().to_string())});
                    let _=tx.send(result);
                }){
                    Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_library_status("Saving a new revision of the same application...".into());}
                    Err(e)=>ui.set_library_status(format!("Revision worker: {e}").into()),
                }
            }
            #[cfg(not(target_os="macos"))]
            ui.set_library_status(format!("Use python3 tools/app_maker_library.py save --app <sandbox folder> --parent <revision>. Library: {}",library.display()).into());
        });
    }
    {
        let weak=ui.as_weak();let job=catalog_job.clone();
        ui.on_search_library(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_library_busy()||job.borrow().is_some(){return;}
            let query=ui.get_catalog_query().to_string();
            let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_library.py");
            let (tx,rx)=mpsc::channel();
            match std::thread::Builder::new().name("app-library-catalog".into()).spawn(move||{
                let result=(||->Result<String,String>{
                    let o=std::process::Command::new("python3").arg(script).arg("list").arg("--query").arg(query).output().map_err(|e|e.to_string())?;
                    if !o.status.success(){return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());}
                    let rows:Vec<serde_json::Value>=serde_json::from_slice(&o.stdout).map_err(|e|e.to_string())?;
                    let mut lines=Vec::new();
                    for row in rows.iter().take(500){
                        let name=row["name"].as_str().unwrap_or("Unknown");
                        let rev=row["revision"].as_str().unwrap_or("?");
                        let runtime=row["runtime"].as_str().unwrap_or("unknown");
                        let integrity=row["integrity"].as_str().unwrap_or("unknown");
                        let parent=row["parent"].as_u64().map(|n|format!(" / parent v{n:04}")).unwrap_or_default();
                        let path=row["path"].as_str().unwrap_or("");
                        let requirements=row["requirements"]["features"].as_array().map(|a|a.iter().filter_map(|v|v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                        lines.push(format!("{name} / {rev} / {runtime} / {integrity}{parent}\n{path}\nRequires: {requirements}"));
                    }
                    if lines.is_empty(){return Ok("No matching revisions.".into());}
                    if rows.len()>500{lines.push(format!("Showing 500 of {} revisions. Narrow the search.",rows.len()));}
                    Ok(lines.join("\n\n"))
                })();
                let _=tx.send(result);
            }){
                Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_catalog_result("Checking revision integrity...".into());}
                Err(e)=>ui.set_catalog_result(format!("Catalog worker: {e}").into()),
            }
        });
    }
    {
        let weak=ui.as_weak();let job=library_job.clone();let library=workspace.library.clone();
        ui.on_deploy_revision(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_library_busy()||ui.get_template_busy()||ui.get_busy()||ui.get_researching()||ui.get_validating()||ui.get_audition_active(){return;}
            #[cfg(target_os="macos")]
            {
                let chooser="on run argv\nPOSIX path of (choose folder with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))\nend run";
                let choose=|prompt:&str,start:&std::path::Path|->Option<std::path::PathBuf>{
                    let o=std::process::Command::new("/usr/bin/osascript").args(["-e",chooser,"--",prompt]).arg(start).output().ok()?;
                    if !o.status.success(){return None;}
                    Some(std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])))
                };
                let Some(current)=choose("Choose the currently installed library revision",&library)else{return;};
                let Some(target)=choose("Choose the desired revision (newer or older)",&library)else{return;};
                let start=std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(||library.clone());
                let Some(build)=choose("Choose the target ROVE build",&start)else{return;};
                let (tx,rx)=mpsc::channel();let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_deploy.py");
                match std::thread::Builder::new().name("app-library-deploy".into()).spawn(move||{
                    let result=(||->Result<String,String>{
                        let call=|action:&str,offline:bool|{
                            let mut cmd=std::process::Command::new("python3");
                            cmd.arg(&script).arg(action).arg("--build").arg(&build).arg("--current").arg(&current).arg("--target").arg(&target);
                            if offline{cmd.arg("--offline");}
                            cmd.output().map_err(|e|e.to_string()).and_then(|o|if o.status.success(){Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())}else{Err(String::from_utf8_lossy(&o.stderr).trim().to_string())})
                        };
                        let report=call("plan",false)?;
                        let message=format!("{report}\n\nCurrent: {}\nDesired: {}\n\nQuit target ROVE and all other writers before proceeding. Previous files will be retained. Confirm only if the target is stopped.",current.display(),target.display());
                        let confirm="on run argv\ndisplay dialog (item 1 of argv) buttons {\"Cancel\", \"ROVE stopped - Replace\"} default button \"Cancel\" cancel button \"Cancel\" with icon caution\nend run";
                        if !std::process::Command::new("/usr/bin/osascript").args(["-e",confirm,"--",&message]).output().is_ok_and(|o|o.status.success()){return Ok("Deployment cancelled. No cartridge replaced.".into());}
                        call("replace",true)
                    })();
                    let _=tx.send(result);
                }){
                    Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_library_status("Checking installed revision and deployment plan...".into());}
                    Err(e)=>ui.set_library_status(format!("Deployment worker: {e}").into()),
                }
            }
            #[cfg(not(target_os="macos"))]
            ui.set_library_status("Use tools/app_maker_deploy.py plan / replace. See APP_MAKER_SANDBOX.md.".into());
        });
    }
    {
        let weak=ui.as_weak();let job=library_job.clone();let library=workspace.library.clone();
        ui.on_recover_deployment(move||{
            let Some(ui)=weak.upgrade()else{return;};
            if ui.get_library_busy()||ui.get_template_busy()||ui.get_busy()||ui.get_researching()||ui.get_validating()||ui.get_audition_active(){return;}
            #[cfg(target_os="macos")]
            {
                let chooser="on run argv\nPOSIX path of (choose folder with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))\nend run";
                let start=std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(||library.clone());
                let o=std::process::Command::new("/usr/bin/osascript").args(["-e",chooser,"--","Choose the target ROVE build to inspect"]).arg(&start).output();
                let build=match o{Ok(o) if o.status.success()=>std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r','\n'])),Ok(_)=>return,Err(e)=>{ui.set_library_status(e.to_string().into());return;}};
                let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_deploy.py");
                let (tx,rx)=mpsc::channel();
                match std::thread::Builder::new().name("app-library-recovery".into()).spawn(move||{
                    let result=(||->Result<String,String>{
                        let out=std::process::Command::new("python3").arg(&script).arg("transactions").arg("--build").arg(&build).output().map_err(|e|e.to_string())?;
                        if !out.status.success(){return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());}
                        let rows:Vec<serde_json::Value>=serde_json::from_slice(&out.stdout).map_err(|e|e.to_string())?;
                        let candidates:Vec<_>=rows.iter().filter(|r|r["status"].as_str()==Some("recoverable")).filter_map(|r|r["transaction"].as_str()).collect();
                        if candidates.is_empty(){return Ok(format!("No verified missing-app recovery candidates. {} transaction(s), {} need manual review.",rows.len(),rows.iter().filter(|r|r["status"].as_str()==Some("manual_review")).count()));}
                        let pick="on run argv\nset selected to choose from list argv with prompt \"Select a verified interrupted deployment to recover\" OK button name \"Inspect\" cancel button name \"Cancel\"\nif selected is false then error number -128\nreturn item 1 of selected\nend run";
                        let selected=std::process::Command::new("/usr/bin/osascript").args(["-e",pick,"--"]).args(&candidates).output().map_err(|e|e.to_string())?;
                        if !selected.status.success(){return Ok("Recovery cancelled.".into());}
                        let txn=String::from_utf8_lossy(&selected.stdout).trim_end_matches(['\r','\n']).to_string();
                        if !candidates.iter().any(|p|*p==txn.as_str()){return Err("Invalid recovery selection".into());}
                        let message=format!("Restore verified backup from:\n{txn}\n\nQuit target ROVE and all other writers first. Recovery will refuse to overwrite any installed app.");
                        let confirm="on run argv\ndisplay dialog (item 1 of argv) buttons {\"Cancel\", \"ROVE stopped - Recover\"} default button \"Cancel\" cancel button \"Cancel\" with icon caution\nend run";
                        if !std::process::Command::new("/usr/bin/osascript").args(["-e",confirm,"--",&message]).output().is_ok_and(|o|o.status.success()){return Ok("Recovery cancelled.".into());}
                        let out=std::process::Command::new("python3").arg(script).arg("recover").arg("--offline").arg("--build").arg(build).arg("--transaction").arg(txn).output().map_err(|e|e.to_string())?;
                        if out.status.success(){Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())}else{Err(String::from_utf8_lossy(&out.stderr).trim().to_string())}
                    })();
                    let _=tx.send(result);
                }){
                    Ok(_)=>{*job.borrow_mut()=Some(rx);ui.set_library_busy(true);ui.set_library_status("Inspecting deployment transactions...".into());}
                    Err(e)=>ui.set_library_status(format!("Recovery worker: {e}").into()),
                }
            }
            #[cfg(not(target_os="macos"))]
            ui.set_library_status("Use tools/app_maker_deploy.py transactions / recover. See APP_MAKER_SANDBOX.md.".into());
        });
    }
    {
        let app = app.clone();
        ui.on_set_choice(move |item, index| { if item >= 0 && index >= 0 { app.borrow_mut().desktop_set_choice(item as usize, index as usize); } });
    }
    {
        let app = app.clone();
        ui.on_set_detail(move |i, on, v| { if i >= 0 { app.borrow_mut().desktop_set_detail(i as usize, on.then_some(v)); } });
    }
    {
        let app = app.clone();
        ui.on_set_name(move |t| app.borrow_mut().desktop_set_name(t.as_str()));
    }
    {
        let app = app.clone(); let weak = ui.as_weak();
        ui.on_random_name(move || {
            let mut app = app.borrow_mut(); app.desktop_random_name();
            if let Some(ui) = weak.upgrade() { ui.set_app_name(app.desktop_name().into()); }
        });
    }
    {
        let app = app.clone();
        ui.on_pick_test(move |i| { if i >= 0 { app.borrow_mut().desktop_pick_test(i as usize); } });
    }
    {
        let app = app.clone(); let weak = ui.as_weak();
        ui.on_pick_skill(move |i| {
            if i < 0 { return; }
            let mut app = app.borrow_mut(); app.desktop_pick_skill(i as usize);
            if let Some(ui) = weak.upgrade() { sync_lists(&mut app, &ui); ui.set_skill_note(app.desktop_skill_preview().into()); }
        });
    }
    let midi = Rc::new(RefCell::new(midi::Midi::start()));
    {
        let m = midi.borrow();
        println!("MIDI inputs: {:?}", m.ports);
        ui.set_midi_status(if m.ports.is_empty() { "MIDI: no inputs found (connect the Push, then reopen)".into() } else { format!("MIDI: {}", m.ports.join(", ")).into() });
    }
    let timer = Timer::default();
    {
        let app = app.clone(); let weak = ui.as_weak(); let held = held.clone(); let worker = worker.clone(); let midi = midi.clone();
        let mut last_skill = String::new();
        let mut last_status = String::new();
        let mut last_name = String::new();
        let mut frame: u32 = 0;
        let items_model = items_model.clone(); let details_model = details_model.clone();
        timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Ok(output) = audio_rx.try_recv() { ui.set_audio_status(format!("Output: {output}").into()); }
            let result = worker.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = result {
                match result {
                    Ok(out) => {
                        *worker.borrow_mut() = None; ui.set_researching(false);
                        ui.set_research_status(match out { Ok(s) => s.into(), Err(e) => format!("Research failed: {e}").into() });
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *worker.borrow_mut() = None; ui.set_researching(false); ui.set_research_status("Research worker stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            let reopened=reopen_job.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=reopened{
                match result{
                    Ok(out)=>{
                        *reopen_job.borrow_mut()=None;ui.set_library_busy(false);
                        let report=out.and_then(|dir|{open_working_copy(&ui,&mut app.borrow_mut(),&dir)?;Ok(dir)});
                        ui.set_library_status(match report{Ok(p)=>format!("Opened independent sandbox copy: {}",p.display()).into(),Err(e)=>format!("Reopen: {e}").into()});
                    }
                    Err(mpsc::TryRecvError::Disconnected)=>{*reopen_job.borrow_mut()=None;ui.set_library_busy(false);ui.set_library_status("Reopen worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let catalog_result=catalog_job.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=catalog_result{
                match result{
                    Ok(out)=>{*catalog_job.borrow_mut()=None;ui.set_library_busy(false);ui.set_catalog_result(match out{Ok(s)=>s.into(),Err(e)=>format!("Catalog: {e}").into()});}
                    Err(mpsc::TryRecvError::Disconnected)=>{*catalog_job.borrow_mut()=None;ui.set_library_busy(false);ui.set_catalog_result("Catalog worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let library_result=library_job.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=library_result{
                match result{
                    Ok(out)=>{*library_job.borrow_mut()=None;ui.set_library_busy(false);ui.set_library_status(match out{Ok(p)=>format!("Library operation complete: {p}").into(),Err(e)=>format!("Library: {e}").into()});}
                    Err(mpsc::TryRecvError::Disconnected)=>{*library_job.borrow_mut()=None;ui.set_library_busy(false);ui.set_library_status("Library worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let effect_result=effect_test.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=effect_result{
                match result{
                    Ok(report)=>{*effect_test.borrow_mut()=None;ui.set_template_busy(false);ui.set_template_status(match report{Ok(s)=>s.into(),Err(e)=>format!("DSP TEST FAIL: {e}").into()});}
                    Err(mpsc::TryRecvError::Disconnected)=>{*effect_test.borrow_mut()=None;ui.set_template_busy(false);ui.set_template_status("DSP test worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let reference_result=reference_job.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=reference_result{
                match result{
                    Ok(out)=>{*reference_job.borrow_mut()=None;ui.set_template_busy(false);
                        ui.set_reference_report(match out.and_then(|p|{apply_palette(&ui,&p)?;Ok(p.report())}){
                            Ok(report)=>format!("{report}. Applied accent only; controls and DSP unchanged.").into(),
                            Err(e)=>format!("Reference: {e}").into(),
                        });
                    }
                    Err(mpsc::TryRecvError::Disconnected)=>{*reference_job.borrow_mut()=None;ui.set_template_busy(false);ui.set_reference_report("Reference worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let layout_result=layout_job.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=layout_result{
                match result{
                    Ok(out)=>{*layout_job.borrow_mut()=None;ui.set_template_busy(false);
                        match out{
                            Ok(json)=>{ui.set_layout_json(json.into());ui.set_layout_page(0);ui.set_template_status(match refresh_layout_preview(&ui){Ok(())=>"Generated valid layout.".into(),Err(e)=>format!("Preview: {e}").into()});}
                            Err(e)=>ui.set_template_status(format!("Layout generation failed: {e}").into()),
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected)=>{*layout_job.borrow_mut()=None;ui.set_template_busy(false);ui.set_template_status("Layout worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let installed=install_job.borrow().as_ref().map(|r|r.try_recv());
            if let Some(result)=installed {
                match result {
                    Ok(out)=>{*install_job.borrow_mut()=None;ui.set_template_busy(false);ui.set_template_status(match out{Ok(path)=>format!("Installed {}. Saved in sandbox. Use SAVE TO APP LIBRARY to retain a revision.",path.display()).into(),Err(e)=>format!("Install failed: {e}").into()});}
                    Err(mpsc::TryRecvError::Disconnected)=>{*install_job.borrow_mut()=None;ui.set_template_busy(false);ui.set_template_status("Installation worker stopped.".into());}
                    Err(mpsc::TryRecvError::Empty)=>{}
                }
            }
            let template_result = template_job.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = template_result {
                match result {
                    Ok(out) => {
                        *template_job.borrow_mut() = None; ui.set_template_busy(false);
                        match out {
                            Ok(json) => {
                                let report = maker_cartridge::parse(&json).map(|t| t.summary()).unwrap_or_default();
                                ui.set_template_json(json.into()); ui.set_template_status(format!("Generated valid configuration.\n{report}").into());
                                if ui.get_template_category().as_str()!="visualizer"{let _=refresh_layout_preview(&ui);}
                            }
                            Err(e) => ui.set_template_status(format!("Generation failed: {e}").into()),
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *template_job.borrow_mut() = None; ui.set_template_busy(false); ui.set_template_status("Generation worker stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            let scan_result = model_scan.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = scan_result {
                match result {
                    Ok(out) => {
                        *model_scan.borrow_mut() = None; ui.set_scanning_models(false);
                        match out {
                            Ok(models) => {
                                ui.set_model_status(format!("Connected: {} installed model(s).", models.len()).into());
                                *installed_models.borrow_mut() = models;
                            }
                            Err(e) => { installed_models.borrow_mut().clear(); ui.set_model_status(format!("Ollama: {e}").into()); }
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *model_scan.borrow_mut() = None; ui.set_scanning_models(false); ui.set_model_status("Model scan stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            let validation_result = validator.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = validation_result {
                match result {
                    Ok(report) => {
                        *validator.borrow_mut() = None; ui.set_validating(false); ui.set_validation_report(report.into());
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *validator.borrow_mut() = None; ui.set_validating(false); ui.set_validation_report("Validation worker stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            if let Some(a)=audition.borrow_mut().as_mut(){
                a.tick();
                if let Some(frame)=a.frame(){
                    let pixels=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&frame.frame_rgba,frame.width,frame.height);
                    ui.set_audition_frame(slint::Image::from_rgba8(pixels));
                }
                ui.set_audition_peak(audition_slot.peak().clamp(0.,1.));
            }
            let mut app = app.borrow_mut();
            let pads = { let screen = *held.borrow(); let midi_pads = midi.borrow().pads(); std::array::from_fn(|i| screen[i] || midi_pads[i]) };
            midi.borrow_mut().show(pads);
            app.tick(&input(None, 0, false, if ui.get_template_mode(){[false;16]}else{pads}));
            for (i, row) in make_rows(&app).into_iter().enumerate() {
                if model.row_data(i).is_some_and(|old| old.label != row.label || old.setting != row.setting) { model.set_row_data(i, row); }
            }
            // RESET, LOAD ON PADS and ASK OLLAMA change choices behind the dropdowns: mirror them back.
            for (i, row) in make_items(&app).into_iter().enumerate() {
                if items_model.row_data(i).is_some_and(|old| old.current != row.current) { items_model.set_row_data(i, row); }
            }
            for (i, row) in make_details(&app).into_iter().enumerate() {
                if details_model.row_data(i).is_some_and(|old| old.on != row.on || old.text != row.text || (row.on && (old.value - row.value).abs() > 1e-6)) { details_model.set_row_data(i, row); }
            }
            let name = app.desktop_name();
            if name != last_name { if name != ui.get_app_name().as_str() { ui.set_app_name(name.clone().into()); } last_name = name; }
            ui.set_ticked(app.desktop_ticked() as i32);
            frame = frame.wrapping_add(1);
            let status = app.hint();
            if status != last_status || frame % 90 == 0 { sync_lists(&mut app, &ui); }
            // The chosen skill and any completed learning/toggle operation change the preview.
            let skill = app.slint_rows().get(7).map(|row| row.1.clone()).unwrap_or_default();
            if last_skill != skill || last_status != status {
                ui.set_skill_note(app.desktop_skill_preview().into());
                last_skill = skill; last_status = status.clone();
            }
            ui.set_status(status.into()); ui.set_summary(app.desktop_summary().into());
            ui.set_busy(app.desktop_busy()); ui.set_level(app.desktop_level());
        });
    }
    ui.run()
}
