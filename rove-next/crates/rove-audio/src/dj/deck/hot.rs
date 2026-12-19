//! Hot cues: eight points per track. A pad on an empty cue stores the
//! head there; on a stored cue it jumps (and starts a stopped deck), so
//! a set of cues plays like a sampler of the track's moments.
use super::Deck;

pub const HOT_CUES: usize = 8;

impl Deck {
    /// Press hot cue `n` (1..8). Returns false for a bad number or no track.
    pub fn hot_cue(&mut self, n: usize) -> bool {
        if self.track.is_none() || !(1..=HOT_CUES).contains(&n) {
            return false;
        }
        match self.hot[n - 1] {
            None => self.hot[n - 1] = Some(self.position),
            Some(at) if self.playing => self.jump(at),
            Some(at) => {
                self.position = at;
                self.play(true);
            }
        }
        true
    }

    pub fn clear_hot_cue(&mut self, n: usize) -> bool {
        match self.hot.get_mut(n.wrapping_sub(1)) {
            Some(cue) => {
                *cue = None;
                true
            }
            None => false,
        }
    }

    /// Where hot cue `n` sits, in seconds.
    pub fn hot_cue_seconds(&self, n: usize) -> Option<f64> {
        let track = self.track.as_ref()?;
        let at = (*self.hot.get(n.wrapping_sub(1))?)?;
        Some(at / f64::from(track.rate()))
    }
}
