//! "Attach files…" through the desktop's own file chooser: the XDG
//! FileChooser portal (org.freedesktop.portal.FileChooser.OpenFile),
//! which GNOME, KDE and the wlroots desktops all answer with their
//! native dialog. Spoken over D-Bus directly with zbus, which the
//! window already carries for accessibility, rather than through a
//! dialog crate and the async runtime it would bring. The call blocks
//! until the dialog closes, so the window runs it on a thread.

use std::path::PathBuf;

/// What the dialog came back with.
#[derive(Debug, PartialEq, Eq)]
pub enum Chosen {
    Files(Vec<PathBuf>),
    /// Closed without a choice.
    Cancelled,
}

/// The chooser while it is up: its answer arrives here from the
/// thread waiting on it, `asked` says when, and `withdraw` takes the
/// request back.
pub struct Asking {
    pub answer: std::sync::mpsc::Receiver<Result<Chosen, String>>,
    pub asked: std::time::Instant,
    pub withdraw: Withdraw,
}

/// A request standing at the portal, for a later one to take back:
/// a portal that never shows its dialog leaves the asking thread
/// blocked on the bus, and withdrawing closes the request and the
/// connection under it, so that thread ends.
#[derive(Clone, Default)]
pub struct Withdraw {
    #[cfg(target_os = "linux")]
    asked: std::sync::Arc<std::sync::Mutex<Option<portal::Asked>>>,
}

impl Withdraw {
    /// Take the request back, if it still stands. Sends and does not
    /// wait: a portal that never answered will not answer this.
    pub fn withdraw(&self) {
        #[cfg(target_os = "linux")]
        if let Some(asked) = self.slot().take() {
            asked.close();
        }
    }

