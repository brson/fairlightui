//! The text scale as an app asks for it: of the session bus the environment
//! names, as a desktop session names it, with a portal of the test's own
//! there.
//!
//! The only test in its binary, since it sets the environment.

#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use zbus::blocking::connection::Builder;
use zbus::zvariant::{OwnedValue, Value};

struct Portal;

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Portal {
    fn read(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
        assert_eq!((namespace, key), ("org.gnome.desktop.interface", "text-scaling-factor"));
        Ok(Value::Value(Box::new(Value::F64(1.5))).try_into().expect("a plain value"))
    }
}

#[test]
fn an_app_reads_the_text_scale_of_its_sessions_portal() {
    let mut daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("dbus-daemon, which this test runs a session bus with");
    let mut address = String::new();
    BufReader::new(daemon.stdout.as_mut().expect("piped")).read_line(&mut address).expect("the bus's address");
    let address = address.trim().to_string();
    let _portal = Builder::address(address.as_str())
        .expect("an address")
        .name("org.freedesktop.portal.Desktop")
        .expect("the portal's name")
        .serve_at("/org/freedesktop/portal/desktop", Portal)
        .expect("served")
        .build()
        .expect("on the bus");

    // SAFETY: the only test in this binary, so no other thread reads the
    // environment.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address) };
    assert_eq!(fairlightui_system::text_scale(), Some(1.5));

    let _ = daemon.kill();
    let _ = daemon.wait();
}
