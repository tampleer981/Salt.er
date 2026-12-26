//! Embeds the icons, the manifest and the version information into the executable.

fn main() {
    println!("cargo::rerun-if-changed=assets");
    println!("cargo::rerun-if-changed=app.manifest");
    println!("cargo::rerun-if-env-changed=SALTER_VERSION");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("SALTER_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    // The numeric part of a version such as 1.2.0-rc.1, as four 16-bit numbers.
    let numbers = version.split(['-', '+']).next().unwrap_or_default().split('.');
    let numeric = numbers.map(|n| n.parse::<u16>().unwrap_or(0)).fold(0u64, |v, n| v << 16 | u64::from(n)) << 16;

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/AppIcon.ico")
        .set_icon_with_id("assets/TrayIcon.ico", "2")
        .set_manifest_file("app.manifest")
        .set("ProductName", "Salt.er")
        .set("FileDescription", "Salt.er")
        .set("CompanyName", "tampleer981")
        .set("LegalCopyright", "Copyright (c) tampleer981. MIT license.")
        .set("OriginalFilename", "Salter.App.exe")
        .set("InternalName", "Salter.App")
        .set("ProductVersion", &version)
        .set("FileVersion", &version)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, numeric)
        .set_version_info(winresource::VersionInfo::FILEVERSION, numeric);
    if let Err(error) = resource.compile() {
        panic!("compiling the Windows resources failed: {error}");
    }
}
