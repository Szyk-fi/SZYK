use rove_runtime::{author, builtins, cartridge::Cartridge, preset, wave_asset::Kind};
use rove_sdk::{midi::NoteEvent, TARGET};

fn packet(kind: Kind, invert: bool) -> Vec<u8> {
    (0..kind.bytes())
        .map(|index| {
            let value = match kind {
                Kind::Wavetable => {
                    if index % 128 < 64 {
                        96_i8
                    } else {
                        -96
                    }
                }
                Kind::Terrain => ((index % 64) as i8 - 32) * 3,
            };
            (if invert { -value } else { value }) as u8
        })
        .collect()
}

#[test]
fn custom_assets_are_typed_and_roundtrip_through_cartridges() {
    let registry = builtins::registry().expect("registry");
    for (kind, engine, wrong) in [
        (Kind::Wavetable, "plaits_wavetable", "plaits_terrain"),
        (Kind::Terrain, "plaits_terrain", "plaits_wavetable"),
    ] {
        let data = packet(kind, false);
        let asset = kind.encode(&data).expect("asset");
        assert_eq!(kind.decode(&asset).expect("decode"), data);
        assert!(kind.encode(&data[..data.len() - 1]).is_none());
        assert!(kind.decode(&(asset.clone() + "00")).is_none());
        assert!(registry
            .defaults(wrong)
            .and_then(|state| state.with_bank(&asset))
            .is_err());
        let source = format!(
            "ROVE-AUTHOR 1\nid wave_test\nrelease 1\ntitle Wave Test\nicon synth\nengine {engine}\ndefault harmonics=0.5\nbank\n{asset}"
        );
        let package = author::compile(&registry, &source).expect("compile");
        let text = package.encode();
        assert!(text.starts_with("ROVE-CARTRIDGE 7\n"));
        assert!(text.contains("\nmode wave-asset\n"));
        let restored = Cartridge::decode(&registry, &text).expect("decode");
        assert_eq!(restored.encode(), text);
        let saved = preset::encode(&restored.launch());
        assert!(saved.starts_with("ROVE-PRESET 6\n"));
        let state = preset::decode(&registry, &saved).expect("preset");
        assert_eq!(state.bank_source(), Some(asset.as_str()));
        assert!(
            Cartridge::decode(&registry, &text.replace("mode wave-asset", "mode sample")).is_err()
        );
        assert!(
            preset::decode(&registry, &saved.replace("ROVE-PRESET 6", "ROVE-PRESET 5")).is_err()
        );
        author::test(&registry, &restored).expect("isolated audition");
    }
}

#[test]
fn custom_waves_render_and_keep_independent_prepared_instances() {
    let registry = builtins::registry().expect("registry");
    for (kind, engine, harmonics) in [
        (Kind::Wavetable, "plaits_wavetable", 0.5),
        (Kind::Terrain, "plaits_terrain", 1.0),
    ] {
        let create = |invert| {
            let asset = kind.encode(&packet(kind, invert)).expect("asset");
            let mut state = registry
                .defaults(engine)
                .expect("state")
                .with_bank(&asset)
                .expect("bank");
            state.set("harmonics", harmonics).expect("harmonics");
            state.set("morph", 0.5).expect("morph");
            let mut synth = registry.instantiate(&state).expect("factory");
            synth.prepare(TARGET).expect("prepare");
            assert!(synth.note(NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 127
            }));
            synth
        };
        let mut a = create(false);
        let mut b = create(true);
        let mut twin = create(false);
        let mut difference = 0.0_f32;
        let mut energy = 0.0_f32;
        for block in 0..256 {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            let (mut x, mut y) = (l, r);
            let (mut u, mut v) = (l, r);
            a.process(&mut l, &mut r);
            b.process(&mut x, &mut y);
            for (u, v) in u.chunks_mut(17).zip(v.chunks_mut(17)) {
                twin.process(u, v);
            }
            assert_eq!((l, r), (u, v));
            assert!(l
                .iter()
                .chain(&r)
                .chain(&x)
                .chain(&y)
                .all(|s| s.is_finite()));
            if block >= 128 {
                difference += l.iter().zip(x).map(|(a, b)| (a - b).abs()).sum::<f32>();
                energy += l.iter().map(|s| s * s).sum::<f32>();
            }
        }
        assert!(difference > 0.001 && difference.is_finite());
        assert!(energy > 0.0 && energy.is_finite());
    }
}
