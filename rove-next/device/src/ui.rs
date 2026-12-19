//! The Slint shell. Presentation only: every action becomes a `Command` for
//! the render worker, and the screen is redrawn from published snapshots.
//!
//! Screens: Home (the shelf: saved sets and every installed app), Set (the
//! open set, drawn either as a patch space of modules and cables or as
//! chains), and App (one app's full controls).
//!
//! Sized for the device: a 7 inch 1920x1080 panel driven at scale 2, so the
//! screen is 960x540 logical px and one px is 0.16 mm. Touch targets are at
//! least 44 px (7 mm) and text at least 12 px; tests/ux.rs holds the file
//! to that. On the desktop the window adds the 4x4 pads beside the screen.
slint::slint! {
import { ScrollView } from "std-widgets.slint";
import "fonts/ArchivoCondensed-SemiBold.ttf";
import "fonts/ArchivoExpanded-ExtraBold.ttf";

export struct TileItem { id: string, release: int, title: string, icon: string, kind: string, category: string, about: string }
export struct ControlItem { key: string, label: string, value: string, normalized: float, live: float, modulated: bool, lo: float, hi: float }
export struct ActionItem { id: string, title: string }
export struct ScopeItem { label: string, path: string, now: float }
export struct DeckItem { title: string, loaded: bool, loading: bool, playing: bool, time: string, remain: string, at: float, cue-at: float, cue-zoom: float, looping: bool, peak: float, tempo: float, tempo-label: string, high: float, mid: float, low: float, filter: float, fader: float, bpm: string, key: string, grid: bool, synced: bool, loop-beats: float, counter: string, beat-in-bar: int, zoom: image, overview: image }
export struct RingItem { status: string, arc: string }
export struct ModuleItem { id: int, solo: bool, rig: int, app: string, shape: string, hue: color, title: string, kind: string, about: string, x: length, y: length, pads: bool, level: float, mute: bool, selected: bool, peak: float, macros: [ControlItem], audio-in: bool, live-input: bool, bypass: bool, scopes: [ScopeItem], visual: string, wave: string, spectrum: string, cutoff: float, cutoff-label: string, level-in: string, level-out: string, rings: [RingItem] }
export struct CableItem { from: int, to: int, kind: string, control: string, label: string, depth: float, signal: float, output: string, path: string, bx: float, by: float, bw: float, bh: float, other: string, outgoing: bool }
export struct TargetItem { key: string, label: string }
export struct CardItem { id: int, title: string, kind: string, selected: bool, shape: string, peak: float }
export struct RigItem { id: int, name: string, patch: bool, single: bool, count: int, titles: string, mute: bool, solo: bool, peak: float, hue: color, first: int }
export struct ChainItem { cards: [CardItem], tail: int }
export struct RowItem { cards: [ModuleItem], mods: bool }
export struct PadItem { note: int, label: string, color: color, held: bool }
export struct PedalItem { id: int, title: string, bypass: bool, macros: [ControlItem] }
export struct FootItem { label: string, bound: string, learning: bool }
export struct DeviceItem { id: int, title: string, kind: string, hue: color, bypass: bool, fx: bool, rule: int, target: string }
export struct LaneItem { id: int, label: string, bars: int, curve: string, position: float, playing: bool }
export struct ClipItem { status: int, position: float, queued: bool }
export struct ArpItem { on: bool, rate: int, mode: int, octaves: int, gate: float, hold: bool }
export struct StudioItem { source: int, pads: bool, title: string, rig: string, hue: color, recorder: bool, clips: [ClipItem], writing: bool, lanes: int, level: float, mute: bool, solo: bool, peak: float }
export struct StripItem { id: int, title: string, rig: string, hue: color, level: float, mute: bool, solo: bool, peak: float, first: bool }
export struct LoopItem { status: string, position: float, length: string, can-undo: bool, level: float }

global Sig {
    out property <color> black: rgb(0, 0, 0);
    out property <color> white: rgb(242, 242, 242);
    out property <color> label: rgb(138, 138, 138);
    out property <color> idle: rgb(110, 110, 110);
    out property <color> line: rgb(28, 28, 28);
    out property <color> well: rgb(20, 20, 20);
    out property <color> red: rgb(255, 59, 48);
    out property <color> amber: rgb(255, 178, 26);
    out property <string> cond: "Archivo Condensed";
    out property <string> wide: "Archivo Expanded";
}

// The older screens' palette, now on true black with white light, so
// every page reads as one device (Signal: light only where something is live).
global Theme {
    out property <color> bg: rgb(0, 0, 0);
    out property <color> panel: rgb(10, 10, 10);
    out property <color> raised: rgb(20, 20, 20);
    out property <color> line: rgb(36, 36, 36);
    out property <color> text: rgb(242, 242, 242);
    out property <color> dim: rgb(138, 138, 138);
    out property <color> accent: rgb(242, 242, 242);
    out property <color> cool: #6f8fb0;
    out property <color> sand: #c9b28f;
    out property <color> hover: rgb(24, 24, 24);
    // Loop states, the colours a loop pedal's ring uses.
    out property <color> rec: #e5484d;
    out property <color> play: #4cc38a;
    out property <length> radius: 10px;
    // The smallest thing a finger can hit reliably: 7 mm on the panel.
    out property <length> touch: 44px;
    // One colour per modulator output, in order.
    public pure function trace-color(i: int) -> color {
        return mod(i, 4) == 0 ? accent : (mod(i, 4) == 1 ? play : (mod(i, 4) == 2 ? cool : sand));
    }
    public pure function kind-color(kind: string) -> color {
        return kind == "modulator" ? accent : kind == "effect" ? cool : text;
    }
    public pure function kind-name(kind: string) -> string {
        return kind == "modulator" ? "MOD" : kind == "effect" ? "EFFECT" : "SOUND";
    }
}

// The older screens' button, drawn the Signal way: four corner brackets,
// solid white when it is on.
component Button inherits Rectangle {
    in property <string> label;
    in property <bool> active;
    in property <bool> primary;
    // Tight side padding, for a row of short labels in a narrow card.
    in property <bool> tight;
    callback clicked;
    min-height: Theme.touch;
    min-width: Theme.touch;
    property <bool> on: active || primary;
    background: on ? Sig.white : (ta.pressed ? Sig.line : transparent);
    property <color> c: on ? Sig.white : (ta.has-hover ? Sig.white : Sig.idle);
    Rectangle { x: 0; y: 0; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: 0; y: 0; width: 1.5px; height: 8px; background: c; }
    Rectangle { x: parent.width - 8px; y: 0; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: parent.width - 1.5px; y: 0; width: 1.5px; height: 8px; background: c; }
    Rectangle { x: 0; y: parent.height - 1.5px; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: 0; y: parent.height - 8px; width: 1.5px; height: 8px; background: c; }
    Rectangle { x: parent.width - 8px; y: parent.height - 1.5px; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: parent.width - 1.5px; y: parent.height - 8px; width: 1.5px; height: 8px; background: c; }
    HorizontalLayout {
        padding-left: tight ? 2px : 12px;
        padding-right: tight ? 2px : 12px;
        Text {
            text: label;
            color: on ? Sig.black : Sig.white;
            font-family: Sig.cond;
            font-size: 15px;
            font-weight: 600;
            letter-spacing: 0.5px;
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
    min-height: compact ? 56px : 150px;
    border-radius: Theme.radius;
    background: ta.has-hover ? Theme.hover : Theme.panel;
    border-width: ta.pressed || ta.has-hover ? 2px : 1px;
    border-color: ta.pressed || ta.has-hover ? tint : Theme.line;
    VerticalLayout {
        padding: compact ? 8px : 12px;
        spacing: compact ? 3px : 6px;
        Text { text: item.modulated ? "~ " + item.label : item.label; color: item.modulated ? Theme.accent : Theme.dim; font-size: compact ? 12px : 14px; overflow: elide; }
        Text { text: item.value; color: Theme.text; font-size: compact ? 15px : 28px; overflow: elide; }
        Rectangle {
            height: 6px;
            border-radius: 3px;
            background: Theme.line;
            Rectangle { x: 0; width: parent.width * clamp(item.normalized, 0, 1); border-radius: 3px; background: tint; }
            // Where modulation moves it right now: a band from the set
            // value to the live one, and a bright marker riding on it.
            // The whole span the cable can reach, faint, behind the rest.
            if item.modulated: Rectangle { x: parent.width * item.lo; width: parent.width * (item.hi - item.lo); y: -2px; height: 10px; border-radius: 3px; border-width: 1px; border-color: Theme.accent.with-alpha(0.5); background: Theme.accent.with-alpha(0.08); }
            if item.modulated: Rectangle { x: parent.width * min(item.normalized, item.live); width: parent.width * abs(item.live - item.normalized); border-radius: 3px; background: Theme.accent.with-alpha(0.45); }
            if item.modulated: Rectangle { x: parent.width * item.live - 3px; y: -4px; width: 6px; height: 14px; border-radius: 3px; background: Theme.accent; }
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
    height: Theme.touch;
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
    callback clicked;
    height: 58px;
    border-radius: Theme.radius;
    background: t.pressed ? Theme.line : (t.has-hover ? Theme.hover : Theme.panel);
    border-width: t.has-hover ? 2px : 1px;
    border-color: t.has-hover ? Theme.accent : Theme.line;
    HorizontalLayout {
        padding-left: 14px;
        padding-right: 14px;
        spacing: 10px;
        VerticalLayout {
            horizontal-stretch: 1;
            alignment: center;
            spacing: 2px;
            Text { text: title; color: Theme.text; font-size: 16px; overflow: elide; }
            if about != "": Text { text: about; color: Theme.dim; font-size: 12px; overflow: elide; }
        }
        Text { text: detail; color: Theme.dim; font-size: 12px; vertical-alignment: center; }
        Text { text: hint; color: Theme.accent; font-size: 15px; vertical-alignment: center; }
    }
    t := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// An app on the shelf: tap to open it, + to add it to the set and stay.
component AppTile inherits Rectangle {
    in property <TileItem> item;
    callback open;
    callback add;
    height: 68px;
    border-radius: Theme.radius;
    background: t.pressed ? Theme.line : (t.has-hover ? Theme.hover : Theme.panel);
    border-width: t.has-hover ? 2px : 1px;
    border-color: t.has-hover ? Theme.accent : Theme.line;
    t := TouchArea { mouse-cursor: pointer; clicked => { root.open(); } }
    HorizontalLayout {
        padding: 10px;
        padding-right: 6px;
        spacing: 10px;
        Rectangle {
            width: 36px;
            height: 36px;
            y: (parent.height - 36px) / 2 - 10px;
            border-radius: 8px;
            background: Theme.kind-color(item.kind == "synth" ? "sound" : item.kind);
            Text { text: item.icon; color: Theme.bg; font-size: 14px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
        }
        VerticalLayout {
            horizontal-stretch: 1;
            spacing: 1px;
            alignment: center;
            Text { text: item.title; color: Theme.text; font-size: 15px; font-weight: 600; overflow: elide; }
            Text { text: item.category; color: Theme.dim; font-size: 12px; overflow: elide; }
            Text { text: item.about; color: Theme.dim; font-size: 12px; overflow: elide; }
        }
        Button { label: "+"; width: Theme.touch; height: Theme.touch; y: (parent.height - Theme.touch) / 2 - 10px; clicked => { root.add(); } }
    }
}

// The shapes a modulator is making: each output's last 2.5 s, newest on
// the right, one colour per output, centre line at zero.
component Scope inherits Rectangle {
    in property <[ScopeItem]> traces;
    // One lane per output instead of overlaid: outputs that move together
    // (a 1:1:1:1 ratio bank) would otherwise hide behind each other.
    in property <bool> lanes;
    property <length> lane: lanes && traces.length > 0 ? self.height / traces.length : self.height;
    border-radius: 6px;
    background: Theme.bg;
    clip: true;
    for t[i] in traces: Rectangle { y: (lanes ? i * lane : 0px) + lane / 2; height: 1px; background: Theme.line; }
    for t[i] in traces: Path {
        y: lanes ? i * lane : 0px;
        width: parent.width;
        height: lane;
        viewbox-x: 0;
        viewbox-y: 0;
        viewbox-width: 120;
        viewbox-height: 100;
        commands: t.path;
        // Stretch to the box: a trace is a graph, not a drawing.
        fit: fill;
        stroke: Theme.trace-color(i);
        stroke-width: 1.5px;
    }
    // Where each output is right now: a dot on the newest point, the
    // playhead of an envelope or LFO.
    for t[i] in traces: Rectangle {
        x: parent.width - 7px;
        y: (lanes ? i * lane : 0px) + lane / 2 - t.now * lane * 0.44 - 3px;
        width: 6px; height: 6px; border-radius: 3px;
        background: Theme.trace-color(i);
    }
    for t[i] in traces: Text { visible: lanes; x: 6px; y: i * lane + 2px; text: t.label; color: Theme.trace-color(i); font-size: 12px; }
}

// A button that acts while held (cue preview, nudge).
component HoldButton inherits Rectangle {
    in property <string> label;
    in property <color> tint: Theme.text;
    in property <bool> lit;
    in property <length> font: 15px;
    callback down;
    callback up;
    min-height: Theme.touch;
    border-radius: 10px;
    background: ta.pressed || lit ? tint.with-alpha(0.35) : (ta.has-hover ? Theme.hover : Theme.raised);
    border-width: 2px;
    border-color: ta.pressed || lit ? tint : Theme.line;
    Text { text: label; color: lit || ta.pressed ? Theme.text : tint; font-size: font; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; width: parent.width; height: parent.height; }
    ta := TouchArea {
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { root.down(); }
            if (e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel) { root.up(); }
        }
    }
}

// A vertical fader: drag or tap anywhere along it.
component VFader inherits Rectangle {
    in property <float> value;
    in property <color> tint: Theme.text;
    callback changed(float);
    width: Theme.touch;
    border-radius: 8px;
    background: Theme.line;
    Rectangle { y: parent.height * (1 - clamp(value, 0, 1)); height: parent.height * clamp(value, 0, 1); border-radius: 8px; background: tint.with-alpha(0.35); }
    Rectangle { y: (parent.height - 10px) * (1 - clamp(value, 0, 1)); height: 10px; border-radius: 4px; background: tint; }
    TouchArea {
        mouse-cursor: ns-resize;
        pointer-event(e) => { if (e.kind == PointerEventKind.down) { changed(clamp(1 - self.mouse-y / self.height, 0, 1)); } }
        moved => { if (self.pressed) { changed(clamp(1 - self.mouse-y / self.height, 0, 1)); } }
    }
}

// The DJ screen's waveform colours: energy below 250 Hz, 250 Hz-4 kHz and
// above 4 kHz, so kicks, vocals and hats read apart at a glance.
global Bands {
    out property <color> low: rgb(255, 106, 26);
    out property <color> mid: rgb(255, 196, 120);
    out property <color> high: rgb(168, 226, 255);
    out property <color> black: rgb(0, 0, 0);
    out property <color> card: rgb(13, 14, 17);
}

// One deck's scrolling waveform across the top: the play head fixed in the
// middle, beat lines (bar lines brighter), the cue, and at the left the
// deck letter, BPM, key and where we are in the bar.
component DeckWave inherits Rectangle {
    in property <DeckItem> item;
    in property <string> letter;
    in property <color> tint;
    border-radius: 10px;
    background: Bands.black;
    border-width: 1px;
    border-color: item.playing ? tint.with-alpha(0.7) : Theme.line;
    clip: true;
    HorizontalLayout {
        Rectangle {
            width: 112px;
            background: Bands.card;
            VerticalLayout {
                padding: 8px;
                spacing: 2px;
                HorizontalLayout {
                    spacing: 6px;
                    Text { text: letter; color: tint; font-size: 22px; font-weight: 800; vertical-alignment: center; }
                    if item.synced: Rectangle {
                        height: 18px; width: 40px; y: 4px; border-radius: 4px; background: tint;
                        Text { text: "SYNC"; color: Bands.black; font-size: 12px; font-weight: 800; horizontal-alignment: center; vertical-alignment: center; }
                    }
                }
                for t in [item.bpm]: Text { text: t; color: Theme.text; font-size: 20px; font-weight: 700; font-family: "JetBrains Mono"; }
                HorizontalLayout {
                    spacing: 6px;
                    for t in [item.key]: Text { text: t; color: Bands.mid; font-size: 13px; font-weight: 700; font-family: "JetBrains Mono"; }
                    for t in [item.counter]: Text { text: t; color: Theme.dim; font-size: 13px; font-family: "JetBrains Mono"; }
                }
                HorizontalLayout {
                    spacing: 3px;
                    height: 6px;
                    for i in 4: Rectangle { border-radius: 2px; background: item.beat-in-bar == i ? (i == 0 ? tint : Theme.text) : Theme.line; }
                }
            }
        }
        Rectangle {
            horizontal-stretch: 1;
            // Drawn as pixels in Rust (wave_raster.rs): one blit a frame.
            Image { width: parent.width; height: parent.height; source: item.zoom; image-fit: fill; }
            if item.cue-zoom >= 0 && item.cue-zoom <= 1: Rectangle { x: parent.width * item.cue-zoom - 1px; width: 2px; background: Theme.sand; }
            Rectangle { x: parent.width / 2 - 1px; width: 2px; background: Theme.text; }
            if item.looping: Rectangle {
                x: 8px; y: 6px; width: 64px; height: 18px; border-radius: 4px; background: Theme.play;
                Text { text: item.loop-beats > 0 ? "LOOP " + (item.loop-beats >= 1 ? Math.round(item.loop-beats) : "1/" + Math.round(1 / item.loop-beats)) : "LOOP"; color: Bands.black; font-size: 12px; font-weight: 800; horizontal-alignment: center; vertical-alignment: center; }
            }
            if !item.loaded: Text { text: item.loading ? "Analysing..." : "Load a track"; color: Theme.dim; font-size: 14px; horizontal-alignment: center; vertical-alignment: center; width: parent.width; height: parent.height; }
        }
    }
}

// One deck's controls: title and time, the whole track in colour (tap to
// jump), cue / play / sync, beat loops with beat jump either side, and
// tempo with nudge. No platter: hands go on the buttons and pads.
component DeckPanel inherits Rectangle {
    in property <DeckItem> item;
    in property <string> letter;
    in property <color> tint;
    callback cmd(int, float);
    callback set(string, float);
    callback load;
    border-radius: 12px;
    background: Bands.card;
    border-width: 1px;
    border-color: Theme.line;
    VerticalLayout {
        padding: 8px;
        spacing: 6px;
        HorizontalLayout {
            height: Theme.touch;
            spacing: 8px;
            Text { text: letter; color: tint; font-size: 22px; font-weight: 800; vertical-alignment: center; width: 18px; }
            VerticalLayout {
                horizontal-stretch: 1;
                alignment: center;
                for t in [item.loading ? "Loading..." : (item.loaded ? item.title : "No track")]: Text { text: t; color: Theme.text; font-size: 15px; font-weight: 600; overflow: elide; }
                for t in [item.time + "   " + item.remain]: Text { text: t; color: Theme.dim; font-size: 12px; font-family: "JetBrains Mono"; }
            }
            Button { label: "Load"; tight: true; clicked => { root.load(); } }
        }
        Rectangle {
            height: 30px;
            border-radius: 6px;
            background: Bands.black;
            clip: true;
            Image { width: parent.width; height: parent.height; source: item.overview; image-fit: fill; }
            Rectangle { width: parent.width * item.at; x: 0; background: Bands.black.with-alpha(0.55); }
            Rectangle { x: parent.width * item.cue-at - 1px; width: 2px; background: Theme.sand; }
            Rectangle { x: parent.width * item.at - 1px; width: 2px; background: Theme.text; }
            TouchArea { mouse-cursor: pointer; clicked => { if (item.loaded) { root.cmd(4, clamp(self.mouse-x / self.width, 0, 1)); } } }
        }
        HorizontalLayout {
            spacing: 6px;
            height: 58px;
            HoldButton { label: "CUE"; tint: Theme.sand; font: 18px; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(1, 1); } up => { root.cmd(1, 0); } }
            HoldButton { label: item.playing ? "PAUSE" : "PLAY"; tint: Theme.play; lit: item.playing; font: 18px; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(0, item.playing ? 0 : 1); } }
            HoldButton { label: "SYNC"; tint: tint; lit: item.synced; font: 15px; width: 76px; down => { if (item.grid) { root.cmd(16, item.synced ? 0 : 1); } } }
        }
        // Beat loops on the grid; the manual loop when there is no grid.
        if item.grid: HorizontalLayout {
            spacing: 4px;
            height: Theme.touch;
            HoldButton { label: "<4"; font: 13px; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(15, -4); } }
            for n in [1, 2, 4, 8, 16]: HoldButton {
                label: n; font: 14px; tint: Theme.play; horizontal-stretch: 1; preferred-width: 10px;
                lit: item.looping && Math.round(item.loop-beats) == n;
                down => { if (item.looping && Math.round(item.loop-beats) == n) { root.cmd(5, 3); } else { root.cmd(14, n); } }
            }
            HoldButton { label: "4>"; font: 13px; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(15, 4); } }
        }
        if !item.grid: HorizontalLayout {
            spacing: 6px;
            height: Theme.touch;
            HoldButton { label: "IN"; tint: Theme.play; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(5, 1); } }
            HoldButton { label: "OUT"; tint: Theme.play; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(5, 2); } }
            HoldButton { label: item.looping ? "EXIT" : "RELOOP"; tint: Theme.play; lit: item.looping; horizontal-stretch: 1; preferred-width: 10px; down => { root.cmd(5, item.looping ? 3 : 4); } }
        }
        HorizontalLayout {
            spacing: 4px;
            height: Theme.touch;
            HoldButton { label: "-"; width: 44px; down => { root.cmd(3, -1); } up => { root.cmd(3, 0); } }
            Fader { horizontal-stretch: 1; max: 1; value: (item.tempo + 8) / 16; tint: tint; label: item.tempo-label; changed(v) => { root.set("tempo", v * 16 - 8); } }
            HoldButton { label: "+"; width: 44px; down => { root.cmd(3, 1); } up => { root.cmd(3, 0); } }
            Button { label: "0"; tight: true; clicked => { root.set("tempo", 0); } }
        }
    }
}

