//! Virtual GPU allocation ledger. Renderer integration must reserve before allocation.
use crate::resources::{Error, Reservation};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Budget {
    allocations: BTreeMap<u64, u64>,
    used: u64,
}

impl Budget {
    pub fn used(&self) -> u64 {
        self.used
    }

    /// Replace an allocation atomically, counting all live reservations.
    pub fn reserve(&mut self, id: u64, bytes: u64) -> Result<(), Error> {
        if bytes == 0 || id == 0 {
            return Err(Error::Budget);
        }
        let previous = self.allocations.get(&id).copied().unwrap_or(0);
        let mut total = Reservation {
            ram_bytes: self.used - previous,
            gpu_bytes: self.used - previous,
            ..Reservation::default()
        };
        total.reserve(Reservation {
            ram_bytes: bytes,
            gpu_bytes: bytes,
            ..Reservation::default()
        })?;
        self.allocations.insert(id, bytes);
        self.used = total.gpu_bytes;
        Ok(())
    }

    pub fn release(&mut self, id: u64) -> bool {
        if let Some(bytes) = self.allocations.remove(&id) {
            self.used -= bytes;
            true
        } else {
            false
        }
    }

    pub fn reserve_rgba8(
        &mut self,
        id: u64,
        width: u32,
        height: u32,
        buffers: u32,
    ) -> Result<(), Error> {
        self.reserve(id, rgba8_bytes(width, height, buffers)?)
    }
}

/// Checked size of a nonempty RGBA8 surface or swapchain.
pub fn rgba8_bytes(width: u32, height: u32, buffers: u32) -> Result<u64, Error> {
    if width == 0 || height == 0 || buffers == 0 {
        return Err(Error::Budget);
    }
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|n| n.checked_mul(u64::from(buffers)))
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::Budget)
}

/// A virtual graphics allocator. Storage is real host RAM, but GPU semantics
/// are synthetic. New handles only: resizing requires releasing first.
#[derive(Default)]
pub struct SurfacePool {
    budget: Budget,
    surfaces: BTreeMap<u64, Vec<u8>>,
}

impl SurfacePool {
    pub fn used(&self) -> u64 {
        self.budget.used()
    }

    pub fn allocate(&mut self, id: u64, bytes: u64) -> Result<(), Error> {
        if self.surfaces.len() >= 32 || self.surfaces.contains_key(&id) {
            return Err(Error::Budget);
        }
        let size = usize::try_from(bytes).map_err(|_| Error::Budget)?;
        self.budget.reserve(id, bytes)?;
        let mut data = Vec::new();
        if data.try_reserve_exact(size).is_err() {
            self.budget.release(id);
            return Err(Error::Budget);
        }
        data.resize(size, 0);
        self.surfaces.insert(id, data);
        Ok(())
    }

    pub fn clear(&mut self, id: u64, byte: u8) -> Result<(), Error> {
        self.surfaces.get_mut(&id).ok_or(Error::Budget)?.fill(byte);
        Ok(())
    }

    pub fn release(&mut self, id: u64) -> bool {
        if self.surfaces.remove(&id).is_some() {
            self.budget.release(id)
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rove_core::device::{GPU_LAB_BYTES, HEIGHT, WIDTH};

    #[test]
    fn actual_virtual_surface_storage_is_bounded_and_reusable() {
        let mut pool = SurfacePool::default();
        pool.allocate(1, 16).expect("surface");
        pool.clear(1, 0x7f).expect("clear");
        assert_eq!(pool.surfaces.get(&1).expect("data"), &[0x7f; 16]);
        assert_eq!(pool.allocate(1, 32), Err(Error::Budget));
        assert_eq!(pool.allocate(2, GPU_LAB_BYTES), Err(Error::Budget));
        assert_eq!(pool.used(), 16);
        assert!(pool.release(1));
        assert_eq!(pool.used(), 0);
        pool.allocate(1, 32).expect("reusable handle");
        assert_eq!(pool.surfaces.get(&1).expect("data"), &[0; 32]);
    }

    #[test]
    fn replacement_and_release_are_transactional() {
        let mut budget = Budget::default();
        budget.reserve(1, GPU_LAB_BYTES).expect("exact limit");
        assert_eq!(budget.reserve(2, 1), Err(Error::Budget));
        assert_eq!(budget.reserve(1, u64::MAX), Err(Error::Budget));
        assert_eq!(budget.used(), GPU_LAB_BYTES);
        budget.reserve(1, 4).expect("shrink");
        assert!(budget.release(1));
        assert!(!budget.release(1));
        assert_eq!(budget.used(), 0);
    }

    #[test]
    fn framebuffer_budget_and_overflow() {
        let mut budget = Budget::default();
        budget
            .reserve_rgba8(1, WIDTH, HEIGHT, 3)
            .expect("triple buffer");
        assert_eq!(budget.used(), 24_883_200);
        assert_eq!(
            budget.reserve_rgba8(2, u32::MAX, u32::MAX, 4),
            Err(Error::Budget)
        );
        assert_eq!(budget.used(), 24_883_200);
    }
}
