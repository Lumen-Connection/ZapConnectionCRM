fn main() {
    println!("cargo:rerun-if-changed=assets/icone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new().set_icon("assets/icone.ico")
            .set("ProductName", "Zap Connection").set("FileDescription", "Zap Connection").set("CompanyName", "Lumen Connection").set("LegalCopyright", "© 2026 Lumen Connection. AGPL-3.0")
            .compile().expect("ícone do programa");
    }
}
