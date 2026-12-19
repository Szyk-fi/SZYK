//! Discovery-based quality gate. Every committed example must compile, decode,
//! preserve its semantics on round-trip and pass the isolated audition suite.
use rove_runtime::{author, builtins, cartridge::Cartridge, cartridge_store::read_package};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn examples(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).expect("example directory") {
        let path = entry.expect("directory entry").path();
        if path.extension().and_then(|value| value.to_str()) == Some(extension) {
            assert!(
                fs::symlink_metadata(&path)
                    .expect("metadata")
                    .file_type()
                    .is_file(),
                "example is not a regular file: {}",
                path.display()
            );
            files.push(path);
        }
    }
    files.sort();
    assert!(
        !files.is_empty(),
        "empty example catalog: {}",
        folder.display()
    );
    files
}

#[test]
fn every_shipped_cartridge_passes_the_install_and_audition_contract() {
    let registry = builtins::registry().expect("registry");
    let mut identities = BTreeSet::new();
    for path in examples(&workspace().join("cartridges"), "roveapp") {
        let package = read_package(&registry, &path)
            .unwrap_or_else(|error| panic!("{}: {error:?}", path.display()));
        let versioned = format!("{}-{}", package.id(), package.release());
        let stem = path.file_stem().and_then(|value| value.to_str());
        assert!(
            stem == Some(versioned.as_str())
                || (package.release() == 1 && stem == Some(package.id())),
            "{}: expected {}.roveapp or an unversioned release-1 filename",
            path.display(),
            versioned
        );
        assert!(identities.insert((package.id().to_owned(), package.release())));
        let canonical = package.encode();
        let restored = Cartridge::decode(&registry, &canonical).expect("canonical package");
        assert_eq!(restored.encode(), canonical);
        let mut candidate = package.launch();
        for control in candidate.descriptor().controls {
            candidate
                .set(control.parameter.id, control.parameter.min)
                .expect("control minimum");
        }
        assert_eq!(
            package.encode(),
            canonical,
            "factory state changed through instance"
        );
        let report = author::test(&registry, &restored)
            .unwrap_or_else(|error| panic!("{} audition: {error:?}", path.display()));
        assert_eq!(report.frames, 96000);
        assert_eq!(
            report.action_count,
            package.ui().map_or(0, |ui| ui.actions().len())
        );
        for invalid in [
            canonical
                .replace("mode builtin", "mode native")
                .replace("mode program", "mode native"),
            canonical.replace("host 1\n", "host 4294967295\n"),
            format!("{canonical}unrecognized payload\n"),
        ] {
            assert!(
                Cartridge::decode(&registry, &invalid).is_err(),
                "{} accepted unsupported capabilities",
                path.display()
            );
        }
    }
    // Every newly shipped engine release must remain covered as well.
    for (id, release) in [
        ("rove_afterimage", 1),
        ("rove_modal", 1),
        ("rove_modal", 2),
        ("rove_phase", 1),
        ("rove_analog", 1),
        ("rove_feedback_fm", 1),
        ("rove_phase_warp", 1),
        ("rove_wavefold", 1),
        ("rove_partials", 1),
        ("rove_grainlets", 1),
        ("rove_wave_atlas", 1),
        ("rove_chord", 1),
        ("rove_string_machine", 1),
        ("rove_chiptune", 1),
        ("rove_swarm", 1),
        ("rove_clocked_noise", 1),
        ("rove_particles", 1),
        ("rove_resonator", 1),
        ("rove_string_resonator", 1),
        ("rove_bass_drum", 1),
        ("rove_snare_drum", 1),
        ("rove_hi_hat", 1),
        ("rove_analog_vcf", 1),
        ("rove_wave_terrain", 1),
        ("rove_phonemes", 1),
        ("rove_fm_bass", 1),
        ("rove_fm_keys", 1),
        ("rove_fm_texture", 1),
        ("rove_string", 1),
        ("rove_texture", 1),
        ("rove_morph", 1),
        ("rove_spectral", 1),
        ("rove_super_envelope", 1),
    ] {
        assert!(
            identities.contains(&(id.to_owned(), release)),
            "missing cartridge: {id}-{release}"
        );
    }
    // Existing starter coverage cannot silently disappear from the catalog.
    for id in [
        "reference_poly",
        "adsr",
        "stereo_delay",
        "stereo_reverb",
        "adsr_performance",
        "amber_envelope",
        "graphic_poly",
        "reactive_poly",
        "pulse_poly",
        "stereo_memory",
        "pixel_poly",
    ] {
        assert!(
            identities.contains(&(id.to_owned(), 1)),
            "missing starter: {id}"
        );
    }
}

#[test]
fn every_author_example_compiles_and_tests_without_installing() {
    let registry = builtins::registry().expect("registry");
    for path in examples(&workspace().join("app-maker/examples"), "rovesrc") {
        let source = author::read_source(&path).expect("bounded source");
        let package = author::compile(&registry, &source)
            .unwrap_or_else(|error| panic!("{} compile: {error:?}", path.display()));
        assert_eq!(
            path.file_stem().and_then(|value| value.to_str()),
            Some(package.id())
        );
        let report = author::test(&registry, &package)
            .unwrap_or_else(|error| panic!("{} audition: {error:?}", path.display()));
        assert_eq!(report.frames, 96000);
        assert_eq!(
            report.action_count,
            package.ui().map_or(0, |ui| ui.actions().len())
        );
        let canonical = package.encode();
        assert_eq!(
            author::compile(&registry, &source)
                .expect("recompile")
                .encode(),
            canonical
        );
    }
}
