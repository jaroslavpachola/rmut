//! Reading a message: its bytes, fetched when only headers are
//! cached; the view the pager shows; its parts; printing; and an
//! edited message stored back.

use super::*;
use std::fmt::Write as _;

impl Session {
    /// The end of a raw edit (mutt's edit-message): the editor has
    /// worked on `temp`, a copy of `original`, the message at `path`.
    /// The copy goes back over the message only when the editor
    /// succeeded, the copy reads back, and it changed; a copy that
    /// cannot be read is an error, never an empty message. The copy
    /// is removed either way.
    pub fn finish_raw_edit(&mut self, path: &Path, temp: &Path, original: &[u8], success: bool) {
        let edited = std::fs::read(temp);
        let _ = std::fs::remove_file(temp);
        match edited {
            _ if !success => self.error("editor failed, message unchanged"),
            Err(err) => self.error(format!(
                "cannot read the edited copy {}: {err}; message unchanged",
                temp.display()
            )),
            Ok(edited) if edited == original => self.note("message unchanged"),
            Ok(edited) => self.store_edited(path, &edited),
        }
    }

    /// Put an edited message back: on IMAP the edited copy is
    /// appended and the original marked deleted (mutt does the same,
    /// since a message on a server cannot be rewritten in place),
    /// locally the file is written over and the mailbox rescanned.
    pub fn store_edited(&mut self, path: &Path, edited: &[u8]) {
        // One connection, one conversation: whatever the tick has in
        // flight is collected first, so the answer waited for is this
        // job's own.
        match self.imap() {
            Some(imap) => {
                let Some(flags) = self
                    .visible
                    .get(self.sel)
                    .map(|&i| self.msgs[i].env.file.flags)
                else {
                    return;
                };
                let mailbox = imap.facts.mailbox.clone();
                let original = path.to_path_buf();
                self.send_then(
                    Job::Append {
                        mailbox: Some(mailbox),
                        flags,
                        body: edited.to_vec(),
                    },
                    true,
                    Box::new(move |session, done| {
                        if let Err(err) = done {
                            session.error(format!("cannot store the edited copy: {err:#}"));
                            return;
                        }
                        let rules = session.delete_rules();
                        if let Some(m) = session
                            .msgs
                            .iter_mut()
                            .find(|m| m.env.file.path == original)
                            && rules.mark(m)
                        {
                            m.dirty = true;
                        }
                        session.check_new_mail();
                        session.note("edited copy appended; original marked deleted ($ purges)");
                    }),
                );
            }
            None => {
                if let Err(err) = maildir::replace_content(path, edited) {
                    self.error(format!("cannot write message: {err:#}"));
                    return;
                }
                self.rescan();
                self.note("message edited");
            }
        }
    }

    /// Open the selected message: the body if it is not here yet,
    /// then the view, which the front end is asked to show.
    pub fn open_message(&mut self) {
        let Some(path) = self.selected_path() else {
            return;
        };
        if !self.have_bodies(std::slice::from_ref(&path), Again::View) {
            return;
        }
        self.mark_read();
        match self.load_view(&path) {
            Ok(view) => {
                let view = self.display_filtered(view);
                self.requests
                    .push_back(Request::ShowMessage(Box::new(view)))
            }
            Err(err) => self.error(format!("cannot open message: {err:#}")),
        }
    }

    /// The body of a cached IMAP message that holds headers only,
    /// fetched now and waited for. Anything that reads a message's
    /// body comes through here first; a header-only file read as the
    /// message gives an empty body, and a reply quoting nothing.
    pub(crate) fn fetch_body(&mut self, path: &Path) -> Result<()> {
        if self.imap().is_none() || !remote::is_partial(path) {
            return Ok(());
        }
        // One connection, one conversation: whatever the tick has in
        // flight is collected first, so the answer waited for is this
        // job's own.
        self.settle();
        if !remote::is_partial(path) {
            return Ok(());
        }
        if let Backend::Imap { imap, .. } = &mut self.backend {
            imap.blocking(Job::FetchBodies(vec![path.to_path_buf()]))
                .context("cannot fetch message")?;
        }
        self.count_body_lines(std::slice::from_ref(&path.to_path_buf()));
        Ok(())
    }

    /// The bodies of these messages are here now: %l can show their
    /// line counts.
    pub(crate) fn count_body_lines(&mut self, paths: &[PathBuf]) {
        for m in self
            .msgs
            .iter_mut()
            .filter(|m| paths.contains(&m.env.file.path))
        {
            if let Ok(raw) = std::fs::read(&m.env.file.path) {
                m.env.lines = Some(message::body_lines(&raw));
            }
        }
    }

