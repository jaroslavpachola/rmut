//! mutt's `$` and the way out: $trash, the sync itself and what
//! follows it, and whether the mailbox may be left yet.

use super::*;

impl Session {
    /// Copy every deleted message into the trash mailbox: UID COPY on
    /// the server for IMAP mailboxes, maildir delivery otherwise (the
    /// deleted mark is dropped on the copy). The server's copy comes
    /// back as the job to send, for the purge to wait on; none when
    /// nothing goes to the trash (every deletion a purge-message).
    pub(crate) fn trash_deleted(&mut self, trash: &str) -> Result<Option<Job>> {
        // purge-message bypasses the trash, as in mutt's mx.c.
        let deleted: Vec<PathBuf> = self
            .msgs
            .iter()
            .filter(|m| m.env.file.flags.deleted && !m.purge)
            .map(|m| m.env.file.path.clone())
            .collect();
        match (remote::parse_spec(trash), self.imap_mut()) {
            (Some((account, folder)), Some(imap)) if imap.facts.account.name == account => {
                if deleted.is_empty() {
                    return Ok(None);
                }
                Ok(Some(Job::CopyToFolder {
                    paths: deleted,
                    mailbox: folder.to_string(),
                }))
            }
            (Some(_), _) => anyhow::bail!("trash must be a folder of the open account"),
            (None, Some(_)) => {
                anyhow::bail!("an IMAP mailbox needs an imap:account/folder trash")
            }
            (None, None) => {
                let dir = expand_tilde(trash);
                maildir::create(&dir)?;
                for m in self
                    .msgs
                    .iter()
                    .filter(|m| m.env.file.flags.deleted && !m.purge)
                {
                    let bytes = std::fs::read(&m.env.file.path)?;
                    let mut flags = m.env.file.flags;
                    flags.deleted = false;
                    maildir::deliver(&dir, &bytes, flags)?;
                }
                Ok(None)
            }
        }
    }

    /// `purge` expunges deleted messages; without it they stay marked
    /// and only flag changes are written.
    pub fn sync(&mut self, purge: bool) {
        if self.deny_readonly() {
            return;
        }
        match purge {
            // The pending moves first, then $trash, then the sync.
            true => self.sync_refiled(Vec::new()),
            false => self.sync_trashed(false, Vec::new()),
        }
    }

    /// A purge's first step: the deleted messages that carry a move
    /// (`Msg::refile`) go to their mailboxes, one mailbox at a time,
    /// and the purge that follows takes the originals. A local
    /// mailbox delivers them here; on IMAP the server moves them
    /// (UID MOVE, or UID COPY where it has no MOVE) and this is
    /// called again, with what has left the folder in `gone`, when it
    /// has. A move that fails purges nothing. A message that has gone
    /// to its mailbox is marked as a purge-message is, so $trash does
    /// not file it a second time.
    pub(crate) fn sync_refiled(&mut self, gone: Vec<PathBuf>) {
        while let Some(to) = self
            .msgs
            .iter()
            .filter(|m| m.env.file.flags.deleted)
            .find_map(|m| m.refile.clone())
        {
            let going: Vec<usize> = (0..self.msgs.len())
                .filter(|&i| {
                    let m = &self.msgs[i];
                    m.env.file.flags.deleted && m.refile.as_deref() == Some(to.as_str())
                })
                .collect();
            let folder = match (remote::parse_spec(&to), self.imap()) {
                (Some((account, folder)), Some(imap)) if imap.facts.account.name == account => {
                    Some(folder.to_string())
                }
                (None, None) => None,
                _ => {
                    self.error(format!(
                        "cannot move to {to}: not a mailbox this one moves to; nothing purged"
                    ));
                    return;
                }
            };
            if let Some(mailbox) = folder {
                let paths: Vec<PathBuf> = going
                    .iter()
                    .map(|&i| self.msgs[i].env.file.path.clone())
                    .collect();
                // The marks a move takes along (a rule that marked it
                // read before another filed it): only where they
                // differ from what the cache file's name says the
                // server has, and never the deleted mark, which is
                // the move itself.
                let flags: Vec<(PathBuf, maildir::Flags)> = going
                    .iter()
                    .filter_map(|&i| {
                        let file = &self.msgs[i].env.file;
                        let name = file.path.file_name()?.to_str()?;
                        let mut now = file.flags;
                        now.deleted = false;
                        let mut then = maildir::Flags::from_filename(name);
                        then.deleted = false;
                        (now != then).then(|| (file.path.clone(), now))
                    })
                    .collect();
                // Refused, the connection is gone and start has said
                // so: nothing has moved and nothing is purged.
                self.start(
                    Job::MoveToFolder {
                        paths: paths.clone(),
                        flags,
                        mailbox,
                    },
                    Pending::Refile { paths, gone },
                );
                return;
            }
            let dir = expand_tilde(&to);
            for &i in &going {
                let file = &self.msgs[i].env.file;
                let mut flags = file.flags;
                flags.deleted = false;
                let delivered = std::fs::read(&file.path)
                    .map_err(anyhow::Error::from)
                    .and_then(|bytes| {
                        maildir::create(&dir)?;
                        maildir::deliver(&dir, &bytes, flags)
                    });
                match delivered {
                    Ok(_) => self.refiled(&[i]),
                    Err(err) => {
                        self.error(format!("cannot move to {to}: {err:#}; nothing purged"));
                        return;
                    }
                }
            }
        }
        self.sync_trash(gone);
    }