// One mixer channel: EQ, filter, level meter and fader.
component Strip inherits VerticalLayout {
    in property <DeckItem> item;
    in property <color> tint;
    callback set(string, float);
    spacing: 6px;
    Fader { max: 1; value: (item.high + 26) / 32; tint: tint; label: "HI " + Math.round(item.high); changed(v) => { root.set("high", v * 32 - 26); } }
    Fader { max: 1; value: (item.mid + 26) / 32; tint: tint; label: "MID " + Math.round(item.mid); changed(v) => { root.set("mid", v * 32 - 26); } }
    Fader { max: 1; value: (item.low + 26) / 32; tint: tint; label: "LOW " + Math.round(item.low); changed(v) => { root.set("low", v * 32 - 26); } }
    Fader { max: 1; value: (item.filter + 1) / 2; tint: Theme.accent; label: item.filter < -0.02 ? "LP" : (item.filter > 0.02 ? "HP" : "FILTER"); changed(v) => { root.set("filter", abs(v * 2 - 1) < 0.04 ? 0 : v * 2 - 1); } }
    HorizontalLayout {
        vertical-stretch: 1;
        spacing: 6px;
        alignment: center;
        Rectangle {
            width: 10px;
            border-radius: 5px;
            background: Theme.line;
            Rectangle { y: parent.height * (1 - clamp(item.peak, 0, 1)); height: parent.height * clamp(item.peak, 0, 1); border-radius: 5px; background: item.peak > 0.9 ? Theme.rec : tint; }
        }
        VFader { value: item.fader; tint: tint; changed(v) => { root.set("fader", v); } }
    }
}

