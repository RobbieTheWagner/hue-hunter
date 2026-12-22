// Tauri links Common Controls v6, which Windows loads only for a binary whose
// manifest asks for it. Without one the unit test binary exits with
// STATUS_ENTRYPOINT_NOT_FOUND. A library's link args don't reach the apps
// that depend on it, so this only affects this crate's tests.
fn main() {
    println!("cargo:rerun-if-changed=windows-test-manifest.xml");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows && msvc {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("windows-test-manifest.xml");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
}
