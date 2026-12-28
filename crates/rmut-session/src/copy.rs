//! Messages leaving the mailbox's hands: save and copy, pipe, bounce,
//! the keys a message carries, and an alias from its sender.

use super::*;
use std::fmt::Write as _;

impl Session {
    /// Copy the message to a mailbox (local maildir path or a folder
    /// of the open IMAP account); a save marks the original deleted
    /// afterwards, mutt's s versus C.
    pub fn copy_message(&mut self, input: &str, op: CopyOp, tagged: bool, form: CopyForm) {
        if input.is_empty() {
            self.error("no mailbox given");
            return;
        }
        let targets = self.op_targets(tagged);
        if targets.is_empty() {
            return;
        }
        // A copy reads the messages, so the bodies come first.
        let paths = self.target_paths(tagged);
        if !self.have_bodies(
            &paths,
            Again::Copy {
                input: input.to_string(),
                op,
                tagged,
                form,
            },
        ) {
            return;
        }
        // A folder of the open account: one batch of APPENDs on the
        // connection's thread, the rest of the save when it answers.
        if let Some((account, folder)) = remote::parse_spec(input)
            && self
                .imap()
                .is_some_and(|imap| imap.facts.account.name == account)
        {
            let target = format!("imap:{account}/{folder}");
            let mut errors: Vec<String> = Vec::new();
            let mut paths = Vec::new();
            let mut messages = Vec::new();
            for &i in &targets {
                match self.copy_bytes(i, form) {
                    Ok(bytes) => {
                        paths.push(self.msgs[i].env.file.path.clone());
                        messages.push((self.msgs[i].env.file.flags, bytes));
                    }
                    Err(err) => errors.push(format!("{err:#}")),
                }
            }
            if messages.is_empty() {
                self.error(format!("cannot {}: {}", op.verb(), errors.join("; ")));
                return;
            }
            let job = Job::AppendAll {
                mailbox: folder.to_string(),
                messages,
            };
            self.send_then(
                job,
                true,
                Box::new(move |session, done| {
                    let outcomes = match done {
                        Ok(Done::Appended(outcomes)) => outcomes,
                        Ok(_) => Vec::new(),
                        Err(err) => vec![Err(format!("{err:#}"))],
                    };
                    let tried = outcomes.len();
                    let mut copied = Vec::new();
                    for (path, outcome) in paths.iter().zip(outcomes) {
                        match outcome {
                            // Found again by path: the list may have
                            // moved while the server was busy.
                            Ok(()) => copied
                                .extend(session.msgs.iter().position(|m| m.env.file.path == *path)),
                            Err(err) => errors.push(err),
                        }
                    }
                    if paths.len() > tried.max(1) {
                        errors.push(format!("{} not tried", paths.len() - tried.max(1)));
                    }
                    let note = Some(format!("the copy in {target} stays"));
                    session.finish_copy(Copied {
                        copied,
                        errors,
                        created: Vec::new(),
                        target,
                        note,
                        op,
                        tagged,
                    });
                }),
            );
            return;
        }
        // What the undo of this step has to take back: the copies just
        // delivered, and (for a save) the originals' deleted marks.
        let mut created: Vec<PathBuf> = Vec::new();
        let mut copied = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let mut target = String::new();
        for &i in &targets {
            match self.copy_one(i, input, form, &mut created) {
                Ok(shown) => {
                    target = shown;
                    copied.push(i);
                }
                // One bad message does not undo the good ones: the
                // rest still go, and the trouble is reported after.
                Err(err) => errors.push(format!("{err:#}")),
            }
        }
        self.finish_copy(Copied {
            copied,
            errors,
            created,
            target,
            note: None,
            op,
            tagged,
        });
    }

    /// The half of a save or copy after the messages have gone: the
    /// undo step, the deleted marks of a save, and the report.
    pub(crate) fn finish_copy(&mut self, done: Copied) {
        let Copied {
            copied,
            errors,
            created,
            target,
            note,
            op,
            tagged,
        } = done;
        let verb = op.verb();
        if copied.is_empty() {
            self.error(format!("cannot {verb}: {}", errors.join("; ")));
            return;
        }
        let marks = copied.iter().map(|&i| self.mark(i)).collect();
        self.push_undo_step(UndoStep {
            what: format!("{verb} to {target}"),
            marks,
            sel: self.selected_path(),
            created,
            note,
            rewritten: Vec::new(),
        });
        let n = copied.len();
        if op == CopyOp::Save {
            let rules = self.delete_rules();
            for &i in &copied {
                if rules.mark(&mut self.msgs[i]) {
                    self.msgs[i].dirty = true;
                    // mutt sets MUTT_PURGE beside MUTT_DELETE on a
                    // saved message (_mutt_save_message, commands.c):
                    // it has a home, and $trash is passed by.
                    self.msgs[i].purge = true;
                }
            }
        }
        // mutt's $resolve, as the save path has it: a successful
        // untagged save steps to the next undeleted message, exactly
        // like delete, staying put on the last one.
        if op == CopyOp::Save
            && !tagged
            && errors.is_empty()
            && let Some(pos) = self.step_message(Direction::Next, Landing::Undeleted)
        {
            self.sel = pos;
        }
        let mut status = match (op, n) {
            (CopyOp::Save, 1) => format!("saved to {target} (original marked deleted)"),
            (CopyOp::Save, _) => format!("saved {n} to {target} (originals marked deleted)"),
            (CopyOp::Copy, 1) => format!("copied to {target}"),
            (CopyOp::Copy, _) => format!("copied {n} to {target}"),
        };
        if !errors.is_empty() {
            let _ = write!(status, "; {} failed: {}", errors.len(), errors.join("; "));
            self.error(status);
        } else {
            self.note(status);
        }
    }

