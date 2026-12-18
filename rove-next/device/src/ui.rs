//! The Slint shell. Presentation only: every action becomes a `Command` for
//! the render worker, and the screen is redrawn from published snapshots.
slint::slint! {
import { ScrollView } from "std-widgets.slint";

export struct TileItem { id: string, release: int, title: string, icon: string, kind: string, category: string, about: string }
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
    out property <color> hover: rgb(26, 30, 36);
    out property <color> chosen: rgb(10, 52, 56);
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
    background: active ? Theme.accent : (ta.pressed ? Theme.line : (ta.has-hover ? Theme.hover : Theme.panel));
    border-width: 1px;
    border-color: ta.has-hover && !active ? Theme.accent : Theme.line;
    Text {
        text: label;
        color: active ? Theme.bg : Theme.text;
        font-size: small ? 14px : 18px;
        overflow: elide;
        horizontal-alignment: center;
        vertical-alignment: center;
    }
    ta := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// One row of a list: the whole row is the target, and it lights up under
// the pointer or the keyboard cursor so it reads as something to pick.
component ListRow inherits Rectangle {
    in property <string> title;
    in property <string> about;
    in property <string> detail;
    in property <string> hint;
    in property <bool> current;
    callback clicked;
    height: 72px;
    border-radius: Theme.radius;
    background: t.pressed ? Theme.line : (current ? Theme.chosen : (t.has-hover ? Theme.hover : Theme.panel));
    border-width: current || t.has-hover ? 2px : 1px;
    border-color: current || t.has-hover ? Theme.accent : Theme.line;
    HorizontalLayout {
        padding-left: 18px;
        padding-right: 18px;
        spacing: 12px;
        VerticalLayout {
            horizontal-stretch: 1;
            alignment: center;
            spacing: 2px;
            Text { text: title; color: Theme.text; font-size: 20px; overflow: elide; }
            if about != "": Text { text: about; color: Theme.dim; font-size: 14px; overflow: elide; }
        }
        Text { text: detail; color: Theme.dim; font-size: 14px; vertical-alignment: center; }
        Text { text: hint; color: current || t.has-hover ? Theme.accent : Theme.dim; font-size: 16px; vertical-alignment: center; width: 70px; horizontal-alignment: right; }
    }
    t := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// One encoder slot. With a mouse or a finger it is a slider: press anywhere
// on it to jump there, drag to follow, scroll to nudge. The hardware
// encoders will drive the same slot index.
component Encoder inherits Rectangle {
    in property <ControlItem> item;
    in property <bool> compact;
    callback changed(float);
    min-height: compact ? 64px : 120px;
    border-radius: Theme.radius;
    background: ta.has-hover ? Theme.hover : Theme.panel;
    border-width: ta.pressed || ta.has-hover ? 2px : 1px;
    border-color: ta.pressed || ta.has-hover ? Theme.accent : Theme.line;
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
        mouse-cursor: ew-resize;
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { changed(clamp(self.mouse-x / self.width, 0, 1)); }
        }
        moved => {
            if (self.pressed) { changed(clamp(self.mouse-x / self.width, 0, 1)); }
        }
        scroll-event(e) => {
            changed(clamp(item.normalized + (e.delta-y - e.delta-x) / 1000px, 0, 1));
            accept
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
    background: item.selected ? Theme.chosen : (row.has-hover ? Theme.hover : Theme.panel);
    border-width: item.selected || row.has-hover ? 2px : 1px;
    border-color: item.selected || row.has-hover ? Theme.accent : (item.linked ? Theme.warm : Theme.line);
    // Under everything else: a tap anywhere that is not a control selects.
    row := TouchArea { mouse-cursor: pointer; clicked => { root.select(); } }
    HorizontalLayout {
        padding: 8px;
        spacing: 8px;
        Rectangle {
            width: 40px;
            height: 40px;
            y: (parent.height - 40px) / 2;
            border-radius: 20px;
            background: item.selected ? Theme.accent : (item.linked ? Theme.warm : Theme.line);
        }
        VerticalLayout {
            width: 190px;
            spacing: 4px;
            alignment: center;
            Text { text: item.title; color: Theme.text; font-size: 20px; overflow: elide; }
            Button { small: true; label: "Open ›"; width: 96px; clicked => { root.open(); } }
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
                mouse-cursor: ew-resize;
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
    title: "Device";
    preferred-width: 1280px;
    preferred-height: 720px;
    background: Theme.bg;

    // The picker's current list and its groups, filled by Rust from the
    // catalog whenever the picker opens or its group changes.
    in property <[TileItem]> choices;
    in property <[string]> categories;
    in-out property <int> picker-category;
    in-out property <int> picker-index;
    in-out property <int> rack-index;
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

    callback filter();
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
    callback key-down(string);
    callback key-up(string);
    callback master-level(float);
    callback all-off;

    function open-picker(mode: int, slot: int) {
        picker-slot = slot;
        picker-mode = mode;
        picker-category = 0;
        picker-index = 0;
        root.filter();
    }
    function show-group(n: int) {
        picker-category = clamp(n, 0, categories.length - 1);
        picker-index = 0;
        root.filter();
    }
    function pick(i: int) {
        if (i < 0 || i >= choices.length) { return; }
        if (picker-mode == 1) { root.add-slot(choices[i].id, choices[i].release); rack-index = slots.length; }
        if (picker-mode == 2) { root.swap(picker-slot, choices[i].id, choices[i].release); }
        if (picker-mode == 3) { root.add-insert(picker-slot, choices[i].id, choices[i].release); }
        picker-mode = 0;
    }
    function select(i: int) {
        if (slots.length == 0) { return; }
        rack-index = clamp(i, 0, slots.length - 1);
        root.select-slot(rack-index);
    }

    fs := FocusScope {
        // Arrows and Return move around lists; Escape steps back. Letters
        // stay on the note keys.
        key-pressed(e) => {
            if (picker-mode != 0) {
                if (e.text == Key.UpArrow) { picker-index = max(0, picker-index - 1); return accept; }
                if (e.text == Key.DownArrow) { picker-index = min(choices.length - 1, picker-index + 1); return accept; }
                if (e.text == Key.LeftArrow) { show-group(picker-category - 1); return accept; }
                if (e.text == Key.RightArrow) { show-group(picker-category + 1); return accept; }
                if (e.text == Key.Return) { pick(picker-index); return accept; }
                if (e.text == Key.Escape) { picker-mode = 0; return accept; }
            } else if (screen == 0) {
                if (e.text == Key.UpArrow) { select(rack-index - 1); return accept; }
                if (e.text == Key.DownArrow) { select(rack-index + 1); return accept; }
                if (e.text == Key.Return && slots.length > 0) { screen = 1; return accept; }
            } else if (e.text == Key.Escape) {
                screen = 0;
                return accept;
            }
            if (!e.repeat) { root.key-down(e.text); }
            accept
        }
        key-released(e) => { root.key-up(e.text); accept }

        VerticalLayout {
            // Header: corner menu on the left, focused app and status.
            Rectangle {
                height: 80px;
                background: Theme.bg;
                HorizontalLayout {
                    padding: 12px;
                    spacing: 16px;
                    Button { label: "Menu"; width: 110px; active: menu-open; clicked => { menu-open = !menu-open; } }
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
                                select => { select(i); }
                                open => { select(i); screen = 1; }
                                macro(n, v) => { root.slot-macro(i, n, v); }
                                mix(level, mute) => { root.slot-mix(i, level, mute); }
                                link(on) => { root.link(i, on); }
                                swap => { open-picker(2, i); }
                                add-fx => { open-picker(3, i); }
                                open-fx(id) => { root.show(id); screen = 1; }
                                remove-fx(n) => { root.remove-insert(i, n); }
                                remove => { root.remove-slot(i); }
                            }
                            if slots.length < 8: Button { height: 64px; label: "+ Add sound"; clicked => { open-picker(1, 0); } }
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
                        horizontal-stretch: 1;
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
                    // The device has hardware pads; the keyboard and MIDI stand in here.
                    VerticalLayout {
                        width: 220px;
                        spacing: 10px;
                        HorizontalLayout {
                            spacing: 8px;
                            height: 56px;
                            Button { label: "Oct -"; clicked => { root.all-off(); octave = max(-3, octave - 1); } }
                            Button { label: "Oct +"; clicked => { root.all-off(); octave = min(3, octave + 1); } }
                        }
                        Text { text: "Octave " + octave + " · keys A–K, Z/X"; color: Theme.dim; font-size: 14px; horizontal-alignment: center; }
                        Rectangle { vertical-stretch: 1; }
                    }
                }

                // Picker: groups on the left, one row per sound or effect on
                // the right. Tap a row (or arrows + Return) to add it.
                if picker-mode != 0: Rectangle {
                    background: Theme.bg;
                    TouchArea { }
                    VerticalLayout {
                        padding: 16px;
                        spacing: 12px;
                        HorizontalLayout {
                            height: 56px;
                            spacing: 12px;
                            Text {
                                text: picker-mode == 1 ? "Add a sound" : picker-mode == 2 ? "Change the sound" : "Add an effect";
                                color: Theme.text; font-size: 24px; vertical-alignment: center;
                            }
                            Rectangle { horizontal-stretch: 1; }
                            Text { text: "↑↓ choose · ←→ group · Return adds"; color: Theme.dim; font-size: 14px; vertical-alignment: center; }
                            Button { label: "Cancel"; width: 120px; clicked => { picker-mode = 0; } }
                        }
                        HorizontalLayout {
                            vertical-stretch: 1;
                            spacing: 16px;
                            ScrollView {
                                width: 260px;
                                VerticalLayout {
                                    spacing: 6px;
                                    for c[n] in categories: Button { label: c; active: n == picker-category; clicked => { show-group(n); } }
                                    Rectangle { vertical-stretch: 1; }
                                }
                            }
                            ScrollView {
                                horizontal-stretch: 1;
                                VerticalLayout {
                                    spacing: 6px;
                                    if choices.length == 0: Text { text: "Nothing in this group yet."; color: Theme.dim; font-size: 18px; }
                                    for c[i] in choices: ListRow {
                                        title: c.title;
                                        about: c.about;
                                        detail: picker-category == 0 ? c.category : "";
                                        hint: "Add ›";
                                        current: i == picker-index;
                                        clicked => { pick(i); }
                                    }
                                    Rectangle { vertical-stretch: 1; }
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