    /// Fetch (IMAP), parse, and PGP-process a message the way the
    /// pager shows it.
    pub fn load_view(&mut self, path: &Path) -> Result<message::MessageView> {
        self.fetch_body(path)?;
        let mut view = message::load_with(path, &self.display)?;
        // PGP messages: decrypt/verify via gpg, prepend the verdict
        // line to whatever body ends up shown.
        if let Ok(raw) = std::fs::read(path)
            && let Some(p) = pgp::view(&self.config.pgp, &raw)
        {
            // The opened message is a MIME tree of its own: render it
            // whole, so attachments inside encrypted mail are
            // announced like any others. Its header fields are the
            // protected ones where the sender protected any: the real
            // subject for the "..." outside.
            if let Some(opened) = &p.opened {
                view.body = message::render_entity(opened, &self.display);
                if let Ok(inner) = message::load_bytes(opened, &self.display) {
                    view.brief = inner.brief;
                    view.all = inner.all;
                }
                self.learn_opened(path, opened, &view.all);
            }
            self.keep_opened(path, p.opened.unwrap_or(raw));
            view.body = format!("{}\n\n{}", p.note, view.body);
        }
        Ok(view)
    }

    /// mutt's $display_filter: the body the pager is about to show,
    /// through a command. Only the pager's: print, a decoded pipe and
    /// decode-save keep the text unfiltered, as in mutt.
    pub(crate) fn display_filtered(
        &mut self,
        mut view: message::MessageView,
    ) -> message::MessageView {
        if let Some(command) = self.config.mail.display_filter.clone()
            && !command.trim().is_empty()
        {
            match message::filter_text(&command, &view.body) {
                Ok(text) => view.body = text,
                Err(err) => self.error(format!("display_filter: {err:#}")),
            }
        }
        view
    }

    /// The message at `path` as rmut reads it: decrypted, when it is
    /// encrypted and gpg can open it, else the file as it stands. What
    /// the pager shows, a reply quotes and the attachment menu lists
    /// all come from here, so they agree.
    pub fn readable(&mut self, path: &Path) -> Result<Vec<u8>> {
        self.fetch_body(path)?;
        let stamp = std::fs::metadata(path).map(|m| (m.len(), m.modified().ok()));
        if let (Some(kept), Ok(stamp)) = (&self.opened, &stamp)
            && kept.key == mail_key(path)
            && (kept.size, kept.mtime) == *stamp
        {
            return Ok(kept.bytes.clone());
        }
        let raw = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let bytes = match pgp::view(&self.config.pgp, &raw) {
            Some(pgp::View {
                opened: Some(opened),
                ..
            }) => {
                if let Ok(inner) = message::load_bytes(&opened, &self.display) {
                    self.learn_opened(path, &opened, &inner.all);
                }
                opened
            }
            Some(_) => raw,
            // Not PGP at all: nothing worth keeping.
            None => return Ok(raw),
        };
        self.keep_opened(path, bytes.clone());
        Ok(bytes)
    }

    pub(crate) fn keep_opened(&mut self, path: &Path, bytes: Vec<u8>) {
        self.opened = std::fs::metadata(path).ok().map(|m| Decrypted {
            key: mail_key(path),
            size: m.len(),
            mtime: m.modified().ok(),
            bytes,
        });
    }