    /// These messages are in the mailbox their move named: what is
    /// left of them here is a deletion that passes $trash by. The
    /// undo stack goes, as after a sync: a step walked back now would
    /// move them a second time.
    pub(crate) fn refiled(&mut self, indices: &[usize]) {
        for &i in indices {
            let m = &mut self.msgs[i];
            m.refile = None;
            m.purge = true;
        }
        self.undo.clear();
        self.undo_marks = 0;
    }

    /// A purge's second step, $trash: purged messages move there
    /// first, and a failed copy aborts the purge. Purging inside the
    /// trash deletes for real. `gone`: what the moves before it took
    /// out of the folder on the server.
    fn sync_trash(&mut self, mut gone: Vec<PathBuf>) {
        let purge = true;
        if self.deleted_count() > 0
            && let Some(trash) = self.config.mail.trash.clone()
            && trash != self.title
            && expand_tilde(&trash) != self.dir
        {
            match self.trash_deleted(&trash) {
                Err(err) => {
                    self.error(format!("trash failed: {err:#}; nothing purged"));
                    return;
                }
                // The server copies first, and the sync follows when
                // it has (resume, Pending::Trash).
                Ok(Some(copy)) => {
                    let filed = match &copy {
                        Job::CopyToFolder { paths, .. } => paths.clone(),
                        _ => Vec::new(),
                    };
                    self.start(copy, Pending::Trash { purge, filed, gone });
                    return;
                }
                Ok(None) => {}
            }
        }
        // A local mailbox has no server to have taken anything.
        if self.imap().is_none() {
            gone.clear();
        }
        self.sync_trashed(purge, gone);
    }

    /// The sync itself, once whatever $trash wanted is there. `moved`:
    /// messages a UID MOVE took out of the folder on the server, so
    /// not deleted there again (a plain EXPUNGE, where the server has
    /// no UIDPLUS, would take other clients' deletions with it), but
    /// still dropped here as the purge's.
    pub(crate) fn sync_trashed(&mut self, purge: bool, moved: Vec<PathBuf>) {
        if self.imap().is_some() {
            let moved: std::collections::HashSet<PathBuf> = moved.into_iter().collect();
            let mut deletes: Vec<PathBuf> = Vec::new();
            let mut flags: Vec<(PathBuf, maildir::Flags)> = Vec::new();
            for m in &self.msgs {
                if moved.contains(&m.env.file.path) {
                    continue;
                }
                if m.env.file.flags.deleted {
                    if purge {
                        deletes.push(m.env.file.path.clone());
                    }
                } else if m.dirty {
                    flags.push((m.env.file.path.clone(), m.env.file.flags));
                }
            }
            // The server takes it on its own thread; the local half
            // waits for the answer, since nothing may be applied here
            // until the server has it.
            let sent = Sent {
                flags: flags.iter().cloned().collect(),
                deletes: deletes.iter().cloned().chain(moved).collect(),
            };
            // Refused, the connection is gone and start has said so:
            // nothing is applied here that the server does not have.
            self.start(Job::Sync { flags, deletes }, Pending::Sync { purge, sent });
            return;
        }
        self.finish_sync(purge, None);
    }