// What a module's signal looks like, drawn from the real audio: a sound's
// waveform, a filter's spectrum with its cutoff, an effect's in (line) and
// out (filled) levels over 2.5 s, a looper's four rings, a modulator's
// shapes.
component Signal inherits Rectangle {
    in property <ModuleItem> item;
    in property <bool> big;
    border-radius: 6px;
    background: Theme.bg;
    clip: true;
    if item.visual == "scope": Scope { traces: item.scopes; lanes: big; }
    if item.visual == "wave": Rectangle {
        Rectangle { y: parent.height / 2; height: 1px; background: Theme.line; }
        Path { width: parent.width; height: parent.height; viewbox-width: 96; viewbox-height: 100; fit: fill; commands: item.wave; stroke: Theme.kind-color(item.kind); stroke-width: 1.5px; }
    }
    if item.visual == "filter": Rectangle {
        Path { width: parent.width; height: parent.height; viewbox-width: 48; viewbox-height: 100; fit: fill; commands: item.spectrum; fill: Theme.kind-color(item.kind).with-alpha(0.35); stroke: Theme.kind-color(item.kind); stroke-width: 1px; }
        Rectangle { x: parent.width * item.cutoff - 1px; width: 2px; background: Theme.accent; }
        if big: Text { x: min(parent.width * item.cutoff + 6px, parent.width - 70px); y: 4px; text: item.cutoff-label; color: Theme.accent; font-size: 12px; }
    }
    if item.visual == "levels": Rectangle {
        Path { width: parent.width; height: parent.height; viewbox-width: 120; viewbox-height: 100; fit: fill; commands: item.level-out; fill: Theme.kind-color(item.kind).with-alpha(0.4); stroke: Theme.kind-color(item.kind); stroke-width: 1px; }
        Path { width: parent.width; height: parent.height; viewbox-width: 120; viewbox-height: 100; fit: fill; commands: item.level-in; stroke: Theme.text.with-alpha(0.7); stroke-width: 1px; }
        if big: Text { x: 6px; y: 4px; text: "in"; color: Theme.text.with-alpha(0.7); font-size: 12px; }
        if big: Text { x: 26px; y: 4px; text: "out"; color: Theme.kind-color(item.kind); font-size: 12px; }
    }
    if item.visual == "loops": HorizontalLayout {
        padding: 2px;
        spacing: 4px;
        alignment: center;
        for r in item.rings: Rectangle {
            width: self.height;
            Rectangle { border-radius: self.width / 2; border-width: 2px; border-color: Theme.line; }
            Path { width: parent.width; height: parent.height; viewbox-width: 100; viewbox-height: 100; commands: r.arc; stroke: r.status == "recording" || r.status == "overdubbing" ? Theme.rec : (r.status == "playing" ? Theme.play : Theme.dim); stroke-width: 3px; }
        }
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
    width: 180px;
    height: 160px;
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
                // The box follows the finger, so the pointer's position
                // inside it only ever holds the newest step: add steps up.
                dx += self.mouse-x - self.pressed-x;
                dy += self.mouse-y - self.pressed-y;
                // A finger wobbles; only a real move is a drag.
                dragging = dragging || abs(dx) > 8px || abs(dy) > 8px;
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
        padding-right: 22px;
        spacing: 3px;
        HorizontalLayout {
            spacing: 6px;
            height: 16px;
            Text { text: Theme.kind-name(item.kind); color: Theme.kind-color(item.kind); font-size: 12px; letter-spacing: 1px; vertical-alignment: center; }
            Rectangle { horizontal-stretch: 1; }
            if item.pads: Rectangle {
                width: 44px; height: 16px; border-radius: 8px; background: Theme.sand;
                Text { text: "PADS"; color: Theme.bg; font-size: 12px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
            }
        }
        Text { text: item.title; color: Theme.text; font-size: 17px; font-weight: 600; overflow: elide; }
        if item.kind == "modulator": Signal { item: item; vertical-stretch: 1; }
        if item.kind != "modulator": Signal { item: item; height: 30px; }
        if item.kind != "modulator": VerticalLayout { spacing: 3px; for c in item.macros: HorizontalLayout {
            spacing: 6px;
            height: 13px;
            Text { text: c.label; color: c.modulated ? Theme.accent : Theme.dim; font-size: 12px; width: 64px; overflow: elide; vertical-alignment: center; }
            Rectangle {
                horizontal-stretch: 1; height: 4px; y: 5px; border-radius: 2px; background: Theme.line;
                Rectangle { x: 0; width: parent.width * clamp(c.normalized, 0, 1); border-radius: 2px; background: Theme.kind-color(item.kind); }
                if c.modulated: Rectangle { x: parent.width * c.lo; width: parent.width * (c.hi - c.lo); y: -2px; height: 8px; border-radius: 2px; background: Theme.accent.with-alpha(0.15); }
                if c.modulated: Rectangle { x: parent.width * min(c.normalized, c.live); width: parent.width * abs(c.live - c.normalized); border-radius: 2px; background: Theme.accent.with-alpha(0.5); }
                if c.modulated: Rectangle { x: parent.width * c.live - 2px; y: -3px; width: 4px; height: 10px; border-radius: 2px; background: Theme.accent; }
            }
        } }
        if item.kind != "modulator": Rectangle { vertical-stretch: 1; }
    }
    // Peak meter along the bottom edge.
    Rectangle { x: 12px; y: parent.height - 5px; height: 3px; width: (parent.width - 24px) * clamp(item.peak, 0, 1); background: Theme.sand; }
    if item.audio-in: Rectangle { x: -7px; y: (parent.height - 14px) / 2; width: 14px; height: 14px; border-radius: 7px; background: Theme.bg; border-width: 2px; border-color: Theme.dim; }
    // The out port: a 24 px ring inside a finger-sized target.
    Rectangle {
        x: parent.width - Theme.touch / 2;
        y: (parent.height - Theme.touch) / 2;
        width: Theme.touch;
        height: Theme.touch;
        Rectangle {
            width: 24px;
            height: 24px;
            border-radius: 12px;
            background: link-source ? Theme.accent : (pt.has-hover ? Theme.kind-color(item.kind) : Theme.bg);
            border-width: 2px;
            border-color: Theme.kind-color(item.kind);
        }
        pt := TouchArea { mouse-cursor: crosshair; clicked => { root.port(); } }
    }
}

component ChainCard inherits Rectangle {
    in property <CardItem> item;
    callback clicked;
    width: 150px;
    height: 64px;
    border-radius: Theme.radius;
    background: item.selected ? Theme.raised : (t.has-hover ? Theme.hover : Theme.panel);
    border-width: item.selected || t.has-hover ? 2px : 1px;
    border-color: item.selected || t.has-hover ? Theme.accent : Theme.line;
    VerticalLayout {
        padding: 10px;
        spacing: 2px;
        Text { text: Theme.kind-name(item.kind); color: Theme.kind-color(item.kind); font-size: 12px; letter-spacing: 1px; }
        Text { text: item.title; color: Theme.text; font-size: 16px; font-weight: 600; overflow: elide; }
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
    height: Theme.touch;
    border-radius: 8px;
    background: Theme.raised;
    border-width: 1px;
    border-color: input.has-focus ? Theme.accent : Theme.line;
    Text {
        x: 12px;
        visible: input.text == "";
        text: placeholder;
        color: Theme.dim;
        font-size: 14px;
        vertical-alignment: center;
        height: parent.height;
    }
    input := TextInput {
        x: 12px;
        width: parent.width - 24px;
        height: parent.height;
        color: Theme.text;
        font-size: 15px;
        vertical-alignment: center;
        single-line: true;
        edited => { root.edited(self.text); }
        accepted => { root.accepted(self.text); }
    }
}

// One hardware pad as the desktop shows it: lit by the app it plays.
component Pad inherits Rectangle {
    in property <PadItem> item;
    callback down(int);
    callback up(int);
    border-radius: 10px;
    background: item.color;
    border-width: item.held ? 2px : 1px;
    border-color: item.held ? #ffffff : item.color.brighter(0.25);
    drop-shadow-blur: item.held ? 22px : 8px;
    drop-shadow-color: item.color.with-alpha(item.held ? 0.8 : 0.35);
    Text { x: 8px; y: parent.height - 22px; text: item.label; color: #ffffff; opacity: 0.75; font-size: 12px; }
    TouchArea {
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { root.down(item.note); }
            if (e.kind == PointerEventKind.up) { root.up(item.note); }
        }
    }
}

// One stompbox: name, three knobs, and a footswitch that fills its foot.
component Pedal inherits Rectangle {
    in property <PedalItem> item;
    callback switched;
    callback knob(int, float);
    callback open;
    callback remove;
    width: 196px;
    border-radius: 14px;
    background: Theme.panel;
    border-width: item.bypass ? 1px : 2px;
    border-color: item.bypass ? Theme.line : Theme.cool;
    VerticalLayout {
        padding: 10px;
        spacing: 6px;
        HorizontalLayout {
            spacing: 4px;
            height: Theme.touch;
            Rectangle {
                horizontal-stretch: 1;
                Text { width: parent.width; height: parent.height; text: item.title; color: Theme.text; font-size: 16px; font-weight: 600; overflow: elide; vertical-alignment: center; }
                TouchArea { clicked => { root.open(); } }
            }
            Button { label: "×"; clicked => { root.remove(); } }
        }
        for c[n] in item.macros: Encoder { compact: true; item: c; tint: Theme.cool; changed(v) => { root.knob(n, v); } }
        Rectangle { vertical-stretch: 1; }
        // The footswitch: big enough for a shoe on a real board.
        Rectangle {
            height: 92px;
            border-radius: 12px;
            background: fs-ta.pressed ? Theme.line : Theme.raised;
            border-width: 1px;
            border-color: Theme.line;
            Rectangle {
                y: 12px;
                width: 16px;
                height: 16px;
                border-radius: 8px;
                background: item.bypass ? #3a1f14 : Theme.accent;
                drop-shadow-blur: item.bypass ? 0px : 12px;
                drop-shadow-color: Theme.accent;
            }
            Text { y: 40px; text: item.bypass ? "OFF" : "ON"; color: item.bypass ? Theme.dim : Theme.text; font-size: 18px; font-weight: 700; letter-spacing: 2px; horizontal-alignment: center; width: parent.width; }
            fs-ta := TouchArea { clicked => { root.switched(); } }
        }
    }
}

// One loop of the looper: a big button that records, plays and overdubs,
// with its position, length, level and the less common actions below.
component LoopCard inherits Rectangle {
    in property <LoopItem> item;
    in property <int> number;
    callback pressed;
    callback act(string);
    callback level(float);
    property <color> state-color: item.status == "recording" ? Theme.rec : item.status == "overdubbing" ? Theme.accent : item.status == "playing" ? Theme.play : Theme.dim;
    border-radius: 14px;
    background: Theme.panel;
    border-width: item.status == "empty" ? 1px : 2px;
    border-color: item.status == "empty" ? Theme.line : state-color;
    VerticalLayout {
        padding: 10px;
        spacing: 8px;
        HorizontalLayout {
            height: 22px;
            Text { text: "Loop " + number; color: Theme.text; font-size: 17px; font-weight: 700; vertical-alignment: center; }
            Rectangle { horizontal-stretch: 1; }
            Text { width: 96px; text: item.status == "empty" ? "Empty" : item.status == "recording" ? "Recording" : item.status == "overdubbing" ? "Overdub" : item.status == "playing" ? "Playing" : "Stopped"; color: state-color; font-size: 13px; horizontal-alignment: right; vertical-alignment: center; }
        }
        // Where the loop is, and how long it is.
        Rectangle {
            height: 8px;
            border-radius: 4px;
            background: Theme.line;
            Rectangle { x: 0; width: parent.width * clamp(item.position, 0, 1); border-radius: 4px; background: state-color; }
        }
        Rectangle {
            height: 18px;
            Text { width: parent.width; height: parent.height; text: item.length; color: Theme.dim; font-size: 13px; }
        }
        // The big button: what a press does next is written on it.
        Rectangle {
            vertical-stretch: 1;
            min-height: 120px;
            border-radius: 12px;
            background: big-ta.pressed ? Theme.line : Theme.raised;
            border-width: 1px;
            border-color: big-ta.has-hover ? state-color : Theme.line;
            Rectangle {
                y: 16px;
                width: 20px;
                height: 20px;
                border-radius: 10px;
                background: item.status == "empty" || item.status == "stopped" ? Theme.line : state-color;
                drop-shadow-blur: item.status == "empty" || item.status == "stopped" ? 0px : 14px;
                drop-shadow-color: state-color;
            }
            Text {
                y: parent.height / 2 - 6px;
                width: parent.width;
                text: item.status == "empty" ? "REC" : item.status == "recording" ? "PLAY" : item.status == "playing" ? "DUB" : "PLAY";
                color: Theme.text;
                font-size: 24px;
                font-weight: 700;
                letter-spacing: 2px;
                horizontal-alignment: center;
            }
            big-ta := TouchArea { mouse-cursor: pointer; clicked => { root.pressed(); } }
        }
        Fader { label: "Level"; value: item.level; max: 1; tint: state-color; changed(v) => { root.level(v); } }
        HorizontalLayout {
            spacing: 6px;
            height: Theme.touch;
            Button { label: "Undo"; tight: true; horizontal-stretch: 1; clicked => { root.act("undo"); } }
            Button { label: "Stop"; tight: true; horizontal-stretch: 1; clicked => { root.act("stop"); } }
            Button { label: "Clear"; tight: true; horizontal-stretch: 1; clicked => { root.act("clear"); } }
        }
    }
}

// ---------------------------------------------------------------- Signal
// The OS design language (see the navigation canvas): true black, light
// only where something is live, kind as a shape and identity as a colour.

// Kind is a shape, never a rounded box: sound disc, effect diamond,
// modulator dashed ring with a tick, sequencer squares, performance
// triangle, utility bar.
component KindShape inherits Rectangle {
    in property <string> kind;
    in property <color> hue;
    in property <bool> filled;
    width: 20px;
    height: 20px;
    if kind == "sound": Rectangle {
        width: parent.width * 0.8;
        height: self.width;
        border-radius: self.width / 2;
        border-width: 1.5px;
        border-color: hue;
        background: filled ? hue : transparent;
    }
    if kind == "effect": Path {
        width: parent.width;
        height: parent.height;
        viewbox-width: 20;
        viewbox-height: 20;
        commands: "M 10 2 L 18 10 L 10 18 L 2 10 Z";
        stroke: hue;
        stroke-width: 1.5px;
        fill: filled ? hue : transparent;
    }
    if kind == "modulator": Path {
        width: parent.width;
        height: parent.height;
        viewbox-width: 20;
        viewbox-height: 20;
        commands: "M 18.00 10.00 A 8 8 0 0 1 17.13 13.63 M 15.66 15.66 A 8 8 0 0 1 12.47 17.61 M 10.00 18.00 A 8 8 0 0 1 6.37 17.13 M 4.34 15.66 A 8 8 0 0 1 2.39 12.47 M 2.00 10.00 A 8 8 0 0 1 2.87 6.37 M 4.34 4.34 A 8 8 0 0 1 7.53 2.39 M 10.00 2.00 A 8 8 0 0 1 13.63 2.87 M 15.66 4.34 A 8 8 0 0 1 17.61 7.53 M 10 10 L 15.6 4.4";
        stroke: hue;
        stroke-width: 1.5px;
    }
    if kind == "sequencer": Rectangle {
        for k in 4: Rectangle {
            x: mod(k, 2) * parent.width * 0.5 + 1px;
            y: floor(k / 2) * parent.height * 0.5 + 1px;
            width: parent.width * 0.5 - 2px;
            height: self.width;
            border-width: 1.2px;
            border-color: hue;
            background: (filled || k == 0 || k == 3) ? hue : transparent;
        }
    }
    if kind == "performance": Path {
        width: parent.width;
        height: parent.height;
        viewbox-width: 20;
        viewbox-height: 20;
        commands: "M 4 2 L 18 10 L 4 18 Z";
        stroke: hue;
        stroke-width: 1.5px;
        fill: filled ? hue : transparent;
    }
    if kind == "utility": Rectangle { y: parent.height / 2 - 2.5px; height: 5px; background: hue; }
}

// An idle control is four corner brackets; it fills solid when it is on.
component Brk inherits Rectangle {
    in property <string> label;
    in property <string> sub;
    in property <color> hue: Sig.white;
    in property <bool> on;
    in property <length> size: 13px;
    callback clicked;
    min-width: 44px;
    min-height: 44px;
    background: on ? hue : (ta.pressed ? hue.with-alpha(0.2) : transparent);
    property <color> c: on ? hue : hue.with-alpha(0.75);
    Rectangle { x: 0; y: 0; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: 0; y: 0; width: 1.5px; height: 8px; background: c; }
    Rectangle { x: parent.width - 8px; y: 0; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: parent.width - 1.5px; y: 0; width: 1.5px; height: 8px; background: c; }
    Rectangle { x: 0; y: parent.height - 1.5px; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: 0; y: parent.height - 8px; width: 1.5px; height: 8px; background: c; }
    Rectangle { x: parent.width - 8px; y: parent.height - 1.5px; width: 8px; height: 1.5px; background: c; }
    Rectangle { x: parent.width - 1.5px; y: parent.height - 8px; width: 1.5px; height: 8px; background: c; }
    VerticalLayout {
        alignment: center;
        padding-left: 8px;
        padding-right: 8px;
        Text { text: label; color: on ? Sig.black : hue; font-family: Sig.cond; font-weight: 600; font-size: size; letter-spacing: 1px; horizontal-alignment: center; }
        if sub != "": Text { text: sub; color: on ? Sig.black : Sig.label; font-family: Sig.cond; font-size: 12px; horizontal-alignment: center; }
    }
    ta := TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// A mode word: underlined in its colour when chosen.
component WordTab inherits Rectangle {
    in property <string> label;
    in property <bool> on;
    in property <color> hue: Sig.white;
    callback clicked;
    height: 44px;
    width: t.preferred-width + 20px;
    t := Text { x: 10px; height: parent.height; text: label; color: on ? Sig.white : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 14px; letter-spacing: 1.4px; vertical-alignment: center; }
    Rectangle { x: 10px; y: parent.height - 6px; width: t.width; height: 3px; background: on ? hue : transparent; }
    TouchArea { mouse-cursor: pointer; clicked => { root.clicked(); } }
}

// A continuous control is a column of light with a white needle. The
// amber band is the span a modulation cable can move it; the amber mark
// is where it is right now.
component LightCol inherits Rectangle {
    in property <ControlItem> item;
    in property <color> hue;
    callback changed(float);
    min-width: 44px;
    max-width: 96px;
    property <length> top: 22px;
    property <length> span: self.height - 44px;
    Text { y: 0; width: parent.width; height: 18px; text: item.label; color: item.modulated ? Sig.amber : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; horizontal-alignment: center; overflow: elide; }
    Rectangle {
        x: (parent.width - 8px) / 2;
        y: top;
        width: 8px;
        height: span;
        background: Sig.well;
        Rectangle { y: parent.height * (1 - item.normalized); height: parent.height * item.normalized; background: hue.with-alpha(0.55); }
        if item.modulated: Rectangle { x: -6px; width: 20px; y: parent.height * (1 - item.hi); height: parent.height * (item.hi - item.lo); border-width: 1px; border-color: Sig.amber.with-alpha(0.6); }
        if item.modulated: Rectangle { x: -6px; width: 20px; y: parent.height * (1 - item.live) - 1px; height: 2px; background: Sig.amber; }
    }
    Rectangle { x: (parent.width - 28px) / 2; y: top + span * (1 - item.normalized) - 1px; width: 28px; height: 2px; background: Sig.white; }
    Text { y: parent.height - 18px; width: parent.width; height: 18px; text: item.value; color: Sig.white; font-family: Sig.cond; font-size: 12px; horizontal-alignment: center; overflow: elide; }
    TouchArea {
        mouse-cursor: ns-resize;
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { root.changed(clamp(1 - (self.mouse-y - top) / span, 0, 1)); }
        }
        moved => { if (self.pressed) { root.changed(clamp(1 - (self.mouse-y - top) / span, 0, 1)); } }
    }
}

// The same control laid flat, for wings and lanes.
component LightBar inherits Rectangle {
    in property <ControlItem> item;
    in property <color> hue;
    callback changed(float);
    height: 44px;
    Text { y: 4px; width: parent.width; text: item.label; color: item.modulated ? Sig.amber : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; overflow: elide; }
    Rectangle {
        y: 26px;
        height: 4px;
        background: Sig.well;
        Rectangle { width: parent.width * item.normalized; background: hue; }
        if item.modulated: Rectangle { x: parent.width * item.live - 1px; y: -4px; width: 2px; height: 12px; background: Sig.amber; }
    }
    Rectangle { x: parent.width * item.normalized - 1px; y: 20px; width: 2px; height: 16px; background: Sig.white; }
    TouchArea {
        mouse-cursor: ew-resize;
        pointer-event(e) => {
            if (e.kind == PointerEventKind.down) { root.changed(clamp(self.mouse-x / self.width, 0, 1)); }
        }
        moved => { if (self.pressed) { root.changed(clamp(self.mouse-x / self.width, 0, 1)); } }
    }
}

// Mute and solo, on every app and rig: there for performing.
component MuteSolo inherits HorizontalLayout {
    in property <bool> mute;
    in property <bool> solo;
    callback mute-clicked;
    callback solo-clicked;
    spacing: 6px;
    width: 94px;
    height: 44px;
    Brk { width: 44px; label: "M"; hue: Sig.red; on: mute; clicked => { root.mute-clicked(); } }
    Brk { width: 44px; label: "S"; hue: Sig.white; on: solo; clicked => { root.solo-clicked(); } }
}

// Where you are: HOME > RIG > APP, each step tappable.
component Crumbs inherits HorizontalLayout {
    in property <string> rig;
    in property <string> app;
    in property <color> hue: Sig.white;
    callback home;
    callback rig-clicked;
    alignment: start;
    spacing: 0;
    WordTab { label: "HOME"; on: rig == "" && app == ""; clicked => { root.home(); } }
    if rig != "": Text { text: "›"; color: Sig.idle; font-size: 16px; vertical-alignment: center; }
    if rig != "": WordTab { label: rig; on: app == ""; hue: hue; clicked => { root.rig-clicked(); } }
    if app != "": Text { text: "›"; color: Sig.idle; font-size: 16px; vertical-alignment: center; }
    if app != "": WordTab { label: app; on: true; hue: hue; }
}

// A rig on Home: its name in its colour, what is in it, OPEN, M and S.
component RigBlock inherits Rectangle {
    in property <RigItem> rig;
    callback open;
    callback mute;
    callback solo;
    background: rig.hue.with-alpha(0.08);
    border-width: 1.5px;
    border-color: rig.hue;
    Text { x: 16px; y: 12px; width: parent.width - 48px; text: rig.name; color: rig.hue; font-family: Sig.wide; font-weight: 800; font-size: 22px; overflow: elide; }
    Text { x: 16px; y: 44px; text: rig.single ? "ONE APP" : (rig.count + (rig.count == 1 ? " APP" : " APPS") + (rig.patch ? " · PATCH" : "")); color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
    for t in [rig.titles]: Text { x: 16px; y: 66px; width: parent.width - 48px; height: parent.height - 130px; text: t; color: Sig.white.with-alpha(0.85); font-family: Sig.cond; font-weight: 600; font-size: 13px; wrap: word-wrap; overflow: elide; }
    Rectangle { x: parent.width - 20px; y: 16px; width: 5px; height: parent.height - 84px; background: Sig.well; }
    Rectangle { x: parent.width - 20px; y: 16px + (parent.height - 84px) * (1 - min(rig.peak, 1)); width: 5px; height: (parent.height - 84px) * min(rig.peak, 1); background: rig.mute ? Sig.idle : rig.hue; }
    Brk { x: 16px; y: parent.height - 56px; width: parent.width - 32px - 100px; height: 44px; label: "OPEN"; hue: rig.hue; clicked => { root.open(); } }
    MuteSolo { x: parent.width - 110px; y: parent.height - 56px; mute: rig.mute; solo: rig.solo; mute-clicked => { root.mute(); } solo-clicked => { root.solo(); } }
}

// An app inside a rig: its own colour and live face, three controls, and
// one explicit OPEN; tapping the card itself never swaps anything.
component AppCard inherits Rectangle {
    in property <ModuleItem> m;
    callback open;
    callback set(int, float);
    callback mute;
    callback solo;
    width: 220px;
    height: 220px;
    border-width: 1px;
    border-color: m.hue.with-alpha(0.45);
    KindShape { x: 12px; y: 12px; kind: m.shape; hue: m.hue; filled: m.peak > 0.01; }
    Text { x: 40px; y: 10px; width: parent.width - 56px; height: 24px; text: m.title; color: m.hue; font-family: Sig.wide; font-weight: 800; font-size: 14px; vertical-alignment: center; overflow: elide; }
    Signal { x: 12px; y: 42px; width: parent.width - 24px; height: 56px; item: m; background: Sig.black; }
    for c[i] in m.macros: LightBar {
        visible: i < 3;
        x: 12px + i * (parent.width - 24px + 8px) / 3;
        y: 104px;
        width: (parent.width - 24px - 16px) / 3;
        item: c;
        hue: m.hue;
        changed(v) => { root.set(i, v); }
    }
    Brk { x: 12px; y: parent.height - 56px; width: parent.width - 24px - 100px; height: 44px; label: "OPEN"; hue: m.hue; clicked => { root.open(); } }
    MuteSolo { x: parent.width - 106px; y: parent.height - 56px; mute: m.mute; solo: m.solo; mute-clicked => { root.mute(); } solo-clicked => { root.solo(); } }
}

// A control on an app's own screen: a ring of the app's light.
component ArcKnob inherits Rectangle {
    in property <ControlItem> item;
    in property <color> hue;
    callback changed(float);
    min-width: 88px;
    min-height: 120px;
    property <length> d: min(self.width, self.height - 40px);
    property <float> v: clamp(item.normalized, 0.001, 0.999);
    Rectangle {
        x: (parent.width - d) / 2;
        y: 0;
        width: d;
        height: d;
        Path {
            width: parent.width;
            height: parent.height;
            viewbox-width: 100;
            viewbox-height: 100;
            stroke: Sig.well;
            stroke-width: 7px;
            MoveTo { x: 50 + 42 * cos(135deg); y: 50 + 42 * sin(135deg); }
            ArcTo { x: 50 + 42 * cos(45deg); y: 50 + 42 * sin(45deg); radius-x: 42; radius-y: 42; large-arc: true; sweep: true; }
        }
        Path {
            width: parent.width;
            height: parent.height;
            viewbox-width: 100;
            viewbox-height: 100;
            stroke: item.modulated ? Sig.amber : hue;
            stroke-width: 7px;
            MoveTo { x: 50 + 42 * cos(135deg); y: 50 + 42 * sin(135deg); }
            ArcTo { x: 50 + 42 * cos(135deg + 270deg * v); y: 50 + 42 * sin(135deg + 270deg * v); radius-x: 42; radius-y: 42; large-arc: v > 0.6667; sweep: true; }
        }
        Text { width: parent.width; height: parent.height; text: item.value; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 14px; horizontal-alignment: center; vertical-alignment: center; overflow: elide; }
    }
    Text { y: d + 6px; width: parent.width; text: item.label; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; horizontal-alignment: center; overflow: elide; }
    TouchArea {
        mouse-cursor: ns-resize;
        pointer-event(e) => { if (e.kind == PointerEventKind.down) { root.changed(clamp(1 - self.mouse-y / d, 0, 1)); } }
        moved => { if (self.pressed) { root.changed(clamp(1 - self.mouse-y / d, 0, 1)); } }
    }
}

// The session clock: tempo, the bar, and a light per beat.
component ClockChip inherits Rectangle {
    in property <float> bpm;
    in property <int> bar;
    in property <int> beat;
    width: 156px;
    height: 44px;
    Text { x: 0; width: 52px; height: parent.height; text: round(bpm); color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 18px; vertical-alignment: center; horizontal-alignment: right; }
    Text { x: 56px; y: 6px; text: "BPM"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; }
    Text { x: 56px; y: 22px; text: "BAR " + bar; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; }
    for i in 4: Rectangle {
        x: 108px + i * 12px;
        y: 18px;
        width: 8px;
        height: 8px;
        background: beat == i ? (i == 0 ? Sig.red : Sig.white) : Sig.well;
    }
}

// One level of menus, the same five words on Home, Studio and Mix, and the
// clock always in the corner.
component MenuBar inherits Rectangle {
    in property <int> at;
    // Which of the four modes this page belongs to: 0 rigs, 1 studio,
    // 2 play, 3 system (-1 the main menu itself, no tabs).
    in property <int> mode;
    in property <float> bpm;
    in property <int> bar;
    in property <int> beat;
    in property <string> note;
    // What the pads play right now, always in sight.
    in property <string> pads;
    callback go(int);
    height: 48px;
    background: Sig.black;
    Rectangle { y: parent.height - 1px; height: 1px; background: Sig.line; }
    HorizontalLayout {
        padding-left: 6px;
        padding-right: 12px;
        padding-top: 2px;
        padding-bottom: 2px;
        spacing: 2px;
        // ROVE is the way back to the four modes, from every page.
        Rectangle {
            width: 92px;
            Text { x: 10px; height: parent.height; text: "ROVE"; color: mode < 0 ? Sig.white : Sig.label; font-family: Sig.wide; font-weight: 800; font-size: 16px; letter-spacing: 2px; vertical-alignment: center; }
            if mode >= 0: Text { x: 70px; height: parent.height; text: "›"; color: Sig.idle; font-family: Sig.cond; font-size: 18px; vertical-alignment: center; }
            TouchArea { mouse-cursor: pointer; clicked => { root.go(-1); } }
        }
        if mode == 0: WordTab { label: "RIGS"; on: at == 0; clicked => { root.go(0); } }
        if mode == 0: WordTab { label: "ALL APPS"; on: at == 1; clicked => { root.go(1); } }
        if mode == 1: WordTab { label: "CLIPS"; on: at == 2; hue: Sig.red; clicked => { root.go(2); } }
        if mode == 2: WordTab { label: "PLAY"; on: at == 5; hue: rgb(198, 255, 26); clicked => { root.go(5); } }
        if mode >= 0 && mode <= 2: WordTab { label: "MIX"; on: at == 3; clicked => { root.go(3); } }
        if mode == 3: WordTab { label: "SYSTEM"; on: at == 4; clicked => { root.go(4); } }
        Rectangle { horizontal-stretch: 1; }
        for n in [note]: Text { width: 120px; text: n; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; horizontal-alignment: right; overflow: elide; }
        Rectangle { width: 12px; }
        Rectangle {
            width: 150px;
            for i in 4: Rectangle { x: mod(i, 2) * 7px; y: (parent.height - 13px) / 2 + floor(i / 2) * 7px; width: 6px; height: 6px; background: Sig.white; }
            for p in [pads]: Text { x: 20px; width: parent.width - 20px; height: parent.height; text: p; color: Sig.white; font-family: Sig.cond; font-weight: 600; font-size: 13px; vertical-alignment: center; overflow: elide; }
        }
        ClockChip { bpm: bpm; bar: bar; beat: beat; }
    }
}

// One clip of an instrument. Red while it records, its instrument's colour
// while it plays, a blinking edge while it waits for the bar line; the bar
// along the bottom is where the loop is.
component ClipCell inherits Rectangle {
    in property <ClipItem> c;
    in property <color> hue;
    in property <int> n;
    in property <bool> blink;
    callback pressed;
    property <bool> red: c.status >= 3 || (c.queued && c.status == 0);
    property <color> tint: red ? Sig.red : hue;
    background: c.status == 2 ? hue.with-alpha(ta.pressed ? 0.35 : 0.22) : (c.status >= 3 ? Sig.red.with-alpha(0.28) : (ta.pressed ? Sig.line : Sig.well));
    border-width: c.queued ? (blink ? 2px : 0px) : (c.status == 0 ? 1px : 1.5px);
    border-color: c.queued ? tint : (c.status == 0 ? Sig.line : tint);
    // Small enough for eight in a row: the state is a word only while it
    // records or waits; otherwise a shape (dot empty, square stopped,
    // triangle playing).
    Text {
        x: 8px;
        y: 6px;
        text: c.queued ? "NEXT" : c.status == 3 ? "REC" : c.status == 4 ? "DUB" : "";
        color: c.status >= 3 ? Sig.white : tint;
        font-family: Sig.cond;
        font-weight: 600;
        font-size: 12px;
        letter-spacing: 1px;
    }
    Text { x: parent.width - 18px; y: 6px; text: n; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; }
    if c.status == 0 && !c.queued: Rectangle { x: 8px; y: parent.height - 22px; width: 10px; height: 10px; border-radius: 5px; border-width: 1.5px; border-color: Sig.idle; }
    if c.status == 1: Rectangle { x: 8px; y: parent.height - 22px; width: 10px; height: 10px; background: hue; }
    if c.status == 2 || c.status == 4: Path {
        x: 8px;
        y: parent.height - 24px;
        width: 12px;
        height: 14px;
        viewbox-width: 12;
        viewbox-height: 14;
        fill: tint;
        MoveTo { x: 0; y: 0; }
        LineTo { x: 12; y: 7; }
        LineTo { x: 0; y: 14; }
        Close { }
    }
    if c.status >= 2: Rectangle { x: 0; y: parent.height - 4px; height: 4px; width: parent.width * c.position; background: tint; }
    ta := TouchArea { mouse-cursor: pointer; clicked => { root.pressed(); } }
}

// A channel on the Mix page: its colour on top, a column of light for its
// level with the meter beside it, and M and S at the bottom.
component MixStrip inherits Rectangle {
    in property <StripItem> s;
    // The master has no mute or solo: it is the output itself.
    in property <bool> buttons: true;
    callback level(float);
    callback mute;
    callback solo;
    background: s.hue.with-alpha(0.05);
    Rectangle { height: 4px; y: 0; background: s.hue; }
    Text { x: 6px; y: 10px; width: parent.width - 12px; height: 34px; text: s.title; color: s.hue; font-family: Sig.cond; font-weight: 600; font-size: 13px; wrap: word-wrap; overflow: elide; }
    Text { x: 6px; y: 46px; width: parent.width - 12px; text: s.rig; color: Sig.label; font-family: Sig.cond; font-size: 12px; overflow: elide; }
    property <length> top: 72px;
    property <length> span: self.height - top - 130px;
    Rectangle { x: 14px; y: top; width: 6px; height: span; background: Sig.well;
        Rectangle { y: parent.height * (1 - min(s.peak, 1)); height: parent.height * min(s.peak, 1); background: s.mute ? Sig.idle : (s.peak > 0.98 ? Sig.red : s.hue); }
    }
    Rectangle { x: 30px; y: top; width: parent.width - 44px; height: span; background: Sig.well;
        Rectangle { y: parent.height * (1 - s.level); height: parent.height * s.level; background: s.hue.with-alpha(s.mute ? 0.15 : 0.45); }
    }
    Rectangle { x: 24px; y: top + span * (1 - s.level) - 1px; width: parent.width - 32px; height: 2px; background: Sig.white; }
    Text { x: 0; y: top + span + 4px; width: parent.width; text: round(s.level * 150) + " %"; color: Sig.white; font-family: Sig.cond; font-size: 12px; horizontal-alignment: center; }
    TouchArea {
        x: 0; y: top; width: parent.width; height: span;
        mouse-cursor: ns-resize;
        pointer-event(e) => { if (e.kind == PointerEventKind.down) { root.level(clamp(1 - self.mouse-y / self.height, 0, 1)); } }
        moved => { if (self.pressed) { root.level(clamp(1 - self.mouse-y / self.height, 0, 1)); } }
    }
    if buttons: Brk { x: 6px; y: parent.height - 102px; width: parent.width - 12px; height: 44px; label: "M"; hue: Sig.red; on: s.mute; clicked => { root.mute(); } }
    if buttons: Brk { x: 6px; y: parent.height - 52px; width: parent.width - 12px; height: 44px; label: "S"; hue: Sig.white; on: s.solo; clicked => { root.solo(); } }
}

export component ShellWindow inherits Window {
    title: "ROVE";
    // The device screen at its exact size, plus the pads on the desktop.
    in property <bool> show-pads: true;
    out property <length> screen-width: 960px;
    out property <length> screen-height: 540px;
    width: show-pads ? screen-width + 440px : screen-width;
    height: screen-height;
    background: #050506;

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
    // The outputs of the linking modulator (key, label), when it has several.
    in property <[TargetItem]> link-outputs;
    in-out property <string> link-output;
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
    in-out property <string> save-name;
    // App
    in property <bool> app-open;
    in property <string> app-title;
    in property <[string]> pages;
    in property <int> page;
    in property <int> bank;
    in property <int> banks: 1;
    in property <[ControlItem]> controls;
    in property <[ActionItem]> actions;
    // Pads
    in property <[PadItem]> pad-lights;
    // Play
    in-out property <int> home-tab: 0;   // 0 play, 1 build
    in property <[PedalItem]> pedal-items;
    in property <[LoopItem]> loops;
    in property <[string]> out-devices;
    in property <[string]> in-devices;
    in property <string> cur-output;
    in property <string> cur-input;
    in property <string> cur-channels;
    in property <[string]> midi-ports;
    in property <[FootItem]> foot-items;
    in property <string> settings-note;
    in property <string> loop-base;
    in property <string> input-device;
    in property <float> input-peak;
    in property <int> sound-count;
    in property <string> pads-play;
    in property <string> status;
    in-out property <int> screen: 11;   // 0 home, 1 set, 2 app, 3 pedalboard, 4 busker, 5 settings, 6 dj, 7 rigs, 8 rig, 9 studio, 10 mix, 11 main menu, 12 play
    // Stage and Session
    in property <[RigItem]> rigs;
    in property <[StudioItem]> studio-rows;
    in property <[StripItem]> mix-strips;
    in property <float> studio-bpm: 120;
    in property <int> studio-bar: 1;
    in property <int> studio-beat: 0;
    in property <int> studio-bars: 2;
    in property <bool> studio-click;
    in property <bool> tempo-locked;
    // What a clip tap does: 0 record/play/overdub, 1 undo, 2 clear.
    in-out property <int> clip-mode: 0;
    // The mode the pages belong to: 0 rigs, 1 studio, 2 play, 3 system.
    in-out property <int> main-mode: 0;
    // When clips land: 0 next bar, 1 next beat, 2 now.
    in property <int> studio-launch: 0;
    // Pads launch clips: a 4x4 window, its top-left at this row and clip.
    in-out property <bool> launch-pads;
    in-out property <int> pad-row: 0;
    in-out property <int> pad-clip: 0;
    // PLAY: every instrument, the one the pads play and its arpeggiator.
    in property <[ModuleItem]> play-rows;
    in property <ModuleItem> play-cur;
    in property <bool> play-has-cur;
    in property <ArpItem> arp;
    callback launch(int);
    callback studio-pads(bool, int, int);
    callback arp-set(int, ArpItem);
    callback tempo(float);
    callback bars(int);
    callback click(bool);
    callback clip-pressed(int, int, int);
    callback scene(int);
    callback write(int, bool);
    callback clear-write(int);
    in property <[RowItem]> rows;
    in property <RigItem> cur-rig;
    in property <bool> in-rig;
    in property <float> master-level: 1;
    in-out property <int> home-pane: 0;   // 0 rigs, 1 browse every app
    in-out property <bool> making-rig;
    in-out property <string> rig-name;
    callback set-master(float);
    callback new-rig(string, bool);
    callback enter-rig(int);
    callback edit-rig(int, string, int);
    callback remove-rig(int);
    callback mix-rig(int, bool, bool);
    callback add-alone(string, int);
    in-out property <int> octave: 0;
    in property <int> base-note: 48;

    callback filter();
    callback refresh-picker();
    callback load-targets(int, int);
    callback add(string, int);
    callback add-after(string, int, int);
    callback select(int);
    callback remove(int);
    callback move(int, length, length);
    callback link(int, int, string, string);
    callback unlink-audio(int, int);
    callback unlink-mod(int, string);
    callback depth(int, string, float);
    callback pads(int, bool);
    callback play-pads(int);
    callback mix(int, float, bool, bool);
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
    callback pad-down(int);
    callback pad-up(int);
    callback octave-changed();
    callback all-off;
    callback add-pedal(string, int);
    callback remove-pedal(int);
    callback bypass(int, bool);
    callback live-input(int, bool);
    callback open-busker();
    callback open-dj();
    callback dj-cmd(int, int, float);
    callback dj-set(string, float);
    callback dj-load(int, int);
    callback dj-rescan();
    in property <[DeckItem]> decks;
    in property <float> crossfader;
    in property <[TargetItem]> library;
    in property <string> music-dir;
    property <int> load-deck: -1;
    callback open-settings();
    callback pick-output(string);
    callback pick-input(string);
    callback pick-channels(string);
    callback learn(int);
    callback unlearn(int);
    callback loop-press(int);
    callback loop-act(int, string);
    callback loop-level(int, float);

    function open-picker(mode: int, after: int) {
        picker-mode = mode;
        picker-after = after;
        picker-category = 0;
        root.refresh-picker();
    }
    function pick(c: TileItem) {
        if (picker-mode == 1) { root.add(c.id, c.release); }
        if (picker-mode == 2) { root.add-after(c.id, c.release, picker-after); }
        if (picker-mode == 3) { root.add(c.id, c.release); screen = 2; }
        if (picker-mode == 4) { root.add-pedal(c.id, c.release); }
        picker-mode = 0;
        fs.focus();
    }
    function tap-module(m: ModuleItem) {
        if (link-from >= 0 && link-from != m.id) {
            if (link-from-kind == "modulator") {
                target-to = m.id;
                root.load-targets(link-from, m.id);
            } else {
                root.link(link-from, m.id, "", "");
                link-from = -1;
            }
        } else {
            link-from = -1;
            root.select(m.id);
        }
    }
    // HOME goes back to the page the mode starts on.
    function go-home() {
        root.enter-rig(-1);
        if (main-mode == 1) { screen = 9; }
        else if (main-mode == 2) { screen = 12; }
        else { screen = 7; }
    }
    // The four modes on the main menu.
    function door(m: int) {
        main-mode = m;
        if (m == 0) { menu(0); }
        else if (m == 1) { menu(2); }
        else if (m == 2) { menu(5); }
        else { menu(4); }
    }
    // The top menu: -1 main menu, 0 rigs, 1 all apps, 2 clips, 3 mix,
    // 4 system, 5 play.
    function menu(i: int) {
        // The pads go back to playing when you leave the clips.
        if (launch-pads && i != 2) { launch-pads = false; root.studio-pads(false, pad-row, pad-clip); }
        if (i == -1) { root.enter-rig(-1); screen = 11; }
        else if (i == 0) { home-pane = 0; root.enter-rig(-1); screen = 7; }
        else if (i == 1) { home-pane = 1; root.filter(); root.enter-rig(-1); screen = 7; }
        else if (i == 5) { root.enter-rig(-1); screen = 12; }
        else if (i == 2) { root.enter-rig(-1); screen = 9; }
        else if (i == 3) { root.enter-rig(-1); screen = 10; }
        else { screen = 5; }
    }
    function open-rig(r: RigItem) {
        root.enter-rig(r.id);
        if (r.single && r.first >= 0) { root.select(r.first); root.play-pads(r.first); screen = 2; }
        else if (r.patch) { view-mode = 0; screen = 1; }
        else { screen = 8; }
    }
    function open-full() {
        if (sel.app == "dj") { root.open-dj(); screen = 6; }
        else if (sel.app == "looper") { root.open-busker(); screen = 4; }
        else { root.select(sel.id); screen = 2; }
    }
    function shift-octave(by: int) {
        root.all-off();
        octave = clamp(octave + by, -3, 3);
        root.octave-changed();
    }

    fs := FocusScope {
        key-pressed(e) => {
            if (e.text == Key.Escape) {
                if (target-to >= 0) { target-to = -1; link-from = -1; }
                else if (picker-mode != 0) { picker-mode = 0; }
                else if (saving) { saving = false; }
                else if (link-from >= 0) { link-from = -1; }
                else if (screen == 2 && in-rig && !cur-rig.single) { open-rig(cur-rig); }
                else if (screen == 8 || screen == 1 || screen == 2) { go-home(); }
                else { menu(-1); }
                return accept;
            }
            if (e.text == "z" || e.text == "x") { shift-octave(e.text == "z" ? -1 : 1); return accept; }
            if (!e.repeat) { root.key-down(e.text); }
            accept
        }
        key-released(e) => { root.key-up(e.text); accept }

        // THE SCREEN: exactly the panel's size.
        Rectangle {
            x: 0;
            y: 0;
            width: screen-width;
            height: screen-height;
            background: Theme.bg;
            clip: true;

            VerticalLayout {
                // Header
                Rectangle {
                    height: screen >= 7 || screen == 2 || screen == 5 ? 0px : 56px;
                    visible: screen < 7 && screen != 2 && screen != 5;
                    Rectangle { y: parent.height - 1px; height: 1px; background: Theme.line; }
                    HorizontalLayout {
                        padding-left: 10px;
                        padding-right: 10px;
                        padding-top: 6px;
                        padding-bottom: 6px;
                        spacing: 6px;
                        alignment: start;
                        Rectangle {
                            width: 70px;
                            Text { text: "ROVE"; color: Theme.text; font-size: 19px; font-weight: 700; letter-spacing: 3px; vertical-alignment: center; height: parent.height; }
                            TouchArea { mouse-cursor: pointer; clicked => { go-home(); } }
                        }
                        Button { label: "‹ Home"; clicked => { go-home(); } }
                        if screen == 1 && in-rig: Button { label: cur-rig.name; width: 140px; active: true; }
                        if screen == 1 && in-rig: Button { label: "Chain view"; clicked => { root.edit-rig(cur-rig.id, "", 0); screen = 8; } }
                        Button { label: "Home"; active: screen == 0; clicked => { screen = 0; } }
                        if screen == 3 || pedal-items.length > 0: Button { label: "Pedals"; active: screen == 3; clicked => { screen = 3; } }
                        if screen == 4 || loops.length > 0: Button { label: "Busker"; active: screen == 4; clicked => { root.open-busker(); screen = 4; } }
                        if screen == 6 || decks.length > 0: Button { label: "DJ"; active: screen == 6; clicked => { root.open-dj(); screen = 6; } }
                        Button { label: set-name; width: 140px; active: screen == 1; clicked => { screen = 1; } }
                        if app-open: Button { label: app-title; width: 130px; active: screen == 2; clicked => { screen = 2; } }
                        Rectangle { horizontal-stretch: 1; min-width: 6px; }
                        if screen == 1: Button { label: "Patch"; active: view-mode == 0; clicked => { view-mode = 0; } }
                        if screen == 1: Button { label: "Chains"; active: view-mode == 1; clicked => { view-mode = 1; } }
                        if screen == 1 || (screen == 0 && home-tab == 1): Button { label: "+ Add"; primary: true; clicked => { open-picker(1, -1); } }
                        if screen == 3 || screen == 4: Button { label: "+ Pedal"; primary: true; clicked => { open-picker(4, -1); } }
                        if screen != 2: Button { label: "Save"; clicked => { save-name = set-name; saving = true; } }
                    }
                }

                Rectangle {
                    vertical-stretch: 1;

                    // STUDIO: a row per instrument, eight clips each, all on one clock.
                    if screen == 9: Rectangle {
                        background: Sig.black;
                        MenuBar { y: 0; at: 2; mode: main-mode; pads: launch-pads ? "CLIPS" : pads-play; bpm: studio-bpm; bar: studio-bar; beat: studio-beat; note: status; go(i) => { menu(i); } }
                        Rectangle {
                            y: 48px;
                            height: 64px;
                            Rectangle { y: parent.height - 1px; height: 1px; background: Sig.line; }
                            HorizontalLayout {
                                padding-left: 12px;
                                padding-right: 12px;
                                padding-top: 2px;
                                padding-bottom: 2px;
                                spacing: 14px;
                                VerticalLayout {
                                    Text { height: 14px; text: tempo-locked ? "TEMPO · LOCKED" : "TEMPO"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                    HorizontalLayout {
                                        Brk { width: 44px; label: "−"; size: 18px; hue: tempo-locked ? Sig.idle : Sig.white; clicked => { root.tempo(studio-bpm - 1); } }
                                        Text { width: 60px; text: round(studio-bpm); color: tempo-locked ? Sig.label : Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 20px; horizontal-alignment: center; vertical-alignment: center; }
                                        Brk { width: 44px; label: "+"; size: 18px; hue: tempo-locked ? Sig.idle : Sig.white; clicked => { root.tempo(studio-bpm + 1); } }
                                    }
                                }
                                VerticalLayout {
                                    Text { height: 14px; text: "TAKE · BARS"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                    HorizontalLayout {
                                        for l in [1, 2, 4, 8]: WordTab { label: l; on: studio-bars == l; hue: Sig.red; clicked => { root.bars(l); } }
                                    }
                                }
                                VerticalLayout {
                                    Text { height: 14px; text: "LAUNCH ON"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                    HorizontalLayout {
                                        WordTab { label: "BAR"; on: studio-launch == 0; clicked => { root.launch(0); } }
                                        WordTab { label: "BEAT"; on: studio-launch == 1; clicked => { root.launch(1); } }
                                        WordTab { label: "NOW"; on: studio-launch == 2; clicked => { root.launch(2); } }
                                    }
                                }
                                VerticalLayout {
                                    Text { height: 14px; text: "A TAP"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                    HorizontalLayout {
                                        WordTab { label: "PLAYS"; on: clip-mode == 0; clicked => { clip-mode = 0; } }
                                        WordTab { label: "UNDOES"; on: clip-mode == 1; hue: Sig.amber; clicked => { clip-mode = 1; } }
                                        WordTab { label: "CLEARS"; on: clip-mode == 2; hue: Sig.red; clicked => { clip-mode = 2; } }
                                    }
                                }
                                Rectangle { horizontal-stretch: 1; }
                                Brk { y: 10px; width: 64px; height: 44px; label: "CLICK"; on: studio-click; clicked => { root.click(!studio-click); } }
                                Brk {
                                    y: 10px;
                                    width: 84px;
                                    height: 44px;
                                    label: "PADS";
                                    sub: launch-pads ? "LAUNCH CLIPS" : "PLAY NOTES";
                                    on: launch-pads;
                                    clicked => {
                                        launch-pads = !launch-pads;
                                        pad-row = min(pad-row, max(studio-rows.length - 1, 0));
                                        root.studio-pads(launch-pads, pad-row, pad-clip);
                                    }
                                }
                            }
                        }
                        if studio-rows.length == 0: VerticalLayout {
                            y: 112px;
                            height: parent.height - 168px;
                            padding: 32px;
                            spacing: 8px;
                            alignment: start;
                            Text { text: "NO INSTRUMENTS YET"; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 22px; }
                            Text { text: "Add a synth or a drum machine from RIGS or ALL APPS. Each one gets a row here with eight clips."; color: Sig.label; font-family: Sig.cond; font-size: 14px; wrap: word-wrap; }
                        }
                        Flickable {
                            x: 0;
                            y: 112px;
                            height: parent.height - 168px;
                            content-height: studio-rows.length * 76px + 8px;
                            for r[i] in studio-rows: Rectangle {
                                y: 4px + i * 76px;
                                height: 72px;
                                Rectangle { x: 12px; y: 6px; width: 4px; height: 60px; background: r.hue; }
                                Rectangle { x: 12px; y: 6px + 60px * (1 - min(r.peak, 1)); width: 4px; height: 60px * min(r.peak, 1); background: r.mute ? Sig.idle : Sig.white; }
                                // The name: tap it and the pads play this instrument
                                // (or, launching clips, move the pads' window here).
                                Rectangle {
                                    x: 20px;
                                    y: 6px;
                                    width: 138px;
                                    height: 60px;
                                    background: name-ta.pressed ? Sig.line : transparent;
                                    Text { x: 6px; y: 4px; width: parent.width - 12px; text: r.title; color: r.hue; font-family: Sig.wide; font-weight: 800; font-size: 14px; overflow: elide; }
                                    Text { x: 6px; y: 24px; width: parent.width - 12px; text: r.rig + (r.lanes > 0 ? " · " + r.lanes + " WRITTEN" : ""); color: r.lanes > 0 ? Sig.amber : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; overflow: elide; }
                                    if r.pads && !launch-pads: Rectangle {
                                        x: 6px;
                                        y: 42px;
                                        for k in 4: Rectangle { x: mod(k, 2) * 6px; y: floor(k / 2) * 6px; width: 5px; height: 5px; background: Sig.white; }
                                        Text { x: 18px; y: -2px; text: "ON THE PADS"; color: Sig.white; font-family: Sig.cond; font-weight: 600; font-size: 12px; }
                                    }
                                    name-ta := TouchArea {
                                        mouse-cursor: pointer;
                                        clicked => {
                                            if (launch-pads) { pad-row = i; root.studio-pads(true, pad-row, pad-clip); }
                                            else { root.play-pads(r.source); }
                                        }
                                    }
                                }
                                for c[j] in r.clips: ClipCell {
                                    x: 164px + j * 66px;
                                    y: 6px;
                                    width: 62px;
                                    height: 60px;
                                    c: c;
                                    hue: r.hue;
                                    n: j + 1;
                                    blink: mod(studio-beat, 2) == 0;
                                    pressed => { root.clip-pressed(r.source, j, clip-mode); }
                                }
                                Brk { x: 694px; y: 14px; width: 70px; height: 44px; label: "WRITE"; hue: Sig.amber; on: r.writing; clicked => { root.write(r.source, !r.writing); } }
                                if r.lanes > 0: Brk { x: 768px; y: 14px; width: 52px; height: 44px; label: "ERASE"; hue: Sig.amber; clicked => { root.clear-write(r.source); } }
                                MuteSolo { x: 832px; y: 14px; mute: r.mute; solo: r.solo; mute-clicked => { root.mix(r.source, r.level, !r.mute, r.solo); } solo-clicked => { root.mix(r.source, r.level, r.mute, !r.solo); } }
                            }
                            // Where the pads are on the clip grid while they launch clips.
                            if launch-pads && studio-rows.length > 0: Rectangle {
                                x: 162px + pad-clip * 66px;
                                y: 8px + pad-row * 76px;
                                width: 4 * 66px;
                                height: min(4, studio-rows.length - pad-row) * 76px - 12px;
                                border-width: 2px;
                                border-color: Sig.white;
                            }
                        }
                        Rectangle {
                            y: parent.height - 56px;
                            height: 56px;
                            Rectangle { y: 0; height: 1px; background: Sig.line; }
                            if !launch-pads: Text { x: 26px; y: 0; height: parent.height; text: "SCENES"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; }
                            // Launching clips, move the pads' window between clips 1-4 and 5-8.
                            if launch-pads: Brk { x: 20px; y: 6px; width: 66px; height: 44px; label: "1-4"; on: pad-clip == 0; clicked => { pad-clip = 0; root.studio-pads(true, pad-row, pad-clip); } }
                            if launch-pads: Brk { x: 92px; y: 6px; width: 66px; height: 44px; label: "5-8"; on: pad-clip == 4; clicked => { pad-clip = 4; root.studio-pads(true, pad-row, pad-clip); } }
                            for j in 8: Brk { x: 164px + j * 66px; y: 6px; width: 62px; height: 44px; label: "SCENE"; sub: j + 1; clicked => { root.scene(j); } }
                            Brk { x: 694px; y: 6px; width: 126px; height: 44px; label: "STOP ALL"; hue: Sig.red; clicked => { root.scene(-1); } }
                        }
                    }

                    // MAIN MENU: the four modes.
                    if screen == 11: Rectangle {
                        background: Sig.black;
                        MenuBar { y: 0; at: -1; mode: -1; pads: pads-play; bpm: studio-bpm; bar: studio-bar; beat: studio-beat; note: status; go(i) => { menu(i); } }
                        for d[k] in [
                            { name: "STUDIO", mode: 1, hue: Sig.red, about: "Loop what you play. Record every instrument and drum machine into clips on one clock, launch them in scenes, write control moves on the fly.", now: studio-rows.length + " INSTRUMENTS" },
                            { name: "PLAY", mode: 2, hue: rgb(198, 255, 26), about: "Just play. Pick any loaded instrument, the pads play it, with an arpeggiator on the clock.", now: play-rows.length + " INSTRUMENTS" },
                            { name: "RIGS", mode: 0, hue: Sig.white, about: "Build. Rigs of apps as chains or as a modular patch, and every app on the device to add.", now: rigs.length + " RIGS · " + modules.length + " APPS" },
                            { name: "SYSTEM", mode: 3, hue: Sig.label, about: "Audio in and out, MIDI, pedals and the device.", now: input-device == "" ? "AUDIO · MIDI · PEDALS" : input-device },
                        ]: Brk {
                            x: 16px + k * 236px;
                            y: 64px;
                            width: 224px;
                            height: parent.height - 84px;
                            hue: d.hue;
                            clicked => { door(d.mode); }
                            Rectangle { x: 18px; y: 22px; width: 36px; height: 4px; background: d.hue; }
                            Text { x: 18px; y: 40px; text: d.name; color: d.hue; font-family: Sig.wide; font-weight: 800; font-size: 26px; }
                            Text { x: 18px; y: 86px; width: parent.width - 36px; text: d.about; color: Sig.white; font-family: Sig.cond; font-size: 14px; wrap: word-wrap; }
                            Text { x: 18px; y: parent.height - 36px; width: parent.width - 36px; text: d.now; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; overflow: elide; }
                        }
                    }

                    // PLAY: the loaded instruments one at a time, on the pads.
                    if screen == 12: Rectangle {
                        background: Sig.black;
                        MenuBar { y: 0; at: 5; mode: main-mode; pads: pads-play; bpm: studio-bpm; bar: studio-bar; beat: studio-beat; note: play-rows.length + " INSTRUMENTS"; go(i) => { menu(i); } }
                        if play-rows.length == 0: VerticalLayout {
                            y: 48px;
                            height: parent.height - 48px;
                            padding: 32px;
                            spacing: 8px;
                            alignment: start;
                            Text { text: "NO INSTRUMENTS LOADED"; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 22px; }
                            Text { text: "Load a synth or a drum machine from RIGS or ALL APPS and it shows up here to play."; color: Sig.label; font-family: Sig.cond; font-size: 14px; wrap: word-wrap; }
                        }
                        Flickable {
                            x: 0;
                            y: 48px;
                            width: 330px;
                            height: parent.height - 48px;
                            content-height: play-rows.length * 64px + 16px;
                            for m[i] in play-rows: Rectangle {
                                x: 12px;
                                y: 8px + i * 64px;
                                width: 306px;
                                height: 58px;
                                background: m.pads ? Sig.well : (row-ta.pressed ? Sig.line : transparent);
                                Rectangle { x: 0; y: 0; width: 4px; height: parent.height; background: m.hue; }
                                Text { x: 16px; y: 8px; width: parent.width - 28px; text: m.title; color: m.pads ? m.hue : Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 14px; overflow: elide; }
                                Text { x: 16px; y: 32px; width: parent.width - 28px; text: m.pads ? "ON THE PADS" : "TAP TO PLAY"; color: m.pads ? Sig.white : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                row-ta := TouchArea { mouse-cursor: pointer; clicked => { root.play-pads(m.id); } }
                            }
                        }
                        Rectangle { x: 330px; y: 48px; width: 1px; height: parent.height - 48px; background: Sig.line; }
                        if play-has-cur: Rectangle {
                            x: 346px;
                            y: 48px;
                            width: parent.width - 358px;
                            height: parent.height - 48px;
                            Text { x: 0; y: 12px; width: parent.width - 150px; text: play-cur.title; color: play-cur.hue; font-family: Sig.wide; font-weight: 800; font-size: 22px; overflow: elide; }
                            Brk { x: parent.width - 140px; y: 8px; width: 140px; height: 44px; label: "OPEN FULL APP"; clicked => { root.select(play-cur.id); screen = 2; } }
                            for c[i] in play-cur.macros: ArcKnob {
                                visible: i < 4;
                                x: i * 146px;
                                y: 64px;
                                width: 136px;
                                height: 130px;
                                item: c;
                                hue: play-cur.hue;
                                changed(v) => { root.macro(play-cur.id, i, v); }
                            }
                            Rectangle { x: 0; y: 206px; width: parent.width; height: 1px; background: Sig.line; }
                            Brk { x: 0; y: 222px; width: 84px; height: 44px; label: "ARP"; sub: arp.on ? "ON" : "OFF"; hue: rgb(198, 255, 26); on: arp.on; clicked => { root.arp-set(play-cur.id, { on: !arp.on, rate: arp.rate, mode: arp.mode, octaves: arp.octaves, gate: arp.gate, hold: arp.hold }); } }
                            Brk { x: 92px; y: 222px; width: 84px; height: 44px; label: "HOLD"; on: arp.hold; clicked => { root.arp-set(play-cur.id, { on: arp.on, rate: arp.rate, mode: arp.mode, octaves: arp.octaves, gate: arp.gate, hold: !arp.hold }); } }
                            VerticalLayout {
                                x: 200px;
                                y: 208px;
                                Text { height: 14px; text: "RATE"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                HorizontalLayout {
                                    for n[k] in ["1/4", "1/8", "1/16", "1/32"]: WordTab { label: n; on: arp.rate == k; hue: rgb(198, 255, 26); clicked => { root.arp-set(play-cur.id, { on: arp.on, rate: k, mode: arp.mode, octaves: arp.octaves, gate: arp.gate, hold: arp.hold }); } }
                                }
                            }
                            VerticalLayout {
                                x: 0;
                                y: 284px;
                                Text { height: 14px; text: "ORDER"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                HorizontalLayout {
                                    for n[k] in ["UP", "DOWN", "UP DOWN", "RANDOM", "AS PLAYED"]: WordTab { label: n; on: arp.mode == k; hue: rgb(198, 255, 26); clicked => { root.arp-set(play-cur.id, { on: arp.on, rate: arp.rate, mode: k, octaves: arp.octaves, gate: arp.gate, hold: arp.hold }); } }
                                }
                            }
                            VerticalLayout {
                                x: 0;
                                y: 360px;
                                Text { height: 14px; text: "OCTAVES"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                HorizontalLayout {
                                    for n in [1, 2, 3]: WordTab { label: n; on: arp.octaves == n; hue: rgb(198, 255, 26); clicked => { root.arp-set(play-cur.id, { on: arp.on, rate: arp.rate, mode: arp.mode, octaves: n, gate: arp.gate, hold: arp.hold }); } }
                                }
                            }
                            VerticalLayout {
                                x: 200px;
                                y: 360px;
                                Text { height: 14px; text: "GATE"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                                HorizontalLayout {
                                    for g in [25, 50, 75, 100]: WordTab { label: g + "%"; on: round(arp.gate * 100) == g; hue: rgb(198, 255, 26); clicked => { root.arp-set(play-cur.id, { on: arp.on, rate: arp.rate, mode: arp.mode, octaves: arp.octaves, gate: g / 100, hold: arp.hold }); } }
                                }
                            }
                            Text { x: 0; y: parent.height - 30px; width: parent.width; text: arp.on ? "Hold pads: the arpeggio plays them on the studio clock, " + round(studio-bpm) + " BPM." : "The pads play this instrument. Switch ARP on to arpeggiate what you hold."; color: Sig.label; font-family: Sig.cond; font-size: 13px; overflow: elide; }
                        }
                    }

                    // MIX: every channel, grouped by rig, and the master.
                    if screen == 10: Rectangle {
                        background: Sig.black;
                        MenuBar { y: 0; at: 3; mode: main-mode; pads: pads-play; bpm: studio-bpm; bar: studio-bar; beat: studio-beat; note: mix-strips.length + " CHANNELS"; go(i) => { menu(i); } }
                        Flickable {
                            x: 0;
                            y: 48px;
                            width: parent.width - 112px;
                            height: parent.height - 48px;
                            content-width: mix-strips.length * 94px + 24px;
                            for st[i] in mix-strips: MixStrip {
                                x: 12px + i * 94px;
                                y: 10px;
                                width: 88px;
                                height: parent.height - 20px;
                                s: st;
                                level(v) => { root.mix(st.id, v * 1.5, st.mute, st.solo); }
                                mute => { root.mix(st.id, st.level * 1.5, !st.mute, st.solo); }
                                solo => { root.mix(st.id, st.level * 1.5, st.mute, !st.solo); }
                            }
                        }
                        Rectangle { x: parent.width - 112px; y: 48px; width: 1px; height: parent.height - 48px; background: Sig.line; }
                        MixStrip {
                            x: parent.width - 100px;
                            y: 58px;
                            width: 88px;
                            height: parent.height - 68px;
                            buttons: false;
                            s: { id: -1, title: "MASTER", rig: "", hue: Sig.white, level: master-level / 1.5, mute: false, solo: false, peak: 0, first: true };
                            level(v) => { root.set-master(v * 1.5); }
                        }
                    }

                    // HOME: every rig, and a place to browse every app.
                    if screen == 7: Rectangle {
                        background: Sig.black;
                        MenuBar {
                            y: 0;
                            at: home-pane;
                            mode: main-mode;
                            pads: pads-play;
                            bpm: studio-bpm;
                            bar: studio-bar;
                            beat: studio-beat;
                            note: rigs.length + " RIGS · " + modules.length + " APPS";
                            go(i) => { menu(i); }
                        }
                        if home-pane == 0: Flickable {
                            y: 48px;
                            height: parent.height - 48px;
                            content-height: ceil((rigs.length + 1) / 3) * 222px + 24px;
                            for r[i] in rigs: RigBlock {
                                x: 16px + mod(i, 3) * 312px;
                                y: 12px + floor(i / 3) * 222px;
                                width: 300px;
                                height: 210px;
                                rig: r;
                                open => { open-rig(r); }
                                mute => { root.mix-rig(r.id, !r.mute, r.solo); }
                                solo => { root.mix-rig(r.id, r.mute, !r.solo); }
                            }
                            Brk {
                                x: 16px + mod(rigs.length, 3) * 312px;
                                y: 12px + floor(rigs.length / 3) * 222px;
                                width: 300px;
                                height: 210px;
                                label: "+ NEW RIG";
                                sub: "chain or patch";
                                hue: Sig.label;
                                size: 16px;
                                clicked => { rig-name = ""; making-rig = true; }
                            }
                        }
                        if home-pane == 1: Rectangle {
                            y: 48px;
                            height: parent.height - 48px;
                            Field { x: 16px; y: 10px; width: 360px; placeholder: "Search " + app-count + " apps"; text <=> root.search; edited(t) => { root.filter(); } }
                            HorizontalLayout {
                                x: 392px;
                                y: 10px;
                                height: 44px;
                                alignment: start;
                                WordTab { label: "ALL"; on: shelf-kind == 0; clicked => { shelf-kind = 0; root.filter(); } }
                                WordTab { label: "SOUNDS"; on: shelf-kind == 1; clicked => { shelf-kind = 1; root.filter(); } }
                                WordTab { label: "EFFECTS"; on: shelf-kind == 2; clicked => { shelf-kind = 2; root.filter(); } }
                                WordTab { label: "MODULATORS"; on: shelf-kind == 3; clicked => { shelf-kind = 3; root.filter(); } }
                            }
                            Flickable {
                                y: 64px;
                                height: parent.height - 64px;
                                content-height: apps.length * 64px;
                                for a[i] in apps: Rectangle {
                                    x: 16px;
                                    y: i * 64px;
                                    width: parent.width - 32px;
                                    height: 64px;
                                    Rectangle { y: parent.height - 1px; height: 1px; background: Sig.line; }
                                    KindShape { x: 0; y: 22px; kind: a.kind == "synth" ? "sound" : a.kind; hue: Sig.white; }
                                    Text { x: 32px; y: 10px; width: 300px; text: a.title; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 14px; overflow: elide; }
                                    Text { x: 32px; y: 34px; width: 300px; text: a.category; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; overflow: elide; }
                                    Text { x: 350px; y: 10px; width: parent.width - 350px - 230px; height: 44px; text: a.about; color: Sig.label; font-size: 12px; wrap: word-wrap; overflow: elide; }
                                    Brk { x: parent.width - 216px; y: 10px; width: 100px; height: 44px; label: "OPEN"; sub: "on its own"; clicked => { root.add-alone(a.id, a.release); screen = 2; } }
                                    Brk { x: parent.width - 108px; y: 10px; width: 108px; height: 44px; label: "+ RIG"; sub: "a new rig"; hue: Sig.label; clicked => { root.new-rig(a.title, false); root.add(a.id, a.release); screen = 8; } }
                                }
                            }
                        }
                        if making-rig: Rectangle {
                            background: Sig.black;
                            TouchArea { }
                            Text { x: 40px; y: 40px; text: "NEW RIG"; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 28px; }
                            Field { x: 40px; y: 96px; width: 420px; placeholder: "Name it (or leave it, it can change)"; text <=> root.rig-name; }
                            Brk {
                                x: 40px;
                                y: 170px;
                                width: 420px;
                                height: 160px;
                                label: "CHAIN";
                                sub: "apps in a row: the sound flows left to right";
                                size: 22px;
                                clicked => { root.new-rig(rig-name, false); making-rig = false; screen = 8; }
                            }
                            Brk {
                                x: 490px;
                                y: 170px;
                                width: 420px;
                                height: 160px;
                                label: "PATCH";
                                sub: "modular: cable anything to anything";
                                hue: Sig.amber;
                                size: 22px;
                                clicked => { root.new-rig(rig-name, true); making-rig = false; view-mode = 0; screen = 1; }
                            }
                            Brk { x: 40px; y: 360px; width: 140px; height: 48px; label: "CANCEL"; hue: Sig.label; clicked => { making-rig = false; } }
                            Text { x: 200px; y: 372px; text: "A rig can switch between chain and patch any time."; color: Sig.label; font-size: 13px; }
                        }
                    }

                    // A RIG: its apps in signal order, each with OPEN, M and S.
                    if screen == 8: Rectangle {
                        background: Sig.black;
                        Rectangle {
                            y: 0;
                            height: 48px;
                            Rectangle { y: parent.height - 1px; height: 1px; background: Sig.line; }
                            HorizontalLayout {
                                padding-left: 6px;
                                padding-right: 12px;
                                spacing: 6px;
                                padding-top: 2px; padding-bottom: 2px;
                                Crumbs { rig: cur-rig.name; hue: cur-rig.hue; home => { go-home(); } }
                                Rectangle { horizontal-stretch: 1; }
                                WordTab { label: "CHAIN"; on: true; hue: cur-rig.hue; }
                                WordTab { label: "PATCH"; clicked => { root.edit-rig(cur-rig.id, "", 1); view-mode = 0; screen = 1; } }
                                Brk { width: 92px; label: "+ ADD"; hue: cur-rig.hue; clicked => { open-picker(1, -1); } }
                                MuteSolo { mute: cur-rig.mute; solo: cur-rig.solo; mute-clicked => { root.mix-rig(cur-rig.id, !cur-rig.mute, cur-rig.solo); } solo-clicked => { root.mix-rig(cur-rig.id, cur-rig.mute, !cur-rig.solo); } }
                            }
                        }
                        if rows.length == 0: VerticalLayout {
                            y: 48px;
                            height: parent.height - 48px;
                            alignment: center;
                            padding: 40px;
                            spacing: 14px;
                            Text { text: "AN EMPTY RIG"; color: cur-rig.hue; font-family: Sig.wide; font-weight: 800; font-size: 22px; }
                            Text { text: "Add a sound, then the effects it goes through. Every app keeps running when you leave."; color: Sig.label; font-size: 14px; wrap: word-wrap; }
                            HorizontalLayout { alignment: start; Brk { width: 160px; height: 48px; label: "+ ADD AN APP"; hue: cur-rig.hue; clicked => { open-picker(1, -1); } } }
                        }
                        Flickable {
                            y: 56px;
                            height: parent.height - 56px;
                            content-height: rows.length * 236px + 8px;
                            for row[ri] in rows: Flickable {
                                x: 0;
                                y: ri * 236px;
                                width: parent.width;
                                height: 228px;
                                content-width: row.cards.length * 252px + 32px;
                                for c[k] in row.cards: Rectangle {
                                    x: 16px + k * 252px;
                                    y: 4px;
                                    width: 252px;
                                    height: 220px;
                                    AppCard {
                                        x: 0;
                                        y: 0;
                                        m: c;
                                        open => { root.select(c.id); root.play-pads(c.id); screen = 2; }
                                        set(i, v) => { root.macro(c.id, i, v); }
                                        mute => { root.mix(c.id, c.level, !c.mute, c.solo); }
                                        solo => { root.mix(c.id, c.level, c.mute, !c.solo); }
                                    }
                                    if k + 1 < row.cards.length && !row.mods: Rectangle { x: 224px; y: 68px; width: 24px; height: 2px; background: c.hue.with-alpha(0.7); }
                                }
                            }
                        }
                    }

                    // AN APP: its own colour, its own live picture, its controls as
                    // rings of its light, in the shared frame (path on top, M and S).
                    if screen == 2: Rectangle {
                        background: Sig.black;
                        if !app-open || !has-sel: Text { x: 40px; y: 80px; text: "Open an app from a rig or from All apps."; color: Sig.label; font-size: 16px; }
                        if app-open && has-sel: Rectangle {
                            Rectangle {
                                x: -200px;
                                y: -100px;
                                width: 900px;
                                height: 700px;
                                background: @radial-gradient(circle, sel.hue.with-alpha(0.13) 0%, transparent 60%);
                            }
                            HorizontalLayout {
                                y: 0;
                                height: 48px;
                                padding-left: 6px;
                                padding-right: 12px;
                                spacing: 6px;
                                padding-top: 2px; padding-bottom: 2px;
                                Crumbs { rig: in-rig && !cur-rig.single ? cur-rig.name : ""; app: app-title; hue: sel.hue; home => { go-home(); } rig-clicked => { open-rig(cur-rig); } }
                                Rectangle { horizontal-stretch: 1; }
                                if banks > 1: Brk { width: 100px; label: "BANK " + (bank + 1) + "/" + banks; hue: sel.hue; clicked => { root.bank-selected(Math.mod(bank + 1, banks)); } }
                                Brk { width: 70px; label: "PADS"; hue: sel.hue; on: sel.pads; clicked => { if (sel.pads) { root.pads(sel.id, false); } else { root.play-pads(sel.id); } } }
                                MuteSolo { mute: sel.mute; solo: sel.solo; mute-clicked => { root.mix(sel.id, sel.level, !sel.mute, sel.solo); } solo-clicked => { root.mix(sel.id, sel.level, sel.mute, !sel.solo); } }
                            }
                            Text { x: 16px; y: 52px; width: 520px; text: app-title; color: sel.hue; font-family: Sig.wide; font-weight: 800; font-size: 38px; overflow: elide; }
                            Text { x: 18px; y: 100px; width: 400px; text: sel.about; color: Sig.label; font-size: 12px; overflow: elide; }
                            HorizontalLayout {
                                x: 540px;
                                y: 52px;
                                width: 410px;
                                height: 44px;
                                alignment: end;
                                for p[i] in pages: WordTab { label: p; on: i == page; hue: sel.hue; clicked => { root.page-selected(i); } }
                            }
                            Signal { x: 16px; y: 126px; width: 400px; height: 220px; item: sel; big: true; background: transparent; }
                            for c[i] in controls: ArcKnob {
                                visible: i < 8;
                                x: 440px + mod(i, 4) * 128px;
                                y: 116px + floor(i / 4) * 168px;
                                width: 120px;
                                height: 150px;
                                item: c;
                                hue: sel.hue;
                                changed(v) => { root.control(i, v); }
                            }
                            HorizontalLayout {
                                x: 16px;
                                y: 360px;
                                width: 400px;
                                height: 120px;
                                LightCol {
                                    max-width: 60px;
                                    item: { label: "LEVEL", value: round(sel.level * 100) + " %", normalized: sel.level / 1.5, live: 0, modulated: false, lo: 0, hi: 0 };
                                    hue: sel.hue;
                                    changed(v) => { root.mix(sel.id, v * 1.5, sel.mute, sel.solo); }
                                }
                                Rectangle { horizontal-stretch: 1; }
                            }
                            HorizontalLayout {
                                x: 440px;
                                y: 470px;
                                width: 500px;
                                height: 48px;
                                spacing: 8px;
                                alignment: start;
                                for a in actions: Brk { label: a.title; hue: sel.hue; clicked => { root.action(a.id); } }
                            }
                        }
                    }

                    // HOME, Play: big doors to apps you just play.
                    if screen == 0 && home-tab == 0: VerticalLayout {
                        padding: 12px;
                        spacing: 10px;
                        HorizontalLayout {
                            height: Theme.touch;
                            spacing: 6px;
                            Button { label: "Play"; active: true; }
                            Button { label: "Build"; clicked => { home-tab = 1; } }
                            Rectangle { horizontal-stretch: 1; }
                            Button { label: "Settings"; clicked => { root.open-settings(); screen = 5; } }
                        }
                        HorizontalLayout {
                            spacing: 10px;
                            vertical-stretch: 1;
                            for door[n] in [
                                { title: "Pedalboard", about: "Guitar, mic or line through a row of pedals. Stomp to switch.", foot: input-device == "" ? "No audio input found" : input-device, tint: Theme.cool },
                                { title: "Busker", about: "Your pedals into four loops. Record, overdub, play on top.", foot: "4 loops, always in time", tint: Theme.rec },
                                { title: "DJ", about: "Two decks and a mixer. Load tracks, cue, loop, blend.", foot: "Music from " + music-dir, tint: Theme.play },
                                { title: "Keys", about: "Pick a sound and play it from the pads. No cables, no setup.", foot: sound-count + " sounds", tint: Theme.sand },
                                { title: "Build", about: "Sets, cables and every app: stack sounds, modulate, go deep.", foot: sets.length + " saved sets", tint: Theme.accent },
                            ]: Rectangle {
                                // Five equal doors, whatever their drawings want.
                                width: (parent.width - 4 * 10px) / 5;
                                clip: true;
                                border-radius: 16px;
                                background: door-ta.pressed ? Theme.line : (door-ta.has-hover ? Theme.hover : Theme.panel);
                                border-width: 1px;
                                border-color: door-ta.has-hover ? door.tint : Theme.line;
                                Rectangle { x: 0; y: 0; width: parent.width; height: 6px; border-radius: 3px; background: door.tint; }
                                VerticalLayout {
                                    padding: 18px;
                                    spacing: 10px;
                                    // A small drawing of what is behind the door.
                                    Rectangle {
                                        height: 130px;
                                        if n == 0: HorizontalLayout {
                                            spacing: 10px;
                                            alignment: start;
                                            for k in 3: Rectangle {
                                                width: 38px;
                                                border-radius: 8px;
                                                background: Theme.raised;
                                                border-width: 2px;
                                                border-color: k == 1 ? Theme.line : door.tint;
                                                Rectangle { y: 14px; width: 12px; height: 12px; border-radius: 6px; background: k == 1 ? Theme.line : Theme.accent; }
                                                Rectangle { y: parent.height - 40px; width: 28px; height: 28px; border-radius: 6px; background: Theme.line; }
                                            }
                                        }
                                        if n == 1: HorizontalLayout {
                                            spacing: 8px;
                                            alignment: start;
                                            for k in 4: VerticalLayout {
                                                spacing: 8px;
                                                width: 28px;
                                                alignment: center;
                                                Rectangle { width: 28px; height: 6px; border-radius: 3px; background: Theme.line; Rectangle { x: 0; width: parent.width * (k == 0 ? 0.7 : k == 1 ? 0.35 : 0); border-radius: 3px; background: k == 0 ? Theme.play : door.tint; } }
                                                Rectangle {
                                                    width: 28px;
                                                    height: 28px;
                                                    border-radius: 14px;
                                                    background: Theme.raised;
                                                    border-width: 3px;
                                                    border-color: k == 0 ? Theme.play : k == 1 ? door.tint : Theme.line;
                                                }
                                            }
                                        }
                                        if n == 2: VerticalLayout {
                                            spacing: 10px;
                                            alignment: center;
                                            for k in 2: Path {
                                                height: 44px;
                                                viewbox-width: 100;
                                                viewbox-height: 40;
                                                fit: fill;
                                                commands: k == 0 ? "M0 20 L10 8 L20 30 L30 4 L40 34 L50 12 L60 26 L70 6 L80 32 L90 14 L100 20" : "M0 20 L12 14 L22 28 L34 10 L44 30 L56 16 L66 24 L78 8 L88 28 L100 20";
                                                stroke: k == 0 ? door.tint : Theme.cool;
                                                stroke-width: 2px;
                                            }
                                        }
                                        if n == 3: GridLayout {
                                            spacing: 6px;
                                            width: 130px;
                                            for r in 4: Row {
                                                for c in 4: Rectangle {
                                                    border-radius: 5px;
                                                    background: (r == 3 && c == 0) || (r == 1 && c == 2) ? door.tint : door.tint.with-alpha(0.3);
                                                }
                                            }
                                        }
                                        if n == 4: Rectangle {
                                            Path {
                                                width: 180px;
                                                height: 130px;
                                                viewbox-width: 220;
                                                viewbox-height: 130;
                                                commands: "M 70 30 C 110 30 100 95 140 95 M 70 30 C 110 30 110 40 150 40";
                                                stroke: door.tint;
                                                stroke-width: 2px;
                                            }
                                            Rectangle { x: 0; y: 10px; width: 70px; height: 40px; border-radius: 8px; background: Theme.raised; border-width: 2px; border-color: Theme.text; }
                                            Rectangle { x: 140px; y: 75px; width: 70px; height: 40px; border-radius: 8px; background: Theme.raised; border-width: 2px; border-color: Theme.cool; }
                                            Rectangle { x: 150px; y: 20px; width: 60px; height: 36px; border-radius: 8px; background: Theme.raised; border-width: 2px; border-color: door.tint; }
                                        }
                                    }
                                    Text { text: door.title; color: Theme.text; font-size: 24px; font-weight: 700; overflow: elide; }
                                    Text { text: door.about; color: Theme.dim; font-size: 15px; wrap: word-wrap; }
                                    Rectangle { vertical-stretch: 1; }
                                    Text { text: door.foot; color: door.tint; font-size: 13px; overflow: elide; }
                                }
                                door-ta := TouchArea {
                                    mouse-cursor: pointer;
                                    clicked => {
                                        if (n == 0) { screen = 3; }
                                        if (n == 1) { root.open-busker(); screen = 4; }
                                        if (n == 2) { root.open-dj(); screen = 6; }
                                        if (n == 3) { open-picker(3, -1); }
                                        if (n == 4) { home-tab = 1; }
                                    }
                                }
                            }
                        }
                    }

                    // HOME, Build: saved sets on top, every installed app below.
                    if screen == 0 && home-tab == 1: VerticalLayout {
                        padding: 12px;
                        spacing: 10px;
                        HorizontalLayout {
                            height: Theme.touch;
                            spacing: 6px;
                            Button { label: "Play"; clicked => { home-tab = 0; } }
                            Button { label: "Build"; active: true; }
                            Rectangle { horizontal-stretch: 1; }
                            Button { label: "Settings"; clicked => { root.open-settings(); screen = 5; } }
                        }
                        HorizontalLayout {
                            height: 60px;
                            spacing: 8px;
                            Rectangle {
                                width: 176px;
                                border-radius: Theme.radius;
                                background: cur.has-hover ? Theme.hover : Theme.raised;
                                border-width: 2px;
                                border-color: Theme.accent;
                                VerticalLayout {
                                    padding-left: 12px;
                                    alignment: center;
                                    spacing: 1px;
                                    Text { text: "OPEN SET"; color: Theme.accent; font-size: 12px; letter-spacing: 1px; }
                                    Text { text: set-name; color: Theme.text; font-size: 16px; font-weight: 600; overflow: elide; }
                                }
                                cur := TouchArea { mouse-cursor: pointer; clicked => { screen = 1; } }
                            }
                            Flickable {
                                horizontal-stretch: 1;
                                content-width: sets.length * 156px;
                                HorizontalLayout {
                                    spacing: 8px;
                                    alignment: start;
                                    for s in sets: Rectangle {
                                        width: 148px;
                                        border-radius: Theme.radius;
                                        background: st.has-hover ? Theme.hover : Theme.panel;
                                        border-width: st.has-hover ? 2px : 1px;
                                        border-color: st.has-hover ? Theme.accent : Theme.line;
                                        VerticalLayout {
                                            padding-left: 12px;
                                            alignment: center;
                                            spacing: 1px;
                                            Text { text: "SAVED"; color: Theme.dim; font-size: 12px; letter-spacing: 1px; }
                                            Text { text: s; color: Theme.text; font-size: 16px; font-weight: 600; overflow: elide; }
                                        }
                                        st := TouchArea { mouse-cursor: pointer; clicked => { root.load-set(s); screen = 1; } }
                                    }
                                }
                            }
                            Button { label: "+ New set"; width: 110px; clicked => { root.new-set(); screen = 1; } }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            height: Theme.touch;
                            Text { text: "Apps"; color: Theme.text; font-size: 18px; font-weight: 600; vertical-alignment: center; }
                            Text { text: app-count; color: Theme.dim; font-size: 13px; vertical-alignment: center; width: 32px; }
                            Button { label: "All"; active: shelf-kind == 0; clicked => { shelf-kind = 0; root.filter(); } }
                            Button { label: "Sounds"; active: shelf-kind == 1; clicked => { shelf-kind = 1; root.filter(); } }
                            Button { label: "Effects"; active: shelf-kind == 2; clicked => { shelf-kind = 2; root.filter(); } }
                            Button { label: "Modulators"; active: shelf-kind == 3; clicked => { shelf-kind = 3; root.filter(); } }
                            Rectangle { horizontal-stretch: 1; }
                            Field { width: 200px; placeholder: "Search"; edited(t) => { search = t; root.filter(); } }
                        }
                        ScrollView {
                            vertical-stretch: 1;
                            VerticalLayout {
                                spacing: 8px;
                                padding-right: 12px;
                                for row in Math.ceil(apps.length / 3): HorizontalLayout {
                                    spacing: 8px;
                                    for col in 3: Rectangle {
                                        property <int> i: row * 3 + col;
                                        horizontal-stretch: 1;
                                        height: 68px;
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
                            // Not flicked by the Flickable itself: it would take
                            // a drag that starts on a module. Drag empty space
                            // (or scroll) to move around instead.
                            if view-mode == 0: patch-view := Flickable {
                                content-width: 6000px;
                                content-height: 4000px;
                                interactive: false;
                                Rectangle {
                                    width: 6000px;
                                    height: 4000px;
                                    background: Theme.bg;
                                    TouchArea {
                                        mouse-cursor: self.pressed ? grabbing : default;
                                        clicked => { link-from = -1; fs.focus(); }
                                        moved => {
                                            if (self.pressed) {
                                                patch-view.content-x = clamp(patch-view.content-x + self.mouse-x - self.pressed-x, patch-view.width - 6000px, 0);
                                                patch-view.content-y = clamp(patch-view.content-y + self.mouse-y - self.pressed-y, patch-view.height - 4000px, 0);
                                            }
                                        }
                                        scroll-event(e) => {
                                            patch-view.content-x = clamp(patch-view.content-x + e.delta-x, patch-view.width - 6000px, 0);
                                            patch-view.content-y = clamp(patch-view.content-y + e.delta-y, patch-view.height - 4000px, 0);
                                            accept
                                        }
                                    }
                                    for c in cables: Path {
                                        x: c.bx * 1px;
                                        y: c.by * 1px;
                                        width: c.bw * 1px;
                                        height: c.bh * 1px;
                                        viewbox-x: 0;
                                        viewbox-y: 0;
                                        viewbox-width: c.bw;
                                        viewbox-height: c.bh;
                                        commands: c.path;
                                        // A modulation cable glows with its signal.
                                        stroke: c.kind == "mod" ? Theme.accent.with-alpha(0.3 + 0.7 * min(1, abs(c.signal) * 2)) : Theme.text.with-alpha(0.35 + 0.6 * min(1, c.signal * 2));
                                        // Audio cables brighten and thicken with the level passing through.
                                        stroke-width: c.kind == "mod" ? 2px + 2px * min(1, abs(c.signal) * 2) : 2px + 2px * min(1, c.signal * 2);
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
                                text: "An empty set. Tap + Add.";
                                color: Theme.dim; font-size: 18px; horizontal-alignment: center; vertical-alignment: center;
                            }
                            if view-mode == 0: Rectangle {
                                x: 10px;
                                y: parent.height - Theme.touch - 10px;
                                width: parent.width - 20px;
                                height: Theme.touch;
                                border-radius: 22px;
                                background: Theme.panel;
                                border-width: 1px;
                                border-color: link-from >= 0 ? Theme.accent : Theme.line;
                                HorizontalLayout {
                                    padding-left: 16px;
                                    spacing: 8px;
                                    Text {
                                        horizontal-stretch: 1;
                                        text: link-from >= 0
                                            ? (link-from-kind == "modulator" ? "Tap the app it should move" : "Tap the app to send sound into")
                                            : "Drag to move · tap ○ to cable";
                                        color: link-from >= 0 ? Theme.accent : Theme.dim; font-size: 14px;
                                        vertical-alignment: center; overflow: elide;
                                    }
                                    if link-from >= 0: Button { label: "Cancel"; clicked => { link-from = -1; } }
                                }
                            }

                            if view-mode == 1: ScrollView {
                                VerticalLayout {
                                    padding: 12px;
                                    spacing: 10px;
                                    for ch[n] in chains: HorizontalLayout {
                                        spacing: 8px;
                                        alignment: start;
                                        height: 64px;
                                        for card[k] in ch.cards: HorizontalLayout {
                                            spacing: 8px;
                                            if k > 0: Text { text: "→"; color: Theme.dim; font-size: 18px; vertical-alignment: center; }
                                            ChainCard { item: card; clicked => { root.select(card.id); } }
                                        }
                                        Text { text: "→"; color: Theme.dim; font-size: 18px; vertical-alignment: center; }
                                        Button { label: "+ Effect"; y: 10px; height: Theme.touch; clicked => { open-picker(2, ch.tail); } }
                                    }
                                    if chains.length == 0: Text { text: "No chains yet. Tap + Add for a sound."; color: Theme.dim; font-size: 16px; }
                                    Rectangle { height: 1px; background: Theme.line; }
                                    Text { text: "MODULATORS · select one, then tap Cable"; color: Theme.accent; font-size: 12px; letter-spacing: 1px; }
                                    HorizontalLayout {
                                        spacing: 8px;
                                        alignment: start;
                                        height: 64px;
                                        for m in modulators: ChainCard {
                                            item: { id: m.id, title: m.title, kind: "modulator", selected: m.selected };
                                            clicked => { root.select(m.id); }
                                        }
                                        if modulators.length == 0: Text { text: "None yet. Tap + Add for an LFO or envelope."; color: Theme.dim; font-size: 14px; vertical-alignment: center; }
                                    }
                                    Rectangle { vertical-stretch: 1; }
                                }
                            }
                        }

                        // Inspector
                        Rectangle {
                            width: 290px;
                            background: Theme.panel;
                            Rectangle { x: 0; width: 1px; background: Theme.line; }
                            if !has-sel: Text { x: 16px; y: 18px; text: "Tap an app to see it here."; color: Theme.dim; font-size: 15px; }
                            if has-sel: ScrollView {
                                VerticalLayout {
                                    padding: 12px;
                                    spacing: 8px;
                                    Text { text: Theme.kind-name(sel.kind); color: Theme.kind-color(sel.kind); font-size: 12px; letter-spacing: 1px; }
                                    Text { text: sel.title; color: Theme.text; font-size: 21px; font-weight: 600; overflow: elide; }
                                    if sel.about != "": Text { text: sel.about; color: Theme.dim; font-size: 12px; wrap: word-wrap; }
                                    Signal { item: sel; big: true; height: sel.kind == "modulator" ? 120px : 96px; }
                                    HorizontalLayout {
                                        spacing: 6px;
                                        Button { label: "Open"; primary: true; clicked => { root.select(sel.id); screen = 2; } }
                                        Button { label: "Cable"; active: link-from == sel.id; clicked => { link-from = sel.id; link-from-kind = sel.kind; view-mode = 0; } }
                                        Button { label: "Remove"; clicked => { root.remove(sel.id); } }
                                    }
                                    for c[n] in sel.macros: Encoder { compact: true; item: c; tint: Theme.kind-color(sel.kind); changed(v) => { root.macro(sel.id, n, v); } }
                                    if sel.kind != "effect": Button {
                                        label: sel.pads ? "Pads play this ✓" : "Play from pads";
                                        active: sel.pads;
                                        clicked => { root.pads(sel.id, !sel.pads); }
                                    }
                                    if sel.audio-in: HorizontalLayout {
                                        spacing: 6px;
                                        Button { label: sel.live-input ? "Hears input ✓" : "Hear the input"; active: sel.live-input; clicked => { root.live-input(sel.id, !sel.live-input); } }
                                        Button { label: sel.bypass ? "Off" : "On"; active: !sel.bypass; clicked => { root.bypass(sel.id, !sel.bypass); } }
                                    }
                                    if sel.kind != "modulator": HorizontalLayout {
                                        spacing: 6px;
                                        Fader { horizontal-stretch: 1; value: sel.level; label: "Level"; changed(v) => { root.mix(sel.id, v, sel.mute, sel.solo); } }
                                        Button { label: "Mute"; active: sel.mute; clicked => { root.mix(sel.id, sel.level, !sel.mute, sel.solo); } }
                                    }
                                    Text { text: "CABLES"; color: Theme.dim; font-size: 12px; letter-spacing: 1px; }
                                    if sel-cables.length == 0: Text { text: "None yet. Tap Cable, then tap another app."; color: Theme.dim; font-size: 12px; wrap: word-wrap; }
                                    for c in sel-cables: VerticalLayout {
                                        spacing: 4px;
                                        HorizontalLayout {
                                            spacing: 6px;
                                            Text {
                                                text: c.kind == "mod" ? (c.outgoing ? c.output + "→ " + c.other + " · " + c.label : "← " + c.other + " " + c.output + "→ " + c.label) : (c.outgoing ? "Sound → " + c.other : "Sound ← " + c.other);
                                                color: c.kind == "mod" ? Theme.accent : Theme.text; font-size: 13px; horizontal-stretch: 1; overflow: elide; vertical-alignment: center;
                                            }
                                            Button { label: "×"; clicked => { if (c.kind == "mod") { root.unlink-mod(c.to, c.control); } else { root.unlink-audio(c.from, c.to); } } }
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

                    // SETTINGS: audio devices, MIDI devices and footswitches.
                    // DJ: both waveforms and decks on the left, the mixer down the right.
                    if screen == 6: Rectangle {
                        background: Bands.black;
                        HorizontalLayout {
                            padding: 8px;
                            spacing: 8px;
                            VerticalLayout {
                                horizontal-stretch: 1;
                                spacing: 6px;
                                if decks.length > 0: DeckWave { height: 92px; item: decks[0]; letter: "A"; tint: Theme.play; }
                                if decks.length > 1: DeckWave { height: 92px; item: decks[1]; letter: "B"; tint: Theme.cool; }
                                HorizontalLayout {
                                    spacing: 8px;
                                    vertical-stretch: 1;
                                    if decks.length > 0: DeckPanel {
                                        horizontal-stretch: 1;
                                        preferred-width: 10px;
                                        item: decks[0];
                                        letter: "A";
                                        tint: Theme.play;
                                        cmd(what, v) => { root.dj-cmd(0, what, v); }
                                        set(key, v) => { root.dj-set(key + "_a", v); }
                                        load => { load-deck = 0; root.dj-rescan(); }
                                    }
                                    if decks.length > 1: DeckPanel {
                                        horizontal-stretch: 1;
                                        preferred-width: 10px;
                                        item: decks[1];
                                        letter: "B";
                                        tint: Theme.cool;
                                        cmd(what, v) => { root.dj-cmd(1, what, v); }
                                        set(key, v) => { root.dj-set(key + "_b", v); }
                                        load => { load-deck = 1; root.dj-rescan(); }
                                    }
                                }
                            }
                            if decks.length > 1: Rectangle {
                                width: 196px;
                                border-radius: 12px;
                                background: Bands.card;
                                border-width: 1px;
                                border-color: Theme.line;
                                VerticalLayout {
                                    padding: 8px;
                                    spacing: 8px;
                                    HorizontalLayout {
                                        spacing: 8px;
                                        vertical-stretch: 1;
                                        Strip { item: decks[0]; tint: Theme.play; set(key, v) => { root.dj-set(key + "_a", v); } }
                                        Strip { item: decks[1]; tint: Theme.cool; set(key, v) => { root.dj-set(key + "_b", v); } }
                                    }
                                    Fader { max: 1; value: (crossfader + 1) / 2; tint: Theme.text; label: "A   X-FADE   B"; changed(v) => { root.dj-set("crossfader", abs(v * 2 - 1) < 0.04 ? 0 : v * 2 - 1); } }
                                }
                            }
                        }
                    }
                    // Load a track into a deck.
                    if screen == 6 && load-deck >= 0: Rectangle {
                        background: #000000c0;
                        TouchArea { clicked => { load-deck = -1; } }
                        Rectangle {
                            width: 560px;
                            height: parent.height - 30px;
                            border-radius: 14px;
                            background: Theme.panel;
                            border-width: 1px;
                            border-color: Theme.accent;
                            TouchArea { }
                            VerticalLayout {
                                padding: 14px;
                                spacing: 8px;
                                HorizontalLayout {
                                    height: Theme.touch;
                                    Text { text: "Load deck " + (load-deck == 0 ? "A" : "B"); color: Theme.text; font-size: 18px; vertical-alignment: center; horizontal-stretch: 1; }
                                    Button { label: "Close"; clicked => { load-deck = -1; } }
                                }
                                if library.length == 0: Text { text: "No music files (MP3, M4A, FLAC, WAV, AIFF, OGG) in " + music-dir + ". Put tracks there, or set ROVE_MUSIC to your music folder."; color: Theme.dim; font-size: 14px; wrap: word-wrap; }
                                ScrollView {
                                    vertical-stretch: 1;
                                    VerticalLayout {
                                        spacing: 6px;
                                        for t in library: ListRow { title: t.label; hint: "Load"; clicked => { root.dj-load(load-deck, t.key.to-float()); load-deck = -1; } }
                                    }
                                }
                            }
                        }
                    }

                    if screen == 5: MenuBar { y: 0; at: 4; mode: main-mode; pads: pads-play; bpm: studio-bpm; bar: studio-bar; beat: studio-beat; note: "AUDIO · MIDI · PEDALS"; go(i) => { menu(i); } }
                    if screen == 5: HorizontalLayout {
                        y: 48px;
                        height: parent.height - 48px;
                        padding: 12px;
                        spacing: 14px;
                        VerticalLayout {
                            width: 440px;
                            spacing: 6px;
                            Text { text: "Audio out"; color: Theme.dim; font-size: 13px; letter-spacing: 1px; }
                            Flickable {
                                height: 150px;
                                content-height: out-devices.length * 50px;
                                VerticalLayout {
                                    alignment: start;
                                    spacing: 6px;
                                    for d in out-devices: Button { label: d; active: d == cur-output; clicked => { root.pick-output(d); } }
                                }
                            }
                            Text { text: "Audio in"; color: Theme.dim; font-size: 13px; letter-spacing: 1px; }
                            Flickable {
                                vertical-stretch: 1;
                                content-height: in-devices.length * 50px;
                                VerticalLayout {
                                    alignment: start;
                                    spacing: 6px;
                                    for d in in-devices: Button { label: d; active: d == cur-input; clicked => { root.pick-input(d); } }
                                }
                            }
                            Text { text: "Input channels"; color: Theme.dim; font-size: 13px; letter-spacing: 1px; }
                            HorizontalLayout {
                                spacing: 6px;
                                height: Theme.touch;
                                for c in ["off", "1", "2", "1-2", "3", "4", "3-4"]: Button { label: c == "off" ? "Off" : c; tight: true; horizontal-stretch: 1; active: c == cur-channels; clicked => { root.pick-channels(c); } }
                            }
                            Rectangle {
                                height: 18px;
                                for t in [settings-note]: Text { width: parent.width; height: parent.height; text: t; color: Theme.accent; font-size: 13px; overflow: elide; }
                            }
                        }
                        VerticalLayout {
                            spacing: 6px;
                            Text { text: "MIDI in"; color: Theme.dim; font-size: 13px; letter-spacing: 1px; }
                            Rectangle {
                                height: 64px;
                                border-radius: Theme.radius;
                                background: Theme.panel;
                                for t in [midi-ports.length == 0 ? "No MIDI devices. Bluetooth ones (an AIRSTEP) show up here once paired." : ""]: Text { x: 12px; width: parent.width - 24px; height: parent.height; text: t; color: Theme.dim; font-size: 13px; wrap: word-wrap; vertical-alignment: center; }
                                VerticalLayout {
                                    padding: 8px;
                                    padding-left: 12px;
                                    alignment: center;
                                    for p in midi-ports: Text { text: p; color: Theme.text; font-size: 14px; overflow: elide; }
                                }
                            }
                            Text { text: "Footswitches"; color: Theme.dim; font-size: 13px; letter-spacing: 1px; }
                            Text { text: "Tap Learn, then press a switch on your AIRSTEP or any MIDI pedal."; color: Theme.dim; font-size: 13px; wrap: word-wrap; }
                            Flickable {
                                vertical-stretch: 1;
                                content-height: foot-items.length * 50px;
                                VerticalLayout {
                                    alignment: start;
                                    spacing: 6px;
                                    for f[n] in foot-items: HorizontalLayout {
                                        spacing: 6px;
                                        height: Theme.touch;
                                        Text { width: 130px; text: f.label; color: Theme.text; font-size: 14px; vertical-alignment: center; overflow: elide; }
                                        Text { horizontal-stretch: 1; text: f.learning ? "Press a switch..." : (f.bound == "" ? "Not set" : f.bound); color: f.learning ? Theme.accent : (f.bound == "" ? Theme.dim : Theme.text); font-size: 14px; vertical-alignment: center; overflow: elide; }
                                        Button { label: f.learning ? "Cancel" : "Learn"; primary: f.learning; width: 84px; clicked => { root.learn(f.learning ? -1 : n); } }
                                        Button { label: "×"; clicked => { root.unlearn(n); } }
                                    }
                                }
                            }
                        }
                    }

                    // BUSKER: the pedalboard into four loops.
                    if screen == 4: VerticalLayout {
                        padding: 12px;
                        spacing: 10px;
                        HorizontalLayout {
                            height: Theme.touch;
                            spacing: 10px;
                            Text { text: "Busker"; color: Theme.text; font-size: 22px; font-weight: 700; vertical-alignment: center; }
                            Rectangle {
                                width: 300px;
                                height: Theme.touch;
                                // Re-created when the text changes: the software renderer can
                                // miss a text change inside this row (see the pads label).
                                for t in [loop-base]: Text { width: parent.width; height: parent.height; text: t; color: Theme.dim; font-size: 14px; vertical-alignment: center; }
                            }
                            Rectangle { horizontal-stretch: 1; }
                            Button { label: pedal-items.length == 0 ? "No pedals" : pedal-items.length == 1 ? "1 pedal" : pedal-items.length + " pedals"; clicked => { screen = 3; } }
                            Button { label: "Look inside"; clicked => { view-mode = 1; screen = 1; } }
                            Button { label: "Settings"; clicked => { root.open-settings(); screen = 5; } }
                        }
                        HorizontalLayout {
                            vertical-stretch: 1;
                            spacing: 8px;
                            Rectangle {
                                width: 64px;
                                border-radius: 12px;
                                background: Theme.panel;
                                border-width: 1px;
                                border-color: Theme.line;
                                Text { y: 12px; width: parent.width; text: "IN"; color: Theme.text; font-size: 15px; font-weight: 700; horizontal-alignment: center; }
                                Rectangle {
                                    x: (parent.width - 14px) / 2;
                                    y: 44px;
                                    width: 14px;
                                    height: parent.height - 60px;
                                    border-radius: 7px;
                                    background: Theme.line;
                                    Rectangle {
                                        y: parent.height * (1 - clamp(input-peak, 0, 1));
                                        height: parent.height * clamp(input-peak, 0, 1);
                                        border-radius: 7px;
                                        background: input-peak > 0.9 ? #ff4040 : Theme.cool;
                                    }
                                }
                            }
                            for l[n] in loops: LoopCard {
                                horizontal-stretch: 1;
                                item: l;
                                number: n + 1;
                                pressed => { root.loop-press(n); }
                                act(a) => { root.loop-act(n, a); }
                                level(v) => { root.loop-level(n, v); }
                            }
                        }
                        if input-device == "": Text { text: "No audio input found. Plug in an interface and restart ROVE."; color: Theme.accent; font-size: 14px; }
                    }

                    // PEDALBOARD: the input through a row of stompboxes.
                    if screen == 3: VerticalLayout {
                        padding: 12px;
                        spacing: 10px;
                        HorizontalLayout {
                            height: Theme.touch;
                            spacing: 10px;
                            Text { text: "Pedalboard"; color: Theme.text; font-size: 22px; font-weight: 700; vertical-alignment: center; }
                            Rectangle { horizontal-stretch: 1; }
                            if pedal-items.length > 0: Button { label: "Look inside"; clicked => { view-mode = 1; screen = 1; } }
                            Button { label: "Settings"; clicked => { root.open-settings(); screen = 5; } }
                        }
                        HorizontalLayout {
                            vertical-stretch: 1;
                            spacing: 8px;
                            // The input, with its level.
                            Rectangle {
                                width: 64px;
                                border-radius: 12px;
                                background: Theme.panel;
                                border-width: 1px;
                                border-color: Theme.line;
                                Text { y: 12px; width: parent.width; text: "IN"; color: Theme.text; font-size: 15px; font-weight: 700; horizontal-alignment: center; }
                                Rectangle {
                                    x: (parent.width - 14px) / 2;
                                    y: 44px;
                                    width: 14px;
                                    height: parent.height - 60px;
                                    border-radius: 7px;
                                    background: Theme.line;
                                    Rectangle {
                                        y: parent.height * (1 - clamp(input-peak, 0, 1));
                                        height: parent.height * clamp(input-peak, 0, 1);
                                        border-radius: 7px;
                                        background: input-peak > 0.9 ? #ff4040 : Theme.cool;
                                    }
                                }
                            }
                            Flickable {
                                horizontal-stretch: 1;
                                content-width: pedal-items.length * 222px + 140px;
                                HorizontalLayout {
                                    spacing: 8px;
                                    alignment: start;
                                    for p in pedal-items: HorizontalLayout {
                                        spacing: 8px;
                                        Text { text: "→"; color: Theme.dim; font-size: 18px; vertical-alignment: center; }
                                        Pedal {
                                            item: p;
                                            switched => { root.bypass(p.id, !p.bypass); }
                                            knob(n, v) => { root.macro(p.id, n, v); }
                                            open => { root.select(p.id); screen = 2; }
                                            remove => { root.remove-pedal(p.id); }
                                        }
                                    }
                                    Text { text: "→"; color: Theme.dim; font-size: 18px; vertical-alignment: center; }
                                    VerticalLayout {
                                        alignment: center;
                                        spacing: 8px;
                                        Rectangle {
                                            width: 64px;
                                            height: 64px;
                                            border-radius: 12px;
                                            background: Theme.panel;
                                            border-width: 1px;
                                            border-color: Theme.line;
                                            Text { text: "OUT"; color: Theme.text; font-size: 15px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
                                        }
                                    }
                                }
                            }
                        }
                        if input-device == "": Text { text: "No audio input found. Plug in an interface and restart ROVE."; color: Theme.accent; font-size: 14px; }
                        if pedal-items.length == 0: Text { text: "No pedals yet. Tap + Pedal for a delay, reverb, grains and more."; color: Theme.dim; font-size: 15px; }
                    }

                    // APP: one app's full controls.
                    // Picker: groups on the left, one row per app on the right.
                    if picker-mode != 0: Rectangle {
                        background: Theme.bg;
                        TouchArea { }
                        VerticalLayout {
                            padding: 12px;
                            spacing: 10px;
                            HorizontalLayout {
                                height: Theme.touch;
                                spacing: 10px;
                                Text { text: picker-mode == 1 ? "Add to the set" : picker-mode == 3 ? "Pick a sound to play" : picker-mode == 4 ? "Add a pedal" : "Add an effect to the chain"; color: Theme.text; font-size: 20px; vertical-alignment: center; }
                                Rectangle { horizontal-stretch: 1; }
                                Button { label: "Close"; width: 96px; clicked => { picker-mode = 0; fs.focus(); } }
                            }
                            HorizontalLayout {
                                vertical-stretch: 1;
                                spacing: 12px;
                                ScrollView {
                                    width: 190px;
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
                                        for c in choices: ListRow { title: c.title; about: c.about; detail: c.category; hint: "Add"; clicked => { pick(c); } }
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
                            width: 420px;
                            height: min(parent.height - 24px, 120px + targets.length * 64px + (link-outputs.length > 1 ? 80px : 0px));
                            border-radius: 14px;
                            background: Theme.panel;
                            border-width: 1px;
                            border-color: Theme.accent;
                            TouchArea { }
                            VerticalLayout {
                                padding: 14px;
                                spacing: 8px;
                                HorizontalLayout {
                                    height: Theme.touch;
                                    Text { text: "Which control should it move?"; color: Theme.text; font-size: 18px; vertical-alignment: center; horizontal-stretch: 1; }
                                    Button { label: "Close"; clicked => { target-to = -1; link-from = -1; } }
                                }
                                if link-outputs.length > 1: Text { text: "From which output?"; color: Theme.dim; font-size: 13px; }
                                if link-outputs.length > 1: HorizontalLayout {
                                    spacing: 6px;
                                    height: Theme.touch;
                                    for o in link-outputs: Button { label: o.label; tight: true; active: link-output == o.key; clicked => { link-output = o.key; } }
                                }
                                if targets.length == 0: Text { text: "This app has no controls a modulator can move."; color: Theme.dim; font-size: 14px; }
                                ScrollView {
                                    vertical-stretch: 1;
                                    VerticalLayout {
                                        spacing: 6px;
                                        for t in targets: ListRow { title: t.label; hint: "Link"; clicked => { root.link(link-from, target-to, t.key, link-output); target-to = -1; link-from = -1; } }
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
                            y: 20px;
                            width: 420px;
                            height: 170px;
                            border-radius: 14px;
                            background: Theme.panel;
                            border-width: 1px;
                            border-color: Theme.accent;
                            TouchArea { }
                            VerticalLayout {
                                padding: 16px;
                                spacing: 10px;
                                Text { text: "Save this set"; color: Theme.text; font-size: 18px; }
                                Field { text <=> save-name; placeholder: "Set name"; init => { self.focus-input(); } accepted(t) => { root.save-set(t); saving = false; fs.focus(); } }
                                HorizontalLayout {
                                    spacing: 8px;
                                    alignment: end;
                                    Button { label: "Cancel"; clicked => { saving = false; fs.focus(); } }
                                    Button { label: "Save"; primary: true; clicked => { root.save-set(save-name); saving = false; fs.focus(); } }
                                }
                            }
                        }
                    }
                }
            }
        }

        // THE PADS: the hardware grid, lit by what it plays (desktop only).
        if show-pads: Rectangle {
            x: screen-width;
            y: 0;
            width: root.width - screen-width;
            height: screen-height;
            background: #08090b;
            Rectangle { x: 0; width: 1px; background: Theme.line; }
            VerticalLayout {
                padding: 14px;
                padding-left: 20px;
                spacing: 8px;
                Text { text: "PADS PLAY"; color: Theme.dim; font-size: 12px; letter-spacing: 2px; }
                Rectangle {
                    height: 20px;
                    Text { x: 0; width: parent.width; height: parent.height; text: pads-play; color: Theme.text; font-size: 15px; overflow: elide; vertical-alignment: center; }
                }
                GridLayout {
                    spacing: 10px;
                    for row in 4: Row {
                        for col in 4: Pad {
                            width: 86px;
                            height: 86px;
                            item: pad-lights[row * 4 + col];
                            down(n) => { root.pad-down(n); }
                            up(n) => { root.pad-up(n); }
                        }
                    }
                }
                HorizontalLayout {
                    spacing: 8px;
                    height: Theme.touch;
                    Button { label: "Oct −"; clicked => { shift-octave(-1); } }
                    Text { text: "Octave " + octave; color: Theme.dim; font-size: 13px; horizontal-alignment: center; vertical-alignment: center; horizontal-stretch: 1; }
                    Button { label: "Oct +"; clicked => { shift-octave(1); } }
                }
                Text { text: status; color: Theme.dim; font-size: 12px; overflow: elide; }
                Rectangle { vertical-stretch: 1; }
            }
        }
    }
    init => { fs.focus(); }
}

// The studio on a monitor: the same session as the 7 inch screen, laid
// out for a big screen. One layout of 1920 x 1080 logical px, drawn at
// scale 1 on a 1080p output and at scale 2 on a 4K one, so it is pixel
// sharp on both and looks the same.

// The studio navigator: a section header that opens and closes.
component NavHead inherits Rectangle {
    in property <string> title;
    in property <int> count;
    in property <bool> open;
    in property <color> hue: Sig.white;
    callback toggled;
    height: 44px;
    background: ta.pressed ? Sig.line : (ta.has-hover ? Sig.well : transparent);
    Rectangle { x: 8px; y: (parent.height - 12px) / 2; width: 3px; height: 12px; background: open ? hue : Sig.idle; }
    Text { x: 20px; height: parent.height; text: title; color: open ? Sig.white : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 14px; letter-spacing: 1.4px; vertical-alignment: center; }
    Text { x: parent.width - 76px; width: 40px; height: parent.height; text: count; color: Sig.label; font-family: Sig.cond; font-size: 12px; vertical-alignment: center; horizontal-alignment: right; }
    Text { x: parent.width - 30px; width: 20px; height: parent.height; text: open ? "−" : "+"; color: open ? Sig.white : Sig.idle; font-family: Sig.cond; font-size: 18px; vertical-alignment: center; horizontal-alignment: center; }
    Rectangle { y: parent.height - 1px; height: 1px; background: Sig.line; }
    ta := TouchArea { mouse-cursor: pointer; clicked => { root.toggled(); } }
}

// One entry of a navigator section.
component NavRow inherits Rectangle {
    in property <string> title;
    in property <string> mark: "+";
    in property <bool> enabled: true;
    in property <bool> on;
    in property <color> hue: Sig.white;
    callback clicked;
    height: 40px;
    background: on ? hue.with-alpha(0.12) : (ta.pressed && enabled ? Sig.line : (ta.has-hover && enabled ? Sig.well : transparent));
    if on: Rectangle { x: 0; width: 3px; background: hue; }
    Text { x: 20px; width: parent.width - (mark-t.preferred-width + 40px); height: parent.height; text: title; color: enabled ? (on ? hue : Sig.white) : Sig.idle; font-family: Sig.cond; font-weight: 600; font-size: 14px; vertical-alignment: center; overflow: elide; }
    mark-t := Text { x: parent.width - self.width - 12px; width: self.preferred-width; height: parent.height; text: mark; color: ta.has-hover && enabled ? Sig.white : Sig.idle; font-family: Sig.cond; font-size: 16px; vertical-alignment: center; horizontal-alignment: right; }
    ta := TouchArea { mouse-cursor: enabled ? pointer : default; clicked => { if (enabled) { root.clicked(); } } }
}

// A device in a track's chain, Bitwig-style: what it is, on or off, and
// (with a clip chosen) whether that clip switches it.
component DeviceBox inherits Rectangle {
    in property <DeviceItem> d;
    in property <bool> selected;
    in property <int> scope;
    callback pick;
    callback bypass(bool);
    callback rule(int);
    width: 196px;
    height: 176px;
    background: selected ? d.hue.with-alpha(0.08) : Sig.well;
    Rectangle { y: 0; height: 4px; background: d.bypass ? Sig.idle : d.hue; }
    Text { x: 10px; y: 12px; width: parent.width - 20px; text: d.kind; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
    Text { x: 10px; y: 30px; width: parent.width - 20px; text: d.title; color: d.bypass ? Sig.label : d.hue; font-family: Sig.wide; font-weight: 800; font-size: 14px; overflow: elide; }
    if d.target != "": Text { x: 10px; y: 54px; width: parent.width - 20px; text: d.target; color: Sig.amber; font-family: Sig.cond; font-weight: 600; font-size: 12px; overflow: elide; }
    TouchArea { y: 0; height: 76px; mouse-cursor: pointer; clicked => { root.pick(); } }
    if d.fx || d.kind == "EFFECT · RECORDED": Brk { x: 10px; y: 76px; width: 84px; height: 40px; label: d.bypass ? "OFF" : "ON"; hue: d.hue; on: !d.bypass; clicked => { root.bypass(!d.bypass); } }
    if d.fx && scope >= 0: Rectangle {
        x: 0;
        y: 122px;
        height: 54px;
        Text { x: 10px; y: 0; text: "IN CLIP " + (scope + 1); color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
        HorizontalLayout {
            x: 0;
            y: 10px;
            height: 44px;
            WordTab { label: "TRACK"; on: d.rule < 0; clicked => { root.rule(-1); } }
            WordTab { label: "ON"; on: d.rule == 1; hue: d.hue; clicked => { root.rule(1); } }
            WordTab { label: "OFF"; on: d.rule == 0; hue: Sig.red; clicked => { root.rule(0); } }
        }
    }
}

export component StudioWindow inherits Window {
    title: "ROVE Studio";
    background: Sig.black;
    width: 1920px;
    height: 1080px;
    in property <string> output-label;
    in property <string> status;
    in property <string> pads-play;
    in property <[StudioItem]> tracks;
    in property <[TileItem]> instruments;
    in property <[TileItem]> effects;
    in property <[TileItem]> modulators;
    in property <[string]> sets;
    in property <string> set-name;
    in-out property <bool> nav-inst: true;
    in-out property <bool> nav-fx: true;
    in-out property <bool> nav-mod: false;
    in-out property <bool> nav-proj: false;
    // The track the bottom panel is about (the selected app's track).
    in property <int> track-id: -1;
    in property <string> track-title;
    in property <color> track-hue: Sig.white;
    in property <[int]> track-clips;
    in property <[DeviceItem]> devices;
    in property <[DeviceItem]> mods;
    in property <[LaneItem]> lanes;
    // 0 controls, 1 devices, 2 modulation.
    in-out property <int> panel: 0;
    // Which lanes and clip switches show: -1 the track's, 0..7 a clip's.
    in-out property <int> scope: -1;
    in-out property <int> lane-sel: -1;
    in-out property <bool> erasing;
    in property <float> bpm: 120;
    in property <int> bar: 1;
    in property <int> beat: 0;
    in property <int> bars: 2;
    in property <bool> click-on;
    in property <int> launch-on: 0;
    in property <bool> tempo-locked;
    in property <float> master-level: 1;
    in-out property <int> clip-mode: 0;
    // The track whose controls show below.
    in property <int> sel-id: -1;
    in property <string> sel-title;
    in property <color> sel-hue: Sig.white;
    in property <bool> sel-sound;
    in property <[ControlItem]> controls;
    in property <ArpItem> arp;
    callback tempo(float);
    callback bars-set(int);
    callback click(bool);
    callback launch(int);
    callback clip-pressed(int, int, int);
    callback scene(int);
    callback write(int, bool);
    callback clear-write(int);
    callback mix(int, float, bool, bool);
    callback set-master(float);
    callback play-pads(int);
    callback select(int);
    callback control(int, float);
    callback add-alone(string, int);
    callback arp-set(int, ArpItem);
    callback add-fx(int, string, int);
    callback add-mod(int, string, int, int, string);
    callback save-set(string);
    callback load-set(string);
    callback add-lane(int, int, int, string);
    callback draw-lane(int, float, float, float, float);
    callback erase-lane(int, float, float);
    callback lane-bars(int, int);
    callback remove-lane(int);
    callback clip-fx(int, int, int, int);
    callback bypass(int, bool);

    // TRANSPORT
    Rectangle {
        y: 0;
        height: 64px;
        Rectangle { y: parent.height - 1px; height: 1px; background: Sig.line; }
        HorizontalLayout {
            padding-left: 16px;
            padding-right: 16px;
            padding-top: 6px;
            padding-bottom: 6px;
            spacing: 22px;
            Text { width: 244px; text: "ROVE STUDIO"; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 20px; letter-spacing: 2px; vertical-alignment: center; }
            VerticalLayout {
                Text { height: 14px; text: tempo-locked ? "TEMPO · LOCKED" : "TEMPO"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                HorizontalLayout {
                    Brk { width: 44px; label: "−"; size: 18px; hue: tempo-locked ? Sig.idle : Sig.white; clicked => { root.tempo(bpm - 1); } }
                    Text { width: 70px; text: round(bpm); color: tempo-locked ? Sig.label : Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 22px; horizontal-alignment: center; vertical-alignment: center; }
                    Brk { width: 44px; label: "+"; size: 18px; hue: tempo-locked ? Sig.idle : Sig.white; clicked => { root.tempo(bpm + 1); } }
                }
            }
            VerticalLayout {
                Text { height: 14px; text: "TAKE · BARS"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                HorizontalLayout { for l in [1, 2, 4, 8]: WordTab { label: l; on: bars == l; hue: Sig.red; clicked => { root.bars-set(l); } } }
            }
            VerticalLayout {
                Text { height: 14px; text: "LAUNCH ON"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                HorizontalLayout {
                    WordTab { label: "BAR"; on: launch-on == 0; clicked => { root.launch(0); } }
                    WordTab { label: "BEAT"; on: launch-on == 1; clicked => { root.launch(1); } }
                    WordTab { label: "NOW"; on: launch-on == 2; clicked => { root.launch(2); } }
                }
            }
            VerticalLayout {
                Text { height: 14px; text: "A CLICK ON A CLIP"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
                HorizontalLayout {
                    WordTab { label: "PLAYS"; on: clip-mode == 0; clicked => { clip-mode = 0; } }
                    WordTab { label: "UNDOES"; on: clip-mode == 1; hue: Sig.amber; clicked => { clip-mode = 1; } }
                    WordTab { label: "CLEARS"; on: clip-mode == 2; hue: Sig.red; clicked => { clip-mode = 2; } }
                }
            }
            Brk { y: 12px; width: 72px; height: 44px; label: "CLICK"; on: click-on; clicked => { root.click(!click-on); } }
            Rectangle { horizontal-stretch: 1; }
            Rectangle {
                width: 220px;
                for i in 4: Rectangle { x: mod(i, 2) * 7px; y: (parent.height - 13px) / 2 + floor(i / 2) * 7px; width: 6px; height: 6px; background: Sig.white; }
                for p in [pads-play]: Text { x: 20px; width: parent.width - 20px; height: parent.height; text: "PADS · " + p; color: Sig.white; font-family: Sig.cond; font-weight: 600; font-size: 13px; vertical-alignment: center; overflow: elide; }
            }
            ClockChip { bpm: bpm; bar: bar; beat: beat; }
            for o in [output-label]: Text { width: 130px; text: o; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; horizontal-alignment: right; }
        }
    }

    // NAVIGATOR: sections that open and close. Instruments add a track;
    // effects go after the chosen track's clips; modulators go on it, into
    // the first control of the app shown below; the project holds sets.
    Rectangle {
        x: 0;
        y: 64px;
        width: 280px;
        height: parent.height - 64px;
        Rectangle { x: parent.width - 1px; width: 1px; background: Sig.line; }
        property <length> h-inst: 44px + (nav-inst ? instruments.length * 40px + 8px : 0);
        property <length> h-fx: 44px + (nav-fx ? 24px + effects.length * 40px + 8px : 0);
        property <length> h-mod: 44px + (nav-mod ? 24px + modulators.length * 40px + 8px : 0);
        property <length> h-proj: 44px + (nav-proj ? 56px + 24px + sets.length * 40px + 24px + tracks.length * 40px + 8px : 0);
        Flickable {
            width: parent.width - 1px;
            content-height: h-inst + h-fx + h-mod + h-proj;
            NavHead { y: 0; title: "INSTRUMENTS"; count: instruments.length; open: nav-inst; toggled => { nav-inst = !nav-inst; } }
            if nav-inst: Rectangle {
                y: 44px;
                height: instruments.length * 40px;
                for t[i] in instruments: NavRow { y: i * 40px; title: t.title; clicked => { root.add-alone(t.id, t.release); } }
            }
            NavHead { y: h-inst; title: "EFFECTS"; count: effects.length; open: nav-fx; toggled => { nav-fx = !nav-fx; } }
            if nav-fx: Rectangle {
                y: h-inst + 44px;
                height: 24px + effects.length * 40px;
                Text { x: 20px; y: 0; height: 24px; width: parent.width - 28px; text: track-id >= 0 ? "AFTER " + track-title + "'S CLIPS" : "PICK A TRACK FIRST"; color: track-id >= 0 ? track-hue : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; overflow: elide; }
                for t[i] in effects: NavRow { y: 24px + i * 40px; title: t.title; enabled: track-id >= 0; clicked => { root.add-fx(track-id, t.id, t.release); } }
            }
            NavHead { y: h-inst + h-fx; title: "MODULATORS"; count: modulators.length; open: nav-mod; hue: Sig.amber; toggled => { nav-mod = !nav-mod; } }
            if nav-mod: Rectangle {
                y: h-inst + h-fx + 44px;
                height: 24px + modulators.length * 40px;
                Text { x: 20px; y: 0; height: 24px; width: parent.width - 28px; text: track-id >= 0 && controls.length > 0 ? "INTO " + sel-title + " · " + controls[0].label : "PICK A TRACK FIRST"; color: track-id >= 0 ? Sig.amber : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; overflow: elide; }
                for t[i] in modulators: NavRow { y: 24px + i * 40px; title: t.title; enabled: track-id >= 0 && controls.length > 0; hue: Sig.amber; clicked => { root.add-mod(track-id, t.id, t.release, sel-id, controls[0].key); } }
            }
            NavHead { y: h-inst + h-fx + h-mod; title: "PROJECT"; count: tracks.length; open: nav-proj; toggled => { nav-proj = !nav-proj; } }
            if nav-proj: Rectangle {
                y: h-inst + h-fx + h-mod + 44px;
                height: 56px + 24px + sets.length * 40px + 24px + tracks.length * 40px;
                Text { x: 20px; y: 6px; width: 150px; height: 44px; text: set-name == "" ? "UNSAVED" : set-name; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 13px; vertical-alignment: center; overflow: elide; }
                Brk { x: parent.width - 96px; y: 6px; width: 84px; height: 44px; label: "SAVE"; clicked => { root.save-set(set-name); } }
                Text { x: 20px; y: 56px; height: 24px; text: "SETS"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; }
                for n[i] in sets: NavRow { y: 80px + i * 40px; title: n; mark: "OPEN"; on: n == set-name; clicked => { root.load-set(n); } }
                Text { x: 20px; y: 80px + sets.length * 40px; height: 24px; text: "TRACKS"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; }
                for r[i] in tracks: NavRow { y: 104px + sets.length * 40px + i * 40px; title: r.title; mark: r.lanes > 0 ? r.lanes + " LANES" : ""; on: r.source == track-id; hue: r.hue; clicked => { root.select(r.source); } }
            }
        }
    }

    // TRACKS: one column per instrument, its clips, then its channel.
    if tracks.length == 0: VerticalLayout {
        x: 296px;
        y: 96px;
        width: 900px;
        height: 120px;
        spacing: 10px;
        Text { text: "NO INSTRUMENTS YET"; color: Sig.white; font-family: Sig.wide; font-weight: 800; font-size: 26px; }
        Text { text: "Pick one on the left. Each instrument gets a column with eight clips and its channel."; color: Sig.label; font-family: Sig.cond; font-size: 16px; }
    }
    Flickable {
        x: 288px;
        y: 64px;
        width: parent.width - 288px - 156px;
        height: 712px;
        content-width: max(self.width, tracks.length * 156px + 8px);
        for r[i] in tracks: Rectangle {
            x: 8px + i * 156px;
            y: 0;
            width: 150px;
            height: parent.height;
            background: r.source == track-id ? r.hue.with-alpha(0.06) : transparent;
            // The header: click to show this track's controls and play it on the pads.
            Rectangle {
                y: 8px;
                height: 54px;
                background: head-ta.pressed ? Sig.line : transparent;
                Rectangle { y: 0; height: 4px; background: r.hue; }
                Text { x: 6px; y: 10px; width: parent.width - 12px; text: r.title; color: r.hue; font-family: Sig.wide; font-weight: 800; font-size: 13px; overflow: elide; }
                Text { x: 6px; y: 32px; width: parent.width - 30px; text: r.rig + (r.lanes > 0 ? " · " + r.lanes + " WRITTEN" : ""); color: r.lanes > 0 ? Sig.amber : Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; overflow: elide; }
                if r.pads: Rectangle {
                    x: parent.width - 18px;
                    y: 34px;
                    for k in 4: Rectangle { x: mod(k, 2) * 6px; y: floor(k / 2) * 6px; width: 5px; height: 5px; background: Sig.white; }
                }
                head-ta := TouchArea { mouse-cursor: pointer; clicked => { root.select(r.source); root.play-pads(r.source); } }
            }
            for c[j] in r.clips: ClipCell {
                x: 0;
                y: 70px + j * 46px;
                width: parent.width;
                height: 42px;
                c: c;
                hue: r.hue;
                n: j + 1;
                blink: mod(beat, 2) == 0;
                pressed => { root.clip-pressed(r.source, j, clip-mode); }
            }
            Brk { x: 0; y: 444px; width: 72px; height: 36px; label: "WRITE"; hue: Sig.amber; on: r.writing; clicked => { root.write(r.source, !r.writing); } }
            if r.lanes > 0: Brk { x: 78px; y: 444px; width: 72px; height: 36px; label: "ERASE"; hue: Sig.amber; clicked => { root.clear-write(r.source); } }
            Brk { x: 0; y: 486px; width: 72px; height: 36px; label: "M"; hue: Sig.red; on: r.mute; clicked => { root.mix(r.source, r.level, !r.mute, r.solo); } }
            Brk { x: 78px; y: 486px; width: 72px; height: 36px; label: "S"; on: r.solo; clicked => { root.mix(r.source, r.level, r.mute, !r.solo); } }
            // The channel: meter on the left, level as a column of light.
            Rectangle {
                y: 532px;
                height: 150px;
                Rectangle { x: 6px; width: 6px; background: Sig.well;
                    Rectangle { y: parent.height * (1 - min(r.peak, 1)); height: parent.height * min(r.peak, 1); background: r.mute ? Sig.idle : (r.peak > 0.98 ? Sig.red : r.hue); }
                }
                Rectangle { x: 20px; width: parent.width - 26px; background: Sig.well;
                    Rectangle { y: parent.height * (1 - r.level / 1.5); height: parent.height * r.level / 1.5; background: r.hue.with-alpha(r.mute ? 0.1 : 0.3); }
                }
                Rectangle { x: 16px; y: parent.height * (1 - r.level / 1.5) - 1px; width: parent.width - 18px; height: 2px; background: Sig.white; }
                TouchArea {
                    x: 16px;
                    mouse-cursor: ns-resize;
                    pointer-event(e) => { if (e.kind == PointerEventKind.down) { root.mix(r.source, 1.5 * clamp(1 - self.mouse-y / self.height, 0, 1), r.mute, r.solo); } }
                    moved => { if (self.pressed) { root.mix(r.source, 1.5 * clamp(1 - self.mouse-y / self.height, 0, 1), r.mute, r.solo); } }
                }
            }
            Text { y: 688px; width: parent.width; text: round(r.level * 100) + " %"; color: Sig.white; font-family: Sig.cond; font-size: 12px; horizontal-alignment: center; }
        }
    }

    // SCENES and the master.
    Rectangle {
        x: parent.width - 150px;
        y: 64px;
        width: 142px;
        height: 712px;
        Rectangle { x: -6px; width: 1px; background: Sig.line; }
        Text { x: 4px; y: 22px; text: "SCENES"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
        for j in 8: Brk { x: 0; y: 70px + j * 46px; width: parent.width; height: 42px; label: "SCENE " + (j + 1); clicked => { root.scene(j); } }
        Brk { x: 0; y: 444px; width: parent.width; height: 78px; label: "STOP ALL"; hue: Sig.red; clicked => { root.scene(-1); } }
        Rectangle {
            y: 532px;
            height: 150px;
            Rectangle { x: 20px; width: parent.width - 26px; background: Sig.well;
                Rectangle { y: parent.height * (1 - master-level / 1.5); height: parent.height * master-level / 1.5; background: Sig.white.with-alpha(0.35); }
            }
            Rectangle { x: 16px; y: parent.height * (1 - master-level / 1.5) - 1px; width: parent.width - 18px; height: 2px; background: Sig.white; }
            TouchArea {
                mouse-cursor: ns-resize;
                pointer-event(e) => { if (e.kind == PointerEventKind.down) { root.set-master(1.5 * clamp(1 - self.mouse-y / self.height, 0, 1)); } }
                moved => { if (self.pressed) { root.set-master(1.5 * clamp(1 - self.mouse-y / self.height, 0, 1)); } }
            }
        }
        Text { y: 688px; width: parent.width; text: "MASTER " + round(master-level * 100) + " %"; color: Sig.white; font-family: Sig.cond; font-size: 12px; horizontal-alignment: center; }
    }

    // DETAIL: the selected track's controls, its device chain, and its
    // modulation lanes (the track's own, or one clip's).
    Rectangle {
        x: 280px;
        y: 776px;
        width: parent.width - 280px;
        height: parent.height - 776px;
        Rectangle { y: 0; height: 1px; background: Sig.line; }
        HorizontalLayout {
            x: 6px;
            y: 6px;
            height: 44px;
            WordTab { label: "CONTROLS"; on: panel == 0; hue: sel-hue; clicked => { panel = 0; } }
            WordTab { label: "DEVICES"; on: panel == 1; hue: track-hue; clicked => { panel = 1; } }
            WordTab { label: "MODULATION"; on: panel == 2; hue: Sig.amber; clicked => { panel = 2; } }
        }
        if panel > 0 && track-id >= 0: HorizontalLayout {
            x: 420px;
            y: 6px;
            height: 44px;
            Text { width: 90px; text: "SHOWING"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; vertical-alignment: center; horizontal-alignment: right; }
            WordTab { label: "TRACK"; on: scope < 0; hue: track-hue; clicked => { scope = -1; lane-sel = -1; } }
            for c[j] in track-clips: WordTab { label: "CLIP " + (j + 1); on: scope == j; hue: c > 0 ? track-hue : Sig.idle; clicked => { scope = j; lane-sel = -1; } }
        }
        if sel-id < 0 && track-id < 0: Text { x: 16px; y: 70px; text: "Click a track's name to see its controls here."; color: Sig.label; font-family: Sig.cond; font-size: 15px; }

        // CONTROLS
        if panel == 0 && sel-id >= 0: Rectangle {
            Rectangle { x: 16px; y: 58px; width: 36px; height: 3px; background: sel-hue; }
            Text { x: 64px; y: 50px; width: 800px; text: sel-title; color: sel-hue; font-family: Sig.wide; font-weight: 800; font-size: 16px; overflow: elide; }
            for c[i] in controls: ArcKnob {
                visible: i < 8;
                x: 16px + i * 128px;
                y: 84px;
                width: 120px;
                height: 160px;
                item: c;
                hue: sel-hue;
                changed(v) => { root.control(i, v); }
            }
        }
        if panel == 0 && sel-id >= 0 && sel-sound: Rectangle {
            x: parent.width - 560px;
            width: 548px;
            Rectangle { x: -12px; y: 60px; width: 1px; height: parent.height - 76px; background: Sig.line; }
            Text { x: 0; y: 60px; text: "ARPEGGIATOR"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
            Brk { x: 0; y: 78px; width: 80px; height: 40px; label: "ARP"; sub: arp.on ? "ON" : "OFF"; hue: rgb(198, 255, 26); on: arp.on; clicked => { root.arp-set(sel-id, { on: !arp.on, rate: arp.rate, mode: arp.mode, octaves: arp.octaves, gate: arp.gate, hold: arp.hold }); } }
            Brk { x: 88px; y: 78px; width: 80px; height: 40px; label: "HOLD"; on: arp.hold; clicked => { root.arp-set(sel-id, { on: arp.on, rate: arp.rate, mode: arp.mode, octaves: arp.octaves, gate: arp.gate, hold: !arp.hold }); } }
            HorizontalLayout {
                x: 184px;
                y: 76px;
                height: 44px;
                for n[k] in ["1/4", "1/8", "1/16", "1/32"]: WordTab { label: n; on: arp.rate == k; hue: rgb(198, 255, 26); clicked => { root.arp-set(sel-id, { on: arp.on, rate: k, mode: arp.mode, octaves: arp.octaves, gate: arp.gate, hold: arp.hold }); } }
            }
            HorizontalLayout {
                x: 0;
                y: 126px;
                height: 44px;
                for n[k] in ["UP", "DOWN", "UP DOWN", "RANDOM", "AS PLAYED"]: WordTab { label: n; on: arp.mode == k; hue: rgb(198, 255, 26); clicked => { root.arp-set(sel-id, { on: arp.on, rate: arp.rate, mode: k, octaves: arp.octaves, gate: arp.gate, hold: arp.hold }); } }
            }
            Text { x: 0; y: 178px; text: "OCTAVES"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
            HorizontalLayout {
                x: 0;
                y: 192px;
                height: 44px;
                for n in [1, 2, 3]: WordTab { label: n; on: arp.octaves == n; hue: rgb(198, 255, 26); clicked => { root.arp-set(sel-id, { on: arp.on, rate: arp.rate, mode: arp.mode, octaves: n, gate: arp.gate, hold: arp.hold }); } }
            }
            Text { x: 184px; y: 178px; text: "GATE"; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; }
            HorizontalLayout {
                x: 184px;
                y: 192px;
                height: 44px;
                for g in [25, 50, 75, 100]: WordTab { label: g + "%"; on: round(arp.gate * 100) == g; hue: rgb(198, 255, 26); clicked => { root.arp-set(sel-id, { on: arp.on, rate: arp.rate, mode: arp.mode, octaves: arp.octaves, gate: g / 100, hold: arp.hold }); } }
            }
        }

        // DEVICES: the track's chain left to right, then its modulators.
        if panel == 1 && track-id >= 0: Flickable {
            x: 0;
            y: 56px;
            width: parent.width;
            height: 196px;
            content-width: (devices.length + mods.length) * 216px + 40px;
            for d[i] in devices: Rectangle {
                x: 16px + i * 216px;
                y: 8px;
                width: 216px;
                height: 176px;
                DeviceBox {
                    x: 0;
                    d: d;
                    scope: scope;
                    selected: d.id == sel-id;
                    pick => { root.select(d.id); }
                    bypass(on) => { root.bypass(d.id, on); }
                    rule(v) => { root.clip-fx(track-id, scope, d.id, v); }
                }
                if i < devices.length - 1: Rectangle { x: 198px; y: 86px; width: 16px; height: 2px; background: Sig.idle; }
            }
            for d[i] in mods: DeviceBox {
                x: 32px + (devices.length + i) * 216px;
                y: 8px;
                d: d;
                scope: -1;
                selected: d.id == sel-id;
                pick => { root.select(d.id); }
            }
        }
        if panel == 1 && track-id >= 0: Text { x: 16px; y: parent.height - 50px; width: parent.width - 32px; text: "Effects after CLIPS play on the live part and the clips; pick a clip above to switch an effect for that clip. Add effects and modulators from the left."; color: Sig.label; font-family: Sig.cond; font-size: 12px; overflow: elide; }

        // MODULATION: lanes of the track, or of one clip; draw on the lane.
        if panel == 2 && track-id >= 0: Rectangle {
            y: 56px;
            height: parent.height - 56px - 30px;
            Flickable {
                x: 16px;
                y: 0;
                width: 360px;
                height: parent.height - 74px;
                content-height: lanes.length * 40px;
                for l[i] in lanes: NavRow {
                    y: i * 40px;
                    width: parent.width;
                    title: l.label;
                    mark: l.bars + " BAR" + (l.bars > 1 ? "S" : "");
                    on: l.id == lane-sel || (lane-sel < 0 && i == 0);
                    hue: Sig.amber;
                    clicked => { lane-sel = l.id; }
                }
            }
            if lanes.length == 0: Text { x: 16px; y: 8px; width: 360px; text: scope < 0 ? "No lanes on this track. Turn on WRITE and move a control, or add one below." : "No lanes in clip " + (scope + 1) + ". Move a control with WRITE on while it plays, or add one below."; color: Sig.label; font-family: Sig.cond; font-size: 13px; wrap: word-wrap; }
            Text { x: 16px; y: parent.height - 72px; width: 360px; text: "ADD A LANE FOR " + sel-title; color: Sig.label; font-family: Sig.cond; font-weight: 600; font-size: 12px; letter-spacing: 1px; overflow: elide; }
            Flickable {
                x: 16px;
                y: parent.height - 56px;
                width: 360px;
                height: 44px;
                content-width: controls.length * 120px;
                HorizontalLayout {
                    for c in controls: WordTab { label: "+ " + c.label; hue: Sig.amber; clicked => { root.add-lane(track-id, scope, sel-id, c.key); } }
                }
            }
            for l[i] in lanes: Rectangle {
                visible: l.id == lane-sel || (lane-sel < 0 && i == 0);
                x: 400px;
                y: 0;
                width: parent.width - 416px;
                height: parent.height;
                HorizontalLayout {
                    x: 0;
                    y: 0;
                    height: 44px;
                    for b in [1, 2, 4, 8, 16]: WordTab { label: b; on: l.bars == b; hue: Sig.amber; clicked => { root.lane-bars(l.id, b); } }
                    Rectangle { width: 24px; }
                    WordTab { label: "DRAW"; on: !erasing; hue: Sig.amber; clicked => { erasing = false; } }
                    WordTab { label: "ERASE"; on: erasing; hue: Sig.red; clicked => { erasing = true; } }
                    Rectangle { width: 24px; }
                    WordTab { label: "REMOVE LANE"; hue: Sig.red; clicked => { root.remove-lane(l.id); lane-sel = -1; } }
                }
                Rectangle {
                    y: 52px;
                    height: parent.height - 52px;
                    background: Sig.well;
                    for k in l.bars * 4: Rectangle { x: parent.width * k / (l.bars * 4); width: 1px; background: mod(k, 4) == 0 ? Sig.idle : Sig.line; }
                    Path {
                        width: parent.width;
                        height: parent.height;
                        viewbox-width: 1000;
                        viewbox-height: 100;
                        fit: fill;
                        stroke: Sig.amber;
                        stroke-width: 2px;
                        commands: l.curve;
                    }
                    if l.playing: Rectangle { x: parent.width * l.position; width: 2px; background: Sig.white; }
                    property <float> lx;
                    property <float> lv;
                    TouchArea {
                        mouse-cursor: crosshair;
                        pointer-event(e) => {
                            if (e.kind == PointerEventKind.down) {
                                lx = clamp(self.mouse-x / self.width, 0, 1);
                                lv = clamp(1 - self.mouse-y / self.height, 0, 1);
                                if (erasing) { root.erase-lane(l.id, lx, lx); } else { root.draw-lane(l.id, lx, lv, lx, lv); }
                            }
                        }
                        moved => {
                            if (self.pressed) {
                                if (erasing) {
                                    root.erase-lane(l.id, lx, clamp(self.mouse-x / self.width, 0, 1));
                                } else {
                                    root.draw-lane(l.id, lx, lv, clamp(self.mouse-x / self.width, 0, 1), clamp(1 - self.mouse-y / self.height, 0, 1));
                                }
                                lx = clamp(self.mouse-x / self.width, 0, 1);
                                lv = clamp(1 - self.mouse-y / self.height, 0, 1);
                            }
                        }
                    }
                }
            }
        }
        for s in [status]: Text { x: 16px; y: parent.height - 26px; width: parent.width - 32px; text: s; color: Sig.label; font-family: Sig.cond; font-size: 12px; overflow: elide; }
    }
}
}
