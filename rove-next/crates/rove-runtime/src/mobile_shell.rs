//! Renderer-neutral mobile navigation. All commands execute on the control plane.
use crate::{
    app_host::{Error as HostError, Host, Id, MAX_INSTANCES},
    cartridge::Cartridge,
    launcher_view::{controls, ControlView, Orientation, Tile},
    registry::Registry,
    resources::MAX_PROGRAM_INSTRUCTIONS,
};

use std::collections::BTreeMap;

pub const ENCODERS: usize = 8;
pub const BOTTOM_HEIGHT: u32 = 96;
pub const HEADER_HEIGHT: u32 = 80;
pub const MIN_TARGET: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub bottom_y: u32,
    pub columns: usize,
    pub control_rows: usize,
}

impl Layout {
    pub fn new(orientation: Orientation) -> Self {
        let (width, height) = orientation.dimensions();
        let columns = match orientation {
            Orientation::Landscape => 4,
            Orientation::Portrait => 2,
        };
        Self {
            width,
            height,
            bottom_y: height - BOTTOM_HEIGHT,
            columns,
            control_rows: ENCODERS / columns,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PageView {
    pub id: String,
    pub title: String,
    pub controls: Vec<ControlView>,
}

#[derive(Clone, Debug)]
pub struct View {
    pub instance: Id,
    pub tile: Tile,
    pub running: bool,
    pub pages: Vec<PageView>,
    pub page: usize,
    pub bank: usize,
    pub actions: Vec<(String, String)>,
    pub fm: Option<crate::fm_app::topology::Topology>,
    pub envelope: Option<crate::fm_app::envelope::EnvelopeView>,
    pub generation: u64,
    pub layout: Layout,
}

impl View {
    /// Preserve the original normalized wire format. The opt-in detailed
    /// form appends integer bounds for FM selectors, sourced from the schema.
    pub fn wire(&self, detail: bool) -> String {
        use std::fmt::Write as _;
        let kind = if detail { "view-detail" } else { "view" };
        let mut result = format!(
            "{kind} {} {} {} {} {} {}",
            self.generation,
            self.instance,
            self.page,
            self.bank,
            self.layout.width,
            self.layout.height
        );
        if let Some(fm) = self.fm.filter(|_| detail) {
            let _ = write!(result, " {}", fm.wire());
        }
        if let Some(envelope) = self.envelope.filter(|_| detail) {
            let _ = write!(result, " {}", envelope.wire());
        }
        for control in self.visible() {
            let _ = write!(result, " {}={}", control.id, control.normalized);
            if detail && self.tile.engine == crate::fm_app::ID && control.unit == "index" {
                let _ = write!(result, ":{}:{}", control.min, control.max);
            }
        }
        result
    }

    pub fn bank_count(&self) -> usize {
        self.pages[self.page]
            .controls
            .len()
            .div_ceil(ENCODERS)
            .max(1)
    }

    pub fn visible(&self) -> &[ControlView] {
        let start = self.bank * ENCODERS;
        let page = &self.pages[self.page].controls;
        &page[start..(start + ENCODERS).min(page.len())]
    }
}

/// System snapshot is available even when no cartridge has focus.
#[derive(Clone, Debug)]
pub struct SystemView {
    pub generation: u64,
    pub layout: Layout,
    pub focus: Option<Id>,
    pub open: Vec<OpenApp>,
    pub instance_limit: usize,
    pub program_usage: usize,
    pub program_limit: usize,
}

#[derive(Clone, Debug)]
pub struct OpenApp {
    pub instance: Id,
    pub tile: Tile,
    pub running: bool,
}

#[derive(Debug)]
pub enum Error {
    NoFocus,
    Stale,
    Bounds,
    Host(HostError),
}

pub struct Shell {
    orientation: Orientation,
    instance: Option<Id>,
    page: usize,
    bank: usize,
    generation: u64,
    navigation: BTreeMap<Id, (usize, usize)>,
}

fn pages(package: &Cartridge, all: &[ControlView]) -> Vec<PageView> {
    if let Some(ui) = package.ui() {
        ui.pages()
            .iter()
            .map(|page| PageView {
                id: page.id.clone(),
                title: page.title.clone(),
                controls: page
                    .controls
                    .iter()
                    .filter_map(|id| all.iter().find(|c| c.id == id).copied())
                    .collect(),
            })
            .collect()
    } else {
        vec![PageView {
            id: "main".into(),
            title: "Main".into(),
            controls: all.to_vec(),
        }]
    }
}

impl Shell {
    pub fn new(orientation: Orientation) -> Self {
        Self {
            orientation,
            instance: None,
            page: 0,
            bank: 0,
            generation: 0,
            navigation: BTreeMap::new(),
        }
    }

    fn invalidate(&mut self) {
        self.generation = self.generation.saturating_add(1);
    }

    fn sync_focus(&mut self, host: &Host) {
        // Only live instance identities may retain navigation state.
        self.navigation.retain(|id, _| host.state(*id).is_some());
        if self.instance != host.focus() {
            self.instance = host.focus();
            (self.page, self.bank) = self
                .instance
                .and_then(|id| self.navigation.get(&id).copied())
                .unwrap_or_default();
            self.invalidate();
        }
    }

    pub fn session_replaced(&mut self) {
        self.navigation.clear();
        self.instance = None;
        self.page = 0;
        self.bank = 0;
        self.invalidate();
    }

    pub fn orient(&mut self, orientation: Orientation) {
        if self.orientation != orientation {
            self.orientation = orientation;
            self.invalidate();
        }
    }

    pub fn show(&mut self, host: &mut Host, id: Id) -> Result<(), Error> {
        host.show(id).map_err(Error::Host)?;
        self.sync_focus(host);
        Ok(())
    }

    pub fn home(&mut self, host: &mut Host) {
        host.home();
        self.sync_focus(host);
    }

    pub fn system(&mut self, host: &Host) -> Result<SystemView, Error> {
        self.sync_focus(host);
        Ok(SystemView {
            generation: self.generation,
            layout: Layout::new(self.orientation),
            focus: self.instance,
            open: host
                .instances()
                .map(|(instance, package, running, ..)| OpenApp {
                    instance,
                    tile: Tile::from(package),
                    running,
                })
                .collect(),
            instance_limit: MAX_INSTANCES,
            program_usage: host.program_usage().map_err(Error::Host)?,
            program_limit: MAX_PROGRAM_INSTRUCTIONS,
        })
    }

    pub fn snapshot(&mut self, host: &Host) -> Result<View, Error> {
        self.sync_focus(host);
        let id = self.instance.ok_or(Error::NoFocus)?;
        let (_, package, running, ..) =
            host.instances().find(|i| i.0 == id).ok_or(Error::NoFocus)?;
        let state = host.state(id).ok_or(Error::NoFocus)?;
        let pages = pages(package, &controls(state));
        let actions = package.ui().map_or_else(Vec::new, |ui| {
            ui.actions()
                .iter()
                .map(|a| (a.id.clone(), a.title.clone()))
                .collect()
        });
        let envelope = pages
            .get(self.page)
            .and_then(|page| crate::fm_app::envelope::EnvelopeView::from_state(state, &page.id));
        Ok(View {
            instance: id,
            tile: Tile::from(package),
            running,
            pages,
            page: self.page,
            bank: self.bank,
            actions,
            fm: crate::fm_app::topology::Topology::from_state(state),
            envelope,
            generation: self.generation,
            layout: Layout::new(self.orientation),
        })
    }

    /// One bounded, validated scene for the exact focused installed release.
    /// Full normalized state is included so artwork can bind off-page controls.
    pub fn visual(&mut self, host: &Host) -> Result<String, Error> {
        use std::fmt::Write as _;
        let view = self.snapshot(host)?;
        let (_, package, ..) = host
            .instances()
            .find(|i| i.0 == view.instance)
            .ok_or(Error::NoFocus)?;
        let ui = package.ui();
        let theme = ui.and_then(|ui| ui.theme()).map_or("-", |t| t.key());
        let mut result = format!("visual {} {} {theme}|", view.generation, view.instance);
        let state = host.state(view.instance).ok_or(Error::NoFocus)?;
        for (index, control) in controls(state).iter().enumerate() {
            if index != 0 {
                result.push(' ');
            }
            let _ = write!(result, "{}={}", control.id, control.normalized);
        }
        if let Some(ui) = ui {
            for shape in ui.artwork() {
                let _ = write!(result, "|{}", shape.encode());
            }
        }
        Ok(result)
    }

    fn checked(&mut self, host: &Host, generation: u64) -> Result<View, Error> {
        let view = self.snapshot(host)?;
        if view.generation != generation {
            return Err(Error::Stale);
        }
        Ok(view)
    }

    pub fn page(&mut self, host: &Host, generation: u64, index: usize) -> Result<(), Error> {
        let view = self.checked(host, generation)?;
        if index >= view.pages.len() {
            return Err(Error::Bounds);
        }
        if self.page != index {
            self.page = index;
            self.bank = 0;
            self.navigation
                .insert(view.instance, (self.page, self.bank));
            self.invalidate();
        }
        Ok(())
    }

    pub fn bank(&mut self, host: &Host, generation: u64, index: usize) -> Result<(), Error> {
        let view = self.checked(host, generation)?;
        let count = view.bank_count();
        if index >= count {
            return Err(Error::Bounds);
        }
        if self.bank != index {
            self.bank = index;
            self.navigation
                .insert(view.instance, (self.page, self.bank));
            self.invalidate();
        }
        Ok(())
    }

    /// The physical encoder and touch slider both refer to the current view
    /// generation, never a global parameter number or an arbitrary instance.
    pub fn control(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        generation: u64,
        slot: usize,
        value: f32,
    ) -> Result<(), Error> {
        let view = self.checked(host, generation)?;
        let control = view.visible().get(slot).ok_or(Error::Bounds)?;
        host.set(registry, view.instance, control.id, value)
            .map_err(Error::Host)
    }

    /// Set an exact algorithm index (-1 inherits) for the focused FM instance.
    pub fn fm_algorithm(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        generation: u64,
        raw: i8,
    ) -> Result<(), Error> {
        let view = self.checked(host, generation)?;
        if view.fm.is_none() || !(-1..=31).contains(&raw) {
            return Err(Error::Bounds);
        }
        host.set(
            registry,
            view.instance,
            "algorithm",
            f32::from(raw + 1) / 32.0,
        )
        .map_err(Error::Host)
    }

    pub fn action(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        generation: u64,
        id: &str,
    ) -> Result<(), Error> {
        let view = self.checked(host, generation)?;
        if !view.actions.iter().any(|a| a.0 == id) {
            return Err(Error::Bounds);
        }
        host.action(registry, view.instance, id)
            .map_err(Error::Host)
    }
}
