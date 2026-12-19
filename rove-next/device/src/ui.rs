//! The Slint shell. Presentation only: every action becomes a `Command` for
//! the render worker, and the screen is redrawn from published snapshots.
slint::slint! {
import { ScrollView } from "std-widgets.slint";

export struct TileItem { id: string, release: int, title: string, icon: string }
export struct StripItem { id: int, title: string, level: float, mute: bool, solo: bool, peak: float, focused: bool }
export struct ControlItem { label: string, value: string, normalized: float }
export struct ActionItem { id: string, title: string }

global Theme {
    out property <color> bg: rgb(0, 0, 0);
    out property <color> panel: rgb(13, 15, 18);
    out property <color> line: rgb(35, 39, 46);
    out property <color> text: rgb(232, 236, 241);
    out property <color> dim: rgb(125, 135, 148);
    out property <color> accent: rgb(57, 208, 216);
    out property <color> warm: rgb(255, 181, 71);
    out property <length> radius: 10px;
}

component Button inherits Rectangle {
    in property <string> label;
    in property <bool> active;
    callback clicked;
    min-height: 56px;
    min-width: 72px;
    border-radius: Theme.radius;
    background: active ? Theme.accent : (ta.pressed ? Theme.line : Theme.panel);
    border-width: 1px;
    border-color: Theme.line;
    Text {
        text: label;
        color: active ? Theme.bg : Theme.text;
        font-size: 18px;
        horizontal-alignment: center;
        vertical-alignment: center;
    }
    ta := TouchArea { clicked => { root.clicked(); } }
}

// One encoder slot. Drag up/right to raise, down/left to lower; the hardware
// encoders will drive the same slot index.
component Encoder inherits Rectangle {
    in property <ControlItem> item;
    callback changed(float);
    property <float> start;
    min-height: 120px;
    border-radius: Theme.radius;
    background: Theme.panel;
    border-width: 1px;
    border-color: ta.pressed ? Theme.accent : Theme.line;
    VerticalLayout {
        padding: 12px;
        spacing: 6px;
        Text { text: item.label; color: Theme.dim; font-size: 16px; overflow: elide; }
        Text { text: item.value; color: Theme.text; font-size: 26px; }
        Rectangle {
            height: 8px;
            border-radius: 4px;
            background: Theme.line;
            Rectangle {
                x: 0;
                width: parent.width * clamp(item.normalized, 0, 1);
                border-radius: 4px;
                background: Theme.accent;
            }
        }
    }
    ta := TouchArea {
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { start = item.normalized; }
        }
        moved => {
            if (self.pressed) {
                changed(clamp(start + ((self.mouse-x - self.pressed-x) - (self.mouse-y - self.pressed-y)) / 300px, 0, 1));
            }
        }
    }
}

component Pad inherits Rectangle {
    in property <string> label;
    in property <bool> root-note;
    callback down;
    callback up;
    border-radius: Theme.radius;
    background: ta.pressed ? Theme.warm : (root-note ? rgb(26, 20, 7) : Theme.panel);
    border-width: 1px;
    border-color: root-note ? rgb(90, 68, 22) : Theme.line;
    Text { text: label; color: ta.pressed ? Theme.bg : Theme.dim; font-size: 14px;
           x: 10px; y: parent.height - self.height - 8px; }
    ta := TouchArea {
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { root.down(); }
            if (e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel) { root.up(); }
        }
    }
}

