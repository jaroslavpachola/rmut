//! New mail and the connection: rescans, the poll tick, the IMAP job
//! plumbing (one job in flight, the rest deferred), other mailboxes'
//! counts and the backfill of a huge folder.

use super::*;

impl Session {
    /// Re-read the maildir, keeping unsynced flag changes and deletion
    /// marks for messages that are still there.
    pub fn rescan(&mut self) {
        let Ok(files) = maildir::scan(&self.dir) else {
            return;
        };
        let keep = self.selected_path();
        let mut old: std::collections::HashMap<PathBuf, Msg> = self
            .msgs
            .drain(..)
            .map(|m| (m.env.file.path.clone(), m))
            .collect();
        let mut arrived = 0usize;
        let mut arrivals: Vec<PathBuf> = Vec::new();
        for file in files {
            match old.remove(&file.path) {
                Some(prev) if prev.pending() => self.msgs.push(prev),
                Some(mut prev) => {
                    // Take fresh on-disk flags, keep the parsed envelope.
                    prev.env.file = file;
                    self.msgs.push(prev);
                }
                None => {
                    if let Ok(env) = message::envelope(file) {
                        if env.file.is_new {
                            arrived += 1;
                            arrivals.push(env.file.path.clone());
                        }
                        self.msgs.push(Msg {
                            env,
                            dirty: false,
                            purge: false,
                            refile: None,
                        });
                    }
                }
            }
        }
        self.dir_mtimes = dir_mtimes(&self.dir);
        self.resort(keep.clone());
        // mutt's $uncollapse_new: a folded thread that just grew
        // unfolds, so the arrival is on screen and not a count.
        if self.sort == SortKey::Threads
            && self.config.index.uncollapse_new()
            && !self.collapsed.is_empty()
        {
            let mut unfolded = false;
            for path in &arrivals {
                if let Some(mi) = self.msgs.iter().position(|m| &m.env.file.path == path) {
                    let root = self.root_of(mi);
                    unfolded |= self.collapsed.remove(&self.msgs[root].env.file.path);
                }
            }
            if unfolded {
                self.rebuild_visible(keep);
            }
        }
        if arrived > 0 {
            self.arrivals = arrivals
                .iter()
                .filter_map(|path| self.msgs.iter().find(|m| &m.env.file.path == path))
                .map(|m| Arrival {
                    path: m.env.file.path.clone(),
                    msg_id: m.env.msg_id.clone(),
                })
                .collect();
            let title = self.title.clone();
            self.notify(Notice::NewMail(format!("new mail in {title} (+{arrived})")));
            self.run_new_mail_command(&title, arrived);
        }
    }

