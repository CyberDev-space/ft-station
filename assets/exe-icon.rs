//! The build script of both programs: the exe's icon on Windows, for Explorer, shortcuts and the
//! taskbar. `ft-station.ico` beside it is the trace of `icon()` in the window's `main.rs`, the
//! window's and the web page's icon, drawn by the same formula at each size Windows asks for. On
//! the other systems nothing is done.

#![expect(
    clippy::print_stdout,
    reason = "a build script speaks to Cargo through its output"
)]
#![expect(
    clippy::expect_used,
    reason = "a build script stops the build by panicking, and Cargo shows why"
)]

use std::path::PathBuf;

fn main() {
    let ico = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/ft-station.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The resource script names the icon by an absolute path, written with forward slashes,
    // which both rc.exe and windres take.
    let path = ico.display().to_string().replace('\\', "/");
    let out = std::env::var_os("OUT_DIR").expect("OUT_DIR, which Cargo gives a build script");
    let rc = PathBuf::from(out).join("icon.rc");
    std::fs::write(&rc, format!("1 ICON \"{path}\"\n")).expect("the resource script written");
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_optional()
        .expect("the icon compiled into the exe");
}
