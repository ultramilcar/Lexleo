fn main() {
    println!("cargo:rerun-if-changed=recursos/icono/lexleo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("recursos/icono/lexleo.ico")
            .set("ProductName", "LexLeo")
            .set("FileDescription", "LexLeo")
            .set("CompanyName", "LexLeo")
            .set("LegalCopyright", "LexLeo")
            .set("OriginalFilename", "lexleo.exe")
            .set_manifest(include_str!("recursos/lexleo.manifest"));
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            r.set_windres_path("x86_64-w64-mingw32-windres");
            r.set_ar_path("x86_64-w64-mingw32-ar");
        }
        r.compile().expect("recursos de Windows");
    }
}
