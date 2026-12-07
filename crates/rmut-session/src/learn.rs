//! `rmut --learn-addresses` (R130): the address history filled from
//! the mail already sent, so Tab knows people from the first day; and
//! learn-addresses (R135), the same from the screen, in the background.

use super::*;

/// What a learning pass took in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Learned {
    /// The messages read.
    pub messages: usize,
    /// The addresses they went to, the user's own left out.
    pub addresses: usize,
}

/// The most of a message read for its headers.
const HEAD_MAX: u64 = 256 * 1024;

impl Session {
    /// The open mailbox's messages (the Sent folder) teach the
    /// address history whom they went to: To, Cc and Bcc, names and
    /// all, one count a message, the newest date and name kept. What
    /// is learned is a floor, never added on, so a second pass over
    /// the same folder counts nothing twice. Only the headers are
    /// read, from the files the open already has (on IMAP, the
    /// header-only copies in the cache), so nothing is downloaded.
    pub fn learn_addresses_here(&mut self) -> anyhow::Result<Learned> {
        use std::io::Read as _;
        let path = self
            .config
            .address_history_path()
            .context("address_history is off: nothing is kept")?;
        // A big IMAP folder's first open has only its newest headers
        // (R134).
        self.fetch_every_header()?;
        let me = self.me();
        // address (lowercase) -> (name, address, count, last)
        let mut seen: std::collections::HashMap<String, (String, String, u32, i64)> =
            std::collections::HashMap::new();
        let mut messages = 0;
        for m in &self.msgs {
            let mut head = Vec::new();
            let Ok(file) = std::fs::File::open(&m.env.file.path) else {
                continue;
            };
            if file.take(HEAD_MAX).read_to_end(&mut head).is_err() {
                continue;
            }
            messages += 1;
            let date = m.env.date;
            let mut this_message = std::collections::HashSet::new();
            for (name, addr) in rmut_core::addresses::recipients(&head) {
                let key = addr.to_ascii_lowercase();
                if me.is_me(&addr) || !this_message.insert(key.clone()) {
                    continue;
                }
                let entry = seen
                    .entry(key)
                    .or_insert_with(|| (String::new(), addr.clone(), 0, i64::MIN));
                entry.2 = entry.2.saturating_add(1);
                if date >= entry.3 {
                    entry.3 = date;
                    if !name.trim().is_empty() {
                        entry.0 = name;
                    }
                } else if entry.0.is_empty() {
                    entry.0 = name;
                }
            }
        }
        let mut history = rmut_core::addresses::History::load(&path);
        for (name, addr, count, last) in seen.values() {
            history.floor(name, addr, *count, (*last).max(0));
        }
        history.save(&path, rmut_core::addresses::now())?;
        Ok(Learned {
            messages,
            addresses: seen.len(),
        })
    }
}

/// learn-addresses under way (R135): the Sent folder opened and read
/// on a thread of its own, by a session of its own, so the open
/// mailbox and its connection are not disturbed.
pub(crate) struct Learning {
    spec: String,
    /// Started by a first start rather than asked for.
    first: bool,
    answer: Receiver<Result<Learned>>,
}

impl Session {
    /// Whether learn-addresses is running.
    pub fn learning(&self) -> bool {
        self.learning.is_some()
    }

    /// R135: a first start (no history file yet, the history on, a
    /// Sent folder known) learns from the Sent folder once, by itself.
    /// The front ends call this once the screen is up.
    pub fn learn_on_first_start(&mut self) {
        let Some(path) = self.config.address_history_path() else {
            return;
        };
        if path.exists() || self.config.sent_spec().is_none() {
            return;
        }
        self.learn_in_background(true);
    }

    /// learn-addresses: `rmut --learn-addresses` over the Sent folder,
    /// on a thread, the answer taken in by [`Session::poll_learning`].
    /// The password is asked for here, as for any open, since asking
    /// may need the terminal.
    pub(crate) fn learn_in_background(&mut self, first: bool) {
        if let Some(learning) = &self.learning {
            self.note(format!("already learning addresses from {}", learning.spec));
            return;
        }
        if self.config.address_history_path().is_none() {
            self.error("address_history is off: nothing is kept");
            return;
        }
        let Some(spec) = self.config.sent_spec() else {
            self.error("which folder holds your sent mail? set [mail] sent");
            return;
        };
        let password = match remote::parse_spec(&spec) {
            None => None,
            Some((account_name, mailbox)) => {
                let prepared = self
                    .config
                    .account(account_name)
                    .with_context(|| format!("no account {account_name} in config"))
                    .cloned()
                    .and_then(|account| {
                        account_password(&account).map(|password| (account, password))
                    });
                match prepared {
                    Ok((account, password)) => Some((account, mailbox.to_string(), password)),
                    Err(err) => {
                        self.error(format!("learning addresses from {spec}: {err:#}"));
                        return;
                    }
                }
            }
        };
        let config = self.config.clone();
        let (tell, answer) = std::sync::mpsc::channel();
        let local = spec.clone();
        // Not joined: a quit while it runs leaves it to the process's
        // end, and the history file is replaced whole or not at all.
        std::thread::spawn(move || {
            let opened = match password {
                Some((account, mailbox, password)) => Session::open_remote(
                    &account,
                    &mailbox,
                    &password,
                    config,
                    Box::new(|_: &str| {}),
                    rmut_core::net::Cutoff::default(),
                    false,
                ),
                None => Session::open_spec(&local, config, Box::new(|_: &str| {})),
            };
            let learned = opened.and_then(|(mut session, _)| {
                session.set_read_only_session(true);
                session.learn_addresses_here()
            });
            let _ = tell.send(learned);
        });
        // A first start's own news (a config warning, -e) is not
        // talked over: the end of the learning speaks for it then.
        match first {
            true if self.notice().is_some() => {}
            true => self.note(format!(
                "learning addresses for Tab from {spec} (address_history = false stops this)"
            )),
            false => self.note(format!(
                "learning addresses from {spec} in the background..."
            )),
        }
        self.learning = Some(Learning {
            spec,
            first,
            answer,
        });
    }

    /// learn-addresses's answer, when it is in.
    pub(crate) fn poll_learning(&mut self) {
        let Some(learning) = &self.learning else {
            return;
        };
        let answer = match learning.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("its thread died")),
        };
        let Some(learning) = self.learning.take() else {
            return;
        };
        let spec = &learning.spec;
        match answer {
            Ok(learned) if learning.first => self.note(format!(
                "learned {} address(es) for Tab from {} message(s) in {spec} \
                 (address_history = false stops this)",
                learned.addresses, learned.messages
            )),
            Ok(learned) => self.note(format!(
                "learned {} address(es) from {} message(s) in {spec}",
                learned.addresses, learned.messages
            )),
            Err(err) if learning.first => {
                // An empty history: the next start does not try again.
                if let Some(path) = self.config.address_history_path() {
                    let _ = rmut_core::addresses::History::default()
                        .save(&path, rmut_core::addresses::now());
                }
                self.error(format!(
                    "learning addresses from {spec}: {err:#}; :exec learn-addresses tries again"
                ));
            }
            Err(err) => self.error(format!("learning addresses from {spec}: {err:#}")),
        }
    }
}
