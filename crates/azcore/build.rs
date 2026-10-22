fn main() {
    // RARLAB's UnRAR code calls security and registry APIs that live in
    // advapi32, which the unrar_sys crate doesn't ask the linker for.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-lib=advapi32");
    }
}
