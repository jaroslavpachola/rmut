//! New mail on the desktop: org.freedesktop.Notifications spoken over
//! D-Bus with zbus's blocking API, as the file chooser is, so a notice
//! carries buttons ("Open", "Mark read") and a newer one replaces the
//! last rather than piling up. The calls go out on a thread of the
//! notifier's own and the button presses come back on another, both
//! as messages the window drains each frame, so a slow notification
//! daemon never stalls a frame.

use std::sync::mpsc::{Receiver, Sender, channel};

/// A notice to put up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Show {
    pub summary: String,
    pub body: String,
    /// The notice this one replaces (0: none), so a second arrival
    /// updates the first notice instead of stacking under it.
    pub replaces: u32,
    /// The buttons, as (key, label); "default" is a click on the
    /// notice itself.
    pub actions: Vec<(&'static str, &'static str)>,
}

/// What came back from the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The daemon took the notice and gave it this id.
    Shown(u32),
    /// A button (or the notice itself, "default") was pressed.
    Action { id: u32, key: String },
}

/// The open line to the notification daemon: notices go out through
/// `show`, and `events` brings back what the user did with them.
pub struct Notifier {
    show: Sender<Show>,
    pub events: Receiver<Event>,
    /// The connection both threads use; closed when the notifier
    /// goes. None for a detached test notifier.
    #[cfg(target_os = "linux")]
    conn: Option<zbus::blocking::Connection>,
}

impl Notifier {
    /// The session bus's notification daemon, woken through `wake`
    /// when an answer arrives; None where there is no bus to reach.
    #[cfg(all(target_os = "linux", not(test)))]
    pub fn start(wake: impl Fn() + Send + Clone + 'static) -> Option<Notifier> {
        let conn = zbus::blocking::Connection::session().ok()?;
        Notifier::start_on(conn, wake).ok()
    }

    /// Tests never reach the desktop's own daemon; the D-Bus side is
    /// tested over a private bus below.
    #[cfg(any(not(target_os = "linux"), test))]
    pub fn start(wake: impl Fn() + Send + Clone + 'static) -> Option<Notifier> {
        let _ = wake;
        None
    }

    /// The notifier over a given connection (a test's private bus).
    #[cfg(target_os = "linux")]
    pub(crate) fn start_on(
        conn: zbus::blocking::Connection,
        wake: impl Fn() + Send + Clone + 'static,
    ) -> zbus::Result<Notifier> {
        let proxy = daemon(&conn)?;
        // Subscribed before anything is shown, so no press is missed.
        let presses = proxy.receive_signal("ActionInvoked")?;
        let (show_tx, show_rx) = channel::<Show>();
        let (event_tx, event_rx) = channel();
        let pressed = event_tx.clone();
        let woken = wake.clone();
        // Ends when the connection closes (the notifier dropped).
        std::thread::spawn(move || {
            for message in presses {
                let Ok((id, key)) = message.body().deserialize::<(u32, String)>() else {
                    continue;
                };
                if pressed.send(Event::Action { id, key }).is_err() {
                    break;
                }
                woken();
            }
        });
        // Ends when the notifier, and with it the sending half, goes.
        std::thread::spawn(move || {
            for show in show_rx {
                if let Ok(id) = notify(&proxy, &show) {
                    if event_tx.send(Event::Shown(id)).is_err() {
                        break;
                    }
                    wake();
                }
            }
        });
        Ok(Notifier {
            show: show_tx,
            events: event_rx,
            conn: Some(conn),
        })
    }

    /// A notifier with no daemon behind it: what is shown is handed to
    /// the test, and the test plays the daemon's part.
    #[cfg(test)]
    pub(crate) fn detached() -> (Notifier, Receiver<Show>, Sender<Event>) {
        let (show_tx, show_rx) = channel();
        let (event_tx, event_rx) = channel();
        let notifier = Notifier {
            show: show_tx,
            events: event_rx,
            #[cfg(target_os = "linux")]
            conn: None,
        };
        (notifier, show_rx, event_tx)
    }

    /// Put a notice up; its id comes back as [`Event::Shown`].
    pub fn show(&self, show: Show) {
        let _ = self.show.send(show);
    }
}

#[cfg(target_os = "linux")]
impl Drop for Notifier {
    /// Closing the connection ends the thread waiting for presses.
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            let _ = conn.close();
        }
    }
}

