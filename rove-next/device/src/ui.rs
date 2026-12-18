//! The Slint shell. Presentation only: every action becomes a `Command` for
//! the render worker, and the screen is redrawn from published snapshots.
//!
//! Screens: Home (the shelf: saved sets and every installed app), Set (the
//! open set, drawn either as a patch space of modules and cables or as
//! chains), and App (one app's full controls).
slint::slint! {
import { ScrollView } from "std-widgets.slint";

export struct TileItem { id: string, release: int, title: string, icon: string, kind: string, category: string, about: string }
export struct ControlItem { label: string, value: string, normalized: float }
export struct ActionItem { id: string, title: string }
export struct ModuleItem { id: int, title: string, kind: string, about: string, x: length, y: length, pads: bool, level: float, mute: bool, selected: bool, peak: float, macros: [ControlItem], audio-in: bool }
export struct CableItem { from: int, to: int, kind: string, control: string, label: string, depth: float, path: string, other: string, outgoing: bool }
export struct TargetItem { key: string, label: string }
export struct CardItem { id: int, title: string, kind: string, selected: bool }
export struct ChainItem { cards: [CardItem], tail: int }

global Theme {
    out property <color> bg: #0b0c0e;
    out property <color> panel: #121418;
    out property <color> raised: rgb(22, 25, 30);
    out property <color> line: #262a31;
    out property <color> text: #eceef1;
    out property <color> dim: #a3abb7;
    out property <color> accent: #ff7a2f;
    out property <color> cool: #6f8fb0;
    out property <color> sand: #c9b28f;
    out property <color> hover: #1b1f25;
    out property <length> radius: 12px;
    public pure function kind-color(kind: string) -> color {
        return kind == "modulator" ? accent : kind == "effect" ? cool : text;
    }
}

component Button inherits Rectangle {
    in property <string> label;
    in property <bool> active;
    in property <bool> small;
    in property <bool> primary;
    callback clicked;
    min-height: small ? 36px : 44px;
    min-width: small ? 40px : 64px;
    border-radius: small ? 8px : 10px;
    background: active || primary ? (primary ? Theme.accent : Theme.text) : (ta.pressed ? Theme.line : (ta.has-hover ? Theme.hover : Theme.panel));
    border-width: 1px;
    border-color: ta.has-hover && !active && !primary ? Theme.accent : Theme.line;
    HorizontalLayout {
        padding-left: small ? 10px : 14px;
        padding-right: self.padding-left;
        Text {
            text: label;
            color: active || primary ? Theme.bg : Theme.text;
            font-size: small ? 13px : 15px;
            font-weight: primary ? 600 : 400;
            overflow: elide;
            horizontal-alignment: center;
            vertical-alignment: center;
        }
    }
    ta := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// A control as a slider: press anywhere to jump, drag to follow, scroll to
// nudge. The hardware encoders drive the same index.
component Encoder inherits Rectangle {
    in property <ControlItem> item;
    in property <bool> compact;
    in property <color> tint: Theme.accent;
    callback changed(float);
    min-height: compact ? 58px : 112px;
    border-radius: Theme.radius;
    background: ta.has-hover ? Theme.hover : Theme.panel;
    border-width: ta.pressed || ta.has-hover ? 2px : 1px;
    border-color: ta.pressed || ta.has-hover ? tint : Theme.line;
    VerticalLayout {
        padding: compact ? 8px : 12px;
        spacing: compact ? 3px : 6px;
        Text { text: item.label; color: Theme.dim; font-size: compact ? 12px : 15px; overflow: elide; }
        Text { text: item.value; color: Theme.text; font-size: compact ? 15px : 24px; overflow: elide; }
        Rectangle {
            height: 6px;
            border-radius: 3px;
            background: Theme.line;
            Rectangle { x: 0; width: parent.width * clamp(item.normalized, 0, 1); border-radius: 3px; background: tint; }
        }
    }
    ta := TouchArea {
        mouse-cursor: ew-resize;
        pointer-event(e) => { if (e.kind == PointerEventKind.down) { changed(clamp(self.mouse-x / self.width, 0, 1)); } }
        moved => { if (self.pressed) { changed(clamp(self.mouse-x / self.width, 0, 1)); } }
        scroll-event(e) => { changed(clamp(item.normalized + (e.delta-y - e.delta-x) / 1000px, 0, 1)); accept }
    }
}

component Fader inherits Rectangle {
    in property <float> value;
    in property <float> max: 1.5;
    in property <string> label;
    in property <color> tint: Theme.text;
    callback changed(float);
    height: 36px;
    border-radius: 8px;
    background: Theme.line;
    Rectangle { x: 0; width: parent.width * clamp(value / max, 0, 1); border-radius: 8px; background: tint.with-alpha(0.35); }
    Text { x: 10px; text: label; color: Theme.text; font-size: 13px; vertical-alignment: center; height: parent.height; }
    TouchArea {
        mouse-cursor: ew-resize;
        pointer-event(e) => { if (e.kind == PointerEventKind.down) { changed(clamp(self.mouse-x / self.width * max, 0, max)); } }
        moved => { if (self.pressed) { changed(clamp(self.mouse-x / self.width * max, 0, max)); } }
    }
}

// One row of a list; the whole row is the target.
component ListRow inherits Rectangle {
    in property <string> title;
    in property <string> about;
    in property <string> detail;
    in property <string> hint;
    in property <bool> current;
    callback clicked;
    height: 68px;
    border-radius: Theme.radius;
    background: t.pressed ? Theme.line : (current ? Theme.raised : (t.has-hover ? Theme.hover : Theme.panel));
    border-width: current || t.has-hover ? 2px : 1px;
    border-color: current || t.has-hover ? Theme.accent : Theme.line;
    HorizontalLayout {
        padding-left: 16px;
        padding-right: 16px;
        spacing: 12px;
        VerticalLayout {
            horizontal-stretch: 1;
            alignment: center;
            spacing: 2px;
            Text { text: title; color: Theme.text; font-size: 18px; overflow: elide; }
            if about != "": Text { text: about; color: Theme.dim; font-size: 13px; overflow: elide; }
        }
        Text { text: detail; color: Theme.dim; font-size: 13px; vertical-alignment: center; }
        Text { text: hint; color: current || t.has-hover ? Theme.accent : Theme.dim; font-size: 15px; vertical-alignment: center; }
    }
    t := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// An app on the shelf: tap to open it, + to add it to the set and stay.
component AppTile inherits Rectangle {
    in property <TileItem> item;
    callback open;
    callback add;
    height: 92px;
    border-radius: Theme.radius;
    background: t.pressed ? Theme.line : (t.has-hover ? Theme.hover : Theme.panel);
    border-width: t.has-hover ? 2px : 1px;
    border-color: t.has-hover ? Theme.accent : Theme.line;
    t := TouchArea { mouse-cursor: pointer; clicked => { root.open(); } }
    HorizontalLayout {
        padding: 12px;
        spacing: 12px;
        Rectangle {
            width: 44px;
            height: 44px;
            y: (parent.height - 44px) / 2 - 12px;
            border-radius: 10px;
            background: Theme.kind-color(item.kind == "synth" ? "sound" : item.kind);
            Text { text: item.icon; color: Theme.bg; font-size: 16px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
        }
        VerticalLayout {
            horizontal-stretch: 1;
            spacing: 2px;
            alignment: center;
            Text { text: item.title; color: Theme.text; font-size: 16px; font-weight: 600; overflow: elide; }
            Text { text: item.category; color: Theme.dim; font-size: 12px; overflow: elide; }
            Text { text: item.about; color: Theme.dim; font-size: 12px; overflow: elide; }
        }
        Button { small: true; label: "+"; width: 40px; y: (parent.height - 36px) / 2 - 12px; height: 36px; clicked => { root.add(); } }
    }
}

// A module on the patch space. Drag to move, tap to select (or to finish a
// cable), tap the port on the right to start a cable from it.
component Module inherits Rectangle {
    in property <ModuleItem> item;
    in property <bool> linking;
    in property <bool> link-source;
    callback tapped;
    callback moved-to(length, length);
    callback port;
    property <length> dx;
    property <length> dy;
    property <bool> dragging;
    x: item.x + dx;
    y: item.y + dy;
    width: 220px;
    height: 120px;
    border-radius: Theme.radius;
    background: item.selected ? Theme.raised : (body.has-hover ? Theme.hover : Theme.panel);
    border-width: item.selected || link-source || (linking && body.has-hover) ? 2px : 1px;
    border-color: link-source ? Theme.accent : (linking && body.has-hover ? Theme.cool : (item.selected ? Theme.accent : Theme.line));
    drop-shadow-blur: item.selected ? 18px : 0px;
    drop-shadow-color: Theme.accent.with-alpha(0.18);
    body := TouchArea {
        mouse-cursor: linking ? pointer : move;
        moved => {
            if (self.pressed && !linking) {
                dx = self.mouse-x - self.pressed-x;
                dy = self.mouse-y - self.pressed-y;
                dragging = dragging || abs(dx) > 4px || abs(dy) > 4px;
            }
        }
        pointer-event(e) => {
            if (e.kind == PointerEventKind.up) {
                if (dragging) { root.moved-to(item.x + dx, item.y + dy); } else { root.tapped(); }
                dragging = false;
                dx = 0; dy = 0;
            }
        }
    }
    VerticalLayout {
        padding: 12px;
        spacing: 4px;
        HorizontalLayout {
            spacing: 6px;
            Text { text: item.kind == "modulator" ? "MOD" : item.kind == "effect" ? "EFFECT" : "SOUND"; color: Theme.kind-color(item.kind); font-size: 10px; letter-spacing: 1.5px; vertical-alignment: center; }
            Rectangle { horizontal-stretch: 1; }
            if item.pads: Rectangle {
                width: 44px; height: 18px; border-radius: 9px; background: Theme.sand;
                Text { text: "PADS"; color: Theme.bg; font-size: 10px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
            }
        }
        Text { text: item.title; color: Theme.text; font-size: 18px; font-weight: 600; overflow: elide; }
        for c in item.macros: HorizontalLayout {
            spacing: 6px;
            height: 12px;
            Text { text: c.label; color: Theme.dim; font-size: 10px; width: 70px; overflow: elide; vertical-alignment: center; }
            Rectangle {
                horizontal-stretch: 1; height: 4px; y: 4px; border-radius: 2px; background: Theme.line;
                Rectangle { x: 0; width: parent.width * clamp(c.normalized, 0, 1); border-radius: 2px; background: Theme.kind-color(item.kind); }
            }
        }
        Rectangle { vertical-stretch: 1; }
    }
    // Peak meter along the bottom edge.
    Rectangle { x: 12px; y: parent.height - 5px; height: 3px; width: (parent.width - 24px) * clamp(item.peak, 0, 1); background: Theme.sand; }
    if item.audio-in: Rectangle { x: -7px; y: (parent.height - 14px) / 2; width: 14px; height: 14px; border-radius: 7px; background: Theme.bg; border-width: 2px; border-color: Theme.dim; }
    out := Rectangle {
        x: parent.width - 11px;
        y: (parent.height - 22px) / 2;
        width: 22px;
        height: 22px;
        border-radius: 11px;
        background: link-source ? Theme.accent : (pt.has-hover ? Theme.kind-color(item.kind) : Theme.bg);
        border-width: 2px;
        border-color: Theme.kind-color(item.kind);
        pt := TouchArea { mouse-cursor: crosshair; clicked => { root.port(); } }
    }
}

component ChainCard inherits Rectangle {
    in property <CardItem> item;
    callback clicked;
    width: 200px;
    height: 84px;
    border-radius: Theme.radius;
    background: item.selected ? Theme.raised : (t.has-hover ? Theme.hover : Theme.panel);
    border-width: item.selected || t.has-hover ? 2px : 1px;
    border-color: item.selected || t.has-hover ? Theme.accent : Theme.line;
    VerticalLayout {
        padding: 12px;
        spacing: 4px;
        Text { text: item.kind == "modulator" ? "MOD" : item.kind == "effect" ? "EFFECT" : "SOUND"; color: Theme.kind-color(item.kind); font-size: 10px; letter-spacing: 1.5px; }
        Text { text: item.title; color: Theme.text; font-size: 17px; font-weight: 600; overflow: elide; }
    }
    t := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}


// A dark text field in the house look (the stock LineEdit is light).
component Field inherits Rectangle {
    in property <string> placeholder;
    in-out property <string> text <=> input.text;
    callback edited(string);
    callback accepted(string);
    public function focus-input() { input.focus(); }
    height: 40px;
    border-radius: 10px;
    background: Theme.raised;
    border-width: 1px;
    border-color: input.has-focus ? Theme.accent : Theme.line;
    Text {
        x: 14px;
        visible: input.text == "";
        text: placeholder;
        color: Theme.dim;
        font-size: 14px;
        vertical-alignment: center;
        height: parent.height;
    }
    input := TextInput {
        x: 14px;
        width: parent.width - 28px;
        height: parent.height;
        color: Theme.text;
        font-size: 14px;
        vertical-alignment: center;
        single-line: true;
        edited => { root.edited(self.text); }
        accepted => { root.accepted(self.text); }
    }
}

export component ShellWindow inherits Window {
    title: "ROVE";
    preferred-width: 1280px;
    preferred-height: 760px;
    background: Theme.bg;

    // Shelf
    in property <[TileItem]> apps;
    in property <int> app-count;
    in property <[string]> sets;
    in property <string> set-name;
    in-out property <int> shelf-kind;   // 0 all, 1 sounds, 2 effects, 3 modulators
    in-out property <string> search;
    // Set
    in property <[ModuleItem]> modules;
    in property <[CableItem]> cables;
    in property <[ChainItem]> chains;
    in property <[ModuleItem]> modulators;
    in property <ModuleItem> sel;
    in property <bool> has-sel;
    in property <[CableItem]> sel-cables;
    in property <[TargetItem]> targets;
    in-out property <int> view-mode;    // 0 patch, 1 chains
    in-out property <int> link-from: -1;
    in-out property <string> link-from-kind;
    in-out property <int> target-to: -1;
    // Picker: 0 closed, 1 add to set, 2 add an effect after picker-after.
    in property <[TileItem]> choices;
    in property <[string]> categories;
    in-out property <int> picker-mode;
    in-out property <int> picker-after;
    in-out property <int> picker-category;
    in-out property <bool> saving;
    // App
    in property <bool> app-open;
    in property <string> app-title;
    in property <[string]> pages;
    in property <int> page;
    in property <int> bank;
    in property <int> banks: 1;
    in property <[ControlItem]> controls;
    in property <[ActionItem]> actions;
    in property <string> status;
    in-out property <int> screen: 0;   // 0 home, 1 set, 2 app
    in-out property <int> octave: 0;
    in property <int> base-note: 48;

    callback filter();
    callback refresh-picker();
    callback load-targets(int);
    callback add(string, int);
    callback add-after(string, int, int);
    callback select(int);
    callback remove(int);
    callback move(int, length, length);
    callback link(int, int, string);
    callback unlink-audio(int, int);
    callback unlink-mod(int, string);
    callback depth(int, string, float);
    callback pads(int, bool);
    callback mix(int, float, bool);
    callback macro(int, int, float);
    callback save-set(string);
    callback load-set(string);
    callback new-set();
    callback control(int, float);
    callback page-selected(int);
    callback bank-selected(int);
    callback action(string);
    callback key-down(string);
    callback key-up(string);
    callback all-off;

    function open-picker(mode: int, after: int) {
        picker-mode = mode;
        picker-after = after;
        picker-category = 0;
        root.refresh-picker();
    }
    function pick(c: TileItem) {
        if (picker-mode == 1) { root.add(c.id, c.release); }
        if (picker-mode == 2) { root.add-after(c.id, c.release, picker-after); }
        picker-mode = 0;
        fs.focus();
    }
    function tap-module(m: ModuleItem) {
        if (link-from >= 0 && link-from != m.id) {
            if (link-from-kind == "modulator") {
                target-to = m.id;
                root.load-targets(m.id);
            } else {
                root.link(link-from, m.id, "");
                link-from = -1;
            }
        } else {
            link-from = -1;
            root.select(m.id);
        }
    }

    fs := FocusScope {
        key-pressed(e) => {
            if (e.text == Key.Escape) {
                if (target-to >= 0) { target-to = -1; link-from = -1; }
                else if (picker-mode != 0) { picker-mode = 0; }
                else if (saving) { saving = false; }
                else if (link-from >= 0) { link-from = -1; }
                else if (screen == 2) { screen = 1; }
                else { screen = 0; }
                return accept;
            }
            if (!e.repeat) { root.key-down(e.text); }
            accept
        }
        key-released(e) => { root.key-up(e.text); accept }

        VerticalLayout {
            // Header
            Rectangle {
                height: 64px;
                Rectangle { y: parent.height - 1px; height: 1px; background: Theme.line; }
                HorizontalLayout {
                    padding-left: 18px;
                    padding-right: 18px;
                    spacing: 8px;
                    alignment: start;
                    Rectangle {
                        width: 92px;
                        Text { text: "ROVE"; color: Theme.text; font-size: 22px; font-weight: 700; letter-spacing: 3px; vertical-alignment: center; height: parent.height; }
                        TouchArea { mouse-cursor: pointer; clicked => { screen = 0; } }
                    }
                    Button { label: "Home"; active: screen == 0; y: 10px; height: 44px; clicked => { screen = 0; } }
                    Button { label: "Set: " + set-name; active: screen == 1; y: 10px; height: 44px; clicked => { screen = 1; } }
                    if app-open: Button { label: app-title; active: screen == 2; y: 10px; height: 44px; clicked => { screen = 2; } }
                    Rectangle { horizontal-stretch: 1; min-width: 20px; }
                    if screen == 1: Button { label: "Patch"; active: view-mode == 0; y: 10px; height: 44px; clicked => { view-mode = 0; } }
                    if screen == 1: Button { label: "Chains"; active: view-mode == 1; y: 10px; height: 44px; clicked => { view-mode = 1; } }
                    if screen == 1: Rectangle { width: 10px; }
                    if screen != 2: Button { label: "+ Add app"; primary: true; y: 10px; height: 44px; clicked => { open-picker(1, -1); } }
                    if screen != 2: Button { label: "Save set"; y: 10px; height: 44px; clicked => { saving = true; } }
                }
            }

            Rectangle {
                vertical-stretch: 1;

                // HOME: saved sets on top, every installed app below.
                if screen == 0: VerticalLayout {
                    padding: 22px;
                    spacing: 14px;
                    HorizontalLayout {
                        spacing: 12px;
                        Text { text: "Sets"; color: Theme.text; font-size: 20px; font-weight: 600; vertical-alignment: center; }
                        Text { text: "Linked apps saved together. Open one and it is wired as you left it."; color: Theme.dim; font-size: 13px; vertical-alignment: center; }
                    }
                    HorizontalLayout {
                        height: 84px;
                        spacing: 10px;
                        alignment: start;
                        Rectangle {
                            width: 220px;
                            border-radius: Theme.radius;
                            background: cur.has-hover ? Theme.hover : Theme.raised;
                            border-width: 2px;
                            border-color: Theme.accent;
                            VerticalLayout {
                                padding: 12px;
                                spacing: 2px;
                                Text { text: "OPEN NOW"; color: Theme.accent; font-size: 10px; letter-spacing: 1.5px; }
                                Text { text: set-name; color: Theme.text; font-size: 17px; font-weight: 600; overflow: elide; }
                                Text { text: modules.length + " apps · " + cables.length + " cables"; color: Theme.dim; font-size: 12px; }
                            }
                            cur := TouchArea { mouse-cursor: pointer; clicked => { screen = 1; } }
                        }
                        for s in sets: Rectangle {
                            width: 180px;
                            border-radius: Theme.radius;
                            background: st.has-hover ? Theme.hover : Theme.panel;
                            border-width: st.has-hover ? 2px : 1px;
                            border-color: st.has-hover ? Theme.accent : Theme.line;
                            VerticalLayout {
                                padding: 12px;
                                spacing: 2px;
                                Text { text: "SAVED"; color: Theme.dim; font-size: 10px; letter-spacing: 1.5px; }
                                Text { text: s; color: Theme.text; font-size: 17px; font-weight: 600; overflow: elide; }
                                Text { text: "Tap to open"; color: Theme.dim; font-size: 12px; }
                            }
                            st := TouchArea { mouse-cursor: pointer; clicked => { root.load-set(s); screen = 1; } }
                        }
                        Button { label: "+ New set"; width: 140px; clicked => { root.new-set(); screen = 1; } }
                    }
                    HorizontalLayout {
                        spacing: 8px;
                        height: 44px;
                        Text { text: "All apps"; color: Theme.text; font-size: 20px; font-weight: 600; vertical-alignment: center; }
                        Text { text: app-count + " installed"; color: Theme.dim; font-size: 13px; vertical-alignment: center; }
                        Rectangle { width: 12px; }
                        Button { small: true; label: "All"; active: shelf-kind == 0; y: 4px; clicked => { shelf-kind = 0; root.filter(); } }
                        Button { small: true; label: "Sounds"; active: shelf-kind == 1; y: 4px; clicked => { shelf-kind = 1; root.filter(); } }
                        Button { small: true; label: "Effects"; active: shelf-kind == 2; y: 4px; clicked => { shelf-kind = 2; root.filter(); } }
                        Button { small: true; label: "Modulators"; active: shelf-kind == 3; y: 4px; clicked => { shelf-kind = 3; root.filter(); } }
                        Rectangle { horizontal-stretch: 1; }
                        Field { width: 280px; placeholder: "Search apps"; edited(t) => { search = t; root.filter(); } }
                    }
                    ScrollView {
                        vertical-stretch: 1;
                        VerticalLayout {
                            spacing: 10px;
                            for row in Math.ceil(apps.length / 4): HorizontalLayout {
                                spacing: 10px;
                                for col in 4: Rectangle {
                                    property <int> i: row * 4 + col;
                                    horizontal-stretch: 1;
                                    height: 92px;
                                    if i < apps.length: AppTile {
                                        width: parent.width;
                                        item: apps[i];
                                        open => { root.add(apps[i].id, apps[i].release); screen = 2; fs.focus(); }
                                        add => { root.add(apps[i].id, apps[i].release); fs.focus(); }
                                    }
                                }
                            }
                            if apps.length == 0: Text { text: "No app matches."; color: Theme.dim; font-size: 16px; }
                        }
                    }
                }

                // SET: patch space or chains, with the inspector on the right.
                if screen == 1: HorizontalLayout {
                    Rectangle {
                        horizontal-stretch: 1;
                        clip: true;
                        if view-mode == 0: Flickable {
                            content-width: 2400px;
                            content-height: 1600px;
                            Rectangle {
                                width: 2400px;
                                height: 1600px;
                                background: Theme.bg;
                                TouchArea { clicked => { link-from = -1; fs.focus(); } }
                                for c in cables: Path {
                                    width: 2400px;
                                    height: 1600px;
                                    viewbox-x: 0;
                                    viewbox-y: 0;
                                    viewbox-width: 2400;
                                    viewbox-height: 1600;
                                    commands: c.path;
                                    stroke: c.kind == "mod" ? Theme.accent : Theme.text.with-alpha(0.75);
                                    stroke-width: c.kind == "mod" ? 2px : 2.5px;
                                }
                                for m in modules: Module {
                                    item: m;
                                    linking: link-from >= 0;
                                    link-source: link-from == m.id;
                                    tapped => { tap-module(m); }
                                    moved-to(x, y) => { root.move(m.id, x, y); }
                                    port => {
                                        if (link-from == m.id) { link-from = -1; }
                                        else { link-from = m.id; link-from-kind = m.kind; root.select(m.id); }
                                    }
                                }
                            }
                        }
                        if view-mode == 0 && modules.length == 0: Text {
                            text: "An empty set. Use + Add app, or open an app from Home.";
                            color: Theme.dim; font-size: 18px; horizontal-alignment: center; vertical-alignment: center;
                        }
                        if view-mode == 0: Rectangle {
                            x: 16px;
                            y: parent.height - 52px;
                            width: hint.preferred-width + 28px;
                            height: 36px;
                            border-radius: 18px;
                            background: Theme.panel;
                            border-width: 1px;
                            border-color: link-from >= 0 ? Theme.accent : Theme.line;
                            hint := Text {
                                text: link-from >= 0
                                    ? (link-from-kind == "modulator" ? "Tap the app to modulate · Esc cancels" : "Tap the app to send audio into · Esc cancels")
                                    : "Drag to arrange · tap the round port on the right to start a cable · tap an app to select it";
                                color: link-from >= 0 ? Theme.accent : Theme.dim; font-size: 13px;
                                x: 14px; height: parent.height; vertical-alignment: center;
                            }
                        }

                        if view-mode == 1: ScrollView {
                            VerticalLayout {
                                padding: 20px;
                                spacing: 14px;
                                for ch[n] in chains: HorizontalLayout {
                                    spacing: 10px;
                                    alignment: start;
                                    height: 84px;
                                    Text { text: "Chain " + (n + 1); color: Theme.dim; font-size: 12px; width: 70px; vertical-alignment: center; }
                                    for card[k] in ch.cards: HorizontalLayout {
                                        spacing: 10px;
                                        if k > 0: Text { text: "→"; color: Theme.dim; font-size: 20px; vertical-alignment: center; }
                                        ChainCard { item: card; clicked => { root.select(card.id); } }
                                    }
                                    Text { text: "→"; color: Theme.dim; font-size: 20px; vertical-alignment: center; }
                                    Button { label: "+ Effect"; width: 110px; y: 20px; height: 44px; clicked => { open-picker(2, ch.tail); } }
                                }
                                if chains.length == 0: Text { text: "No chains yet. Add a sound with + Add app."; color: Theme.dim; font-size: 16px; }
                                Rectangle { height: 1px; background: Theme.line; }
                                Text { text: "MODULATORS · select one, then tap Cable in the inspector and tap the app it should move"; color: Theme.accent; font-size: 11px; letter-spacing: 1px; }
                                HorizontalLayout {
                                    spacing: 10px;
                                    alignment: start;
                                    height: 84px;
                                    for m in modulators: ChainCard {
                                        item: { id: m.id, title: m.title, kind: "modulator", selected: m.selected };
                                        clicked => { root.select(m.id); }
                                    }
                                    if modulators.length == 0: Text { text: "None in this set. Add Peaks, Tides, Marbles and more from + Add app."; color: Theme.dim; font-size: 14px; vertical-alignment: center; }
                                }
                                Rectangle { vertical-stretch: 1; }
                            }
                        }
                    }

                    // Inspector
                    Rectangle {
                        width: 330px;
                        background: Theme.panel;
                        Rectangle { x: 0; width: 1px; background: Theme.line; }
                        if !has-sel: Text { x: 20px; y: 24px; text: "Select an app to see it here."; color: Theme.dim; font-size: 15px; }
                        if has-sel: ScrollView {
                            VerticalLayout {
                                padding: 18px;
                                spacing: 10px;
                                Text { text: sel.kind == "modulator" ? "MODULATOR" : sel.kind == "effect" ? "EFFECT" : "SOUND"; color: Theme.kind-color(sel.kind); font-size: 11px; letter-spacing: 1.5px; }
                                Text { text: sel.title; color: Theme.text; font-size: 26px; font-weight: 600; overflow: elide; }
                                if sel.about != "": Text { text: sel.about; color: Theme.dim; font-size: 13px; wrap: word-wrap; }
                                HorizontalLayout {
                                    spacing: 8px;
                                    Button { label: "Open ›"; primary: true; clicked => { root.select(sel.id); screen = 2; } }
                                    Button { label: link-from == sel.id ? "Cabling…" : "Cable"; active: link-from == sel.id; clicked => { link-from = sel.id; link-from-kind = sel.kind; view-mode = 0; } }
                                    Button { label: "Remove"; clicked => { root.remove(sel.id); } }
                                }
                                for c[n] in sel.macros: Encoder { compact: true; item: c; tint: Theme.kind-color(sel.kind); changed(v) => { root.macro(sel.id, n, v); } }
                                if sel.kind != "effect": Button {
                                    label: sel.pads ? "Pads play this ✓" : "Play from pads";
                                    active: sel.pads;
                                    clicked => { root.pads(sel.id, !sel.pads); }
                                }
                                if sel.kind != "modulator": HorizontalLayout {
                                    spacing: 8px;
                                    Fader { horizontal-stretch: 1; value: sel.level; label: "Level"; changed(v) => { root.mix(sel.id, v, sel.mute); } }
                                    Button { small: true; label: "Mute"; active: sel.mute; width: 64px; clicked => { root.mix(sel.id, sel.level, !sel.mute); } }
                                }
                                Text { text: "CABLES"; color: Theme.dim; font-size: 11px; letter-spacing: 1.5px; }
                                if sel-cables.length == 0: Text { text: "None. Tap the port on the right of a module, then tap another app."; color: Theme.dim; font-size: 12px; wrap: word-wrap; }
                                for c in sel-cables: VerticalLayout {
                                    spacing: 4px;
                                    HorizontalLayout {
                                        spacing: 8px;
                                        Text {
                                            text: c.kind == "mod" ? (c.outgoing ? "→ " + c.other + " · " + c.label : "← " + c.other + " → " + c.label) : (c.outgoing ? "Audio → " + c.other : "Audio ← " + c.other);
                                            color: c.kind == "mod" ? Theme.accent : Theme.text; font-size: 13px; horizontal-stretch: 1; overflow: elide; vertical-alignment: center;
                                        }
                                        Button { small: true; label: "×"; width: 36px; clicked => { if (c.kind == "mod") { root.unlink-mod(c.to, c.control); } else { root.unlink-audio(c.from, c.to); } } }
                                    }
                                    if c.kind == "mod": Fader {
                                        value: (c.depth + 1) / 2; max: 1; tint: Theme.accent;
                                        label: "Depth " + Math.round(c.depth * 100) + "%";
                                        changed(v) => { root.depth(c.to, c.control, v * 2 - 1); }
                                    }
                                }
                            }
                        }
                    }
                }

                // APP: one app's full controls.
                if screen == 2: HorizontalLayout {
                    padding: 18px;
                    spacing: 16px;
                    VerticalLayout {
                        horizontal-stretch: 1;
                        spacing: 12px;
                        if !app-open: Text { text: "Open an app from Home or the set."; color: Theme.dim; font-size: 20px; }
                        if app-open: HorizontalLayout {
                            spacing: 8px;
                            height: 48px;
                            Button { label: "‹ Set"; clicked => { screen = 1; } }
                            for p[i] in pages: Button { label: p; active: i == page; clicked => { root.page-selected(i); } }
                            Rectangle { horizontal-stretch: 1; }
                            if banks > 1: Button { label: "Bank " + (bank + 1) + "/" + banks; clicked => { root.bank-selected(Math.mod(bank + 1, banks)); } }
                        }
                        if app-open: GridLayout {
                            spacing: 12px;
                            Row { for c[i] in [0, 1, 2, 3]: Rectangle { if i < controls.length: Encoder { item: controls[i]; changed(v) => { root.control(i, v); } } } }
                            Row { for c[i] in [4, 5, 6, 7]: Rectangle { if i + 4 < controls.length: Encoder { item: controls[i + 4]; changed(v) => { root.control(i + 4, v); } } } }
                        }
                        if app-open && actions.length > 0: HorizontalLayout {
                            spacing: 8px;
                            height: 48px;
                            for a in actions: Button { label: a.title; clicked => { root.action(a.id); } }
                            Rectangle { horizontal-stretch: 1; }
                        }
                        Rectangle { vertical-stretch: 1; }
                    }
                    VerticalLayout {
                        width: 220px;
                        spacing: 10px;
                        HorizontalLayout {
                            spacing: 8px;
                            height: 48px;
                            Button { label: "Oct -"; clicked => { root.all-off(); octave = max(-3, octave - 1); } }
                            Button { label: "Oct +"; clicked => { root.all-off(); octave = min(3, octave + 1); } }
                        }
                        Text { text: "Octave " + octave + " · keys A–K, Z/X"; color: Theme.dim; font-size: 13px; horizontal-alignment: center; }
                        Rectangle { vertical-stretch: 1; }
                    }
                }

                // Picker: groups on the left, one row per app on the right.
                if picker-mode != 0: Rectangle {
                    background: Theme.bg;
                    TouchArea { }
                    VerticalLayout {
                        padding: 18px;
                        spacing: 12px;
                        HorizontalLayout {
                            height: 48px;
                            spacing: 12px;
                            Text { text: picker-mode == 1 ? "Add an app to the set" : "Add an effect to the end of the chain"; color: Theme.text; font-size: 24px; vertical-alignment: center; }
                            Rectangle { horizontal-stretch: 1; }
                            Button { label: "Cancel"; width: 120px; clicked => { picker-mode = 0; fs.focus(); } }
                        }
                        HorizontalLayout {
                            vertical-stretch: 1;
                            spacing: 16px;
                            ScrollView {
                                width: 260px;
                                VerticalLayout {
                                    spacing: 6px;
                                    for c[n] in categories: Button { label: c; active: n == picker-category; clicked => { picker-category = n; root.refresh-picker(); } }
                                    Rectangle { vertical-stretch: 1; }
                                }
                            }
                            ScrollView {
                                horizontal-stretch: 1;
                                VerticalLayout {
                                    spacing: 6px;
                                    for c in choices: ListRow { title: c.title; about: c.about; detail: c.category; hint: "Add ›"; clicked => { pick(c); } }
                                    Rectangle { vertical-stretch: 1; }
                                }
                            }
                        }
                    }
                }

                // Which control a modulation cable drives.
                if target-to >= 0: Rectangle {
                    background: #000000c0;
                    TouchArea { clicked => { target-to = -1; link-from = -1; } }
                    Rectangle {
                        width: 460px;
                        height: min(parent.height - 80px, 120px + targets.length * 64px);
                        border-radius: 16px;
                        background: Theme.panel;
                        border-width: 1px;
                        border-color: Theme.accent;
                        TouchArea { }
                        VerticalLayout {
                            padding: 18px;
                            spacing: 8px;
                            Text { text: "Which control should it move?"; color: Theme.text; font-size: 20px; }
                            if targets.length == 0: Text { text: "This app has no controls a modulator can move."; color: Theme.dim; font-size: 14px; }
                            ScrollView {
                                vertical-stretch: 1;
                                VerticalLayout {
                                    spacing: 6px;
                                    for t in targets: ListRow { title: t.label; hint: "Link ›"; clicked => { root.link(link-from, target-to, t.key); target-to = -1; link-from = -1; } }
                                }
                            }
                        }
                    }
                }

                // Save the set under a name.
                if saving: Rectangle {
                    background: #000000c0;
                    TouchArea { clicked => { saving = false; } }
                    Rectangle {
                        width: 460px;
                        height: 200px;
                        border-radius: 16px;
                        background: Theme.panel;
                        border-width: 1px;
                        border-color: Theme.accent;
                        TouchArea { }
                        VerticalLayout {
                            padding: 20px;
                            spacing: 12px;
                            Text { text: "Save this set"; color: Theme.text; font-size: 20px; }
                            name := Field { text: set-name; placeholder: "Set name"; init => { self.focus-input(); } accepted(t) => { root.save-set(t); saving = false; fs.focus(); } }
                            HorizontalLayout {
                                spacing: 8px;
                                alignment: end;
                                Button { label: "Cancel"; clicked => { saving = false; fs.focus(); } }
                                Button { label: "Save"; primary: true; clicked => { root.save-set(name.text); saving = false; fs.focus(); } }
                            }
                        }
                    }
                }
            }

            // Status line
            Rectangle {
                height: 28px;
                Rectangle { height: 1px; background: Theme.line; }
                Text { x: 18px; text: status; color: Theme.dim; font-size: 12px; vertical-alignment: center; height: parent.height; overflow: elide; width: parent.width - 36px; }
            }
        }
    }
    init => { fs.focus(); }
}
}
