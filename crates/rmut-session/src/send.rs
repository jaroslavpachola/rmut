//! Sending a draft and the compose menu's work on it: markdown, the
//! attachment list, the outgoing text, and the SMTP account it goes
//! through.

use super::*;

impl Session {
    /// Which account to submit outgoing mail through. Explicit sendmail
    /// configuration ($RMUT_SENDMAIL or mail.sendmail) wins; otherwise
    /// the open mailbox's account, or the first one with an smtp_host.
    pub fn smtp_account(&self) -> Option<Account> {
        if std::env::var("RMUT_SENDMAIL").is_ok() || self.config.mail.sendmail.is_some() {
            return None;
        }
        if let Backend::Imap { imap, .. } = &self.backend
            && imap.facts.account.smtp_host.is_some()
        {
            return Some(imap.facts.account.clone());
        }
        self.config
            .accounts
            .iter()
            .find(|a| a.smtp_host.is_some())
            .cloned()
    }

    /// Send the draft in hand. It may need a question answered
    /// first, and if it cannot go the draft stays in hand with a
    /// request to put it back on screen.
    pub fn send_draft(&mut self) -> Option<Ask> {
        let compose_state = self.drafting.draft.take()?;
        let raw = match draft_full(&compose_state) {
            Ok(r) => r,
            Err(err) => {
                self.error(format!("cannot read draft: {err:#}"));
                self.hand_back(compose_state);
                return None;
            }
        };
        // neomutt's $abort_noattach: the body says "attached" and
        // nothing is. Asked once per draft; an answered draft sends.
        let attach_confirmed = mem::take(&mut self.drafting.attach_confirmed);
        if !attach_confirmed && self.attachment_forgotten(&raw, &compose_state) {
            self.drafting.draft = Some(compose_state);
            match self.config.mail.abort_noattach {
                // neomutt's "yes" aborts outright: attach the file,
                // or take the word out of the body.
                Some(Quad::Yes) => {
                    self.error("no attachment: not sent (abort_noattach); a attaches one");
                    self.requests.push_back(Request::ShowDraft);
                    return None;
                }
                _ => {
                    return Some(Ask::key(
                        "The body mentions an attachment and none is attached. Send?",
                        "(y/n): ",
                        KeyAsk::NoAttach,
                    ));
                }
            }
        }
        // The copy kept is encrypted to the sender's address too, and
        // gpg may pick a key for it whose secret is not here (an old
        // key a keyserver still serves): ask before sending what
        // nobody here can read.
        let unreadable_confirmed = mem::take(&mut self.drafting.unreadable_confirmed);
        if !unreadable_confirmed && let Some(key) = self.unreadable_copy(&raw, &compose_state) {
            self.drafting.draft = Some(compose_state);
            self.drafting.attach_confirmed = attach_confirmed;
            return Some(Ask::key(
                format!(
                    "Your copy goes to {key}, with no secret key here: you could not read it. Send?"
                ),
                "(y/n): ",
                KeyAsk::Unreadable,
            ));
        }
        // mutt's $forward_decrypt: asked about only when a message
        // attached to the draft is encrypted.
        let decrypt = match self.drafting.forward_decrypt_answer.take() {
            Some(answer) => answer,
            None => match self.config.mail.forward_decrypt.unwrap_or(Quad::Yes) {
                Quad::Yes => true,
                Quad::No => false,
                ask @ (Quad::AskYes | Quad::AskNo) => {
                    if !self.encrypted_attached(&raw, &compose_state) {
                        ask == Quad::AskYes
                    } else {
                        self.drafting.draft = Some(compose_state);
                        self.drafting.attach_confirmed = attach_confirmed;
                        self.drafting.unreadable_confirmed = unreadable_confirmed;
                        return Some(Ask::key(
                            "Decrypt message attachment?",
                            "(y/n): ",
                            KeyAsk::ForwardDecrypt {
                                default_yes: ask == Quad::AskYes,
                            },
                        ));
                    }
                }
            },
        };
        // mutt's $fcc_attach: asked about only when there is an
        // attachment for the answer to matter to.
        let keep_attachments = match self.drafting.fcc_attach_answer.take() {
            Some(answer) => answer,
            None => match self.config.mail.fcc_attach.unwrap_or(Quad::Yes) {
                Quad::No => false,
                ask @ (Quad::AskYes | Quad::AskNo)
                    if compose_state.attach.is_some()
                        || !compose::extract_attachments(&raw).1.is_empty() =>
                {
                    // The questions already answered stay answered.
                    self.drafting.draft = Some(compose_state);
                    self.drafting.attach_confirmed = attach_confirmed;
                    self.drafting.unreadable_confirmed = unreadable_confirmed;
                    self.drafting.forward_decrypt_answer = Some(decrypt);
                    return Some(Ask::key(
                        "Save attachments in Fcc?",
                        "(y/n): ",
                        KeyAsk::FccAttach {
                            default_yes: ask == Quad::AskYes,
                        },
                    ));
                }
                _ => true,
            },
        };
        // mutt's fcc-hook, evaluated on the draft as it stands after
        // the editor (its file too, for the patterns that read one);
        // an Fcc picked in the menu still wins.
        let hook_fcc = self.fcc_hook_target(&raw, &compose_state.path);
        let (raw, files) = compose::extract_attachments(&raw);
        let (raw, markdown) = self.take_markdown(&raw);
        let host = maildir::hostname();
        let from = self
            .current_identity(&[])
            .from_line()
            .unwrap_or_else(|| default_from(&host));
        // mutt's $hostname overrides the Message-ID host.
        let msg_host = self
            .config
            .mail
            .hostname
            .clone()
            .filter(|h| !h.trim().is_empty())
            .unwrap_or(host);
        let final_text = match compose::finalize_with(
            &raw,
            &from,
            &compose::make_message_id(&msg_host),
            &compose::rfc2822_now(),
            self.config.mail.user_agent(),
        ) {
            Ok(t) => t,
            Err(err) => {
                self.error(format!("{err:#}; press e to edit"));
                self.hand_back(compose_state);
                return None;
            }
        };
        let original = match &compose_state.attach {
            Some(path) => match std::fs::read(path) {
                Ok(bytes) => Some(bytes),
                Err(err) => {
                    self.error(format!("cannot attach the original: {err}"));
                    self.hand_back(compose_state);
                    return None;
                }
            },
            None => None,
        };
        // The copy kept differs from what is sent when $fcc_attach
        // leaves the attachments out or $fcc_clear the crypto.
        let fcc_security = match self.config.mail.fcc_clear {
            true => Security::None,
            false => compose_state.security,
        };
        let fcc_text = match (keep_attachments, fcc_security == compose_state.security) {
            (true, true) => Ok(None),
            (true, false) => self
                .secure_message(
                    fcc_security,
                    final_text.clone(),
                    &files,
                    original.as_deref(),
                    markdown,
                    decrypt,
                )
                .map(Some),
            (false, _) => self
                .secure_message(
                    fcc_security,
                    final_text.clone(),
                    &[],
                    None,
                    markdown,
                    decrypt,
                )
                .map(Some),
        };
        let final_text = self
            .secure_message(
                compose_state.security,
                final_text,
                &files,
                original.as_deref(),
                markdown,
                decrypt,
            )
            .and_then(|sent| Ok((sent, fcc_text?)));
        let (final_text, fcc_text) = match final_text {
            Ok(t) => t,
            Err(err) => {
                self.error(format!("{err:#}; e edits, s changes security"));
                self.hand_back(compose_state);
                return None;
            }
        };
        // The menu's Fcc wins, then any fcc-hook; empty means keep no
        // copy, and $copy = no makes that the default.
        let held = Held {
            text: final_text,
            fcc_text,
            fcc: compose_state.fcc.clone().or(hook_fcc),
            label: {
                let head = raw.split_once("\n\n").map_or(raw.as_str(), |(h, _)| h);
                header_value(head, "Subject")
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| header_value(head, "To"))
                    .unwrap_or_else(|| "message".into())
            },
            state: compose_state,
            due: Instant::now() + Duration::from_secs(self.config.mail.undo_send),
        };
        // $undo_send: the message waits, and z takes it back.
        if self.config.mail.undo_send > 0 {
            self.note(format!(
                "sending {} in {}s (z cancels)",
                held.label, self.config.mail.undo_send
            ));
            self.hold_send(held);
            return None;
        }
        self.deliver_in_background(held);
        None
    }

    /// The draft without its markdown header, and whether it goes out
    /// as markdown: the header's say, else `[mail] markdown`.
    pub(crate) fn take_markdown(&self, raw: &str) -> (String, bool) {
        let (raw, said) = compose::take_markdown(raw);
        (raw, said.unwrap_or(self.config.mail.markdown))
    }

    /// Whether the draft in hand goes out as markdown, as the compose
    /// menu shows it.
    pub fn draft_markdown(&self) -> bool {
        match header_value(&self.draft_head(), compose::MARKDOWN_HEADER) {
            Some(v) => matches!(v.trim().to_lowercase().as_str(), "yes" | "true" | "on"),
            None => self.config.mail.markdown,
        }
    }

    /// The compose menu's `M`: markdown on or off for this draft.
    pub fn toggle_draft_markdown(&mut self) {
        let on = !self.draft_markdown();
        self.set_draft_header(compose::MARKDOWN_HEADER, if on { "yes" } else { "no" });
        self.note(match on {
            true => "markdown: this draft goes out as text and html",
            false => "markdown off: this draft goes out as plain text",
        });
    }

    /// The attachment reminder is answered for this draft: the next
    /// send goes through without asking again.
    pub(crate) fn confirm_attachment(&mut self) {
        self.drafting.attach_confirmed = true;
    }

    /// Sending what you could not read is answered for this draft.
    pub(crate) fn confirm_unreadable(&mut self) {
        self.drafting.unreadable_confirmed = true;
    }

    /// The key an encrypted draft's kept copy would go to, when its
    /// secret is not in this keyring. None when the draft is not
    /// encrypted, the copy is kept in the clear, or gpg cannot tell
    /// (the send itself reports that).
    pub(crate) fn unreadable_copy(&self, raw: &str, compose: &Compose) -> Option<String> {
        if !matches!(compose.security, Security::Encrypt | Security::Both)
            || self.config.mail.fcc_clear
        {
            return None;
        }
        let from = compose::from_address(raw).or_else(|| {
            let line = self.current_identity(&[]).from_line()?;
            compose::bare_address(&line)
        })?;
        let to = self.crypt_key_for(&from).unwrap_or(from);
        pgp::missing_secret(&self.config.pgp, &to).ok().flatten()
    }

    /// A draft that could not go: back in hand, and back on screen.
    pub(crate) fn hand_back(&mut self, draft: Compose) {
        self.drafting.draft = Some(draft);
        self.requests.push_back(Request::ShowDraft);
    }

    /// The draft in hand, for a front end showing it.
    pub fn draft(&self) -> Option<&Compose> {
        self.drafting.draft.as_ref()
    }

    pub fn draft_mut(&mut self) -> Option<&mut Compose> {
        self.drafting.draft.as_mut()
    }

    /// Take it out of the session's hands (the front end is about to
    /// edit it, postpone it, or throw it away).
    pub fn take_draft(&mut self) -> Option<Compose> {
        self.drafting.draft.take()
    }

    /// The editor has come back: the draft is in hand. mutt's
    /// $abort_unmodified drops it instead when the first pass changed
    /// nothing, which is what an editor quit with :q looks like from
    /// here. A re-edit from the compose menu is not a first pass and
    /// is never dropped, so a deliberate second look costs nothing.
    pub fn set_draft(&mut self, draft: Compose) {
        if let Some((path, staged)) = self.drafting.staged.take()
            && self.config.mail.abort_unmodified()
            && path == draft.path
            && std::fs::read_to_string(&draft.path).is_ok_and(|now| now == staged)
        {
            let _ = std::fs::remove_file(&draft.path);
            self.drafting.draft = None;
            self.error("aborted unmodified message");
            return;
        }
        self.drafting.draft = Some(draft);
        // The editor may have changed the recipients (edit_headers).
        self.opportunistic_encrypt();
    }

    /// The submitted d / ctrl+t edit: rewrite the k-th Attach: line
    /// with the new description or content-type.
    pub fn set_attach_field(&mut self, k: usize, input: &str, is_type: bool) {
        let value = input.trim().to_string();
        self.edit_draft_head(|head| {
            let mut seen = 0usize;
            head.lines()
                .map(|l| {
                    let is_attach = l
                        .split_once(':')
                        .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("attach"));
                    if is_attach {
                        // Count like extract_attachments (empty-value
                        // lines don't), so k matches the menu entry.
                        let (_, mut atts) = compose::extract_attachments(l);
                        if let Some(mut a) = atts.pop() {
                            let idx = seen;
                            seen += 1;
                            if idx == k {
                                let new = (!value.is_empty()).then(|| value.clone());
                                if is_type {
                                    a.mime = new;
                                } else {
                                    a.description = new;
                                }
                                return compose::attach_line(&a);
                            }
                        }
                    }
                    l.to_string()
                })
                .collect::<Vec<_>>()
                .join("\n")
        });
    }

    /// The k of the Attach: file a compose-menu row names, or an
    /// error when the row is the body or the forwarded original.
    pub fn attach_index(&mut self, sel: usize) -> Option<usize> {
        let fixed = 1 + usize::from(self.draft().is_some_and(|c| c.attach.is_some()));
        if sel < fixed {
            self.error("only Attach: files can be changed here");
            return None;
        }
        Some(sel - fixed)
    }

    /// The draft's Attach: files as they stand.
    pub fn attachments(&self) -> Vec<compose::Attachment> {
        self.draft()
            .and_then(|c| draft_full(c).ok())
            .map(|full| compose::extract_attachments(&full).1)
            .unwrap_or_default()
    }

    /// Rewrite the k-th Attach: line through `f`.
    pub fn edit_attachment(&mut self, k: usize, f: impl Fn(&mut compose::Attachment)) {
        self.edit_draft_head(|head| {
            let mut seen = 0usize;
            head.lines()
                .map(|l| {
                    let is_attach = l
                        .split_once(':')
                        .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("attach"));
                    if is_attach {
                        let (_, mut atts) = compose::extract_attachments(l);
                        if let Some(mut a) = atts.pop() {
                            let idx = seen;
                            seen += 1;
                            if idx == k {
                                f(&mut a);
                                return compose::attach_line(&a);
                            }
                        }
                    }
                    l.to_string()
                })
                .collect::<Vec<_>>()
                .join("\n")
        });
    }

    /// mutt's toggle-unlink (u): the file goes once the message has
    /// been sent.
    pub fn toggle_unlink(&mut self, sel: usize) {
        let Some(k) = self.attach_index(sel) else {
            return;
        };
        self.edit_attachment(k, |a| a.unlink = !a.unlink);
        let on = self.attachments().get(k).is_some_and(|a| a.unlink);
        self.note(if on {
            "the file will be deleted after sending"
        } else {
            "the file will be kept after sending"
        });
    }

    /// mutt's toggle-disposition (Ctrl+D): inline or attachment.
    pub fn toggle_disposition(&mut self, sel: usize) {
        let Some(k) = self.attach_index(sel) else {
            return;
        };
        self.edit_attachment(k, |a| a.inline = !a.inline);
    }

    /// mutt's move-up / move-down: the k-th Attach: line swaps with
    /// its neighbour. Whether anything moved.
    pub fn move_attachment(&mut self, sel: usize, up: bool) -> bool {
        let Some(k) = self.attach_index(sel) else {
            return false;
        };
        let n = self.attachments().len();
        let other = if up {
            k.checked_sub(1)
        } else {
            (k + 1 < n).then_some(k + 1)
        };
        let Some(other) = other else { return false };
        self.edit_draft_head(|head| {
            let mut lines: Vec<String> = head.lines().map(String::from).collect();
            let attach_rows: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    l.split_once(':')
                        .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("attach"))
                })
                .map(|(i, _)| i)
                .collect();
            if let (Some(&a), Some(&b)) = (attach_rows.get(k), attach_rows.get(other)) {
                lines.swap(a, b);
            }
            lines.join("\n")
        });
        true
    }

    /// One more Attach: line on the draft, wherever its head lives.
    pub(crate) fn push_attach_line(&mut self, line: &str) -> std::io::Result<()> {
        let Some(c) = self.draft_mut() else {
            return Ok(());
        };
        match &mut c.hidden_head {
            Some(head) => {
                *head = format!("{}\n{line}", head.trim_end());
                Ok(())
            }
            None => std::fs::read_to_string(&c.path).and_then(|text| {
                let updated = match text.split_once("\n\n") {
                    Some((head, body)) => format!("{head}\n{line}\n\n{body}"),
                    None => format!("{}\n{line}\n", text.trim_end()),
                };
                std::fs::write(&c.path, updated)
            }),
        }
    }

    /// mutt's attach-message (A): mutt opens a mailbox and has you
    /// tag messages in it; rmut takes the tagged messages of the open
    /// mailbox (the one under the cursor when none is tagged), each
    /// as a message/rfc822 part, inline as mutt makes them. A
    /// header-only IMAP cache file is refused: open it first.
    pub fn attach_messages(&mut self) {
        if self.draft().is_none() {
            return;
        }
        let tagged = self.msgs.iter().any(|m| m.env.tagged);
        let paths = self.target_paths(tagged);
        let mut attached = 0usize;
        for path in paths {
            if remote::is_partial(&path) {
                self.error(format!(
                    "{} is not fetched yet: open it first",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("?")
                ));
                continue;
            }
            let mut a = compose::Attachment::of(path);
            a.mime = Some("message/rfc822".into());
            a.inline = true;
            let line = compose::attach_line(&a);
            match self.push_attach_line(&line) {
                Ok(()) => attached += 1,
                Err(err) => self.error(format!("cannot attach: {err}")),
            }
        }
        if attached > 0 {
            self.note(format!("attached {attached} message(s)"));
        }
        self.requests.push_back(Request::ShowDraft);
    }

    /// mutt's new-mime, both halves answered: the file exists (made
    /// empty when it did not), is attached under the type given, and
    /// goes to the editor.
    pub fn new_mime(&mut self, path: &str, mime: &str) {
        if mime.is_empty() {
            self.requests.push_back(Request::ShowDraft);
            return;
        }
        if !mime.contains('/') || mime.starts_with('/') || mime.ends_with('/') {
            self.error("Content-Type is of the form base/sub");
            self.requests.push_back(Request::ShowDraft);
            return;
        }
        let file = expand_tilde(path);
        if !file.exists()
            && let Err(err) = std::fs::write(&file, b"")
        {
            self.error(format!("cannot create {}: {err}", file.display()));
            self.requests.push_back(Request::ShowDraft);
            return;
        }
        let mut a = compose::Attachment::of(file.clone());
        a.mime = Some(mime.to_string());
        let line = compose::attach_line(&a);
        if let Err(err) = self.push_attach_line(&line) {
            self.error(format!("cannot attach: {err}"));
        } else {
            self.requests.push_back(Request::EditFile(file));
        }
        self.requests.push_back(Request::ShowDraft);
    }

    /// mutt's ispell (i): the command that spell-checks the draft on
    /// the real terminal, `$ispell -x FILE`.
    pub fn ispell_command(&self) -> Option<String> {
        let path = self.draft()?.path.display().to_string();
        let ispell = self.config.mail.ispell.as_deref().unwrap_or("ispell");
        Some(format!("{ispell} -x {}", rmut_core::shell_quote(&path)))
    }

    /// The message as it would go out: headers finalized, attachments
    /// and the forwarded original assembled, security applied.
    pub(crate) fn outgoing_text(&self, c: &Compose) -> Result<Vec<u8>> {
        let raw = draft_full(c).context("reading the draft")?;
        let (raw, files) = compose::extract_attachments(&raw);
        let (raw, markdown) = self.take_markdown(&raw);
        let host = maildir::hostname();
        let from = self
            .current_identity(&[])
            .from_line()
            .unwrap_or_else(|| default_from(&host));
        let msg_host = self
            .config
            .mail
            .hostname
            .clone()
            .filter(|h| !h.trim().is_empty())
            .unwrap_or(host);
        let text = compose::finalize_with(
            &raw,
            &from,
            &compose::make_message_id(&msg_host),
            &compose::rfc2822_now(),
            self.config.mail.user_agent(),
        )?;
        let original = match &c.attach {
            Some(path) => Some(std::fs::read(path).context("reading the original")?),
            None => None,
        };
        // No one to ask here: an ask-yes is a yes.
        let decrypt = matches!(
            self.config.mail.forward_decrypt.unwrap_or(Quad::Yes),
            Quad::Yes | Quad::AskYes
        );
        self.secure_message(
            c.security,
            text,
            &files,
            original.as_deref(),
            markdown,
            decrypt,
        )
    }

    /// Whether a message attached to the draft (`raw`, its attach
    /// lines still in) is encrypted: the forwarded original, or a file
    /// attached as message/rfc822. For $forward_decrypt's question.
    fn encrypted_attached(&self, raw: &str, compose_state: &Compose) -> bool {
        let encrypted = |path: &std::path::Path| {
            std::fs::read(path).is_ok_and(|bytes| pgp::classify(&bytes).encrypted)
        };
        if compose_state.attach.as_deref().is_some_and(encrypted) {
            return true;
        }
        compose::extract_attachments(raw).1.iter().any(|a| {
            a.mime
                .as_deref()
                .unwrap_or_else(|| compose::content_type(&a.path))
                .eq_ignore_ascii_case("message/rfc822")
                && encrypted(&a.path)
        })
    }

    /// mutt's write-fcc (w): the message as it stands into a mailbox
    /// (a local maildir, or a folder of the open IMAP account), not
    /// sent, the draft untouched.
    pub fn write_draft_to(&mut self, mailbox: &str) {
        let Some(c) = self.draft() else { return };
        let text = match self.outgoing_text(c) {
            Ok(t) => t,
            Err(err) => {
                self.error(format!("cannot write the message: {err:#}"));
                return;
            }
        };
        let flags = maildir::Flags {
            seen: true,
            ..Default::default()
        };
        match remote::parse_spec(mailbox) {
            Some((account, folder)) => {
                if !self.imap().is_some_and(|i| i.facts.account.name == account) {
                    self.error("write-fcc to IMAP needs a folder of the open account");
                    return;
                }
                let mailbox = mailbox.to_string();
                self.send_then(
                    Job::Append {
                        mailbox: Some(folder.to_string()),
                        flags,
                        body: text,
                    },
                    false,
                    Box::new(move |session, done| match done {
                        Ok(_) => session.note(format!("Message written to {mailbox}.")),
                        Err(err) => session.error(format!("write failed: {err:#}")),
                    }),
                );
            }
            None => {
                let dir = expand_tilde(mailbox);
                if !dir.join("cur").is_dir() {
                    self.error(format!("{mailbox} is not a maildir"));
                    return;
                }
                match maildir::deliver(&dir, &text, flags) {
                    Ok(_) => self.note(format!("Message written to {mailbox}.")),
                    Err(err) => self.error(format!("write failed: {err:#}")),
                }
            }
        }
    }

    /// D in the compose menu: drop the `Attach:` line the menu's
    /// `sel`-th row stands for (the body and a forwarded original
    /// cannot be detached).
    pub fn detach(&mut self, sel: usize) {
        let fixed = 1 + usize::from(self.draft().is_some_and(|c| c.attach.is_some()));
        if sel < fixed {
            self.error("only Attach: files can be detached");
            return;
        }
        let k = sel - fixed;
        self.edit_draft_head(|head| {
            let mut seen = 0usize;
            head.lines()
                .filter(|l| {
                    let is_attach = l
                        .split_once(':')
                        .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("attach"));
                    if is_attach {
                        seen += 1;
                        seen - 1 != k
                    } else {
                        true
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        });
    }

    /// Add an `Attach:` line to the draft's header block without a
    /// trip through the editor (send prompt `a`).
    pub fn attach_file(&mut self, input: &str) {
        let input = input.trim();
        if !input.is_empty() {
            if !expand_tilde(input).is_file() {
                self.error(format!("{input} is not a file"));
            } else if let Some(c) = self.draft_mut() {
                // Quote paths with spaces the way extract_attachments
                // reads them back.
                let value = if input.contains(char::is_whitespace) && !input.starts_with('"') {
                    format!("\"{input}\"")
                } else {
                    input.to_string()
                };
                let result = match &mut c.hidden_head {
                    // Withheld headers: the Attach: line joins them.
                    Some(head) => {
                        *head = format!("{}\nAttach: {value}", head.trim_end());
                        Ok(())
                    }
                    None => std::fs::read_to_string(&c.path).and_then(|text| {
                        let updated = match text.split_once("\n\n") {
                            Some((head, body)) => format!("{head}\nAttach: {value}\n\n{body}"),
                            None => format!("{}\nAttach: {value}\n", text.trim_end()),
                        };
                        std::fs::write(&c.path, updated)
                    }),
                };
                if let Err(err) = result {
                    self.error(format!("cannot attach: {err}"));
                }
            }
        }
        self.requests.push_back(Request::ShowDraft);
    }
}
