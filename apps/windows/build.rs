//! Memasang ikon, manifest, dan versi ke dalam file exe.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=package");
    println!("cargo:rerun-if-env-changed=NOTCH_TAIL_VERSION");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("package/icon.ico")
        .set_manifest_file("package/manifest.xml")
        .set("ProductName", "Notch Tail")
        .set("FileDescription", "Notch Tail");
    // Nomor release, yang tidak ada di build lokal.
    if let Ok(version) = env::var("NOTCH_TAIL_VERSION") {
        resource.set("ProductVersion", &version);
        resource.set("FileVersion", &version);
    }
    resource.compile().expect("rc.exe dari Windows SDK");
}
