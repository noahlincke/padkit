// Where to find SDL3: SDL3_LIB_DIR, else the copy scripts/fetch-sdl3 puts
// under vendor/, else the system's (Homebrew's on the Mac).
use std::path::PathBuf;

const SDL: &str = "3.4.22";

fn main() {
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
    if let Some(dir) = std::env::var_os("SDL3_LIB_DIR").map(PathBuf::from).or(vendored.canonicalize().ok()) {
        println!("cargo:rustc-link-search=native={}", dir.display());
    } else if target.contains("apple") {
        for dir in ["/opt/homebrew/lib", "/usr/local/lib"] {
            println!("cargo:rustc-link-search=native={dir}");
        }
    }
}