#[cfg(target_os = "linux")]
fn daemon(conn: &zbus::blocking::Connection) -> zbus::Result<zbus::blocking::Proxy<'static>> {
    zbus::blocking::proxy::Builder::new(conn)
        .destination("org.freedesktop.Notifications")?
        .path("/org/freedesktop/Notifications")?
        .interface("org.freedesktop.Notifications")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
}

/// Notify(app_name, replaces_id, app_icon, summary, body, actions,
/// hints, expire_timeout) -> id, as the specification spells it.
#[cfg(target_os = "linux")]
fn notify(proxy: &zbus::blocking::Proxy<'_>, show: &Show) -> zbus::Result<u32> {
    use std::collections::HashMap;
    use zbus::zvariant::Value;
    let actions: Vec<&str> = show
        .actions
        .iter()
        .flat_map(|(key, label)| [*key, *label])
        .collect();
    let mut hints: HashMap<&str, Value> = HashMap::new();
    // The desktop files the notice under the window's own entry.
    hints.insert("desktop-entry", Value::from("rmut-egui"));
    hints.insert("category", Value::from("email.arrived"));
    proxy.call(
        "Notify",
        &(
            "rmut",
            show.replaces,
            "mail-unread",
            show.summary.as_str(),
            markup_escaped(&show.body).as_str(),
            actions,
            hints,
            -1i32,
        ),
    )
}

/// A body is markup to a daemon that speaks it: a subject's own `<`
/// or `&` must reach the screen as itself.
pub fn markup_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_reaches_the_screen_as_written() {
        assert_eq!(
            markup_escaped("Jane <jane@example.com>: R&D"),
            "Jane &lt;jane@example.com&gt;: R&amp;D"
        );
    }

    /// The whole exchange against a stand-in daemon on a private bus
    /// of the test's own (skipped where dbus-daemon is missing): the
    /// call carries the notice and its buttons, the id comes back,
    /// and a press on a button arrives as an event.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_notice_goes_out_and_its_buttons_come_back() {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};
        use std::time::Duration;
        use zbus::zvariant::OwnedValue;

        let Some((_daemon, address)) = crate::testbus::private_bus() else {
            return;
        };
        let bus = || zbus::blocking::connection::Builder::address(address.as_str()).unwrap();
        type Seen = Arc<Mutex<Vec<(u32, String, String, Vec<String>)>>>;
        struct Fake(Seen);
        #[zbus::interface(name = "org.freedesktop.Notifications")]
        impl Fake {
            #[allow(clippy::too_many_arguments)]
            fn notify(
                &self,
                app: &str,
                replaces: u32,
                _icon: &str,
                summary: &str,
                body: &str,
                actions: Vec<String>,
                hints: HashMap<String, OwnedValue>,
                _timeout: i32,
            ) -> u32 {
                assert_eq!(app, "rmut");
                assert!(hints.contains_key("desktop-entry"));
                self.0
                    .lock()
                    .unwrap()
                    .push((replaces, summary.into(), body.into(), actions));
                42
            }
        }
        let seen: Seen = Arc::default();
        let daemon_side = bus()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .serve_at("/org/freedesktop/Notifications", Fake(seen.clone()))
            .unwrap()
            .build()
            .unwrap();
        let notifier = Notifier::start_on(bus().build().unwrap(), || {}).unwrap();
        notifier.show(Show {
            summary: "new mail in INBOX (+1)".into(),
            body: "Sam: R&D".into(),
            replaces: 7,
            actions: vec![("default", "Open"), ("mark-read", "Mark read")],
        });
        let event = notifier.events.recv_timeout(Duration::from_secs(5));
        assert_eq!(event, Ok(Event::Shown(42)));
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [(
                7,
                "new mail in INBOX (+1)".to_string(),
                "Sam: R&amp;D".to_string(),
                ["default", "Open", "mark-read", "Mark read"]
                    .map(String::from)
                    .to_vec(),
            )]
        );
        daemon_side
            .emit_signal(
                None::<&str>,
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
                "ActionInvoked",
                &(42u32, "mark-read"),
            )
            .unwrap();
        let event = notifier.events.recv_timeout(Duration::from_secs(5));
        assert_eq!(
            event,
            Ok(Event::Action {
                id: 42,
                key: "mark-read".into()
            })
        );
    }
}
