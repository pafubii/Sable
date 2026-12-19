//! Embed the Sable icon (and basic version details) into the Windows
//! executable, so Explorer, shortcuts and the taskbar show the app mark
//! instead of the generic blank-file icon. Other platforms get their icon
//! from the `.app` bundle / desktop launcher instead.
//!
//! `winresource` is a Windows-only build dependency, so the code that uses it
//! is compiled only when the build script itself runs on Windows; on Linux and
//! macOS runners this file is an empty no-op.

#[cfg(windows)]
fn embed_windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set("ProductName", "Sable");
    res.set("FileDescription", "Sable — monochrome image editor");
    res.set("CompanyName", "Sable");
    res.set("LegalCopyright", "MIT licensed");
    res.set("OriginalFilename", "sable.exe");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    res.set("ProductVersion", &version);
    res.set("FileVersion", &version);
    res.compile().expect("failed to compile the Windows icon resource (needs rc.exe from the Windows SDK)");
}

#[cfg(not(windows))]
fn embed_windows_resources() {}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}
