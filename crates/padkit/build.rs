// Where to find SDL3 to link against. Windows: the official mingw/MSVC
// development package unpacked under vendor/ (scripts/fetch-sdl3.ps1), or
// SDL3_LIB_DIR. macOS: Homebrew's sdl3, or SDL3_LIB_DIR.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=SDL3_LIB_DIR");
    if let Ok(dir) = std::env::var("SDL3_LIB_DIR") {
        println!("cargo:rustc-link-search=native={dir}");
        return;
    }
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../vendor");
    let target = std::env::var("TARGET").unwrap();
    if target.contains("windows-gnu") {
        let lib = root.join("sdl3/SDL3-3.4.22/x86_64-w64-mingw32/lib");
        println!("cargo:rustc-link-search=native={}", lib.display());
    } else if target.contains("windows-msvc") {
        let lib = root.join("sdl3-vc/SDL3-3.4.22/lib/x64");
        println!("cargo:rustc-link-search=native={}", lib.display());
    } else if target.contains("apple") {
        for dir in ["/opt/homebrew/lib", "/usr/local/lib"] {
            println!("cargo:rustc-link-search=native={dir}");
        }
    }
}