    /// The half of a sync that needs no server: the mbox write-back,
    /// the maildir renames and removals, and what to say about it.
    ///
    /// `sent`: an IMAP sync applies what the server was sent and no
    /// more. The keys kept working while it was out, and a message
    /// marked or changed meanwhile must stay pending, or the server
    /// never hears of it.
    pub(crate) fn finish_sync(&mut self, purge: bool, sent: Option<&Sent>) {
        if let Backend::Mbox(mbox) = &mut self.backend {
            // The wanted end state per message id; untouched messages
            // keep whatever the file already says.
            let mut state: HashMap<String, Option<(maildir::Flags, bool)>> = HashMap::new();
            for m in &self.msgs {
                let Some(id) = mbox::id_of(&m.env.file.path) else {
                    continue;
                };
                if m.env.file.flags.deleted && purge {
                    state.insert(id, None);
                } else if m.pending() {
                    let is_new = m.env.file.is_new && !m.dirty;
                    state.insert(id, Some((m.env.file.flags, is_new)));
                }
            }
            if let Err(err) = mbox.write_back(&state) {
                // Nothing applied locally: everything stays pending.
                self.error(format!("sync failed: {err:#}"));
                return;
            }
        }
        // Where the cursor ends up, best first: its own message, then
        // the ones after it, then the ones before, as mutt's
        // OP_MAIN_SYNC_FOLDER has it (curs_main.c, "figure out what
        // header the cursor should be on").
        let (before, after) = self.visible.split_at(self.sel.min(self.visible.len()));
        let cursor: Vec<PathBuf> = after
            .iter()
            .chain(before.iter().rev())
            .map(|&i| self.msgs[i].env.file.path.clone())
            .collect();
        // Writing flags renames the file, so the paths above go stale.
        let mut renamed: HashMap<PathBuf, PathBuf> = HashMap::new();
        let mut removed = 0usize;
        let mut saved = 0usize;
        let mut errors: Vec<String> = Vec::new();
        // mutt's $maildir_trash: a purge writes the T flag and keeps
        // the message, still marked, instead of unlinking it. Only a
        // real maildir: the server purges IMAP, the mirror mbox.
        let trash = self.config.mail.maildir_trash && !self.is_mirror();
        self.msgs.retain_mut(|m| {
            let path = &m.env.file.path;
            if let Some(sent) = sent {
                if sent.deletes.contains(path) {
                    // Expunged on the server, even if undeleted since.
                    match maildir::remove(&m.env.file) {
                        Ok(()) => {
                            removed += 1;
                            return false;
                        }
                        Err(err) => {
                            errors.push(err.to_string());
                            return true;
                        }
                    }
                }
                if m.env.file.flags.deleted {
                    return true; // marked meanwhile: the next purge
                }
                if m.dirty && sent.flags.get(path) != Some(&m.env.file.flags) {
                    return true; // changed meanwhile: the next sync
                }
            }
            if m.env.file.flags.deleted {
                if !purge {
                    return true; // stays marked for a later purge
                }
                if trash {
                    if m.dirty {
                        match maildir::store_flags(&m.env.file) {
                            Ok(path) => {
                                let was = mem::replace(&mut m.env.file.path, path);
                                renamed.insert(was, m.env.file.path.clone());
                                m.env.file.is_new = false;
                                m.dirty = false;
                                saved += 1;
                            }
                            Err(err) => errors.push(err.to_string()),
                        }
                    }
                    return true;
                }
                match maildir::remove(&m.env.file) {
                    Ok(()) => {
                        removed += 1;
                        false
                    }
                    Err(err) => {
                        errors.push(err.to_string());
                        true
                    }
                }
            } else {
                if m.dirty {
                    match maildir::store_flags(&m.env.file) {
                        Ok(path) => {
                            let was = mem::replace(&mut m.env.file.path, path);
                            renamed.insert(was, m.env.file.path.clone());
                            m.env.file.is_new = false;
                            m.dirty = false;
                            saved += 1;
                        }
                        Err(err) => errors.push(err.to_string()),
                    }
                }
                true
            }
        });
        self.dir_mtimes = dir_mtimes(&self.dir);
        // The marks are on disk now, and the paths the stack keyed on
        // have been renamed away: there is nothing left to walk back.
        self.undo.clear();
        self.undo_marks = 0;
        // A folded thread is keyed on its root's path too.
        for (was, now) in &renamed {
            if self.collapsed.remove(was) {
                self.collapsed.insert(now.clone());
            }
        }
        self.resort(None);
        let on_screen: HashMap<&Path, usize> = self
            .visible
            .iter()
            .enumerate()
            .map(|(pos, &i)| (self.msgs[i].env.file.path.as_path(), pos))
            .collect();
        let landed = cursor.iter().find_map(|path| {
            let path = renamed.get(path).unwrap_or(path);
            on_screen.get(path.as_path()).copied()
        });
        if let Some(pos) = landed {
            self.sel = pos;
        }
        match errors.is_empty() {
            true => self.notify(Notice::Synced {
                deleted: removed,
                updated: saved,
            }),
            false => self.note(format!("sync errors: {}", errors.join("; "))),
        }
    }