    /// A message's bytes as a save or copy delivers them. mutt's
    /// decode-save/decode-copy deliver the message as the pager shows
    /// it (weeded headers, decoded body), decrypt-save/decrypt-copy
    /// the whole message with its encryption opened (still MIME, the
    /// attachments in it); plain save keeps the bytes verbatim.
    pub(crate) fn copy_bytes(&mut self, i: usize, form: CopyForm) -> Result<Vec<u8>> {
        match form {
            CopyForm::Decoded => Ok(self.displayed_text(i)?.into_bytes()),
            CopyForm::Decrypted => {
                let path = self.msgs[i].env.file.path.clone();
                self.readable(&path).context("cannot read the message")
            }
            CopyForm::Raw => self.message_bytes(i).context("cannot read the message"),
        }
    }

    /// One message into `spec`, a local maildir path (created if
    /// missing): a folder of the open account goes through
    /// `copy_message`'s batch instead. Returns where it went, and
    /// pushes the delivered file, which undo removes.
    pub(crate) fn copy_one(
        &mut self,
        i: usize,
        spec: &str,
        form: CopyForm,
        created: &mut Vec<PathBuf>,
    ) -> Result<String> {
        if remote::parse_spec(spec).is_some() {
            anyhow::bail!("can only save to a folder of the open account");
        }
        let flags = self.msgs[i].env.file.flags;
        let bytes = self.copy_bytes(i, form)?;
        let dir = expand_tilde(spec);
        maildir::create(&dir)
            .and_then(|()| maildir::deliver(&dir, &bytes, flags))
            .map(|path| {
                created.push(path);
                dir.display().to_string()
            })
    }

    /// mutt's extract-keys: the PGP public keys the message carries
    /// (key attachments, armored blocks in its text, inside the
    /// encryption too) imported into gpg's keyring.
    pub fn extract_keys(&mut self, tagged: bool) {
        let paths = self.target_paths(tagged);
        if paths.is_empty() || !self.have_bodies(&paths, Again::ExtractKeys { tagged }) {
            return;
        }
        let mut blocks = Vec::new();
        for path in &paths {
            match self.readable(path) {
                Ok(raw) => blocks.extend(pgp::key_blocks(&raw)),
                Err(err) => {
                    self.error(format!("cannot read the message: {err:#}"));
                    return;
                }
            }
        }
        if blocks.is_empty() {
            self.error("no PGP keys in the message");
            return;
        }
        self.key_known.clear();
        match pgp::import_keys(&self.config.pgp, &blocks) {
            Ok(done) => self.note(done),
            Err(err) => self.error(format!("cannot import the keys: {err:#}")),
        }
    }

    /// Whether `nick` can be a new alias: one word, and not one the
    /// alias file holds already, which mutt refuses in these words
    /// (alias.c) rather than letting a later line override it. Said
    /// when not.
    pub fn alias_nick_free(&mut self, nick: &str) -> bool {
        if nick.is_empty() || nick.contains(char::is_whitespace) {
            self.error("the alias nick must be one word");
            return false;
        }
        let aliases = alias::load(self.config.mail.alias_file.as_deref());
        if alias::exists(&aliases, nick) {
            self.error("You already have an alias defined with that name!");
            return false;
        }
        true
    }

    /// mutt's create-alias: one line appended to the alias file.
    pub fn create_alias(&mut self, nick: &str, addr: &str) {
        if !self.alias_nick_free(nick) {
            return;
        }
        match alias::append_to(self.config.mail.alias_file.as_deref(), nick, addr) {
            Ok(_) => self.note(format!("added: alias {nick} {addr}")),
            Err(err) => self.error(format!("cannot save the alias: {err:#}")),
        }
    }

    /// R136: the address book's `d` on a history entry: the address
    /// out of the history (a typo once sent stays otherwise).
    pub fn forget_address(&mut self, addr: &str) {
        let Some(path) = self.config.address_history_path() else {
            self.error("address_history is off: nothing is kept");
            return;
        };
        let mut history = rmut_core::addresses::History::load(&path);
        if !history.forget(addr) {
            self.error(format!("{addr} is not in the address history"));
            return;
        }
        match history.save(&path, rmut_core::addresses::now()) {
            Ok(()) => self.note(format!("forgot {addr}")),
            Err(err) => self.error(format!("cannot write the address history: {err:#}")),
        }
    }

