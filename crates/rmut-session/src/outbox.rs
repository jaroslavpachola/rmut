//! Mail on its way out: $undo_send's held messages, delivery, the
//! Fcc copy, and the last checks (a forgotten attachment, the
//! encryption) before a message leaves.

use super::*;
use std::fmt::Write as _;

impl Session {
    /// Anything due in the outbox goes out; whatever still waits owns
    /// the status line, counting down.
    pub fn tick_outbox(&mut self) {
        // The triage command answers whenever it is done, outbox or no.
        self.poll_triage();
        // A mailbox on its way in: the mail goes out from it, a
        // moment later, rather than from under the switch.
        if self.holding() {
            return;
        }
        while self.outbox.front().is_some_and(|h| h.due <= Instant::now()) {
            let Some(held) = self.outbox.pop_front() else {
                break;
            };
            if let Err(err) = self.deliver(held) {
                self.error(format!("{err:#}"));
            }
        }
        if let Some(next) = self.outbox.front()
            && !self.notice().is_some_and(|n| n.is_error())
        {
            let left = next.due.saturating_duration_since(Instant::now()).as_secs() + 1;
            self.note(format!("sending {} in {left}s (z cancels)", next.label));
        }
    }

    /// Everything still owed on the way out. The messages held for
    /// $undo_send go (they were confirmed; only `z` takes one back),
    /// then whatever the server has yet to hear: see
    /// [`Session::wind_down`]. Trouble comes back as lines for the
    /// front end to print once the terminal is its own again, since
    /// nobody would see a message line by then.
    pub fn flush_on_exit(&mut self) -> Vec<String> {
        let mut trouble = Vec::new();
        while let Some(held) = self.outbox.pop_front() {
            let label = held.label.clone();
            if let Err(err) = self.deliver(held) {
                trouble.push(format!("{label}: {err:#}"));
            }
        }
        self.wind_down();
        if let Some(err) = self.take_error() {
            trouble.push(err);
        }
        trouble
    }

    /// The error on the message line, taken off it.
    pub(crate) fn take_error(&mut self) -> Option<String> {
        let err = self.notice().filter(|n| n.is_error()).map(|n| n.text())?;
        self.clear_notice();
        Some(err)
    }

    /// Before this session goes, on quit or with another mailbox
    /// taking its place: what is in flight is waited for, and the jobs
    /// queued behind it go out too (a sync `q` asked for behind a
    /// new-mail check, the copies kept in the background), which were
    /// dropped with the session. A read, a switch or a poll queued for
    /// a screen that is going away is not. The screen waits; the
    /// session is leaving anyway, and each wait has the network
    /// timeout.
    pub fn wind_down(&mut self) {
        loop {
            self.settle();
            let Some(next) = self.deferred.pop_front() else {
                break;
            };
            if let Deferred::Job(job, pending) = next
                && matches!(
                    pending,
                    Pending::Sync { .. }
                        | Pending::Trash { .. }
                        | Pending::Then { hold: false, .. }
                )
            {
                self.start(job, pending);
            }
        }
    }

    /// Hold a sent message for its $undo_send window. It goes out on
    /// the next tick after it falls due, or when the session is
    /// flushed on the way out.
    pub fn hold_send(&mut self, held: Held) {
        self.outbox.push_back(held);
    }

    /// Take the newest held message back, draft and all. False when
    /// nothing was waiting.
    pub fn cancel_send(&mut self) -> bool {
        let Some(held) = self.outbox.pop_back() else {
            return false;
        };
        self.note(format!("send cancelled: {}", held.label));
        self.hand_back(held.state);
        true
    }

