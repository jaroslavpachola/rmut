//! `rmut --learn-addresses` (R130): the address history filled from
//! the mail already sent, so Tab knows people from the first day.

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
