//! Device-profile resource admission and virtual surface ownership.
use super::{Error, Host};
use crate::{registry::State, resources};

impl Host {
    pub fn program_usage(&self) -> Result<usize, Error> {
        Ok(self.resource_usage()?.instructions_per_frame)
    }

    fn account_with_gpu<'a>(
        states: impl IntoIterator<Item = &'a State>,
        gpu: u64,
    ) -> Result<resources::Reservation, Error> {
        let mut usage = resources::account(states).map_err(Error::Resources)?;
        usage
            .reserve(resources::Reservation {
                ram_bytes: gpu,
                gpu_bytes: gpu,
                ..resources::Reservation::default()
            })
            .map_err(Error::Resources)?;
        Ok(usage)
    }

    /// Active logical DSP and virtual surface storage, not process RSS.
    pub fn resource_usage(&self) -> Result<resources::Reservation, Error> {
        Self::account_with_gpu(
            self.instances
                .values()
                .filter(|i| i.engine.is_some())
                .map(|i| &i.state),
            self.gpu.used(),
        )
    }

    pub(super) fn admit(&self, candidate: &State) -> Result<(), Error> {
        Self::account_with_gpu(
            self.instances
                .values()
                .filter(|i| i.engine.is_some())
                .map(|i| &i.state)
                .chain(std::iter::once(candidate)),
            self.gpu.used(),
        )
        .map(|_| ())
    }

    /// Allocate a CPU-backed virtual RGBA8 surface, not a native GPU texture.
    pub fn gpu_allocate(
        &mut self,
        id: u64,
        width: u32,
        height: u32,
        buffers: u32,
    ) -> Result<(), Error> {
        let bytes = crate::gpu_budget::rgba8_bytes(width, height, buffers)
            .map_err(Error::Resources)?;
        let mut total = self.resource_usage()?;
        total
            .reserve(resources::Reservation {
                ram_bytes: bytes,
                gpu_bytes: bytes,
                ..resources::Reservation::default()
            })
            .map_err(Error::Resources)?;
        self.gpu
            .allocate(id, bytes)
            .map_err(Error::Resources)
    }

    pub fn gpu_release(&mut self, id: u64) -> Result<(), Error> {
        if self.gpu.release(id) {
            Ok(())
        } else {
            Err(Error::Resources(resources::Error::Budget))
        }
    }

    pub fn gpu_clear(&mut self, id: u64, byte: u8) -> Result<(), Error> {
        self.gpu.clear(id, byte).map_err(Error::Resources)
    }
}
