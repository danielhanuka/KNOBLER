//! Compile the system screen-lock probe at build time with the system `cc`.
//! The probe links only macOS CoreGraphics/CoreFoundation, so the Rust crate
//! keeps zero third-party dependencies and `unsafe_code = "forbid"` holds.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=lockprobe/lockprobe.c");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("lockprobe")
        .join("lockprobe.c");
    let dst = out.join("knobler-gui-lockprobe");
    let status = Command::new("cc")
        .arg("-framework")
        .arg("CoreGraphics")
        .arg("-framework")
        .arg("CoreFoundation")
        .arg("-o")
        .arg(&dst)
        .arg(&src)
        .status()
        .expect("failed to run cc for the screen-lock probe");
    assert!(status.success(), "screen-lock probe compile failed");
    println!("cargo:rustc-env=KNOBLER_GUI_LOCKPROBE={}", dst.display());
}
