//! The shell side of the launcher styles (DECK, ORBIT, WALL, MARQUEE, SHELF): it owns the `Browser` (src/launcher_styles.rs),
//! turns the pointer events of the Slint panel into calls on it, and pushes the display list it builds into the pool of
//! `LPrim` rows the panel paints. Only rows that changed since the last frame are written, so a resting launcher costs
//! nothing and a moving one rewrites a few dozen rows. It never touches audio: an open request is handed back to the
//! timer, which opens the app on the same path a press on the list takes.
use super::*;
use slint::Model;
use portamax_sim::launcher_styles::{self as ls, Browser, Entry, Favs, Kind, Prim};

pub enum Ev {
    Down(f32, f32),
    Move(f32, f32),
    Up(f32, f32),
    Wheel(f32, f32),
}

pub struct StyleHost {
    pub b: Browser,
    prev: Vec<Prim>,
    model: Rc<slint::VecModel<LPrim>>,
    events: Rc<RefCell<Vec<Ev>>>,
    size: Rc<std::cell::Cell<(f32, f32)>>,
    last: std::time::Instant,
    /// The Launcher's section last seen, so a tile that opens the launcher on a section is followed.
    pub cat_seen: usize,
    /// Wall time spent building and writing frames, for the measurements.
    pub spent: std::time::Duration,
    pub frames: u32,
}

/// What the launcher knows about each app, in app order.
pub fn entries_for(names: &[String]) -> Vec<Entry> {
    names
        .iter()
        .map(|n| Entry {
            name: n.clone(),
            category: launcher::category(n),
            description: launcher::description(n),
            accent: app_palette(n).map_or(0xFFDA8A, |p| ((p.2.red() as u32) << 16) | ((p.2.green() as u32) << 8) | p.2.blue() as u32),
            has_preview: launcher::preview_file(n).is_some_and(|f| f.exists()),
            running: false,
        })
        .collect()
}

impl StyleHost {
    pub fn new(ui: &LiveHomeScreen, names: &[String]) -> StyleHost {
        let model = Rc::new(slint::VecModel::from(vec![LPrim::default(); ls::POOL]));
        ui.set_style_prims(model.clone().into());
        let events: Rc<RefCell<Vec<Ev>>> = Rc::default();
        let size = Rc::new(std::cell::Cell::new((764.0, 428.0)));
        { let e = events.clone(); ui.on_style_pointer(move |k, x, y| e.borrow_mut().push(match k { 0 => Ev::Down(x, y), 1 => Ev::Move(x, y), _ => Ev::Up(x, y) })); }
        { let e = events.clone(); ui.on_style_wheel(move |x, y| e.borrow_mut().push(Ev::Wheel(x, y))); }
        { let s = size.clone(); ui.on_style_resized(move |w, h| if w > 1.0 && h > 1.0 { s.set((w, h)); }); }
        let favs = Favs::load(portamax_sim::util::saves_dir().join("launcher_favourites.json"));
        let b = Browser::new(entries_for(names), favs, 764.0, 428.0, false);
        StyleHost { b, prev: Vec::new(), model, events, size, last: std::time::Instant::now(), cat_seen: 0, spent: Default::default(), frames: 0 }
    }

    /// The apps changed (a copy was made or removed): list them again, keeping the focus where it can be kept.
    pub fn sync_names(&mut self, names: &[String]) {
        if self.b.entries.len() != names.len() || self.b.entries.iter().zip(names).any(|(e, n)| &e.name != n) {
            let fresh = entries_for(names);
            self.b.entries = fresh;
            self.b.set_category(self.b.category);
        }
    }

    /// One frame of the shell's timer: the pointer events since the last one, the animation, and the repaint when
    /// something changed. Returns the app to open, if one was chosen.
    pub fn tick(&mut self, ui: &LiveHomeScreen, style: ls::LauncherStyle, compact: bool) -> Option<usize> {
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let (w, h) = self.size.get();
        self.b.set_style(style);
        self.b.set_size(w, h, compact);
        let events: Vec<Ev> = self.events.borrow_mut().drain(..).collect();
        for ev in events {
            match ev {
                Ev::Down(x, y) => self.b.pointer_down(x, y),
                Ev::Move(x, y) => self.b.pointer_move(x, y),
                Ev::Up(x, y) => self.b.pointer_up(x, y),
                Ev::Wheel(x, y) => self.b.wheel(x, y),
            }
        }
        if self.b.tick(dt) || self.prev.is_empty() {
            self.paint(ui);
        }
        self.b.take_open()
    }

    /// Writes the rows that changed.
    pub fn paint(&mut self, ui: &LiveHomeScreen) {
        let t = std::time::Instant::now();
        let frame = self.b.frame();
        let mut next = frame.prims;
        next.resize(ls::POOL.min(ls::POOL), Prim::NONE);
        if self.prev.len() != next.len() { self.prev = vec![Prim { kind: Kind::None, ..Prim::NONE }; next.len()]; self.prev[0].x = -1.0; }
        for (i, p) in next.iter().enumerate() {
            if self.prev[i] == *p { continue; }
            self.model.set_row_data(i, self.lprim(p));
        }
        self.prev = next;
        ui.set_launcher_style(self.b.style.index() as i32);
        self.spent += t.elapsed();
        self.frames += 1;
    }

    fn lprim(&self, p: &Prim) -> LPrim {
        let c = p.color;
        let image = match (p.kind, p.app) {
            (Kind::Image, Some(a)) => self.b.entries.get(a).and_then(|e| launcher_preview(&e.name)).unwrap_or_default(),
            _ => slint::Image::default(),
        };
        LPrim {
            kind: match p.kind { Kind::None => 0, Kind::Rect => 1, Kind::Ellipse => 2, Kind::Image => 3, Kind::Text => 4 },
            x: p.x, y: p.y, w: p.w, h: p.h,
            color: slint::Color::from_argb_u8((c & 255) as u8, (c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8),
            radius: p.radius,
            text: p.text.as_str().into(),
            size: p.size,
            align: p.align as i32,
            bold: p.bold,
            img: image,
            cover: p.cover,
        }
    }
}
