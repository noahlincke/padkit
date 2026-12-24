// Where to find SDL3: SDL3_LIB_DIR, else the copy scripts/fetch-sdl3 puts
// under vendor/, else the system's (Homebrew's on the Mac).
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn fingerprint(hash: &mut Sha256, path: &Path) {
    // Finder's .DS_Store and editors' swap files are not build inputs.
    if path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')) {
        return;
    }
    if path.is_dir() {
        let mut entries: Vec<_> = path.read_dir().unwrap().map(|entry| entry.unwrap().path()).collect();
        entries.sort();
        for entry in entries {
            fingerprint(hash, &entry);
        }
    } else {
        hash.update(path.to_str().unwrap().replace('\\', "/"));
        hash.update([0]);
        // CRLF as LF, so a Windows checkout gets the same fingerprint.
        let bytes = std::fs::read(path).unwrap();
        let mut text = Vec::with_capacity(bytes.len());
        for (i, b) in bytes.iter().enumerate() {
            if !(*b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
                text.push(*b);
            }
        }
        hash.update(text);
        hash.update([0]);
    }
}

const SDL: &str = "3.4.22";

fn main() {
    let mut hash = Sha256::new();
    for path in [
        "../../Cargo.toml",
        "../../Cargo.lock",
        "Cargo.toml",
        "build.rs",
        "src",
        "../core/Cargo.toml",
        "../core/src",
        "../../library",
        "../../layouts/default.json",
        "../../controllers/mappings.txt",
        "../../scripts/fetch-sdl3.sh",
        "../../scripts/fetch-sdl3.ps1",
    ] {
        println!("cargo:rerun-if-changed={path}");
        fingerprint(&mut hash, Path::new(path));
    }
    let source = u64::from_be_bytes(hash.finalize()[..8].try_into().unwrap());
    println!("cargo:rustc-env=PADKIT_SOURCE={source:016x}");
    println!("cargo:rerun-if-env-changed=SDL3_LIB_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    let vendor = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../vendor");
    let target = std::env::var("TARGET").unwrap();
    let vendored = if target.contains("windows-gnu") {
        vendor.join(format!("sdl3/SDL3-{SDL}/x86_64-w64-mingw32/lib"))
    } else if target.contains("apple") {
        vendor.join(format!("sdl3-macos/{SDL}"))
    } else {
        vendor.join(format!("sdl3-linux/{SDL}"))
    };
    if target.contains("linux") {
        // The release has SDL beside the program; a build finds vendor's.
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN:$ORIGIN/../lib/padkit");
    }
    if target.contains("apple") {
        // Beside the program in padkit.app, and vendor/ from target/release.
        println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
        println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../../vendor/sdl3-macos/{SDL}");
        // Tests run from deeper down; a release must not say where it was built.
        if let (Ok("debug"), Ok(dir)) = (std::env::var("PROFILE").as_deref(), vendored.canonicalize()) {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
        }
    }
    if let Some(dir) = std::env::var_os("SDL3_LIB_DIR").map(PathBuf::from).or(vendored.canonicalize().ok()) {
        println!("cargo:rustc-link-search=native={}", dir.display());
    } else if target.contains("apple") {
        for dir in ["/opt/homebrew/lib", "/usr/local/lib"] {
            println!("cargo:rustc-link-search=native={dir}");
        }
    }
}