    /// neomutt's new_mail_command: fire-and-forget shell hook on
    /// arrivals; %f = the mailbox, %n = how many.
    pub(crate) fn run_new_mail_command(&self, mailbox: &str, count: usize) {
        let Some(cmd) = &self.config.mail.new_mail_command else {
            return;
        };
        let cmd = cmd
            .replace("%f", &rmut_core::shell_quote(mailbox))
            .replace("%n", &count.to_string());
        let _ = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    /// Look for new mail: the server first, then the mbox file, the
    /// other configured mailboxes, and this one's own maildir.
    ///
    /// The server's part goes off to the connection's thread and the
    /// rest follows when it answers, so a poll tick never stops the
    /// screen. Everything local happens straight away.
    pub fn check_new_mail(&mut self) {
        // The tick never waits for the connection: whatever is in
        // flight is a user's, and the next tick is soon enough.
        if self.net.pending.is_some() {
            return;
        }
        let backfilling = matches!(
            &self.backend,
            Backend::Imap { backfill: Some(b), .. } if !b.done()
        );
        // While the backfill streams headers in, skip the server
        // check, since a full reconcile would refetch its tail
        // synchronously; the rescan below integrates the files.
        if !backfilling && self.start(Job::CheckNew, Pending::CheckNew) {
            return;
        }
        self.check_local_mail();
    }

    /// The half that needs no server: the mbox mirror, the other
    /// mailboxes' counts, and this mailbox's own rescan.
    pub(crate) fn check_local_mail(&mut self) {
        self.maybe_backfill();
        if let Backend::Mbox(mbox) = &mut self.backend {
            // Re-mirror when the file changed; same rescan pickup.
            if let Err(err) = mbox.refresh() {
                self.error(format!("mbox: {err:#}"));
            }
        }
        self.check_other_mailboxes();
        // The counts moved: whatever shows them wants redrawing.
        self.requests.push_back(Request::MailboxesChanged);
        // mutt's $check_new: off, a local maildir is not rescanned
        // while open; what the server says still lands (IMAP is
        // unaffected, as in mutt).
        let check_new = self.config.mail.check_new() || self.imap().is_some();
        if check_new && dir_mtimes(&self.dir) != self.dir_mtimes {
            self.rescan();
        }
        // The server's own counts follow when it gets round to them,
        // unless a user operation is waiting its turn: that goes first.
        if self.net.deferred.is_empty() {
            self.refresh_unseen();
        }
    }

    /// Collect whatever the connection has finished, and carry on the
    /// operation that was waiting for it. A front end calls this every
    /// time round its loop; it costs nothing when nothing is running.
    pub fn poll_network(&mut self) {
        self.poll_opening();
        // A mailbox waiting for this one's last jobs takes over once
        // they are done (or given up with Ctrl+G).
        self.arrive();
        if let Some(line) = self.imap_mut().and_then(Imap::take_progress) {
            // After an abort the line is stale news, and picking it
            // up would take the abort's own note off the screen.
            if !self.net.aborted {
                self.note_progress(line);
            }
        }
        let Some(done) = self.imap_mut().and_then(Imap::collect) else {
            return;
        };
        // The progress line has served its purpose; whatever the
        // operation has to say goes in its place.
        if mem::take(&mut self.net.progress_noted) {
            self.clear_notice();
        }
        if let Some(pending) = self.net.pending.take() {
            self.resume(pending, done);
        }
        // The connection is free: what stood aside for the tick gets
        // it now, in the order it asked.
        while self.net.pending.is_none()
            && let Some(next) = self.net.deferred.pop_front()
        {
            match next {
                Deferred::Again(again) => self.run_again(again),
                Deferred::Job(job, pending) => {
                    self.start(job, pending);
                }
            }
        }
    }

    /// The background open, carried on: its progress on the message
    /// line, and the new session in place once it is ready.
    pub(crate) fn poll_opening(&mut self) {
        let Some(opening) = &self.net.opening else {
            return;
        };
        let line = opening
            .progress
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let answer = match opening.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => {
                if let Some(line) = line {
                    self.note_progress(line);
                }
                return;
            }
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("the connection is gone")),
        };
        let Some(opening) = self.net.opening.take() else {
            return;
        };
        if mem::take(&mut self.net.progress_noted) {
            self.clear_notice();
        }
        match answer {
            Ok((next, warnings)) => self.become_(next, warnings, opening.read_only),
            Err(err) => self.error(format!("cannot open {}: {err:#}", opening.spec)),
        }
    }

    /// What the connection is doing, for a front end that says so.
    pub fn busy(&self) -> Option<&'static str> {
        if self.net.sending.is_some() {
            return Some("sending");
        }
        if self.net.opening.is_some() {
            return Some("opening the folder");
        }
        self.imap().and_then(Imap::busy)
    }

    /// The progress line on the message line, without its abort hint,
    /// while nothing said since has covered it: a window shows it
    /// beside its own busy mark and Cancel button rather than as a
    /// note.
    pub fn progress(&self) -> Option<&str> {
        (self.net.progress_noted && !self.net.spoken).then_some(self.net.progress_line.as_str())
    }

    /// Whether Ctrl+G has anything to give up on: the connection at
    /// work, or the triage command out.
    pub fn abortable(&self) -> bool {
        self.busy().is_some() || self.triage_running()
    }

    /// mutt's Ctrl+G: give up on the connection's work when there is
    /// any, else on a triage command still out.
    pub fn abort(&mut self) {
        // A send already done is collected first, so the key goes to
        // what is still going on rather than to it.
        self.poll_sending();
        match self.busy() {
            Some(_) => self.abort_network(),
            None => self.abort_triage(),
        }
    }

    /// mutt's Ctrl+G: give up on whatever the connection is doing.
    /// The operation waiting for it says it was aborted; the next one
    /// gets a fresh connection.
    pub fn abort_network(&mut self) {
        let Some(what) = self.busy() else {
            return;
        };
        if let Some(sending) = &self.net.sending {
            // The answer comes back as a failure, and the draft with it.
            sending.cutoff.cut();
            self.note(format!("aborted: {what}"));
            self.net.progress_noted = false;
            return;
        }
        if let Some(opening) = self.net.opening.take() {
            // Whatever the open was waiting for fails at once, and
            // the thread ends with nobody to hand anything to; this
            // session never moved.
            opening.cutoff.cut();
            self.note(format!("aborted: {what}"));
            self.net.progress_noted = false;
            return;
        }
        if let Backend::Imap { imap, .. } = &self.backend {
            imap.abort();
        }
        self.note(format!("aborted: {what}"));
        // Giving up covers what was queued behind it too, but for
        // the copies kept in the background.
        self.net.deferred.retain(Deferred::outlives_abort);
        self.listing = false;
        // This note replaces the progress line rather than following
        // it, so it must not be swept away when the answer lands.
        self.net.progress_noted = false;
        self.net.aborted = true;
    }

    /// Send a job off with the operation waiting for it. False when
    /// there is no connection to send it to, and the caller carries
    /// on by itself.
    ///
    /// With a job already in flight this one waits its turn, since
    /// the answers come back in order and each belongs to its own.
    pub(crate) fn start(&mut self, job: Job, pending: Pending) -> bool {
        if self.imap().is_none() {
            return false;
        }
        if self.net.pending.is_some() {
            self.net.deferred.push_back(Deferred::Job(job, pending));
            return true;
        }
        let Backend::Imap { imap, .. } = &mut self.backend else {
            return false;
        };
        let what = job.what();
        match imap.start(job) {
            Ok(()) => {
                // Say what is happening before the connection has
                // anything of its own to report, so a slow server
                // never looks like a hung one.
                self.note_progress(format!("{what}..."));
                self.net.pending = Some(pending);
                true
            }
            // The operation waiting hears it: a continuation gets the
            // error as its answer, anything else has it said here.
            Err(err) => {
                match pending {
                    Pending::Then { then, .. } => then(self, Err(err)),
                    _ => self.error(format!("imap: {err:#}")),
                }
                false
            }
        }
    }

    /// A progress line on the message line, unless something the
    /// user has not read yet is there: a progress line only ever
    /// replaces another, or nothing.
    /// `line` says what is going on; the abort hint is added here.
    pub(crate) fn note_progress(&mut self, line: String) {
        if self.net.progress_noted || !self.net.spoken {
            self.note(format!("{line} (Ctrl+G aborts)"));
            self.net.progress_line = line;
            self.net.spoken = false;
            self.net.progress_noted = true;
        }
    }

    /// Send a job whose answer goes to `then`, which also hears it
    /// when there is no connection to send it to. `hold`: the user is
    /// waiting on it (see [`Session::holding`]).
    pub(crate) fn send_then(&mut self, job: Job, hold: bool, then: Then) {
        if self.imap().is_none() {
            then(self, Err(anyhow::anyhow!("not connected")));
            return;
        }
        // start() only refuses when the channel is gone, and then
        // hands `then` the error.
        self.start(job, Pending::Then { hold, then });
    }

    /// Wait for whatever is in flight and carry it on, so the next
    /// job starts with the connection to itself.
    pub(crate) fn settle(&mut self) {
        while let Some(pending) = self.net.pending.take() {
            let Backend::Imap { imap, .. } = &mut self.backend else {
                break;
            };
            let done = imap.wait();
            if mem::take(&mut self.net.progress_noted) {
                self.clear_notice();
            }
            self.resume(pending, done);
        }
    }

    pub(crate) fn resume(&mut self, pending: Pending, done: Result<Done>) {
        if mem::take(&mut self.net.aborted) && done.is_err() {
            // The error is the abort the user asked for; the note
            // about it is already on the message line.
            return;
        }
        match pending {
            Pending::CheckNew => {
                if let Err(err) = done {
                    self.error(format!("imap: {err:#}"));
                }
                self.check_local_mail();
            }
            Pending::Sync { purge, sent } => match done {
                // Nothing applied locally: everything stays pending,
                // and a switch queued behind it is off: leaving would
                // drop the changes the server never took.
                Err(err) => {
                    self.error(format!("sync failed: {err:#}"));
                    self.net.deferred.retain(|d| !d.holds());
                }
                Ok(_) => self.finish_sync(purge, Some(&sent)),
            },
            Pending::Refile { paths, mut gone } => match done {
                Err(err) => {
                    self.error(format!("move failed: {err:#}; nothing purged"));
                    // A switch queued behind it is off, as after a
                    // failed sync: the moves are still pending here.
                    self.net.deferred.retain(|d| !d.holds());
                }
                Ok(done) => {
                    let there: Vec<usize> = (0..self.msgs.len())
                        .filter(|&i| paths.contains(&self.msgs[i].env.file.path))
                        .collect();
                    self.refiled(&there);
                    // Moved, they are out of the folder; copied, the
                    // purge deletes them as it deletes the rest.
                    if matches!(done, Done::Moved(true)) {
                        gone.extend(paths);
                    }
                    self.sync_refiled(gone);
                }
            },
            Pending::Trash {
                purge,
                filed,
                mut gone,
            } => match done {
                Err(err) => {
                    self.error(format!("trash failed: {err:#}; nothing purged"));
                    // A switch queued behind it is off too, as after a
                    // failed sync: the deletions are still here.
                    self.net.deferred.retain(|d| !d.holds());
                }
                // Moved, they are gone from the server: the purge
                // asks for the rest alone, and drops the local copies.
                Ok(Done::Moved(true)) => {
                    gone.extend(filed);
                    self.sync_trashed(purge, gone)
                }
                Ok(_) => self.sync_trashed(purge, gone),
            },
            Pending::Counts(specs) => {
                if let Ok(Done::Counts(counts)) = done {
                    for (spec, count) in specs.into_iter().zip(counts) {
                        self.unseen.insert(spec, count);
                    }
                    self.requests.push_back(Request::MailboxesChanged);
                }
            }
            Pending::Again(again, paths) => match done {
                Err(err) => self.error(format!("cannot fetch message: {err:#}")),
                Ok(_) => {
                    self.count_body_lines(&paths);
                    self.run_again(again)
                }
            },
            Pending::Then { then, .. } => then(self, done),
        }
    }

    /// The operation whose bodies have arrived, run again. Nothing is
    /// partial now, so it goes straight through.
    pub(crate) fn run_again(&mut self, again: Again) {
        match again {
            Again::View => self.open_message(),
            Again::Copy {
                input,
                op,
                tagged,
                form,
            } => self.copy_message(&input, op, tagged, form),
            Again::Pipe { command, tagged } => self.pipe_message(&command, tagged),
            Again::Print { tagged } => self.print_current(tagged),
            Again::Bounce { to, tagged } => self.bounce_current(&to, tagged),
            Again::ExtractKeys { tagged } => self.extract_keys(tagged),
            Again::Triage => self.triage(),
            Again::RunRules => self.run_rules(),
            Again::Function(function) => match self.run_function(function, false, 0) {
                Outcome::Done => {}
                Outcome::Ask(ask) => self.requests.push_back(Request::Ask(ask)),
                Outcome::Front(op) => self.requests.push_back(Request::Front(op)),
            },
            Again::Compose { kind, base, part } => {
                if let Some(ask) = self.continue_setup_with(kind, Some(*base), part, None) {
                    self.requests.push_back(Request::Ask(ask));
                }
            }
        }
    }

    /// The bodies these messages need, here before the operation runs.
    ///
    /// A cached IMAP message starts as headers only, so anything that
    /// reads one has to ask the server first. True when everything is
    /// on disk and the caller can carry on; false when the fetch went
    /// off, and the operation will be run again when it lands.
    pub(crate) fn have_bodies(&mut self, paths: &[PathBuf], again: Again) -> bool {
        if self.imap().is_none() {
            return true;
        }
        let missing: Vec<PathBuf> = paths
            .iter()
            .filter(|path| remote::is_partial(path))
            .cloned()
            .collect();
        if missing.is_empty() {
            return true;
        }
        // The poll tick has the connection: wait for it in
        // poll_network rather than here, so the front end keeps
        // drawing and reading keys meanwhile.
        if self.net.pending.is_some() {
            self.net.deferred.push_back(Deferred::Again(again));
            return false;
        }
        // Started, the operation runs again when the bodies land;
        // refused (the connection is gone, and start said so), it
        // does not run at all, rather than on the headers alone.
        self.start(
            Job::FetchBodies(missing.clone()),
            Pending::Again(again, missing),
        );
        false
    }

    /// The selected message's body, here before `function` reads it.
    /// False when the fetch went off, and `function` runs again when
    /// it lands.
    pub(crate) fn selected_body_here(&mut self, function: Function) -> bool {
        match self.selected_path() {
            Some(path) => self.have_bodies(&[path], Again::Function(function)),
            None => true,
        }
    }

    /// The paths an operation is about, for the fetch that comes
    /// before it.
    pub(crate) fn target_paths(&self, tagged: bool) -> Vec<PathBuf> {
        self.op_targets(tagged)
            .into_iter()
            .map(|i| self.msgs[i].env.file.path.clone())
            .collect()
    }

    /// Whether the open IMAP folder's IDLE watcher has seen a change
    /// since it was last asked.
    pub fn idle_kick(&self) -> bool {
        matches!(&self.backend, Backend::Imap { idle: Some(w), .. } if w.take_changed())
    }

    /// Watch the other configured local mailboxes for growth in their
    /// new/ (mutt's `mailboxes`); the first poll only sets a baseline.
    pub(crate) fn check_other_mailboxes(&mut self) {
        let mut grew: Vec<String> = Vec::new();
        for spec in self.config.mail.mailboxes.clone() {
            if spec.starts_with("imap:") || spec == self.title {
                continue; // other accounts are not worth a connection
            }
            let dir = expand_tilde(&spec);
            if dir == self.dir || !dir.join("new").is_dir() {
                continue;
            }
            let count = maildir::new_count(&dir);
            let prev = self.mailbox_new.insert(spec.clone(), count);
            if let Some(p) = prev.filter(|&p| count > p) {
                self.run_new_mail_command(&spec, count - p);
                grew.push(spec);
            } else if !self.config.mail.mail_check_recent() {
                // mutt's $mail_check_recent unset: a mailbox holding
                // new mail is announced whether or not it grew, once,
                // until it has been emptied.
                if count == 0 {
                    self.mailbox_announced.remove(&spec);
                } else if self.mailbox_announced.insert(spec.clone()) {
                    grew.push(spec);
                }
            }
        }
        // The open mailbox's own announcement (from the rescan) wins.
        if !grew.is_empty() && self.notice().is_none() {
            // About other mailboxes: nothing here to mark read.
            self.arrivals.clear();
            self.notify(Notice::NewMail(format!("new mail in {}", grew.join(", "))));
        }
    }

    /// Spawn (or finish) the background mirror for a huge folder's
    /// leftover headers; the poll rescan integrates them as they land.
    pub fn maybe_backfill(&mut self) {
        let Backend::Imap { imap, backfill, .. } = &mut self.backend else {
            return;
        };
        if backfill.as_ref().is_some_and(|b| !b.done()) {
            return;
        }
        *backfill = None;
        if imap.facts.pending_backfill.is_empty() {
            return;
        }
        let uids = imap.take_backfill();
        let facts = imap.facts.clone();
        let Ok(password) = account_password(&facts.account) else {
            return;
        };
        let count = uids.len();
        *backfill = Some(remote::backfill(
            &facts.account,
            &facts.mailbox,
            &password,
            facts.cache,
            uids,
        ));
        self.note(format!(
            "loading {count} older message(s) in the background"
        ));
    }

    /// mutt's error-history: what has gone wrong lately, oldest
    /// first. Empty when $error_history is 0.
    pub fn error_history(&self) -> Vec<String> {
        self.error_history.iter().cloned().collect()
    }

    /// mutt's next-unread-mailbox: the next configured mailbox after
    /// the open one that holds new mail (a local new/ with files, an
    /// IMAP folder with an unseen count), wrapping round. None when
    /// no mailbox has any, which mutt reports as an error.
    pub fn next_unread_mailbox(&self) -> Option<String> {
        let boxes = &self.config.mail.mailboxes;
        let start = boxes
            .iter()
            .position(|spec| *spec == self.title || expand_tilde(spec) == self.dir)
            .map(|i| i + 1)
            .unwrap_or(0);
        (0..boxes.len())
            .map(|k| &boxes[(start + k) % boxes.len()])
            .filter(|spec| **spec != self.title && expand_tilde(spec) != self.dir)
            .find(|spec| {
                if spec.starts_with("imap:") {
                    self.unseen.get(*spec).copied().unwrap_or(0) > 0
                } else {
                    maildir::new_count(&expand_tilde(spec)) > 0
                }
            })
            .cloned()
    }
}