    /// Transmit a held message and keep the Fcc copy. A send that
    /// fails hands the draft back, for the front end to put on screen
    /// again, and comes back as the error, for the caller to say.
    pub fn deliver(&mut self, held: Held) -> anyhow::Result<()> {
        // Nothing here waits on the connection: the server's Fcc copy
        // queues behind whatever is in flight (fcc_to_server).
        let Held {
            state: compose_state,
            text: final_text,
            fcc_text,
            fcc: chosen,
            ..
        } = held;
        let envelope = self
            .config
            .mail
            .envelope(&compose::from_address(&final_text).unwrap_or_default());
        let send_result = match self.smtp_account() {
            Some(account) => send_via_smtp(&account, &final_text, &envelope),
            None => run_sendmail(
                final_text.as_bytes(),
                self.config.mail.sendmail.as_deref(),
                None,
                &envelope,
            ),
        };
        // What the sent copy holds, which $fcc_attach and $fcc_clear
        // may have made different from what went out.
        let replied = compose::in_reply_to(&final_text);
        let copy = fcc_text.unwrap_or(final_text);
        match send_result {
            Ok(()) => {
                self.mark_replied(&replied);
                let mut note = String::from("message sent");
                // Where the server's copy goes (None: the account's
                // Sent), kept in the background.
                let mut fcc_to_server: Option<(Vec<u8>, Option<String>)> = None;
                // An Fcc that could not be kept, said as the error it is.
                let mut fcc_failed: Option<String> = None;
                let seen = maildir::Flags {
                    seen: true,
                    ..Default::default()
                };
                let skip_copy = chosen.as_deref() == Some("")
                    || (chosen.is_none() && self.config.mail.copy == Some(false));
                if skip_copy {
                    // Nothing kept, on request.
                } else if let Some(fcc) = chosen
                    .as_deref()
                    .filter(|f| Some(*f) != Some(self.default_fcc(None).as_str()))
                {
                    // An explicit Fcc: another folder of this account on
                    // the server, or a local maildir path.
                    match remote::parse_spec(fcc) {
                        Some((account, folder)) => match self.imap() {
                            Some(imap) if imap.facts.account.name == account => {
                                fcc_to_server = Some((copy.into_bytes(), Some(folder.to_string())));
                            }
                            _ => {
                                fcc_failed = Some(format!(
                                    "Fcc to {fcc} failed: only the open account's folders take a copy"
                                ));
                            }
                        },
                        None => {
                            let dir = expand_tilde(fcc);
                            let kept = match dir.join("cur").is_dir() {
                                true => maildir::deliver(&dir, copy.as_bytes(), seen).map(|_| ()),
                                false => Err(anyhow::anyhow!("{} is not a maildir", dir.display())),
                            };
                            match kept {
                                Ok(()) => {
                                    let _ = write!(note, ", copy in {fcc}");
                                }
                                Err(err) => {
                                    fcc_failed = Some(format!("Fcc to {fcc} failed: {err:#}"))
                                }
                            }
                        }
                    }
                } else {
                    match self.imap_mut() {
                        // Fcc goes to the account's Sent folder on the
                        // server, in the background: the send is done,
                        // and says so now.
                        Some(_) => fcc_to_server = Some((copy.into_bytes(), None)),
                        None => {
                            let sent_dir = self
                                .config
                                .mail
                                .sent
                                .as_deref()
                                .map(expand_tilde)
                                .filter(|p| p.join("cur").is_dir())
                                .or_else(|| {
                                    maildir::find_special(&self.dir, &["sent", "sent-mail"])
                                });
                            match sent_dir {
                                Some(sent) => {
                                    match maildir::deliver(&sent, copy.as_bytes(), seen) {
                                        Ok(_) => note += ", copy in Sent",
                                        Err(err) => {
                                            fcc_failed =
                                                Some(format!("Fcc to Sent failed: {err:#}"));
                                        }
                                    }
                                }
                                None => note += " (no Sent maildir, no copy kept)",
                            }
                        }
                    }
                }
                // mutt's toggle-unlink: files marked to go, go.
                if let Ok(full) = draft_full(&compose_state) {
                    for a in compose::extract_attachments(&full).1 {
                        if a.unlink {
                            let _ = std::fs::remove_file(&a.path);
                        }
                    }
                }
                let _ = std::fs::remove_file(&compose_state.path);
                if let Some(src) = &compose_state.recall_source {
                    let _ = std::fs::remove_file(src);
                }
                match (fcc_to_server, fcc_failed) {
                    (Some((body, folder)), _) => self.fcc_to_server(note, body, folder),
                    (None, Some(failed)) => self.error(format!("{note}, {failed}")),
                    (None, None) => self.note(note),
                }
                Ok(())
            }
            Err(err) => {
                self.hand_back(compose_state);
                Err(err.context("send failed"))
            }
        }
    }

    /// mutt's replied mark: the messages a sent reply answered, found
    /// by Message-ID in the open mailbox, get the Answered flag, and
    /// the next sync writes it. Found by id rather than remembered
    /// from compose, so a recalled draft and a reply sent after a
    /// change of mailbox mark whatever of it is open, and nothing
    /// otherwise.
    pub(crate) fn mark_replied(&mut self, ids: &[String]) {
        if self.read_only || ids.is_empty() {
            return;
        }
        for m in &mut self.msgs {
            if !m.env.file.flags.answered
                && m.env.msg_id.as_ref().is_some_and(|id| ids.contains(id))
            {
                m.env.file.flags.answered = true;
                m.dirty = true;
            }
        }
    }

