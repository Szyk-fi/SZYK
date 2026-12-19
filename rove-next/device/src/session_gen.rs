//! Generated sessions for the navigation tests: N running apps laid out the
//! way a player builds them (a sound, one or two effects after it, and a
//! modulator on every fifth app), so the shell and the render are measured on
//! 5, 20, 50 and 100 apps instead of the three a hand-made set usually has.
use crate::{messages::Tile, space::Space};
use rove_runtime::{
    app_host::{Host, Id},
    cartridge_store::Store,
    registry::Registry,
};

/// One step of building a session, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Launch `app`; later steps name it by its position in the launches.
    Add(String, u32),
    /// Audio cable from launch `from` into launch `to`.
    Chain(usize, usize),
    /// Modulation from launch `from` into the first modulatable control of `to`.
    Modulate(usize, usize),
    /// Start a new rig (true: a patch rig); later launches go into it.
    Rig(bool),
}

/// Plan a session of exactly `n` apps from the catalog. Apps cycle through
/// each kind so a large session holds many different apps, not one repeated.
pub fn plan(catalog: &[Tile], n: usize) -> Vec<Step> {
    let of = |kind: &str| -> Vec<&Tile> { catalog.iter().filter(|t| t.kind == kind).collect() };
    let (sounds, effects, mods) = (of("synth"), of("effect"), of("modulator"));
    let mut steps = Vec::new();
    if sounds.is_empty() {
        return steps;
    }
    let (mut launched, mut s, mut e, mut m) = (0usize, 0usize, 0usize, 0usize);
    let mut group = 0usize;
    while launched < n {
        // Two chains to a rig, every third rig a patch: how a player who
        // builds a lot would end up, many small rigs rather than one heap.
        if group.is_multiple_of(2) {
            steps.push(Step::Rig(group / 2 % 3 == 2));
        }
        group += 1;
        let head = add(&mut steps, &mut launched, sounds[s % sounds.len()]);
        s += 1;
        // Effects after the sound: two in every other group, else one.
        let mut tail = head;
        for _ in 0..(1 + head % 2) {
            if launched >= n || effects.is_empty() {
                break;
            }
            let fx = add(&mut steps, &mut launched, effects[e % effects.len()]);
            e += 1;
            steps.push(Step::Chain(tail, fx));
            tail = fx;
        }
        if launched < n && !mods.is_empty() && launched % 5 >= 3 {
            let lfo = add(&mut steps, &mut launched, mods[m % mods.len()]);
            m += 1;
            steps.push(Step::Modulate(lfo, head));
        }
    }
    steps
}

/// Run a plan on the open set. The first app ends up selected, on stage.
pub fn build(
    space: &mut Space,
    host: &mut Host,
    registry: &Registry,
    store: &Store,
    steps: &[Step],
) -> Result<Vec<Id>, String> {
    let mut ids: Vec<Id> = Vec::new();
    for step in steps {
        match step {
            Step::Add(app, release) => ids.push(space.add(host, registry, store, app, *release)?),
            Step::Chain(a, b) => space.link(host, ids[*a], ids[*b], None, None)?,
            Step::Rig(patch) => {
                space.new_rig("", *patch, false);
            }
            Step::Modulate(a, b) => {
                let target = host.modulation_targets().find(|(to, _)| *to == ids[*b]);
                if let Some((to, key)) = target {
                    space.link(host, ids[*a], to, Some(key), None)?;
                }
            }
        }
    }
    space.enter_rig(None)?;
    if let Some(first) = ids.first() {
        space.select(*first)?;
    }
    Ok(ids)
}

fn add(steps: &mut Vec<Step>, launched: &mut usize, t: &Tile) -> usize {
    steps.push(Step::Add(t.id.clone(), t.release));
    *launched += 1;
    *launched - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(id: &str, kind: &str) -> Tile {
        Tile {
            id: id.into(),
            release: 1,
            kind: kind.into(),
            ..Tile::default()
        }
    }

    #[test]
    fn plans_exactly_n_apps_with_cables_only_between_launched_ones() {
        let catalog = [
            tile("s1", "synth"),
            tile("s2", "synth"),
            tile("f1", "effect"),
            tile("m1", "modulator"),
        ];
        for n in [1, 5, 20, 50, 100] {
            let steps = plan(&catalog, n);
            let adds = steps.iter().filter(|s| matches!(s, Step::Add(..))).count();
            assert_eq!(adds, n);
            let mut seen = 0;
            for step in &steps {
                match step {
                    Step::Add(..) => seen += 1,
                    Step::Chain(a, b) | Step::Modulate(a, b) => assert!(*a < seen && *b < seen),
                    Step::Rig(_) => {}
                }
            }
        }
        assert!(plan(&[tile("f1", "effect")], 5).is_empty());
    }
}
