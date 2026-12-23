//! The settings portal, `org.freedesktop.portal.Settings`, on the session
//! bus.
//!
//! The portal is how a desktop publishes its settings to any app, sandboxed
//! or not, and GNOME's backend publishes its gsettings there: the text size
//! is `org.gnome.desktop.interface`'s `text-scaling-factor`, which the Large
//! Text switch sets to 1.25. A desktop whose backend keeps no such setting
//! answers that it has none.

use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::zvariant::{OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.gnome.desktop.interface";
const KEY: &str = "text-scaling-factor";

/// How long to wait for the portal, which is asked as a window opens: a
/// portal that is starting up or stuck should cost a moment, not the window.
const PATIENCE: Duration = Duration::from_millis(500);

pub fn text_scale() -> Option<f32> {
    read(&Builder::session().ok()?.method_timeout(PATIENCE).build().ok()?)
}

/// The text scale the portal on `bus` says.
///
/// `Read` rather than `ReadOne`, which only portals since 1.15 have. `Read`
/// wraps the value in one variant more than its signature says, which
/// [`factor`] sees through.
fn read(bus: &Connection) -> Option<f32> {
    let reply = bus.call_method(Some(PORTAL), PATH, Some(SETTINGS), "Read", &(NAMESPACE, KEY)).ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    factor(&value)
}

/// The number in `v`, through any variants around it.
fn factor(v: &Value<'_>) -> Option<f32> {
    match v {
        Value::Value(inner) => factor(inner),
        Value::F64(k) => Some(*k as f32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    /// A session bus of the test's own, gone when it is dropped.
    struct Bus {
        daemon: Child,
        address: String,
    }

    impl Bus {
        fn start() -> Bus {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon, which the settings portal's tests run a bus with");
            let mut address = String::new();
            BufReader::new(daemon.stdout.as_mut().expect("piped")).read_line(&mut address).expect("the bus's address");
            Bus { daemon, address: address.trim().to_string() }
        }

        fn connect(&self) -> Connection {
            Builder::address(self.address.as_str()).expect("an address").method_timeout(PATIENCE).build().expect("on the bus")
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    /// A portal that knows `factor`, if anything, under GNOME's name for it.
    struct Portal {
        factor: Option<f64>,
    }

    #[zbus::interface(name = "org.freedesktop.portal.Settings")]
    impl Portal {
        /// As the real one does: a variant in the variant.
        fn read(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
            match self.factor {
                Some(k) if namespace == NAMESPACE && key == KEY => {
                    Ok(Value::Value(Box::new(Value::F64(k))).try_into().expect("a plain value"))
                }
                _ => Err(zbus::fdo::Error::Failed("Requested setting not found".into())),
            }
        }
    }

    fn serve(bus: &Bus, factor: Option<f64>) -> Connection {
        Builder::address(bus.address.as_str())
            .expect("an address")
            .name(PORTAL)
            .expect("the portal's name")
            .serve_at(PATH, Portal { factor })
            .expect("served")
            .build()
            .expect("on the bus")
    }

    #[test]
    fn the_portal_says_gnomes_text_scaling_factor() {
        let bus = Bus::start();
        let _portal = serve(&bus, Some(1.25));
        assert_eq!(read(&bus.connect()), Some(1.25));
    }

    #[test]
    fn a_portal_with_no_such_setting_says_nothing() {
        let bus = Bus::start();
        let _portal = serve(&bus, None);
        assert_eq!(read(&bus.connect()), None);
    }

    #[test]
    fn with_no_portal_on_the_bus_nothing_is_said() {
        let bus = Bus::start();
        assert_eq!(read(&bus.connect()), None);
    }

    #[test]
    fn a_factor_is_read_through_its_variants() {
        assert_eq!(factor(&Value::F64(1.5)), Some(1.5));
        assert_eq!(factor(&Value::Value(Box::new(Value::Value(Box::new(Value::F64(2.0)))))), Some(2.0));
        assert_eq!(factor(&Value::Str("1.5".into())), None);
    }
}
