//! Every app answers the shell's questions (what kind, which macros, which pad
//! modes) through one profile, declared or derived, so the navigation and the
//! pad map never special-case an app.
use rove_runtime::{
    builtins,
    registry::{Registry, RegistryError},
};
use rove_sdk::{
    app::Category,
    profile::{Kind, Profile, ProfileError},
};

#[test]
fn every_app_has_a_valid_profile() {
    let registry = builtins::registry().expect("registry");
    let mut count = 0;
    for d in registry.descriptors() {
        let p = registry
            .profile(d.id)
            .expect("profile for a registered app");
        p.validate(d).expect("profile valid");
        assert!(
            p.macro_controls(d).next().is_some() || d.controls.is_empty(),
            "{}",
            d.id
        );
        count += 1;
    }
    assert!(count > 40, "{count}");
}

#[test]
fn declared_profiles_win_over_derived_ones() {
    let registry = builtins::registry().expect("registry");
    let dj = registry.profile("dj").expect("dj");
    assert_eq!(dj.kind, Kind::Performance);
    assert!(dj.follows_tempo);
    assert!(dj.pad_modes.iter().any(|m| m.id == "chop" && m.pads == 16));
    assert_eq!(dj.macros[0], "crossfader");

    let looper = registry.profile("looper").expect("looper");
    assert_eq!(looper.kind, Kind::Performance);

    // An app with no declared profile is derived from its descriptor.
    let derived = registry
        .descriptors()
        .find(|d| d.category == Category::Instrument && d.id != "dj")
        .expect("an instrument");
    assert_eq!(registry.profile(derived.id).expect("p").kind, Kind::Sound);
}

static BAD: Profile = Profile {
    kind: Kind::Sound,
    macros: &["no_such_control"],
    pad_modes: &[],
    follows_tempo: false,
    tags: &[],
};

static GOOD: Profile = Profile {
    kind: Kind::Utility,
    macros: &[],
    pad_modes: &[],
    follows_tempo: false,
    tags: &["test"],
};

#[test]
fn bad_or_orphan_profiles_are_refused() {
    let mut registry: Registry = builtins::registry().expect("registry");
    assert_eq!(
        registry.register_profile("looper", &BAD),
        Err(RegistryError::Profile(ProfileError::UnknownMacro))
    );
    assert!(registry.register_profile("not_an_app", &GOOD).is_err());
    // Looper already declared one; a second is a duplicate.
    assert!(registry.register_profile("looper", &GOOD).is_err());
    assert!(registry.profile("not_an_app").is_none());
}
