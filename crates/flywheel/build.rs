//! Compiles the app's icons into a GResource, which the binary registers at startup so that the icon theme finds them by name.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let data =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
            .join("../../data");
    let icons = data.join("icons/hicolor");
    let description = data.join("flywheel.gresource.xml");
    println!("cargo:rerun-if-changed={}", description.display());
    println!("cargo:rerun-if-changed={}", icons.display());

    let target =
        PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("flywheel.gresource");
    let status = Command::new("glib-compile-resources")
        .arg(format!("--sourcedir={}", icons.display()))
        .arg(format!("--target={}", target.display()))
        .arg(&description)
        .status()
        .expect("glib-compile-resources, from GLib's development files, must be installed to build Flywheel");
    assert!(status.success(), "glib-compile-resources failed");
}
