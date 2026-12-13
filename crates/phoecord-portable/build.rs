//! Embeds the icon and version info in `PhoeCord Portable.exe` and `PhoeCord Settings.exe` (Windows only).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico")
        .set("ProductName", "PhoeCord Portable")
        .set("FileDescription", "PhoeCord Portable")
        .set("LegalCopyright", "GPL-3.0-or-later");
    res.compile().expect("embedding the Windows icon resource");
}