    /// What a decrypted message tells the rest of rmut: its body, for
    /// `~b`, and its subject when the sender protected it, for the
    /// index and a reply: in memory, and in the header cache too with
    /// save_protected_subject (mutt's $crypt_protected_headers_save).
    pub(crate) fn learn_opened(&mut self, path: &Path, opened: &[u8], all: &[(String, String)]) {
        if let Ok(body) = message::body_text_in(opened) {
            self.decrypted.insert(mail_key(path), body);
        }
        let subject = all
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("Subject"))
            .map(|(_, value)| value.clone());
        if let Some(subject) = subject
            && let Some(m) = self.msgs.iter_mut().find(|m| m.env.file.path == path)
            && m.env.subject != subject
        {
            m.env.subject = subject;
            if self.config.pgp.save_protected_subject {
                hdrcache::remember_subject(
                    &self.dir,
                    &self.config.cache_base(),
                    &m.env.file,
                    &m.env.subject,
                );
            }
        }
    }

    /// The attachment menu's leaves of the message at `path`, read
    /// through `readable`.
    pub fn parts(&mut self, path: &Path) -> Result<Vec<message::Part>> {
        message::parts_in(&self.readable(path)?)
    }

    /// Decoded bytes of one leaf, as `parts` counts them.
    pub fn part_bytes(&mut self, path: &Path, index: usize) -> Result<Vec<u8>> {
        message::part_bytes_in(&self.readable(path)?, index)
    }

    /// Decoded text of one leaf, as `parts` counts them.
    pub fn part_text(&mut self, path: &Path, index: usize) -> Result<String> {
        message::part_text_in(&self.readable(path)?, index)
    }

    /// An attached message (message/rfc822), as `parts` counts them,
    /// the way the pager shows a message: its weeded header fields
    /// over its rendered body, as mutt's view-attach shows one. Read
    /// through `readable`, so one that was encrypted shows in the
    /// clear.
    pub fn part_message(&mut self, path: &Path, index: usize) -> Result<message::MessageView> {
        let bytes = self.part_bytes(path, index)?;
        message::load_bytes(&bytes, &self.display).context("parsing the attached message")
    }

    /// One leaf through a filter command, as `parts` counts them.
    pub fn filter_part(&mut self, path: &Path, index: usize, command: &str) -> Result<String> {
        message::filter_part_in(&self.readable(path)?, index, command)
    }

    /// The text body a reply or a forward quotes.
    pub fn body_text(&mut self, path: &Path) -> Result<String> {
        message::body_text_in(&self.readable(path)?)
    }

    /// The message as the pager shows it: brief (weeded) headers and
    /// the decoded body. Used by print, decode-save/copy, and a
    /// decoded pipe.
    pub(crate) fn displayed_text(&mut self, i: usize) -> Result<String> {
        let path = self.msgs[i].env.file.path.clone();
        let view = self.load_view(&path).context("cannot decode")?;
        let mut text = String::new();
        for (name, value) in &view.brief {
            let _ = writeln!(text, "{name}: {value}");
        }
        text.push('\n');
        text += &view.body;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Ok(text)
    }

    /// Pipe the message to the print command (lpr by default). mutt's
    /// $print_decode (on) prints the decoded form; $print_split runs
    /// the command once per message.
    pub fn print_current(&mut self, tagged: bool) {
        let paths = self.target_paths(tagged);
        if !self.have_bodies(&paths, Again::Print { tagged }) {
            return;
        }
        let targets = self.op_targets(tagged);
        if targets.is_empty() {
            return;
        }
        let command = self
            .config
            .mail
            .print
            .clone()
            .unwrap_or_else(|| "lpr".into());
        let decode = self.config.mail.print_decode();
        let split = self.config.mail.print_split();
        let n = targets.len();
        match self.run_over(&targets, &command, decode, split, "\n") {
            Ok(()) => self.note(match n {
                1 => format!("printed via {command}"),
                _ => format!("printed {n} messages via {command}"),
            }),
            Err(err) => self.error(format!("print failed: {err:#}")),
        }
    }

    /// The bytes of one message for pipe/print/save: decoded (as the
    /// pager shows it) or raw.
    pub(crate) fn op_one_bytes(&mut self, i: usize, decode: bool) -> Result<Vec<u8>> {
        if decode {
            self.displayed_text(i).map(String::into_bytes)
        } else {
            self.message_bytes(i)
                .map(|mut b| {
                    if !b.ends_with(b"\n") {
                        b.push(b'\n');
                    }
                    b
                })
                .context("cannot read the message")
        }
    }

    /// Run `command` over the targets: once per message when `split`,
    /// else once over them all joined by `sep` (mutt's $pipe_split /
    /// $pipe_sep, and the same for print).
    pub(crate) fn run_over(
        &mut self,
        targets: &[usize],
        command: &str,
        decode: bool,
        split: bool,
        sep: &str,
    ) -> Result<()> {
        if split {
            for &i in targets {
                let bytes = self.op_one_bytes(i, decode)?;
                pipe_to(command, &bytes)?;
            }
            return Ok(());
        }
        let mut all: Vec<u8> = Vec::new();
        for (n, &i) in targets.iter().enumerate() {
            if n > 0 {
                all.extend_from_slice(sep.as_bytes());
            }
            all.extend_from_slice(&self.op_one_bytes(i, decode)?);
        }
        pipe_to(command, &all)
    }
}
