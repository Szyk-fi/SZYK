//! Original ROVE forward loop playback with an overlapping seam crossfade.
//! Borrowed mono samples, fractional playback and no allocation.

use crate::finite_sample;

pub struct LoopPlayer<'a> {
    source: &'a [f32],
    fade: usize,
    position: f64,
    increment: f64,
}

impl<'a> LoopPlayer<'a> {
    /// Source is the exact selected loop region. Fade is in source
    /// frames; overlap shortens the repeating period by fade frames.
    /// No bandlimiting, automatic loop search or reverse crossfade.
    pub fn new(source: &'a [f32], fade: usize, increment: f64) -> Option<Self> {
        if !(2..=16_777_216).contains(&source.len())
            || fade > (source.len() - 2) / 2
            || !(0.0..=4.0).contains(&increment)
        {
            return None;
        }
        Some(Self {
            source,
            fade,
            position: fade as f64,
            increment,
        })
    }

    pub fn period(&self) -> usize {
        self.source.len() - self.fade
    }

    pub fn reset(&mut self) {
        self.position = self.fade as f64;
    }

    pub fn set_increment(&mut self, increment: f64) -> bool {
        if !(0.0..=4.0).contains(&increment) {
            return false;
        }
        self.increment = increment;
        true
    }

    fn sample(&self, position: f64) -> f64 {
        let index = position as usize;
        let fraction = position - index as f64;
        let next = if index + 1 == self.source.len() {
            self.fade
        } else {
            index + 1
        };
        let a = f64::from(
            finite_sample(self.source.get(index).copied().unwrap_or(0.0)).clamp(-1.0, 1.0),
        );
        let b = f64::from(
            finite_sample(self.source.get(next).copied().unwrap_or(0.0)).clamp(-1.0, 1.0),
        );
        a + (b - a) * fraction
    }

    pub fn tick(&mut self) -> f32 {
        let seam = self.period() as f64;
        let output = if self.fade > 0 && self.position >= seam {
            let offset = self.position - seam;
            let blend = offset / self.fade as f64;
            let end = self.sample(self.position);
            let start = self.sample(offset);
            end + (start - end) * blend
        } else {
            self.sample(self.position)
        };
        self.position += self.increment;
        if self.position >= self.source.len() as f64 {
            self.position = self.fade as f64 + (self.position - self.fade as f64) % seam;
        }
        finite_sample(output as f32).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::LoopPlayer;

    #[test]
    fn integer_loop_without_fade() -> Result<(), &'static str> {
        let mut player = LoopPlayer::new(&[0.0, 0.25, 0.5, 0.75], 0, 1.0).ok_or("loop")?;
        for _ in 0..8 {
            for expected in [0.0, 0.25, 0.5, 0.75] {
                assert_eq!(player.tick(), expected);
            }
        }
        Ok(())
    }

    #[test]
    fn crossfade_period_and_seam() -> Result<(), &'static str> {
        let source = [0.0, 0.25, 0.5, 0.75, 1.0, -0.5];
        let mut player = LoopPlayer::new(&source, 2, 1.0).ok_or("loop")?;
        assert_eq!(player.period(), 4);
        for _ in 0..8 {
            for expected in [0.5, 0.75, 1.0, -0.125] {
                assert_eq!(player.tick(), expected);
            }
        }
        player.reset();
        assert_eq!(player.tick(), 0.5);
        assert!(!player.set_increment(f64::NAN));
        assert!(LoopPlayer::new(&source, 3, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn fractional_wrap_and_constant_input() -> Result<(), &'static str> {
        for fade in [0, 1, 2] {
            for increment in [0.0, 0.125, 1.0, 3.75, 4.0] {
                let mut player = LoopPlayer::new(&[0.5; 6], fade, increment).ok_or("loop")?;
                for _ in 0..4096 {
                    assert_eq!(player.tick(), 0.5);
                }
            }
        }
        Ok(())
    }
}
