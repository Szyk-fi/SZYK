//! The Slint shell. Presentation only: every action becomes a `Command` for
//! the render worker, and the screen is redrawn from published snapshots.
slint::slint! {
import { ScrollView } from "std-widgets.slint";

export struct TileItem { id: string, release: int, title: string, icon: string, kind: string }
export struct ControlItem { label: string, value: string, normalized: float }
export struct InsertItem { id: int, title: string }
export struct SlotItem { title: string, macros: [ControlItem], inserts: [InsertItem], level: float, mute: bool, linked: bool, selected: bool, peak: float }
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
    in property <bool> small;
    callback clicked;
    min-height: small ? 36px : 56px;
    min-width: small ? 44px : 72px;
    border-radius: Theme.radius;
    background: active ? Theme.accent : (ta.pressed ? Theme.line : Theme.panel);
    border-width: 1px;
    border-color: Theme.line;
    Text {
        text: label;
        color: active ? Theme.bg : Theme.text;
        font-size: small ? 14px : 18px;
        overflow: elide;
        horizontal-alignment: center;
        vertical-alignment: center;
    }
    ta := TouchArea { clicked => { root.clicked(); } }
}

// One encoder slot. Drag up/right to raise, down/left to lower; the hardware
// encoders will drive the same slot index.
component Encoder inherits Rectangle {
    in property <ControlItem> item;
    in property <bool> compact;
    callback changed(float);
    property <float> start;
    min-height: compact ? 64px : 120px;
    border-radius: Theme.radius;
    background: Theme.panel;
    border-width: 1px;
    border-color: ta.pressed ? Theme.accent : Theme.line;
    VerticalLayout {
        padding: compact ? 8px : 12px;
        spacing: compact ? 3px : 6px;
        Text { text: item.label; color: Theme.dim; font-size: compact ? 13px : 16px; overflow: elide; }
        Text { text: item.value; color: Theme.text; font-size: compact ? 17px : 26px; overflow: elide; }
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

// One Rack slot: tap the name to open the full app, the dot to play it from
// the pads without opening, and the knobs for its four macros.
component SlotRow inherits Rectangle {
    in property <SlotItem> item;
    callback select;
    callback open;
    callback macro(int, float);
    callback mix(float, bool);
    callback link(bool);
    callback swap;
    callback add-fx;
    callback open-fx(int);
    callback remove-fx(int);
    callback remove;
    height: 92px;
    border-radius: Theme.radius;
    background: Theme.panel;
    border-width: item.selected ? 2px : 1px;
    border-color: item.selected ? Theme.accent : (item.linked ? Theme.warm : Theme.line);
    HorizontalLayout {
        padding: 8px;
        spacing: 8px;
        Rectangle {
            width: 40px;
            height: 40px;
            y: (parent.height - 40px) / 2;
            border-radius: 20px;
            background: item.selected ? Theme.accent : (item.linked ? Theme.warm : Theme.line);
            TouchArea { clicked => { root.select(); } }
        }
        Rectangle {
            width: 190px;
            border-radius: Theme.radius;
            background: head.pressed ? Theme.line : transparent;
            VerticalLayout {
                padding: 6px;
                alignment: center;
                Text { text: item.title; color: Theme.text; font-size: 20px; overflow: elide; }
                Text { text: "Open ›"; color: Theme.dim; font-size: 13px; }
            }
            head := TouchArea { clicked => { root.open(); } }
        }
        for m[n] in item.macros: Encoder {
            compact: true;
            horizontal-stretch: 1;
            item: m;
            changed(v) => { root.macro(n, v); }
        }
        VerticalLayout {
            width: 170px;
            spacing: 4px;
            for fx[n] in item.inserts: HorizontalLayout {
                spacing: 4px;
                Button { small: true; label: fx.title; horizontal-stretch: 1; clicked => { root.open-fx(fx.id); } }
                Button { small: true; label: "×"; width: 44px; clicked => { root.remove-fx(n); } }
            }
            if item.inserts.length < 2: Button { small: true; label: "+ FX"; clicked => { root.add-fx(); } }
        }
        Rectangle {
            width: 130px;
            border-radius: 6px;
            background: Theme.line;
            Rectangle { x: 0; width: parent.width * clamp(item.level / 1.5, 0, 1); border-radius: 6px;
                        background: item.mute ? Theme.dim : rgb(30, 110, 116); }
            Rectangle { x: 0; y: parent.height - 6px; height: 6px; width: parent.width * clamp(item.peak, 0, 1); background: Theme.warm; }
            Text { text: "Level"; color: Theme.text; font-size: 13px; x: 8px; y: 6px; }
            lt := TouchArea {
                moved => { if (self.pressed) { root.mix(clamp(self.mouse-x / self.width * 1.5, 0, 1.5), item.mute); } }
                clicked => { root.mix(clamp(self.mouse-x / self.width * 1.5, 0, 1.5), item.mute); }
            }
        }
        GridLayout {
            width: 150px;
            spacing: 4px;
            Row {
                Button { small: true; label: "Mute"; active: item.mute; clicked => { root.mix(item.level, !item.mute); } }
                Button { small: true; label: "Link"; active: item.linked; clicked => { root.link(!item.linked); } }
            }
            Row {
                Button { small: true; label: "Engine"; clicked => { root.swap(); } }
                Button { small: true; label: "Remove"; clicked => { root.remove(); } }
            }
        }
    }
}

export component ShellWindow inherits Window {
    title: "ROVE Next";
    preferred-width: 1280px;
    preferred-height: 720px;
    background: Theme.bg;

    in property <[TileItem]> synths;
    in property <[TileItem]> effects;
    in property <[SlotItem]> slots;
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
    in-out property <int> screen: 0;   // 0 rack, 1 app, 3 settings
    // 0 closed, 1 add a slot, 2 change a slot's engine, 3 add an effect.
    in-out property <int> picker-mode;
    in-out property <int> picker-slot;
    in-out property <bool> menu-open;
    in-out property <int> octave: 0;
    in property <int> base-note: 48;

    callback add-slot(string, int);
    callback select-slot(int);
    callback remove-slot(int);
    callback swap(int, string, int);
    callback add-insert(int, string, int);
    callback remove-insert(int, int);
    callback slot-macro(int, int, float);
    callback slot-mix(int, float, bool);
    callback link(int, bool);
    callback show(int);
    callback control(int, float);
    callback page-selected(int);
    callback bank-selected(int);
    callback action(string);
    callback pad-down(int);
    callback pad-up(int);
    callback key-down(string);
    callback key-up(string);
    callback master-level(float);
    callback all-off;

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
                    if screen != 0: Button { label: "‹ Rack"; width: 120px; clicked => { screen = 0; } }
                    Text {
                        text: screen == 0 ? "Rack" : screen == 3 ? "Settings"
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

                if screen == 0: VerticalLayout {
                    padding: 16px;
                    spacing: 10px;
                    ScrollView {
                        vertical-stretch: 1;
                        VerticalLayout {
                            spacing: 10px;
                            if slots.length == 0: Text { text: "The Rack is empty. Add a sound to start."; color: Theme.dim; font-size: 20px; }
                            for s[i] in slots: SlotRow {
                                item: s;
                                select => { root.select-slot(i); }
                                open => { root.select-slot(i); screen = 1; }
                                macro(n, v) => { root.slot-macro(i, n, v); }
                                mix(level, mute) => { root.slot-mix(i, level, mute); }
                                link(on) => { root.link(i, on); }
                                swap => { picker-slot = i; picker-mode = 2; }
                                add-fx => { picker-slot = i; picker-mode = 3; }
                                open-fx(id) => { root.show(id); screen = 1; }
                                remove-fx(n) => { root.remove-insert(i, n); }
                                remove => { root.remove-slot(i); }
                            }
                            if slots.length < 8: Button { height: 64px; label: "+ Add sound"; clicked => { picker-mode = 1; } }
                            Rectangle { vertical-stretch: 1; }
                        }
                    }
                    Rectangle {
                        height: 56px;
                        border-radius: Theme.radius;
                        background: Theme.panel;
                        HorizontalLayout {
                            padding: 10px;
                            spacing: 12px;
                            Text { text: "Master"; color: Theme.text; font-size: 18px; width: 240px; vertical-alignment: center; }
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
                }

                if screen == 1: HorizontalLayout {
                    padding: 16px;
                    spacing: 16px;
                    // Left: the app's pages and its encoder bank.
                    VerticalLayout {
                        horizontal-stretch: 3;
                        spacing: 12px;
                        if !app-open: Text { text: "Add a sound on the Rack."; color: Theme.dim; font-size: 20px; }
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
                        if app-open && actions.length > 0: HorizontalLayout {
                            spacing: 8px;
                            height: 56px;
                            for a in actions: Button { label: a.title; clicked => { root.action(a.id); } }
                            Rectangle { horizontal-stretch: 1; }
                        }
                        Rectangle { vertical-stretch: 1; }
                    }
                    // Right: the 4x4 pads, lowest note bottom-left.
                    VerticalLayout {
                        horizontal-stretch: 2;
                        spacing: 10px;
                        HorizontalLayout {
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
                                label: root.note-name(base-note + octave * 12 + index);
                                root-note: Math.mod(index, 12) == 0;
                                down => { root.pad-down(index); }
                                up => { root.pad-up(index); }
                            }
                        }
                    }
                }

                if screen == 3: VerticalLayout {
                    padding: 16px;
                    spacing: 12px;
                    Text { text: "Engine: 48 kHz, 128-frame blocks."; color: Theme.text; font-size: 20px; }
                    Text { text: status; color: Theme.dim; font-size: 16px; wrap: word-wrap; }
                    Text { text: "Keyboard: A W S E D F T G Y H U J K play notes, Z and X change octave."; color: Theme.dim; font-size: 16px; wrap: word-wrap; }
                    Rectangle { vertical-stretch: 1; }
                }

                // Picker: sounds for a new slot or a new engine, effects for inserts.
                if picker-mode != 0: Rectangle {
                    background: Theme.bg;
                    property <[TileItem]> choices: picker-mode == 3 ? effects : synths;
                    VerticalLayout {
                        padding: 16px;
                        spacing: 12px;
                        HorizontalLayout {
                            height: 56px;
                            spacing: 12px;
                            Text {
                                text: picker-mode == 1 ? "Add a sound" : picker-mode == 2 ? "Choose an engine" : "Add an effect";
                                color: Theme.text; font-size: 24px; vertical-alignment: center;
                            }
                            Rectangle { horizontal-stretch: 1; }
                            Button { label: "Cancel"; width: 120px; clicked => { picker-mode = 0; } }
                        }
                        ScrollView {
                            vertical-stretch: 1;
                            VerticalLayout {
                                spacing: 10px;
                                for row in Math.ceil(choices.length / 4): HorizontalLayout {
                                    spacing: 10px;
                                    for col in 4: Rectangle {
                                        property <int> i: row * 4 + col;
                                        height: 72px;
                                        horizontal-stretch: 1;
                                        border-radius: Theme.radius;
                                        background: i < choices.length ? (t.pressed ? Theme.line : Theme.panel) : transparent;
                                        border-width: i < choices.length ? 1px : 0px;
                                        border-color: Theme.line;
                                        if i < choices.length: Text {
                                            x: 14px;
                                            width: parent.width - 28px;
                                            text: choices[i].title; color: Theme.text; font-size: 18px;
                                            vertical-alignment: center; overflow: elide;
                                        }
                                        t := TouchArea {
                                            enabled: i < choices.length;
                                            clicked => {
                                                if (picker-mode == 1) { root.add-slot(choices[i].id, choices[i].release); }
                                                if (picker-mode == 2) { root.swap(picker-slot, choices[i].id, choices[i].release); }
                                                if (picker-mode == 3) { root.add-insert(picker-slot, choices[i].id, choices[i].release); }
                                                picker-mode = 0;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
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
                        Button { label: "Rack"; active: screen == 0; clicked => { screen = 0; menu-open = false; } }
                        Button { label: app-open ? app-title : "App"; active: screen == 1; clicked => { screen = 1; menu-open = false; } }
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
