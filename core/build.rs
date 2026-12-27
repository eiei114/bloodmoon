// Links the shared C glue built by the top-level Makefile: build/libskshim.a (everything) with the
// "platform" feature, build/libskcore.a (crypto and clocks only) without it.
fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("build");
    println!("cargo:rustc-link-search=native={}", root.display());
    let platform = std::env::var("CARGO_FEATURE_PLATFORM").is_ok();
    let lib = if platform { "skshim" } else { "skcore" };
    println!("cargo:rustc-link-lib=static={lib}");
    println!("cargo:rerun-if-changed={}", root.join(format!("lib{lib}.a")).display());
    if !platform { return; }
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        for f in ["ApplicationServices", "Foundation", "ScreenCaptureKit", "VideoToolbox", "CoreMedia", "CoreVideo", "CoreFoundation"] {
            println!("cargo:rustc-link-lib=framework={f}");
        }
    } else {
        for l in ["SDL3", "avcodec", "avutil"] {
            println!("cargo:rustc-link-lib={l}");
        }
    }
}
