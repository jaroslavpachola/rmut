//! A D-Bus of a test's own, for the code that speaks to the desktop
//! (the file chooser portal, the notification daemon).

/// A dbus-daemon of the test's own, and its address; None (the test
/// skipped) where dbus-daemon is missing. The daemon is killed and
/// reaped however the test ends.
pub(crate) fn private_bus() -> Option<(Daemon, String)> {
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

pub(crate) struct Daemon(std::process::Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
