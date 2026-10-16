use std::{env, path::PathBuf};
fn main() {
    let root = PathBuf::from(
        env::var("ROVE_NATIVE_REPO").expect("Set ROVE_NATIVE_REPO to the native repository"),
    );
    let sdk = PathBuf::from(
        env::var("WASI_SDK_PATH").expect("Set WASI_SDK_PATH to the official WASI SDK"),
    );
    println!("cargo:rerun-if-env-changed=ROVE_NATIVE_REPO");
    println!("cargo:rerun-if-env-changed=WASI_SDK_PATH");
    for dir in ["eurorack/plaits","eurorack/clouds","eurorack/beads","eurorack/stmlib","dexed","bridge"] {println!("cargo:rerun-if-changed={}",root.join("vendor").join(dir).display());}
    let wasm = env::var("TARGET").unwrap().starts_with("wasm32");
    let data = std::fs::read_to_string("cpp-sources.json").unwrap();
    // Source lists are extracted verbatim from the native build.rs / bridge manifests.
    for (name, files) in parse_lists(&data) {
        let mut b = cc::Build::new();
        b.cpp(true)
            .include(root.join("vendor/eurorack"))
            .include(root.join("vendor/eurorack/stmlib"))
            .include(root.join("vendor/dexed/shim"))
            .define("TEST", None)
            .flag("-std=c++14")
            .flag("-fno-exceptions")
            .flag("-fno-rtti")
            .flag("-include")
            .flag("cstdio")
            .warnings(false);
        if wasm {
            b.compiler(sdk.join("bin/clang++"))
                .archiver(sdk.join("bin/llvm-ar"))
                .flag("--target=wasm32-wasip1")
                .flag("-Wno-c++11-narrowing");
        }
        for f in files {
            b.file(root.join("vendor/eurorack").join(f));
        }
        b.compile(&format!("{}_bridge", name));
    }
    if wasm {
        println!(
            "cargo:rustc-link-search=native={}/share/wasi-sysroot/lib/wasm32-wasip1/noeh",
            sdk.display()
        );
        println!("cargo:rustc-link-lib=static=c++");
        println!("cargo:rustc-link-lib=static=c++abi");
    }
    println!("cargo:rerun-if-changed=cpp-sources.json");
}
fn parse_lists(s: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut name = String::new();
    let mut files = Vec::new();
    for l in s.lines() {
        let l = l.trim();
        if l.ends_with("[") {
            name = l.split('"').nth(1).unwrap().to_string();
            files = Vec::new();
        } else if l.starts_with('"') {
            files.push(l.split('"').nth(1).unwrap().to_string());
        } else if l.starts_with(']') {
            out.push((name.clone(), files.clone()));
        }
    }
    out
}
