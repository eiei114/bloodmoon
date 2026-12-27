// Links the shared platform shim (../build/libskshim.a, built by the top-level Makefile).
fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("build");
    println!("cargo:rustc-link-search=native={}", root.display());
    println!("cargo:rustc-link-lib=static=skshim");
    println!("cargo:rerun-if-changed={}", root.join("libskshim.a").display());
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        for f in ["Foundation", "ScreenCaptureKit", "VideoToolbox", "CoreMedia", "CoreVideo", "CoreFoundation"] {
            println!("cargo:rustc-link-lib=framework={f}");
        }
    } else {
        for l in ["SDL3", "avcodec", "avutil"] {
            println!("cargo:rustc-link-lib={l}");
        }
    }
}
