//! Puts the Steam API library next to the game's executable, and tells the
//! executable to look for it there, so `cargo run` and a zipped build both
//! start without any LD_LIBRARY_PATH setup.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-env-changed=STEAM_SDK_LOCATION");

    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let (dir, file) = match (os.as_str(), arch.as_str()) {
        ("linux", "x86_64") => ("linux64", "libsteam_api.so"),
        ("linux", "aarch64") => ("linuxarm64", "libsteam_api.so"),
        ("linux", _) => ("linux32", "libsteam_api.so"),
        ("windows", "x86_64") => ("win64", "steam_api64.dll"),
        ("windows", _) => ("", "steam_api.dll"),
        ("macos", _) => ("osx", "libsteam_api.dylib"),
        _ => return,
    };
    match os.as_str() {
        "linux" => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN"),
        "macos" => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,@executable_path"),
        _ => {}
    }

    let Some(sdk) = sdk_dir() else {
        println!("cargo:warning=Steam SDK not found; copy {file} next to the executable by hand");
        return;
    };
    let src = sdk.join("redistributable_bin").join(dir).join(file);
    // OUT_DIR is somewhere under target/<profile>/build/; the executable
    // lives in target/<profile>.
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let Some(profile_dir) = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).and_then(Path::parent) else {
        return;
    };
    if let Err(e) = std::fs::copy(&src, profile_dir.join(file)) {
        println!("cargo:warning=could not copy {}: {e}", src.display());
    }
}

/// The SDK steamworks-sys builds against: STEAM_SDK_LOCATION, or the copy
/// inside the steamworks-sys crate of the version in Cargo.lock.
fn sdk_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("STEAM_SDK_LOCATION") {
        return Some(dir.into());
    }
    let lock = std::fs::read_to_string("Cargo.lock").ok()?;
    let version = lock
        .split("[[package]]")
        .find(|p| p.contains("name = \"steamworks-sys\""))?
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))?
        .trim_end_matches('"')
        .to_string();
    let home = std::env::var("CARGO_HOME")
        .map(PathBuf::from)
        .ok()
        .or_else(|| std::env::var("HOME").ok().map(|h| Path::new(&h).join(".cargo")))?;
    std::fs::read_dir(home.join("registry").join("src"))
        .ok()?
        .flatten()
        .map(|d| d.path().join(format!("steamworks-sys-{version}")).join("lib").join("steam"))
        .find(|p| p.is_dir())
}
