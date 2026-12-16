#[cfg(target_os = "macos")]
#[test]
fn native_preview_typechecks_against_macos_sdk() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../simulator/macos/Preview.swift");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-typecheck", "-parse-as-library"])
        .arg(&source)
        .arg(source.with_file_name("LibraryIndex.swift"))
        .arg(source.with_file_name("LibraryBrowser.swift"))
        .arg(source.with_file_name("LibraryPreviewWorker.swift"))
        .arg(source.with_file_name("LibraryPreviewSheet.swift"))
        .arg(source.with_file_name("LibraryPresets.swift"))
        .arg(source.with_file_name("LiveAudio.swift"))
        .arg(source.with_file_name("PerformanceState.swift"))
        .arg(source.with_file_name("MidiInput.swift"))
        .arg(source.with_file_name("SpectrumView.swift"))
        .arg(source.with_file_name("RackDraft.swift"))
        .arg(source.with_file_name("RackBuilder.swift"))
        .arg(source.with_file_name("CartridgePages.swift"))
        .arg(source.with_file_name("AuthorDraft.swift"))
        .arg(source.with_file_name("AuthorRunner.swift"))
        .arg(source.with_file_name("AuthorWorker.swift"))
        .arg(source.with_file_name("AuthorEditor.swift"))
        .arg(source.with_file_name("AuthorAssetEditor.swift"))
        .arg(source.with_file_name("PlaitsLayerPicker.swift"))
        .arg(source.with_file_name("SpeechPhraseEditor.swift"))
        .arg(source.with_file_name("AuthorSource.swift"))
        .arg(source.with_file_name("CartridgeVisuals.swift"))
        .arg(source.with_file_name("CartridgeArtwork.swift"))
        .arg(source.with_file_name("ArtworkCanvas.swift"))
        .arg(source.with_file_name("SessionPipe.swift"))
        .arg(source.with_file_name("SessionStudio.swift"))
        .arg(source.with_file_name("SampleBankDraft.swift"))
        .arg(source.with_file_name("SamplerStudio.swift"))
        .arg(source.with_file_name("RhythmDraft.swift"))
        .arg(source.with_file_name("RhythmStudio.swift"))
        .output()
        .expect("macOS SDK");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_performance_input_ownership_and_midi_parser() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-performance-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("performance-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("PerformanceState.swift"))
        .arg(source.join("PerformanceTests.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_rack_draft_validates_and_remaps_connections() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-rack-draft-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("rack-draft-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("RackDraft.swift"))
        .arg(source.join("RackDraftTests.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_author_draft_validates_and_generates_source() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-author-draft-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("author-draft-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("AuthorDraft.swift"))
        .arg(source.join("AuthorDraftTests.swift"))
        .arg(source.join("AuthorSource.swift"))
        .arg(source.join("CartridgePages.swift"))
        .arg(source.join("CartridgeArtwork.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(unix)]
#[test]
fn native_launcher_preserves_persistent_data_and_isolates_test_runs() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos/test_run.sh");
    let output = std::process::Command::new("bash")
        .arg(source)
        .output()
        .expect("launcher path regression test");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_sample_bank_draft_validates_references_and_ranges() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-sample-draft-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("sample-draft-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("SampleBankDraft.swift"))
        .arg(source.join("SampleBankDraftTests.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_rhythm_status_parser_checks_scene_and_targets() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-rhythm-parser-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("rhythm-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("RhythmDraft.swift"))
        .arg(source.join("RhythmDraftTests.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_author_worker_contains_failed_auditions() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-worker-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("worker-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("AuthorWorker.swift"))
        .arg(source.join("AuthorWorkerTests.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_library_index_preserves_endpoint_and_release_identity() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir = std::env::temp_dir().join(format!("rove-library-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("library-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("LibraryIndex.swift"))
        .arg(source.join("LibraryIndexTests.swift"))
        .arg(source.join("LibraryPresets.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_library_preview_validates_untrusted_rows() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../simulator/macos");
    let dir =
        std::env::temp_dir().join(format!("rove-library-preview-test-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("temporary directory");
    let binary = dir.join("preview-tests");
    let output = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library"])
        .arg(source.join("LibraryPreviewWorker.swift"))
        .arg(source.join("LibraryPreviewTests.swift"))
        .arg(source.join("CartridgePages.swift"))
        .arg(source.join("CartridgeArtwork.swift"))
        .arg(source.join("AuthorWorker.swift"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Swift compiler");
    let result = if output.status.success() {
        Some(std::process::Command::new(&binary).output().expect("tests"))
    } else {
        None
    };
    std::fs::remove_dir_all(dir).expect("cleanup");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = result.expect("test result");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