export component ShellWindow inherits Window {
    title: "ROVE Next";
    preferred-width: 1280px;
    preferred-height: 720px;
    background: Theme.bg;

    in property <[TileItem]> catalog;
    in property <[StripItem]> strips;
    in property <float> master: 1.0;
    in property <bool> app-open;
    in property <string> app-title;
    in property <[string]> pages;
    in property <int> page;
    in property <int> bank;
    in property <int> banks: 1;
    in property <[ControlItem]> controls;
    in property <[ActionItem]> actions;
    in property <string> status;
    in property <bool> effect-open;
    in property <int> effect-scene;
    in property <int> effect-variant;
    in property <string> effect-status;
    in property <int> effect-slot;
    in property <bool> effect-occupied;
    in property <bool> effect-copied;
    in property <int> effect-expression;
    in property <int> effect-channel;
    in property <bool> effect-clock;
    in property <string> effect-input;
    in property <[string]> effect-pads: ["Braid", "Shuffle", "Pitch Tide", "Mist", "Orbit", "Cascade", "Scatter", "Cutaway", "Steps", "Lattice", "Refraction", "Variation", "Record", "Play", "Overdub", "Stop"];
    in property <[string]> expressions: ["Activity", "Shape", "Filter", "Mix", "Repeats", "Space", "Loop level"];
    callback effect-command(string, int);
    in-out property <int> screen: 1;   // 0 home, 1 app, 2 mixer, 3 settings
    in-out property <bool> menu-open;
    in-out property <int> octave: 0;
    in property <int> base-note: 48;

    callback launch(string, int);
    callback show(int);
    callback close-app(int);
    callback control(int, float);
    callback page-selected(int);
    callback bank-selected(int);
    callback action(string);
    callback pad-down(int);
    callback pad-up(int);
    callback key-down(string);
    callback key-up(string);
    callback strip(int, float, bool, bool);
    callback master-level(float);
    callback all-off;
    callback home;

    function note-name(n: int) -> string {
        ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][Math.mod(n, 12)]
            + (Math.floor(n / 12) - 1);
    }

    fs := FocusScope {
        key-pressed(e) => { if (!e.repeat) { root.key-down(e.text); } accept }
        key-released(e) => { root.key-up(e.text); accept }

        VerticalLayout {
            // Header: corner menu on the left, focused app and status.
            Rectangle {
                height: 80px;
                background: Theme.bg;
                HorizontalLayout {
                    padding: 12px;
                    spacing: 16px;
                    Button { label: "ROVE"; width: 110px; active: menu-open; clicked => { menu-open = !menu-open; } }
                    Text {
                        text: screen == 0 ? "Home" : screen == 2 ? "Mixer" : screen == 3 ? "Settings"
                            : (app-open ? app-title : "No app open");
                        color: Theme.text; font-size: 28px; vertical-alignment: center;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Text { text: status; color: Theme.dim; font-size: 15px; vertical-alignment: center; }
                }
            }

            // Body
            Rectangle {
                vertical-stretch: 1;

                if screen == 0: ScrollView {
                    VerticalLayout {
                        padding: 16px;
                        spacing: 12px;
                        Text { text: "Installed apps (tap to open)"; color: Theme.dim; font-size: 16px; }
                        for row in Math.ceil(catalog.length / 4): HorizontalLayout {
                            spacing: 12px;
                            for col in 4: Rectangle {
                                property <int> i: row * 4 + col;
                                height: 96px;
                                horizontal-stretch: 1;
                                border-radius: Theme.radius;
                                background: i < catalog.length ? (t.pressed ? Theme.line : Theme.panel) : transparent;
                                border-width: i < catalog.length ? 1px : 0px;
                                border-color: Theme.line;
                                if i < catalog.length: VerticalLayout {
                                    padding: 14px;
                                    Text { text: catalog[i].title; color: Theme.text; font-size: 20px; overflow: elide; }
                                    Text { text: catalog[i].icon + "  ·  r" + catalog[i].release; color: Theme.dim; font-size: 14px; }
                                }
                                t := TouchArea {
                                    enabled: i < catalog.length;
                                    clicked => { root.launch(catalog[i].id, catalog[i].release); screen = 1; }
                                }
                            }
                        }
                    }
                }

                if screen == 1: HorizontalLayout {
                    padding: 16px;
                    spacing: 16px;
                    // Left: the app's pages and its encoder bank.
                    VerticalLayout {
                        horizontal-stretch: 3;
                        spacing: 12px;
                        if !app-open: Text { text: "Open an app from Home."; color: Theme.dim; font-size: 20px; }
                        if app-open: HorizontalLayout {
                            spacing: 8px;
                            height: 56px;
                            for p[i] in pages: Button { label: p; active: i == page; clicked => { root.page-selected(i); } }
                            Rectangle { horizontal-stretch: 1; }
                            if banks > 1: Button { label: "Bank " + (bank + 1) + "/" + banks; clicked => { root.bank-selected(Math.mod(bank + 1, banks)); } }
                        }
                        if app-open: GridLayout {
                            spacing: 12px;
                            Row {
                                for c[i] in [0, 1, 2, 3]: Rectangle {
                                    if i < controls.length: Encoder { item: controls[i]; changed(v) => { root.control(i, v); } }
                                }
                            }
                            Row {
                                for c[i] in [4, 5, 6, 7]: Rectangle {
                                    if i + 4 < controls.length: Encoder { item: controls[i + 4]; changed(v) => { root.control(i + 4, v); } }
                                }
                            }
                        }
                        if app-open && !effect-open && actions.length > 0: HorizontalLayout {
                            spacing: 8px;
                            height: 56px;
                            for a in actions: Button { label: a.title; clicked => { root.action(a.id); } }
                            Rectangle { horizontal-stretch: 1; }
                        }
                        if effect-open: VerticalLayout {
                            spacing: 6px;
                            HorizontalLayout {
                                spacing: 6px;
                                Button { label: "Tap"; clicked => { root.effect-command("tap", 0); } }
                                Button { label: "Hold"; clicked => { root.action("hold_on"); } }
                                Button { label: "Release"; clicked => { root.action("hold_off"); } }
                                Button { label: "Undo"; clicked => { root.action("loop_5"); } }
                                Button { label: "Erase"; clicked => { root.action("loop_6"); } }
                            }
                            HorizontalLayout {
                                spacing: 6px;
                                Button { label: "‹"; clicked => { root.effect-command("select", Math.mod(effect-slot + 15, 16)); } }
                                Button { label: "Slot " + (effect-slot + 1) + (effect-occupied ? " ●" : " ○"); clicked => { root.effect-command("recall", 0); } }
                                Button { label: "›"; clicked => { root.effect-command("select", Math.mod(effect-slot + 1, 16)); } }
                                Button { label: "Copy"; active: effect-copied; clicked => { root.effect-command("copy", 0); } }
                                Button { label: "Save"; clicked => { root.effect-command("save", 0); } }
                                Button { label: "Transfer"; clicked => { root.effect-command("transfer", 0); } }
                            }
                        }
                        Rectangle { vertical-stretch: 1; }
                    }
                    // Right: the 4x4 pads, lowest note bottom-left.
                    VerticalLayout {
                        horizontal-stretch: 2;
                        spacing: 10px;
                        if effect-open: Rectangle {
                            height: 66px;
                            border-radius: Theme.radius;
                            border-width: 1px;
                            border-color: #9d5bff;
                            background: #100914;
                            VerticalLayout {
                                padding: 8px;
                                Text { text: effect-pads[effect-scene] + "  /  " + (effect-variant + 1); color: #f158d1; font-size: 22px; }
                                Text { text: effect-status; color: #7fffd7; font-size: 16px; }
                            }
                        }
                        if effect-open: Button { label: "Send: " + effect-input; clicked => { root.effect-command("input", 0); } }
                        if effect-open: HorizontalLayout {
                            spacing: 4px;
                            Button { label: effect-clock ? "EXT" : "INT"; active: effect-clock; clicked => { root.effect-command("clock", effect-clock ? 0 : 1); } }
                            Button { label: "CH " + (effect-channel + 1); clicked => { root.effect-command("channel", Math.mod(effect-channel + 1, 16)); } }
                            Button { label: expressions[effect-expression]; clicked => { root.effect-command("expression", Math.mod(effect-expression + 1, 7)); } }
                        }
                        if !effect-open: HorizontalLayout {
                            spacing: 8px;
                            height: 56px;
                            Button { label: "Oct -"; clicked => { root.all-off(); octave = max(-3, octave - 1); } }
                            Text { text: "Octave " + octave; color: Theme.dim; font-size: 16px; vertical-alignment: center; horizontal-alignment: center; horizontal-stretch: 1; }
                            Button { label: "Oct +"; clicked => { root.all-off(); octave = min(3, octave + 1); } }
                        }
                        for row in 4: HorizontalLayout {
                            spacing: 10px;
                            vertical-stretch: 1;
                            for col in 4: Pad {
                                property <int> index: (3 - row) * 4 + col;
                                horizontal-stretch: 1;
                                label: effect-open ? effect-pads[index] : root.note-name(base-note + octave * 12 + index);
                                root-note: effect-open ? index == effect-scene : Math.mod(index, 12) == 0;
                                down => { root.pad-down(index); }
                                up => { root.pad-up(index); }
                            }
                        }
                    }
                }

                if screen == 2: VerticalLayout {
                    padding: 16px;
                    spacing: 12px;
                    if strips.length == 0: Text { text: "Nothing is running."; color: Theme.dim; font-size: 20px; }
                    for s in strips: Rectangle {
                        height: 84px;
                        border-radius: Theme.radius;
                        background: Theme.panel;
                        border-width: 1px;
                        border-color: s.focused ? Theme.accent : Theme.line;
                        HorizontalLayout {
                            padding: 12px;
                            spacing: 12px;
                            Text { text: s.title; color: Theme.text; font-size: 20px; width: 240px; vertical-alignment: center; overflow: elide; }
                            Rectangle {
                                horizontal-stretch: 1;
                                border-radius: 6px;
                                background: Theme.line;
                                Rectangle { x: 0; width: parent.width * clamp(s.level / 1.5, 0, 1); border-radius: 6px; background: s.mute ? Theme.dim : Theme.accent; }
                                Rectangle { x: 0; y: parent.height - 6px; height: 6px; width: parent.width * clamp(s.peak, 0, 1); background: Theme.warm; }
                                lt := TouchArea {
                                    moved => { if (self.pressed) { root.strip(s.id, clamp(self.mouse-x / self.width * 1.5, 0, 1.5), s.mute, s.solo); } }
                                    clicked => { root.strip(s.id, clamp(self.mouse-x / self.width * 1.5, 0, 1.5), s.mute, s.solo); }
                                }
                            }
                            Button { label: "M"; active: s.mute; clicked => { root.strip(s.id, s.level, !s.mute, s.solo); } }
                            Button { label: "S"; active: s.solo; clicked => { root.strip(s.id, s.level, s.mute, !s.solo); } }
                            Button { label: "Open"; clicked => { root.show(s.id); screen = 1; } }
                            Button { label: "Close"; clicked => { root.close-app(s.id); } }
                        }
                    }
                    Rectangle {
                        height: 64px;
                        border-radius: Theme.radius;
                        background: Theme.panel;
                        HorizontalLayout {
                            padding: 12px;
                            spacing: 12px;
                            Text { text: "Master"; color: Theme.text; font-size: 20px; width: 240px; vertical-alignment: center; }
                            Rectangle {
                                horizontal-stretch: 1;
                                border-radius: 6px;
                                background: Theme.line;
                                Rectangle { x: 0; width: parent.width * clamp(master / 1.5, 0, 1); border-radius: 6px; background: Theme.warm; }
                                mt := TouchArea {
                                    moved => { if (self.pressed) { root.master-level(clamp(self.mouse-x / self.width * 1.5, 0, 1.5)); } }
                                    clicked => { root.master-level(clamp(self.mouse-x / self.width * 1.5, 0, 1.5)); }
                                }
                            }
                        }
                    }
                    Rectangle { vertical-stretch: 1; }
                }

                if screen == 3: VerticalLayout {
                    padding: 16px;
                    spacing: 12px;
                    Text { text: "Engine: 48 kHz, 128-frame blocks."; color: Theme.text; font-size: 20px; }
                    Text { text: status; color: Theme.dim; font-size: 16px; wrap: word-wrap; }
                    Text { text: "Keyboard: A W S E D F T G Y H U J K play notes, Z and X change octave."; color: Theme.dim; font-size: 16px; wrap: word-wrap; }
                    Rectangle { vertical-stretch: 1; }
                }

                // Corner menu replaces the old bottom soft-key bar.
                if menu-open: Rectangle {
                    x: 12px;
                    y: 0;
                    width: 260px;
                    height: menu.preferred-height;
                    border-radius: Theme.radius;
                    background: Theme.panel;
                    border-width: 1px;
                    border-color: Theme.accent;
                    menu := VerticalLayout {
                        padding: 10px;
                        spacing: 8px;
                        Button { label: "Home"; active: screen == 0; clicked => { screen = 0; menu-open = false; root.home(); } }
                        Button { label: app-open ? app-title : "App"; active: screen == 1; clicked => { screen = 1; menu-open = false; } }
                        Button { label: "Mixer"; active: screen == 2; clicked => { screen = 2; menu-open = false; } }
                        Button { label: "Settings"; active: screen == 3; clicked => { screen = 3; menu-open = false; } }
                        Button { label: "All notes off"; clicked => { root.all-off(); menu-open = false; } }
                    }
                }
            }
        }
    }
    init => { fs.focus(); }
}
}
