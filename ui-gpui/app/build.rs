// Links build/libskcore.a (host monitor, crypto, clocks), built by the top-level Makefile.
fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build");
    println!("cargo:rustc-link-search=native={}", root.display());
    println!("cargo:rustc-link-lib=static=skcore");
    println!("cargo:rerun-if-changed={}", root.join("libskcore.a").display());
}
