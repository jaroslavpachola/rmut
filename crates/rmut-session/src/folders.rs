//! Folders as things to manage: create, delete, rename, subscribe,
//! the candidates a prompt completes from, and the unread counts.

use super::*;

impl Session {
    /// An error status: rendered in the error color with a bell,
    /// unlike informational notes (mutt's mutt_error vs mutt_message).
    /// Mailbox specs for the folder browser and for Tab completion at
    /// a mailbox prompt: the configured mailboxes, the open account's
    /// folders (IMAP LIST), and maildirs discovered next to the open
    /// one.
    /// mutt's folder management from the browser. A spec names an
    /// `imap:account/folder` of the open account, or a local path; a
    /// remote verb goes to the connection, a local one touches the
    /// filesystem. Returns what to say on success.
    pub fn create_folder(&mut self, spec: &str) -> Result<String, String> {
        let id = self.manage(
            spec,
            |_account, folder| Manage::Create(folder),
            |path| {
                maildir::create(&path).map_err(|e| format!("{e:#}"))?;
                Ok(path.display().to_string())
            },
        )?;
        Ok(format!("created {id}"))
    }

    pub fn delete_folder(&mut self, spec: &str) -> Result<String, String> {
        let id = self.manage(
            spec,
            |_account, folder| Manage::Delete(folder),
            |path| {
                // A maildir is a directory tree; removing it is what
                // "delete this mailbox" means locally.
                std::fs::remove_dir_all(&path).map_err(|e| format!("{e}"))?;
                Ok(path.display().to_string())
            },
        )?;
        Ok(format!("deleted {id}"))
    }

    pub fn set_subscribed(&mut self, spec: &str, on: bool) -> Result<String, String> {
        let verb = if on {
            "subscribed to"
        } else {
            "unsubscribed from"
        };
        let done = self
            .manage(
                spec,
                move |_account, folder| Manage::Subscribe(folder, on),
                |_path| Err("subscription is an IMAP notion".into()),
            )
            .map(|shown| format!("{verb} {shown}"))?;
        // The browser's subscribed-only view follows at once.
        if let (Some(subscribed), Some((_, folder))) =
            (&mut self.server_subscribed, remote::parse_spec(spec))
        {
            let folder = remote::clean_mailbox(folder);
            match on {
                true => subscribed.insert(folder),
                false => subscribed.remove(&folder),
            };
        }
        Ok(done)
    }

    /// The browser's `T` (mutt's toggle-subscribed): every folder of
    /// the account, or only the subscribed ones.
    pub fn toggle_subscribed_only(&mut self) {
        if self.imap().is_none() {
            self.error("only an IMAP account has subscriptions");
            return;
        }
        self.subscribed_only = !self.subscribed_only;
        match self.subscribed_only {
            true if self.server_subscribed.is_none() && self.server_folders.is_some() => {
                self.error("the server gave no subscribed list; showing every folder")
            }
            true => self.note("subscribed folders only"),
            false => self.note("every folder"),
        }
    }

    /// Rename a mailbox to `new` (a bare folder name for an imap spec,
    /// or a path for a local maildir).
    pub fn rename_folder(&mut self, spec: &str, new: &str) -> Result<String, String> {
        if new.trim().is_empty() {
            return Err("no new name given".into());
        }
        match remote::parse_spec(spec) {
            Some((account, from)) => {
                let to = new.trim().to_string();
                self.on_account(account, Manage::Rename(from.to_string(), to.clone()))?;
                Ok(format!("renamed to {to}"))
            }
            None => {
                let from = expand_tilde(spec);
                let to = expand_tilde(new);
                std::fs::rename(&from, &to).map_err(|e| format!("{e}"))?;
                Ok(format!("renamed to {}", to.display()))
            }
        }
    }

    /// The shared routing: an imap spec's verb goes to the account,
    /// a local path runs `local`. `make` builds the remote action
    /// from the account and folder.
    pub(crate) fn manage(
        &mut self,
        spec: &str,
        make: impl FnOnce(&str, String) -> Manage,
        local: impl FnOnce(std::path::PathBuf) -> Result<String, String>,
    ) -> Result<String, String> {
        match remote::parse_spec(spec) {
            Some((account, folder)) => {
                let action = make(account, folder.to_string());
                self.on_account(account, action)?;
                Ok(format!("imap:{account}/{folder}"))
            }
            None => local(expand_tilde(spec)),
        }
    }

    /// Send a management action to the open IMAP account, refusing a
    /// spec for a different or absent account.
    pub(crate) fn on_account(&mut self, account: &str, action: Manage) -> Result<(), String> {
        // One connection, one conversation: whatever the tick has in
        // flight is collected first, so the answer waited for is this
        // job's own.
        self.settle();
        // Whatever it does, the folder list is not the one the server
        // last gave: the next browser asks again.
        self.server_folders = None;
        match self.imap_mut() {
            Some(imap) if imap.facts.account.name == account => imap
                .blocking(Job::Manage(action))
                .map(drop)
                .map_err(|e| format!("{e:#}")),
            Some(_) | None => Err("that mailbox is not on the open account".into()),
        }
    }