    #[cfg(target_os = "linux")]
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<portal::Asked>> {
        self.asked.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Open the chooser, several files allowed, and wait for it;
/// `withdraw` can take the request back meanwhile.
pub fn pick_files(title: &str, withdraw: &Withdraw) -> Result<Chosen, String> {
    // A test must not put a real dialog up on the desktop running it;
    // the portal itself is tested over a private bus below.
    #[cfg(test)]
    {
        let _ = (title, withdraw);
        Err("no file chooser in tests".into())
    }
    #[cfg(all(target_os = "linux", not(test)))]
    {
        portal::open_files(title, withdraw).map_err(|err| format!("no file chooser: {err}"))
    }
    #[cfg(all(not(target_os = "linux"), not(test)))]
    {
        let _ = (title, withdraw);
        Err("no file chooser here; Tab or ? at the attach prompt browses".into())
    }
}

/// A `file://` URI as a path, percent escapes decoded byte by byte (a
/// name need not be UTF-8). Anything else is None: the portal hands
/// back local files only for an OpenFile.
pub fn uri_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // file://host/path: only the local host means a local file.
    let path = match rest.find('/') {
        Some(0) => rest,
        Some(i) if &rest[..i] == "localhost" => &rest[i..],
        _ => return None,
    };
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1), bytes.get(i + 2)) {
            (b'%', Some(&h), Some(&l)) if hex(h).is_some() && hex(l).is_some() => {
                out.push((hex(h)? * 16 + hex(l)?) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    use std::os::unix::ffi::OsStringExt as _;
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

#[cfg(target_os = "linux")]
mod portal {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use zbus::blocking::{Connection, Proxy, proxy::Builder};
    use zbus::proxy::CacheProperties;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    use super::{Chosen, Withdraw, uri_path};

    const DESKTOP: &str = "org.freedesktop.portal.Desktop";
    const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";

    fn request(conn: &Connection, path: &str) -> zbus::Result<Proxy<'static>> {
        Builder::new(conn)
            .destination(DESKTOP)?
            .path(path.to_string())?
            .interface("org.freedesktop.portal.Request")?
            .cache_properties(CacheProperties::No)
            .build()
    }

    /// A request asked: the connection it waits on and the Request
    /// object the answer comes from.
    pub(super) struct Asked {
        pub(super) conn: Connection,
        pub(super) path: String,
    }

    impl Asked {
        /// The portal's Request.Close, sent without waiting for a
        /// reply, then the connection closed, which ends the wait for
        /// a Response on it.
        pub(super) fn close(self) {
            let close = zbus::Message::method_call(self.path.as_str(), "Close")
                .and_then(|m| m.destination(DESKTOP))
                .and_then(|m| m.interface("org.freedesktop.portal.Request"))
                .and_then(|m| m.with_flags(zbus::message::Flags::NoReplyExpected))
                .and_then(|m| m.build(&()));
            if let Ok(close) = close {
                let _ = self.conn.send(&close);
            }
            let _ = self.conn.close();
        }
    }

    /// The portal's request/response dance: the answer comes as a
    /// Response signal on a Request object whose path the caller can
    /// predict from its handle_token, so the signal is subscribed to
    /// before the call is made and cannot be missed.
    #[cfg(not(test))]
    pub fn open_files(title: &str, withdraw: &Withdraw) -> zbus::Result<Chosen> {
        open_files_on(&Connection::session()?, title, withdraw)
    }

    /// [`open_files`] over a given bus connection (a test's private
    /// bus, rather than the one the environment names).
    pub(super) fn open_files_on(
        conn: &Connection,
        title: &str,
        withdraw: &Withdraw,
    ) -> zbus::Result<Chosen> {
        static SERIAL: AtomicUsize = AtomicUsize::new(0);
        let token = format!(
            "rmut_{}_{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        );
        let sender = conn
            .unique_name()
            .map(|n| n.trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let expected = format!("{DESKTOP_PATH}/request/{sender}/{token}");
        let mut responses = request(conn, &expected)?.receive_signal("Response")?;
        let chooser = Builder::<Proxy>::new(conn)
            .destination(DESKTOP)?
            .path(DESKTOP_PATH)?
            .interface("org.freedesktop.portal.FileChooser")?
            .cache_properties(CacheProperties::No)
            .build()?;
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options.insert("multiple", Value::from(true));
        options.insert("modal", Value::from(true));
        // Withdrawable from here: a portal that never answers the
        // call itself is let go as one that never sends its Response.
        *withdraw.slot() = Some(Asked {
            conn: conn.clone(),
            path: expected.clone(),
        });
        // No parent window handle: the window has no exported
        // xdg-foreign handle to give, so the dialog stands alone.
        let handle: OwnedObjectPath = chooser.call("OpenFile", &("", title, options))?;
        // A portal older than handle_token answers on a path of its
        // own choosing; listen there instead.
        if handle.as_str() != expected {
            responses = request(conn, handle.as_str())?.receive_signal("Response")?;
            if let Some(asked) = withdraw.slot().as_mut() {
                asked.path = handle.to_string();
            }
        }
        let answered = responses.next();
        withdraw.slot().take();
        let Some(message) = answered else {
            return Err(zbus::Error::Failure("the portal never answered".into()));
        };
        let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
        // 0 is success, 1 the user cancelled, 2 anything else.
        match code {
            0 => {}
            1 => return Ok(Chosen::Cancelled),
            _ => return Err(zbus::Error::Failure("the file chooser failed".into())),
        }
        let uris = match results.get("uris").map(|v| &**v) {
            Some(Value::Array(uris)) => uris
                .iter()
                .filter_map(|u| match u {
                    Value::Str(s) => uri_path(s.as_str()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(Chosen::Files(uris))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dbus-daemon of the test's own, and its address; None (the
    /// test skipped) where dbus-daemon is missing. The daemon is
    /// killed and reaped however the test ends.
    #[cfg(target_os = "linux")]
    fn private_bus() -> Option<(Daemon, String)> {
        let Ok(mut daemon) = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(std::process::Stdio::piped())
            .spawn()
        else {
            eprintln!("no dbus-daemon; skipped");
            return None;
        };
        let stdout = daemon.stdout.take().unwrap();
        let daemon = Daemon(daemon);
        let mut address = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(stdout), &mut address).unwrap();
        // Both ends get the private bus's address from here, not from
        // DBUS_SESSION_BUS_ADDRESS: setting the environment races the
        // tests that read it on other threads.
        Some((daemon, address.trim().to_string()))
    }

    #[cfg(target_os = "linux")]
    struct Daemon(std::process::Child);

    #[cfg(target_os = "linux")]
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A portal that never answers: retrying withdraws the request,
    /// Close reaches the portal's Request object (here on the path an
    /// older portal names itself), and the thread that was waiting
    /// on the Response ends rather than staying blocked for good.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_withdrawn_request_lets_its_thread_go() {
        use std::collections::HashMap;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};
        use zbus::zvariant::{OwnedObjectPath, OwnedValue};

        const OLD: &str = "/org/freedesktop/portal/desktop/request/old/1";
        let Some((_daemon, address)) = private_bus() else {
            return;
        };
        let bus = || zbus::blocking::connection::Builder::address(address.as_str()).unwrap();
        struct Silent;
        #[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
        impl Silent {
            fn open_file(
                &self,
                _parent: &str,
                _title: &str,
                _options: HashMap<String, OwnedValue>,
            ) -> OwnedObjectPath {
                OwnedObjectPath::try_from(OLD).unwrap()
            }
        }
        struct Request(Arc<AtomicBool>);
        #[zbus::interface(name = "org.freedesktop.portal.Request")]
        impl Request {
            fn close(&self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let closed = Arc::new(AtomicBool::new(false));
        let _portal = bus()
            .name("org.freedesktop.portal.Desktop")
            .unwrap()
            .serve_at("/org/freedesktop/portal/desktop", Silent)
            .unwrap()
            .serve_at(OLD, Request(closed.clone()))
            .unwrap()
            .build()
            .unwrap();
        let client = bus().build().unwrap();
        let withdraw = Withdraw::default();
        let held = withdraw.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(
                portal::open_files_on(&client, "Attach files", &held).map_err(|e| e.to_string()),
            );
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while withdraw.slot().as_ref().map(|a| a.path.as_str()) != Some(OLD) {
            assert!(Instant::now() < deadline, "the call never came back");
            std::thread::sleep(Duration::from_millis(5));
        }
        withdraw.withdraw();
        let answer = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the waiting thread ends once withdrawn");
        assert!(answer.is_err(), "{answer:?}");
        while !closed.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "the portal never heard Close");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn file_uris_decode_to_paths() {
        assert_eq!(
            uri_path("file:///home/jane/My%20Report.pdf"),
            Some(PathBuf::from("/home/jane/My Report.pdf"))
        );
        assert_eq!(
            uri_path("file://localhost/tmp/a%2Fb"),
            Some(PathBuf::from("/tmp/a/b"))
        );
        // Not UTF-8 is still a name.
        use std::os::unix::ffi::OsStrExt as _;
        assert_eq!(
            uri_path("file:///tmp/%FF").unwrap().as_os_str().as_bytes(),
            b"/tmp/\xff"
        );
        // A stray % stays itself.
        assert_eq!(
            uri_path("file:///tmp/100%"),
            Some(PathBuf::from("/tmp/100%"))
        );
        assert_eq!(uri_path("https://example.com/x"), None);
        assert_eq!(uri_path("file://elsewhere/x"), None);
    }

    /// The whole request/response dance against a stand-in portal on
    /// a private bus of the test's own (skipped where dbus-daemon is
    /// missing): the call carries the options, the Response signal on
    /// the predicted request path brings the files back, and a
    /// cancel comes back as one.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_portal_answer_comes_back_as_files() {
        use std::collections::HashMap;
        use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

        let Some((_daemon, address)) = private_bus() else {
            return;
        };
        let bus = || zbus::blocking::connection::Builder::address(address.as_str()).unwrap();

        struct Fake {
            answer: u32,
        }
        #[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
        impl Fake {
            fn open_file(
                &self,
                #[zbus(connection)] conn: &zbus::Connection,
                #[zbus(header)] header: zbus::message::Header<'_>,
                _parent: &str,
                title: &str,
                options: HashMap<String, OwnedValue>,
            ) -> OwnedObjectPath {
                assert_eq!(title, "Attach files");
                assert_eq!(*options["multiple"], Value::from(true));
                let Value::Str(token) = &*options["handle_token"] else {
                    panic!("a handle_token");
                };
                let sender = header.sender().unwrap().to_string();
                let path = format!(
                    "/org/freedesktop/portal/desktop/request/{}/{token}",
                    sender.trim_start_matches(':').replace('.', "_")
                );
                let conn = zbus::blocking::Connection::from(conn.clone());
                let (answer, at) = (self.answer, path.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    let mut results: HashMap<&str, Value> = HashMap::new();
                    results.insert(
                        "uris",
                        Value::from(vec![
                            "file:///tmp/My%20Report.pdf".to_string(),
                            "file:///tmp/notes.txt".to_string(),
                        ]),
                    );
                    conn.emit_signal(
                        Some(sender.as_str()),
                        at.as_str(),
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(answer, results),
                    )
                    .unwrap();
                });
                OwnedObjectPath::try_from(path).unwrap()
            }
        }

        for (answer, want) in [
            (
                0,
                Chosen::Files(vec![
                    PathBuf::from("/tmp/My Report.pdf"),
                    PathBuf::from("/tmp/notes.txt"),
                ]),
            ),
            (1, Chosen::Cancelled),
        ] {
            let _portal = bus()
                .name("org.freedesktop.portal.Desktop")
                .unwrap()
                .serve_at("/org/freedesktop/portal/desktop", Fake { answer })
                .unwrap()
                .build()
                .unwrap();
            let client = bus().build().unwrap();
            assert_eq!(
                portal::open_files_on(&client, "Attach files", &Withdraw::default())
                    .map_err(|e| e.to_string()),
                Ok(want)
            );
        }
    }
}
