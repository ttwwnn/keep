fn main() {
    // Android 15 and later may run with 16 KB memory pages, where a library whose segments are aligned to 4 KB does
    // not load. The NDK 27 still links at 4 KB; 32-bit phones always have 4 KB pages.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android")
        && std::env::var("CARGO_CFG_TARGET_POINTER_WIDTH").as_deref() == Ok("64")
    {
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
    }
    tauri_build::build()
}
