//! User-owned arrangement with exact installed package references.
use crate::{
    cartridge_store::{self, Store},
    combined_session,
    patch::{CvPatch, ModPatch},
    project::{Connection, InstanceId, Project, ProjectError},
    project_file,
    registry::Registry,
};
use rove_sdk::app::valid_id;
use std::collections::BTreeMap;

pub const MAX_MODULES: usize = 16;
pub const MAX_BYTES: usize = 1024 * 1024;
const MAGIC: &str = "ROVE-ARRANGEMENT 1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageRef {
    pub id: String,
    pub release: u32,
}

#[derive(Debug)]
pub enum Error {
    Store(cartridge_store::Error),
    Project(ProjectError),
    File(project_file::FileError),
    Compile(combined_session::Error),
    Format,
    Incompatible,
    Capacity,
    InvalidControl,
    Io(std::io::Error),
}

#[derive(Clone, Debug, Default)]
pub struct Arrangement {
    project: Project,
    packages: BTreeMap<InstanceId, PackageRef>,
}

impl Arrangement {
    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn packages(&self) -> &BTreeMap<InstanceId, PackageRef> {
        &self.packages
    }

    pub fn add(
        &mut self,
        registry: &Registry,
        store: &Store,
        id: &str,
        release: u32,
    ) -> Result<InstanceId, Error> {
        if self.packages.len() >= MAX_MODULES {
            return Err(Error::Capacity);
        }
        let package = store.get(registry, id, release).map_err(Error::Store)?;
        let instance = self
            .project
            .add_state(package.launch())
            .map_err(Error::Project)?;
        self.packages.insert(
            instance,
            PackageRef {
                id: id.to_owned(),
                release,
            },
        );
        Ok(instance)
    }

    pub fn remove(&mut self, id: InstanceId) -> Result<(), Error> {
        self.project
            .remove(id)
            .ok_or(Error::Project(ProjectError::UnknownInstance))?;
        self.packages.remove(&id);
        Ok(())
    }

    pub fn connect_audio(&mut self, edge: Connection) -> Result<(), Error> {
        self.project.connect(edge).map_err(Error::Project)
    }

    pub fn disconnect_audio(&mut self, edge: Connection) -> Result<(), Error> {
        if self.project.disconnect(edge) {
            Ok(())
        } else {
            Err(Error::Format)
        }
    }

    pub fn connect_cv(&mut self, patch: CvPatch) -> Result<(), Error> {
        self.project.connect_cv(patch).map_err(Error::Project)
    }

    pub fn connect_modulation(&mut self, patch: ModPatch) -> Result<(), Error> {
        self.project
            .connect_modulation(patch)
            .map_err(Error::Project)
    }

    pub fn disconnect_cv(&mut self, patch: &CvPatch) -> Result<(), Error> {
        let before = self.project.cv.len();
        self.project.cv.retain(|p| p != patch);
        if self.project.cv.len() == before {
            Err(Error::Format)
        } else {
            Ok(())
        }
    }

    pub fn disconnect_modulation(&mut self, patch: &ModPatch) -> Result<(), Error> {
        let before = self.project.modulation.len();
        self.project.modulation.retain(|p| p != patch);
        if self.project.modulation.len() == before {
            Err(Error::Format)
        } else {
            Ok(())
        }
    }

    pub fn set_output(&mut self, id: InstanceId) -> Result<(), Error> {
        self.project.set_output(Some(id)).map_err(Error::Project)
    }

    pub fn set_control(&mut self, id: InstanceId, key: &str, normalized: f32) -> Result<(), Error> {
        if !(0.0..=1.0).contains(&normalized) {
            return Err(Error::InvalidControl);
        }
        let state = self.project.state_mut(id).ok_or(Error::InvalidControl)?;
        let p = state
            .descriptor()
            .control(key)
            .ok_or(Error::InvalidControl)?
            .parameter;
        let value = p
            .from_normalized(normalized)
            .map_err(|_| Error::InvalidControl)?;
        state.set(key, value).map_err(|_| Error::InvalidControl)
    }

    /// Check exact releases and the actual graph compiler, not just syntax.
    pub fn validate(&self, registry: &Registry, store: &Store) -> Result<(), Error> {
        if self.packages.len() > MAX_MODULES
            || self.packages.len() != self.project.instances().count()
        {
            return Err(Error::Capacity);
        }
        for (&id, reference) in &self.packages {
            let package = store
                .get(registry, &reference.id, reference.release)
                .map_err(Error::Store)?;
            let state = self.project.state(id).ok_or(Error::Incompatible)?;
            let expected = package.launch();
            if !std::ptr::eq(state.descriptor(), expected.descriptor())
                || state.program_source() != expected.program_source()
            {
                return Err(Error::Incompatible);
            }
        }
        combined_session::prepare(&self.project, registry, rove_sdk::TARGET)
            .map_err(Error::Compile)?;
        Ok(())
    }

    pub fn encode(&self) -> Result<String, Error> {
        use std::fmt::Write as _;
        let mut text = format!("{MAGIC}\n");
        for (id, reference) in &self.packages {
            let _ = writeln!(text, "package {id} {} {}", reference.id, reference.release);
        }
        text.push_str("project\n");
        text.push_str(&project_file::encode(&self.project).map_err(Error::File)?);
        if text.len() > MAX_BYTES {
            return Err(Error::Capacity);
        }
        Ok(text)
    }

    pub fn decode(registry: &Registry, store: &Store, text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::Capacity);
        }
        let (header, body) = text.split_once("\nproject\n").ok_or(Error::Format)?;
        let mut lines = header.lines();
        if lines.next() != Some(MAGIC) {
            return Err(Error::Format);
        }
        let mut packages = BTreeMap::new();
        for line in lines {
            let fields: Vec<_> = line.split(' ').collect();
            let ["package", id, package, release] = fields.as_slice() else {
                return Err(Error::Format);
            };
            let id = id.parse().map_err(|_| Error::Format)?;
            let release = release.parse().map_err(|_| Error::Format)?;
            if packages.len() >= MAX_MODULES || !valid_id(package) || release == 0 {
                return Err(Error::Format);
            }
            if packages
                .insert(
                    id,
                    PackageRef {
                        id: (*package).to_owned(),
                        release,
                    },
                )
                .is_some()
            {
                return Err(Error::Format);
            }
        }
        let project = project_file::decode(registry, body).map_err(Error::File)?;
        let arrangement = Self { project, packages };
        arrangement.validate(registry, store)?;
        Ok(arrangement)
    }
}
