//! Embeds the repository's adapter manifests, so an installed daemon needs no source checkout.

use std::{env, fs, path::PathBuf};

fn main() {
    let adapters = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../adapters");
    println!("cargo:rerun-if-changed={}", adapters.display());
    let mut paths: Vec<PathBuf> = fs::read_dir(&adapters)
        .expect("adapters directory")
        .map(|entry| entry.expect("adapters entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    let mut code = String::from("const EMBEDDED_MANIFESTS: &[&str] = &[\n");
    for path in paths {
        let path = path.canonicalize().expect("manifest path");
        code.push_str(&format!("    include_str!({:?}),\n", path.display()));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("adapters.rs");
    fs::write(out, code).expect("write adapters.rs");
}
