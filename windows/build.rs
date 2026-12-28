fn main() {
    println!("cargo:rerun-if-changed=assets");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    if cfg!(not(windows)) {
        r.set_ar_path("x86_64-w64-mingw32-ar").set_windres_path("x86_64-w64-mingw32-windres");
    }
    r.set_icon("assets/tunepaper.ico").set_manifest(include_str!("assets/app.manifest"));
    r.set("ProductName", "Tunepaper").set("FileDescription", "Tunepaper");
    r.compile().expect("could not add the icon and manifest");
}
