//! `cfg(freedesktop)`: the systems whose desktops publish their settings
//! through the freedesktop.org settings portal.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(freedesktop)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").expect("cargo says the target");
    if ["linux", "freebsd", "openbsd", "netbsd", "dragonfly"].contains(&os.as_str()) {
        println!("cargo::rustc-cfg=freedesktop");
    }
}
