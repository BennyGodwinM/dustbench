// Tell the linker where libopengl32.a is (see winlibs/make-importlib.ps1).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.ends_with("windows-gnullvm") || target.ends_with("windows-gnu") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-search=native={dir}/winlibs");
    }
}
