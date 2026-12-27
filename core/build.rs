// Links the shared C core built by the top-level Makefile (build/libskcore.a: crypto, clocks, host
// monitor) and, on Linux, generates the constants the Rust viewer glue needs from the SDL3 and FFmpeg
// headers (tools/gen-ffi.c). The capture, encode and input glue for macOS is Rust (src/glue_mac.rs).
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().unwrap().to_path_buf();
    let build = root.join("build");
    let platform = std::env::var("CARGO_FEATURE_PLATFORM").is_ok();
    let macos = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos";
    println!("cargo:rustc-link-search=native={}", build.display());
    println!("cargo:rustc-link-lib=static=skcore");
    println!("cargo:rerun-if-changed={}", build.join("libskcore.a").display());
    println!("cargo:rustc-check-cfg=cfg(sk_opus)");
    if !platform { return; }
    if macos {
        for f in ["ApplicationServices", "Foundation", "ScreenCaptureKit", "VideoToolbox", "CoreMedia", "CoreVideo", "CoreFoundation", "CoreAudio"] {
            println!("cargo:rustc-link-lib=framework={f}");
        }
        // Opus for the sound, linked statically so that the sender needs nothing installed where it runs.
        // Without the library the sound goes out uncompressed.
        let dirs = [std::env::var("SK_OPUS_LIB").unwrap_or_default(), "/opt/homebrew/opt/opus/lib".into(), "/usr/local/opt/opus/lib".into()];
        if let Some(dir) = dirs.iter().find(|d| !d.is_empty() && PathBuf::from(d).join("libopus.a").exists()) {
            println!("cargo:rustc-link-search=native={dir}");
            println!("cargo:rustc-link-lib=static=opus");
            println!("cargo:rustc-cfg=sk_opus");
        }
        return;
    }
    if Command::new("pkg-config").args(["--exists", "opus"]).status().is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-lib=opus");
        println!("cargo:rustc-cfg=sk_opus");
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