    /// R136: the address book's `d` on an alias: mutt's unalias, out
    /// of the alias file.
    pub fn remove_alias(&mut self, nick: &str) {
        match alias::remove_from(self.config.mail.alias_file.as_deref(), &[nick.to_string()]) {
            Ok(0) => self.error("no such alias"),
            Ok(_) => self.note(format!("removed alias {nick}")),
            Err(err) => self.error(format!("cannot rewrite the alias file: {err:#}")),
        }
    }

    /// R136: the address book's `a`: create-alias with the address
    /// known, as mutt's query menu calls mutt_create_alias with the
    /// entry's address; "Alias as: " is the one question.
    pub fn ask_alias_of(&self, address: &str) -> crate::ask::Ask {
        crate::ask::Ask::Line {
            label: "Alias as: ".into(),
            prefill: alias::nick_for(address),
            wants: crate::ask::Wants::Other,
            what: crate::ask::LineAsk::AliasNick {
                offer: Vec::new(),
                addr: Some(address.to_string()),
            },
        }
    }

    /// Pipe the raw message to a shell command, like mutt's |. With
    /// `;` the tagged messages are concatenated into one run of the
    /// command, which is what mutt does with $pipe_split unset.
    pub fn pipe_message(&mut self, command: &str, tagged: bool) {
        if command.is_empty() {
            self.error("no command given");
            return;
        }
        let paths = self.target_paths(tagged);
        if !self.have_bodies(
            &paths,
            Again::Pipe {
                command: command.to_string(),
                tagged,
            },
        ) {
            return;
        }
        let targets = self.op_targets(tagged);
        let n = targets.len();
        let decode = self.config.mail.pipe_decode();
        let split = self.config.mail.pipe_split();
        let sep = self
            .config
            .mail
            .pipe_sep
            .clone()
            .unwrap_or_else(|| "\n".into());
        match self.run_over(&targets, command, decode, split, &sep) {
            Ok(()) => self.note(match n {
                1 => format!("piped to {command}"),
                _ => format!("piped {n} messages to {command}"),
            }),
            Err(err) => self.error(format!("pipe failed: {err:#}")),
        }
    }

    /// Resend the message as-is to new recipients: Resent-* headers on
    /// top, the rest untouched.
    pub fn bounce_current(&mut self, to: &str, tagged: bool) {
        let rcpts = compose::addresses(to);
        if rcpts.is_empty() {
            self.error(format!("cannot parse the addresses in {to:?}"));
            return;
        }
        let paths = self.target_paths(tagged);
        if !self.have_bodies(
            &paths,
            Again::Bounce {
                to: to.to_string(),
                tagged,
            },
        ) {
            return;
        }
        if self.net.sending.is_some() {
            self.error("a message is still going out; bounce when it has gone");
            return;
        }
        let targets = self.op_targets(tagged);
        let mut list = Vec::with_capacity(targets.len());
        for i in targets {
            let Some(bytes) = self.message_bytes(i) else {
                return;
            };
            match self.bounce_one(&bytes, to, &rcpts) {
                Ok(t) => list.push(t),
                Err(err) => {
                    self.error(format!("bounce failed: {err:#}"));
                    return;
                }
            }
        }
        // Out on a thread, like a send: one SMTP session per message,
        // none of them with the screen stopped.
        let count = list.len();
        let to = to.to_string();
        self.send_out(
            "bouncing".into(),
            list,
            Box::new(move |session, sent| match sent {
                Ok(()) => {
                    let learned: Vec<(String, String)> = rmut_core::message::mailboxes(&to)
                        .into_iter()
                        .map(|m| (m.display_name.unwrap_or_default(), m.addr))
                        .collect();
                    // A bounce is not a message of yours: no nudge.
                    let _ = session.learn_addresses(&learned);
                    session.note(match count {
                        1 => format!("message bounced to {to}"),
                        _ => format!("{count} messages bounced to {to}"),
                    })
                }
                Err(err) => session.error(format!("bounce failed: {err:#}")),
            }),
        );
    }

    /// One message to resend as-is, ready to go: Resent-* headers on
    /// top, the rest untouched.
    pub(crate) fn bounce_one(
        &mut self,
        bytes: &[u8],
        to: &str,
        rcpts: &[String],
    ) -> Result<crate::outbox::Transmission> {
        let host = maildir::hostname();
        let from = self
            .current_identity(rcpts)
            .from_line()
            .unwrap_or_else(|| default_from(&host));
        let text = compose::bounce_text(
            bytes,
            &from,
            to,
            &compose::rfc2822_now(),
            &compose::make_message_id(&host),
        );
        let envelope_from = compose::bare_address(&from).unwrap_or_else(|| from.clone());
        let envelope = self.config.mail.envelope(&envelope_from);
        let route = match self.smtp_account() {
            Some(account) => crate::outbox::Route::Smtp {
                password: account_password(&account)?,
                account: Box::new(account),
                from: envelope_from,
                rcpts: rcpts.to_vec(),
            },
            None => crate::outbox::Route::Sendmail {
                command: self.config.mail.sendmail.clone(),
                rcpts: Some(rcpts.to_vec()),
            },
        };
        Ok(crate::outbox::Transmission {
            route,
            bytes: text,
            envelope,
        })
    }
}
