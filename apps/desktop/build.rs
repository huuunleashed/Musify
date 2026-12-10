//! Embeds `assets/musify.rc` — the app icon and version information — into `musify.exe`, using MinGW `windres` (on PATH with the WinLibs
//! toolchain this crate already needs for `dlltool`/`as`). If `windres` is missing the
//! build still succeeds with a warning and the exe simply carries no icon resources;
//! the window icon then falls back to `rune::set_app_icon` bytes (see main.rs).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest_dir.join("assets");
    for name in ["musify.rc", "musify.ico"] {
        println!("cargo:rerun-if-changed=assets/{name}");
    }
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("musify.res");
    let rc = assets.join("musify.rc");
    // The .rc names its icon and manifest by bare file name, so run inside assets/.
    let run = Command::new(&windres)
        .args([
            "-O",
            "coff",
            &rc.to_string_lossy(),
            "-o",
            &out.to_string_lossy(),
        ])
        .current_dir(&assets)
        .output();
    match run {
        Ok(output) if output.status.success() => {
            println!("cargo:rustc-link-arg={}", out.display());
        }
        Ok(output) => {
            println!(
                "cargo:warning=windres failed ({}), musify.exe will have no icon/version resources: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Err(e) => {
            println!(
                "cargo:warning=could not run {windres} ({e}), musify.exe will have no icon/version resources"
            );
        }
    }
}