    /// Leave for `spec`, the one way both front ends change mailbox:
    /// unread mail that arrived ages to old ($mark_old), message-hook
    /// settings stay with the message they were for rather than
    /// passing into the next mailbox's config, the flag changes are
    /// written, and the next mailbox opens. Refused, before anything
    /// changes, while another is still on its way in or while deleted
    /// messages wait for a sync.
    pub fn leave_for(&mut self, spec: &str, read_only: bool) {
        if self.holding() {
            self.error("still opening the last one (Ctrl+G gives up on it)");
            return;
        }
        if self.deleted_count() > 0 {
            self.error("deleted messages pending; sync with $ or undelete first");
            return;
        }
        self.mark_old_unread();
        self.clear_message_hooks();
        if self.ready_to_leave() {
            self.switch_to(spec, read_only);
        }
    }

    /// Leaving the mailbox (c, sidebar open, folder browser): flag
    /// changes are written silently like q; only pending deletions
    /// block the switch. True when it is safe to go.
    pub fn ready_to_leave(&mut self) -> bool {
        if self.deleted_count() > 0 {
            self.error("deleted messages pending; sync with $ or undelete first");
            return false;
        }
        if self.pending_count() > 0 {
            // Asked twice (the change-mailbox prompt, then the switch),
            // one sync is enough.
            if !self.sync_queued() {
                self.sync(false);
            }
            // On IMAP the sync is on its way, and the screen does not
            // wait for it: a switch on this connection queues behind
            // it, and a mailbox opened any other way waits for it
            // before taking over (become_). Either way, a failed sync
            // keeps this mailbox open.
            if self.sync_queued() {
                return true;
            }
            if self.pending_count() > 0 {
                return false; // sync failed; its status says why
            }
        }
        true
    }

    /// Whether a sync is out or waiting its turn on the connection.
    pub(crate) fn sync_queued(&self) -> bool {
        matches!(
            self.net.pending,
            Some(Pending::Sync { .. } | Pending::Trash { .. } | Pending::Refile { .. })
        ) || self.net.deferred.iter().any(|d| {
            matches!(
                d,
                Deferred::Job(
                    _,
                    Pending::Sync { .. } | Pending::Trash { .. } | Pending::Refile { .. }
                )
            )
        })
    }
}
