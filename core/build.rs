// Links the shared C core built by the top-level Makefile and, on Linux, generates the constants
// the Rust viewer glue needs from the SDL3 and FFmpeg headers (tools/gen-ffi.c).
//   macOS + "platform": build/libskshim.a (capture, encode, input injection, crypto) and frameworks.
//   Linux, or without "platform": build/libskcore.a (crypto, clocks, host monitor).
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().unwrap().to_path_buf();
    let build = root.join("build");
    let platform = std::env::var("CARGO_FEATURE_PLATFORM").is_ok();
    let macos = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos";
    println!("cargo:rustc-link-search=native={}", build.display());
    let lib = if platform && macos { "skshim" } else { "skcore" };
    println!("cargo:rustc-link-lib=static={lib}");
    println!("cargo:rerun-if-changed={}", build.join(format!("lib{lib}.a")).display());
    if !platform { return; }
    if macos {
        for f in ["ApplicationServices", "Foundation", "ScreenCaptureKit", "VideoToolbox", "CoreMedia", "CoreVideo", "CoreFoundation"] {
            println!("cargo:rustc-link-lib=framework={f}");
        }
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let source = root.join("tools/gen-ffi.c");
    println!("cargo:rerun-if-changed={}", source.display());
    let cflags = Command::new("pkg-config").args(["--cflags", "sdl3", "libavcodec", "libavutil"]).output().expect("pkg-config");
    let cflags = String::from_utf8_lossy(&cflags.stdout).to_string();
    let generator = out.join("gen-ffi");
    let ok = Command::new("cc").args(cflags.split_whitespace()).arg(&source).arg("-o").arg(&generator).status().expect("cc").success();
    assert!(ok, "tools/gen-ffi.c failed to compile (SDL3 and FFmpeg headers are needed)");
    let consts = Command::new(&generator).output().expect("run gen-ffi");
    std::fs::write(out.join("ffi_consts.rs"), consts.stdout).unwrap();
}