    /// The mailboxes a folder browser or mailbox completion offers:
    /// the configured ones, and the open account's folders (or the
    /// maildirs beside a local one).
    ///
    /// The server's folders are its last listing, so this never
    /// waits: with none yet a LIST goes off, and
    /// [`Request::FoldersChanged`] says when to ask again.
    pub fn folder_candidates(&mut self) -> Vec<(String, usize)> {
        // Local entries carry their new/ count; imap: specs of other
        // accounts show without one (no connection just for a count).
        let mut dirs: Vec<(String, usize)> = self
            .config
            .mail
            .mailboxes
            .iter()
            .filter(|m| m.starts_with("imap:") || expand_tilde(m).join("cur").is_dir())
            .map(|m| {
                let count = if m.starts_with("imap:") {
                    0
                } else {
                    maildir::new_count(&expand_tilde(m))
                };
                (m.clone(), count)
            })
            .collect();
        match self.imap() {
            Some(imap) => {
                let account = imap.facts.account.name.clone();
                // Subscribed only: what LSUB named, and INBOX, which
                // servers seldom list there but nobody means to hide.
                let shown = |f: &str| match (&self.server_subscribed, self.subscribed_only) {
                    (Some(subscribed), true) => {
                        f.eq_ignore_ascii_case("INBOX") || subscribed.contains(f)
                    }
                    _ => true,
                };
                match &self.server_folders {
                    Some(folders) => dirs.extend(
                        folders
                            .iter()
                            .filter(|(f, _)| shown(f))
                            .map(|(f, unseen)| (format!("imap:{account}/{f}"), *unseen)),
                    ),
                    None => self.refresh_folders(),
                }
            }
            None => dirs.extend(
                maildir::discover(&self.dir)
                    .iter()
                    .map(|p| (p.display().to_string(), maildir::new_count(p))),
            ),
        }
        // One entry per name, the first spelling kept, the counts
        // merged; then mutt's $sort_browser over the lot.
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut unique: Vec<(String, usize)> = Vec::new();
        for (name, count) in dirs {
            match seen.get(&name) {
                Some(&at) => unique[at].1 = unique[at].1.max(count),
                None => {
                    seen.insert(name.clone(), unique.len());
                    unique.push((name, count));
                }
            }
        }
        let mut dirs = unique;
        sort_browser(&mut dirs, self.config.ui.sort_browser.as_deref());
        // Kept for the shape the old sort+dedup had: nothing to merge
        // now, so this is a no-op that keeps the borrow simple.
        dirs.dedup_by(|a, b| {
            if a.0 == b.0 {
                b.1 = b.1.max(a.1);
                true
            } else {
                false
            }
        });
        dirs
    }

    /// Ask the server for its folders again, for a browser that is
    /// opening: it shows the last list at once, and the fresh one
    /// follows with [`Request::FoldersChanged`].
    pub fn refresh_folders(&mut self) {
        if self.imap().is_none() || self.listing {
            return;
        }
        self.listing = true;
        self.send_then(
            Job::Folders,
            false,
            Box::new(|session, done| {
                session.listing = false;
                match done {
                    Ok(Done::Folders(folders, subscribed)) => {
                        session.server_folders = Some(folders);
                        session.server_subscribed =
                            subscribed.map(|names| names.into_iter().collect());
                        session.requests.push_back(Request::FoldersChanged);
                    }
                    Ok(_) => {}
                    Err(err) => session.error(format!("imap: {err:#}")),
                }
            }),
        );
    }

    /// How many unread messages a configured mailbox holds, for a
    /// front end drawing a sidebar.
    ///
    /// A local maildir is counted on the spot. A folder on the server
    /// costs a STATUS, so the number is the last one the connection
    /// gave: `Session::refresh_unseen` asks for a fresh set in the
    /// background, and says so when they land. Other accounts show 0
    /// rather than costing a connection of their own.
    pub fn unseen_count(&self, spec: &str) -> usize {
        match remote::parse_spec(spec) {
            Some(_) => self.unseen.get(spec).copied().unwrap_or(0),
            None => maildir::new_count(&expand_tilde(spec)),
        }
    }

    /// Ask the server for the unread counts of the configured folders
    /// of the open account. They land on a later poll.
    pub(crate) fn refresh_unseen(&mut self) -> bool {
        let Backend::Imap { imap, .. } = &self.backend else {
            return false;
        };
        let account = imap.facts.account.name.clone();
        let wanted: Vec<(String, String)> = self
            .config
            .mail
            .mailboxes
            .iter()
            .filter_map(|spec| match remote::parse_spec(spec) {
                Some((a, folder)) if a == account => Some((spec.clone(), folder.to_string())),
                _ => None,
            })
            .collect();
        if wanted.is_empty() {
            return false;
        }
        let (specs, folders): (Vec<String>, Vec<String>) = wanted.into_iter().unzip();
        self.start(Job::Unseen(folders), Pending::Counts(specs))
    }
}
