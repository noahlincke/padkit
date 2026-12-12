// Builds library/ into the program, so adding a game is adding to a file there.
use std::fmt::Write;
use std::path::PathBuf;

fn main() {
    let lib = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../library")
        .canonicalize()
        .unwrap();
    println!("cargo:rerun-if-changed={}", lib.display());
    println!("cargo:rerun-if-changed={}", lib.join("profiles").display());
    let mut files: Vec<PathBuf> = std::fs::read_dir(lib.join("profiles"))
        .unwrap()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let mut out = String::new();
    writeln!(out, "const LAYERS: &str = include_str!({:?});", lib.join("layers.json")).unwrap();
    writeln!(out, "const GAMES: &str = include_str!({:?});", lib.join("games.json")).unwrap();
    writeln!(out, "const PROFILES: &[(&str, &str)] = &[").unwrap();
    for f in files {
        writeln!(out, "    ({:?}, include_str!({:?})),", f.file_stem().unwrap().to_str().unwrap(), f)
            .unwrap();
    }
    writeln!(out, "];").unwrap();
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("library.rs"), out).unwrap();
}
