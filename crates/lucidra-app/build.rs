// SPDX-License-Identifier: GPL-3.0-or-later
//! Embeds the app icon and version info in the Windows executable (Explorer, the taskbar, the
//! Start menu, Apps & features, the file's Properties). The version is Cargo's.
// ponytail: keyed on the host OS, so native Windows builds only (CI, the owner's machine); a cross
// build from Linux (clippy here) skips it and its exe has no icon.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../../packaging/icons/lucidra.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = env!("CARGO_PKG_VERSION");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/icons/lucidra.ico")
            .set("ProductName", "Lucidra")
            .set("FileDescription", "Lucidra")
            .set("CompanyName", "Lucidra")
            .set("LegalCopyright", "GPL-3.0-or-later")
            .set("OriginalFilename", "lucidra.exe")
            .set("InternalName", "lucidra")
            .set("ProductVersion", version)
            .set("FileVersion", version);
        if let Err(e) = res.compile() {
            panic!("embedding the Windows icon and version info failed: {e}");
        }
    }
}
