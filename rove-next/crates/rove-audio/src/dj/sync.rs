//! Beat sync between the two decks. The deck that turns sync on follows
//! the other (the leader): its tempo tracks the leader's BPM, a jump puts
//! it on the leader's beat when sync engages or it starts, and a small
//! speed correction holds the phase from then on, as DJ software does.
use super::{Deck, DECKS};

/// Phase pull: speed correction per beat of phase error, capped so the
/// pitch never audibly wobbles.
const PULL: f64 = 0.2;
const MAX_PULL: f64 = 0.02;

#[derive(Default)]
pub struct Sync {
    pub on: [bool; DECKS],
    pub leader: usize,
}

impl Sync {
    /// The deck that follows, if any.
    pub fn follower(&self) -> Option<usize> {
        (0..DECKS).find(|&d| self.on[d] && d != self.leader)
    }

    pub fn engage(&mut self, deck: usize, on: bool) {
        self.on[deck] = on;
        if on {
            self.leader = (deck + 1) % DECKS;
        }
    }
}

/// Tempo ratio that makes `follower` play at `leader`'s BPM, matching at
/// half or double time when that is closer (a 70 BPM track against 140).
fn matched_tempo(leader: &Deck, follower: &Deck) -> Option<f64> {
    let target = leader.bpm()? * (1.0 + leader.tempo());
    let own = follower.bpm()?;
    let mut ratio = target / own;
    while ratio > 1.5 {
        ratio *= 0.5;
    }
    while ratio < 0.75 {
        ratio *= 2.0;
    }
    Some(ratio - 1.0)
}

/// Phase of the leader in beats of the follower: equal tempos mean equal
/// phase; at half/double time, each follower beat spans two leader beats.
fn leader_phase(leader: &Deck, follower: &Deck) -> Option<f64> {
    let beat = leader.beat()?;
    let ratio =
        (follower.bpm()? * (1.0 + follower.tempo())) / (leader.bpm()? * (1.0 + leader.tempo()));
    Some((beat * ratio).rem_euclid(1.0))
}

/// Snap the follower onto the leader's beat.
pub fn align(decks: &mut [Deck; DECKS], sync: &Sync) {
    let Some(f) = sync.follower() else { return };
    let (l, f) = split(decks, sync.leader, f);
    if let Some(tempo) = matched_tempo(l, f) {
        f.set_tempo(tempo);
    }
    if let Some(phase) = leader_phase(l, f) {
        f.align(phase);
    }
}

/// Once per block: hold the follower's tempo and phase on the leader.
pub fn follow(decks: &mut [Deck; DECKS], sync: &Sync) {
    let Some(f) = sync.follower() else {
        for d in decks.iter_mut() {
            d.set_bias(0.0);
        }
        return;
    };
    let (l, f) = split(decks, sync.leader, f);
    let Some(tempo) = matched_tempo(l, f) else {
        f.set_bias(0.0);
        return;
    };
    f.set_tempo(tempo);
    let bias = match (leader_phase(l, f), f.beat()) {
        (Some(target), Some(beat)) if l.playing() && f.playing() && !f.nudging() => {
            let mut error = target - beat.rem_euclid(1.0);
            if error > 0.5 {
                error -= 1.0;
            } else if error < -0.5 {
                error += 1.0;
            }
            (error * PULL).clamp(-MAX_PULL, MAX_PULL)
        }
        _ => 0.0,
    };
    f.set_bias(bias);
}

fn split(decks: &mut [Deck; DECKS], leader: usize, follower: usize) -> (&Deck, &mut Deck) {
    let (a, b) = decks.split_at_mut(1);
    if leader == 0 {
        (&a[0], &mut b[follower - 1])
    } else {
        (&b[leader - 1], &mut a[follower])
    }
}
