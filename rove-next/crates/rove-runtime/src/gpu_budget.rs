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
        let bytes = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|n| n.checked_mul(u64::from(buffers)))
            .and_then(|n| n.checked_mul(4))
            .ok_or(Error::Budget)?;
        self.reserve(id, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rove_core::device::{GPU_LAB_BYTES, HEIGHT, WIDTH};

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
        budget.reserve_rgba8(1, WIDTH, HEIGHT, 3).expect("triple buffer");
        assert_eq!(budget.used(), 24_883_200);
        assert_eq!(
            budget.reserve_rgba8(2, u32::MAX, u32::MAX, 4),
            Err(Error::Budget)
        );
        assert_eq!(budget.used(), 24_883_200);
    }
}
