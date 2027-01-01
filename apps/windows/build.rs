//! Memasang ikon, manifest, dan versi ke dalam file exe, dan menunda DLL yang tidak selalu ada.

use std::env;

use winresource::VersionInfo;

fn main() {
    println!("cargo:rerun-if-changed=package");
    println!("cargo:rerun-if-env-changed=NOTCH_TAIL_VERSION");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Windows edisi N tidak punya Media Foundation, yang hanya dipakai cermin.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for library in ["mf", "mfplat", "mfreadwrite"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{library}.dll");
        }
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("package/icon.ico")
        .set_manifest_file("package/manifest.xml")
        .set("ProductName", "Notch Tail")
        .set("FileDescription", "Notch Tail");
    // Nomor release, yang tidak ada di build lokal.
    let version = env::var("NOTCH_TAIL_VERSION").unwrap_or_default();
    if let [major, minor, patch] = version.split('.').collect::<Vec<_>>()[..] {
        let part = |text: &str| text.parse::<u64>().expect("nomor versi");
        let number = part(major) << 48 | part(minor) << 32 | part(patch) << 16;
        resource
            .set("ProductVersion", &version)
            .set("FileVersion", &version)
            .set_version_info(VersionInfo::PRODUCTVERSION, number)
            .set_version_info(VersionInfo::FILEVERSION, number);
    }
    resource.compile().expect("rc.exe dari Windows SDK");
}