    /// The Fcc of a sent message, into a folder of the account on the
    /// server: `folder`, or its Sent when None. The send has happened;
    /// `sent` is what to say about it, and the copy's fate follows it
    /// onto the message line.
    pub(crate) fn fcc_to_server(&mut self, sent: String, body: Vec<u8>, folder: Option<String>) {
        self.send_then(
            Job::Append {
                mailbox: folder,
                flags: maildir::Flags {
                    seen: true,
                    ..Default::default()
                },
                body,
            },
            false,
            Box::new(move |session, done| match done {
                Ok(Done::Folder(folder)) => session.note(format!("{sent}, copy in {folder}")),
                Ok(_) => session.note(format!("{sent}, copy in Sent")),
                Err(err) => session.error(format!("{sent}, Fcc to Sent failed: {err:#}")),
            }),
        );
    }

    /// neomutt's attachment reminder: does the body mention one when
    /// nothing is attached? Quoted lines and anything below a `-- `
    /// signature do not count, so a reply to "see attached" and a
    /// signature naming one are not false alarms.
    pub fn attachment_forgotten(&self, raw: &str, compose: &Compose) -> bool {
        if self.config.mail.abort_noattach.unwrap_or(Quad::No) == Quad::No {
            return false;
        }
        if compose.attach.is_some() || !compose::extract_attachments(raw).1.is_empty() {
            return false;
        }
        let body = raw.split_once("\n\n").map_or("", |(_, body)| body);
        for line in body.lines() {
            if line.trim_end() == "--" || line == "-- " {
                break;
            }
            if self.quote_re.is_match(line) {
                continue;
            }
            if self.attach_re.is_match(line) {
                return true;
            }
        }
        false
    }

    /// Assemble the outgoing message from a finalized draft: `files`
    /// and the forwarded `original` first turn it into multipart/mixed,
    /// then the chosen PGP treatment wraps whatever entity resulted.
    pub fn secure_message(
        &self,
        security: Security,
        text: String,
        files: &[compose::Attachment],
        original: Option<&[u8]>,
        markdown: bool,
    ) -> Result<String> {
        let cfg = &self.config.pgp;
        let text = compose::encode_headers(&text);
        // Encrypt to every recipient plus the sender, so the Fcc copy
        // stays readable.
        let recipients = |text: &str| -> Result<Vec<String>> {
            let (mut rcpts, _) = compose::smtp_envelope(text)?;
            if let Some(from) = compose::from_address(text) {
                rcpts.push(from);
            }
            // mutt's crypt-hook: a recipient with a key of its own is
            // encrypted to that key id, not to its address.
            for r in &mut rcpts {
                if let Some(key) = self.crypt_key_for(r) {
                    *r = key;
                }
            }
            rcpts.sort();
            rcpts.dedup();
            Ok(rcpts)
        };
        let flowed = self.config.mail.text_flowed;
        if files.is_empty() && original.is_none() && !markdown {
            match security {
                // No MIME wrapper at all, so the body has to be
                // declared in the message's own header.
                Security::None => return Ok(compose::declare_plain(&text, flowed)),
                Security::Sign => return pgp::sign_message(cfg, &text, flowed),
                // Encrypted, the text is an entity like any other, so
                // its headers can be protected inside it.
                Security::Encrypt | Security::Both => {}
            }
        }
        let (head, body) = text.split_once("\n\n").unwrap_or((text.trim_end(), ""));
        let entity = match files.is_empty() && original.is_none() {
            true => compose::body_entity(body, flowed, markdown),
            false => compose::mixed_entity(body, files, original, flowed, markdown)?,
        };
        match security {
            Security::None => Ok(format!("{}\nMIME-Version: 1.0\n{entity}", head.trim_end())),
            Security::Sign => pgp::sign_entity(cfg, head, entity.as_bytes()),
            Security::Encrypt | Security::Both => {
                let (head, entity) = match cfg.protect_subject {
                    true => pgp::protect_headers(
                        head,
                        entity.as_bytes(),
                        cfg.subject_placeholder.as_deref().unwrap_or("..."),
                    ),
                    false => (head.to_string(), entity.into_bytes()),
                };
                pgp::encrypt_entity(
                    cfg,
                    &recipients(&text)?,
                    security == Security::Both,
                    &head,
                    &entity,
                )
            }
        }
    }
}
