fn main() {
    // The self-extractor's .exe icon (resource 1, also used by its window).
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("../azapp/icons/files/exe.ico");
            res.set("FileDescription", "Astra Zip — autoextraíble");
            res.set("ProductName", "Astra Zip");
            res.set("CompanyName", "JoseGR");
            res.set("LegalCopyright", "© 2026 JoseGR");
            if let Err(e) = res.compile() {
                println!("cargo:warning=icon not embedded: {e}");
            }
        }
    }
}
