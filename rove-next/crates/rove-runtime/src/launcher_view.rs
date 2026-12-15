//! Read-only mobile launcher and control models for a future native compositor.
use crate::{
    cartridge::{Cartridge, Icon},
    cartridge_store::{self, Store},
    launcher::{InstanceId, Launcher, Status},
    registry::{Registry, State},
};
use rove_core::Scale;
use rove_sdk::app::Update;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Landscape,
    Portrait,
}

impl Orientation {
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Landscape => (rove_core::device::WIDTH, rove_core::device::HEIGHT),
            Self::Portrait => (rove_core::device::HEIGHT, rove_core::device::WIDTH),
        }
    }

    pub fn columns(self) -> usize {
        match self {
            Self::Landscape => 6,
            Self::Portrait => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub id: String,
    pub release: u32,
    pub title: String,
    pub icon: Icon,
    pub engine: &'static str,
}

impl From<&Cartridge> for Tile {
    fn from(package: &Cartridge) -> Self {
        Self {
            id: package.id().to_owned(),
            release: package.release(),
            title: package.title().to_owned(),
            icon: package.icon(),
            engine: package.engine(),
        }
    }
}

/// One tile per installed cartridge ID. Highest release selected for discovery;
/// explicit older releases are still available through Store and Launcher.
pub fn home_tiles(store: &Store, registry: &Registry) -> Result<Vec<Tile>, cartridge_store::Error> {
    let packages = store.list(registry)?;
    let mut tiles: Vec<Tile> = Vec::new();
    for package in &packages {
        let tile = Tile::from(package);
        if let Some(last) = tiles.last_mut().filter(|last| last.id == tile.id) {
            *last = tile;
        } else {
            tiles.push(tile);
        }
    }
    Ok(tiles)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTile {
    pub instance: InstanceId,
    pub cartridge: Tile,
    pub status: Status,
}

pub fn open_tiles(launcher: &Launcher) -> Vec<OpenTile> {
    launcher
        .instances()
        .map(|(instance, package, status)| OpenTile {
            instance,
            cartridge: Tile::from(package),
            status,
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct ControlView {
    pub id: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub value: f32,
    pub normalized: f32,
    pub min: f32,
    pub max: f32,
    pub scale: Scale,
    pub update: Update,
}

/// The native view and physical encoder bindings consume the same values.
pub fn controls(state: &State) -> Vec<ControlView> {
    state
        .descriptor()
        .controls
        .iter()
        .filter_map(|control| {
            let p = control.parameter;
            let value = state.get(p.id)?;
            Some(ControlView {
                id: p.id,
                label: control.name,
                unit: p.unit,
                value,
                normalized: p.normalized(value).ok()?,
                min: p.min,
                max: p.max,
                scale: p.scale,
                update: control.update,
            })
        })
        .collect()
}
