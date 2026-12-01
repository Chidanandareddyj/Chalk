use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    tauri_build::build();
    copy_ffmpeg_dlls();
}

/// Shared LGPL FFmpeg needs its DLLs next to the process that launches the sidecar.
fn copy_ffmpeg_dlls() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let binaries = manifest_dir.join("binaries");
    if !binaries.is_dir() {
        return;
    }

    let Some(profile_dir) = profile_output_dir() else {
        return;
    };
    let _ = fs::create_dir_all(&profile_dir);

    if let Ok(entries) = fs::read_dir(&binaries) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name() else {
                continue;
            };
            if path.extension().and_then(|e| e.to_str()) != Some("dll") {
                continue;
            }
            let dest = profile_dir.join(name);
            if let Err(err) = fs::copy(&path, &dest) {
                println!(
                    "cargo:warning=could not copy {} to {}: {err}",
                    path.display(),
                    dest.display()
                );
            }
        }
    }

    println!("cargo:rerun-if-changed=binaries");
}

fn profile_output_dir() -> Option<PathBuf> {
    let out_dir = PathBuf::from(env::var("OUT_DIR").ok()?);
    // OUT_DIR = <target>/<profile>/build/<crate>/out
    let profile_dir = out_dir.ancestors().nth(3)?;
    if looks_like_profile_dir(profile_dir) {
        Some(profile_dir.to_path_buf())
    } else {
        None
    }
}

fn looks_like_profile_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "debug" || n == "release" || n.contains("debug") || n.contains("release"))
}
