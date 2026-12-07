//! Postponed drafts: where they are kept, postponing one, recalling
//! it, and the draft's own header lines.

use super::*;

impl Session {
    pub fn postponed_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = self
            .config
            .mail
            .postponed
            .as_deref()
            .map(expand_tilde)
            .filter(|p| p.join("cur").is_dir())
        {
            return Some(dir);
        }
        if !self.in_cache() {
            return maildir::find_special(&self.dir, &["drafts", "postponed", "rmut-postponed"]);
        }
        // An IMAP, mbox or notmuch mirror is a cache: nothing in or
        // beside it is safe (a clear takes it, and the Drafts beside
        // an IMAP folder is a mirror the server never hears from).
        // Drafts older rmut put in one come along on first look.
        let dir = postponed_fallback();
        let legacy = self.dir.join(".rmut-postponed");
        if legacy.join("cur").is_dir() && maildir::create(&dir).is_ok() {
            for file in maildir::scan(&legacy).unwrap_or_default() {
                if let Some(name) = file.path.file_name() {
                    let _ = std::fs::rename(&file.path, dir.join("cur").join(name));
                }
            }
        }
        Some(dir).filter(|d| d.join("cur").is_dir())
    }

    /// Whether this mailbox is one of rmut's mirrors under the cache.
    pub(crate) fn in_cache(&self) -> bool {
        self.dir.starts_with(remote::cache_base())
    }

    pub fn has_postponed(&self) -> bool {
        self.postponed_dir()
            .and_then(|d| maildir::scan(&d).ok())
            .is_some_and(|files| !files.is_empty())
    }

    /// R132: the postponed drafts marked in the recall list, gone. Only
    /// files of the postponed folder (its cur/ and new/) are removed;
    /// any other path is left alone. Says how many went; how many.
    pub fn delete_postponed(&mut self, paths: &[PathBuf]) -> usize {
        let Some(dir) = self.postponed_dir() else {
            return 0;
        };
        let inside = |p: &PathBuf| {
            ["cur", "new"]
                .iter()
                .any(|sub| p.parent() == Some(dir.join(sub).as_path()))
        };
        let mut gone = 0;
        let mut failed = None;
        for path in paths.iter().filter(|p| inside(p)) {
            match std::fs::remove_file(path) {
                Ok(()) => gone += 1,
                Err(err) => failed = Some(format!("cannot delete {}: {err}", path.display())),
            }
        }
        match failed {
            Some(err) => self.error(err),
            None => self.note(match gone {
                1 => "1 postponed draft deleted".to_string(),
                n => format!("{n} postponed drafts deleted"),
            }),
        }
        gone
    }

    /// mutt's postpone: the draft goes to the postponed maildir,
    /// headers and all, ready for a recall.
    pub fn postpone_draft(&mut self, compose_state: Compose) {
        let target = match self.postponed_dir() {
            Some(d) => Ok(d),
            None => {
                let d = match self.in_cache() {
                    true => postponed_fallback(),
                    false => self.dir.join(".rmut-postponed"),
                };
                maildir::create(&d).map(|()| d)
            }
        };
        let security = compose_state.security;
        let opportunistic = compose_state.opportunistic;
        let result = target.and_then(|dir| {
            // The full message, headers included, so the recall (and
            // the postponed picker's subject) sees them, and mutt's
            // X-Mutt-PGP line for the security it had.
            let text = with_pgp_line(&draft_full(&compose_state)?, security, opportunistic);
            // mutt's $postpone_encrypt: a draft that will go out
            // encrypted is not kept in clear meanwhile. The headers
            // stay readable, for the postponed list.
            let text = match self.config.pgp.postpone_encrypt && security.encrypts() {
                true => {
                    let me = self.postpone_key(&text)?;
                    pgp::encrypt_message(&self.config.pgp, &[me], false, &text, false)?
                }
                false => text,
            };
            let bytes = text.into_bytes();
            let flags = maildir::Flags {
                draft: true,
                seen: true,
                ..Default::default()
            };
            maildir::deliver(&dir, &bytes, flags)
        });
        match result {
            Ok(path) => {
                let _ = std::fs::remove_file(&compose_state.path);
                self.note(format!("postponed to {}", path.display()));
            }
            Err(err) => {
                self.error(format!(
                    "postpone failed: {err:#}; draft at {}",
                    compose_state.path.display()
                ));
            }
        }
    }

    /// Whose key a postponed draft is encrypted to: the sign key when
    /// one is set, else the draft's From (through a crypt-hook).
    pub(crate) fn postpone_key(&self, text: &str) -> Result<String> {
        if let Some(key) = &self.config.pgp.sign_key {
            return Ok(key.clone());
        }
        let from = compose::from_address(text)
            .or_else(|| {
                let line = self.current_identity(&[]).from_line()?;
                compose::bare_address(&line)
            })
            .context("no From address to encrypt the postponed draft to")?;
        Ok(self.crypt_key_for(&from).unwrap_or(from))
    }

    /// A postponed draft as text again: decrypted when it was stored
    /// encrypted ($postpone_encrypt), its X-Mutt-PGP line taken out
    /// and read back as the security it had.
    pub(crate) fn recalled_text(
        &mut self,
        raw: Vec<u8>,
    ) -> Result<(String, Option<(Security, bool)>)> {
        let text = match pgp::classify(&raw).encrypted {
            false => String::from_utf8_lossy(&raw).into_owned(),
            true => {
                let opened = pgp::view(&self.config.pgp, &raw)
                    .and_then(|v| v.opened.ok_or(v.note).ok())
                    .context("cannot decrypt the postponed draft")?;
                let head: Vec<&str> = std::str::from_utf8(&opened)
                    .unwrap_or_default()
                    .split("\n\n")
                    .next()
                    .unwrap_or_default()
                    .lines()
                    .collect();
                // The fields encryption put there go again, folded
                // lines with them.
                let mut kept = Vec::new();
                let mut skip = false;
                for line in head {
                    let line = line.trim_end_matches('\r');
                    if !line.starts_with([' ', '\t']) {
                        let name = line
                            .split(':')
                            .next()
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        skip = name.starts_with("content-") || name == "mime-version";
                    }
                    if !skip {
                        kept.push(line);
                    }
                }
                let body = message::body_text_in(&opened)?.replace("\r\n", "\n");
                format!("{}\n\n{body}", kept.join("\n"))
            }
        };
        Ok(take_pgp_line(&text))
    }

    /// A postponed draft read back into a compose state, for the
    /// front end to hand to the editor. None when it cannot be read.
    pub fn recall_file(&mut self, source: PathBuf) -> Option<Compose> {
        let result = std::fs::read(&source)
            .map_err(anyhow::Error::from)
            .and_then(|raw| self.recalled_text(raw))
            .and_then(|(content, security)| {
                self.stage_draft(&content).map(|staged| (staged, security))
            });
        match result {
            Ok(((path, hidden_head), security)) => {
                let (security, opportunistic) = security.unwrap_or_else(|| {
                    let security = self.default_security();
                    (security, self.opportunistic_for(security))
                });
                Some(Compose {
                    path,
                    recall_source: Some(source),
                    security,
                    attach: None,
                    hidden_head,
                    fcc: None,
                    opportunistic,
                })
            }
            Err(err) => {
                self.error(format!("cannot recall: {err:#}"));
                None
            }
        }
    }

    /// The draft's header block, wherever it currently lives.
    pub fn draft_head(&self) -> String {
        let Some(c) = &self.drafting.draft else {
            return String::new();
        };
        match &c.hidden_head {
            Some(head) => head.clone(),
            None => {
                let text = std::fs::read_to_string(&c.path).unwrap_or_default();
                match text.split_once("\n\n") {
                    Some((head, _)) => head.to_string(),
                    None => text.trim_end().to_string(),
                }
            }
        }
    }

    /// Rewrite the draft's header block in place (hidden or in-file).
    pub fn edit_draft_head(&mut self, f: impl Fn(&str) -> String) {
        let Some(c) = &mut self.drafting.draft else {
            return;
        };
        match &mut c.hidden_head {
            Some(head) => *head = f(head),
            None => {
                if let Ok(text) = std::fs::read_to_string(&c.path) {
                    let (head, body) = compose::head_body(&text);
                    let _ = std::fs::write(&c.path, format!("{}\n\n{body}", f(head)));
                }
            }
        }
    }

    /// Replace (or add, or with an empty value drop) one header.
    pub fn set_draft_header(&mut self, name: &str, value: &str) {
        let value = value.trim().to_string();
        let name = name.to_string();
        self.edit_draft_head(|head| {
            let mut lines: Vec<&str> = head
                .lines()
                .filter(|l| {
                    !l.split_once(':')
                        .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(&name))
                })
                .collect();
            let added = format!("{name}: {value}");
            if !value.is_empty() {
                lines.push(&added);
            }
            lines.join("\n")
        });
        if ["to", "cc", "bcc"].contains(&name.to_ascii_lowercase().as_str()) {
            self.opportunistic_encrypt();
        }
    }

    /// Whether a draft starting out with `security` has opportunistic
    /// encryption: on in the config, and not encrypted already.
    pub fn opportunistic_for(&self, security: Security) -> bool {
        self.config.pgp.opportunistic_encrypt && !security.encrypts()
    }

    /// mutt's $crypt_opportunistic_encrypt: the draft in hand is
    /// encrypted when gpg has a key for every recipient (a crypt-hook
    /// key standing in for its address), and not when one is missing.
    pub fn opportunistic_encrypt(&mut self) {
        if !self
            .drafting
            .draft
            .as_ref()
            .is_some_and(|c| c.opportunistic)
        {
            return;
        }
        let head = self.draft_head();
        let mut recipients = Vec::new();
        for name in ["To", "Cc", "Bcc"] {
            if let Some(value) = header_value(&head, name) {
                recipients.extend(compose::addresses(&value));
            }
        }
        let mut all = !recipients.is_empty();
        for address in recipients {
            if !all {
                break;
            }
            let key = self.crypt_key_for(&address).unwrap_or(address);
            all = match self.key_known.get(&key) {
                Some(&known) => known,
                None => {
                    let known = pgp::can_encrypt_to(&self.config.pgp, &key);
                    self.key_known.insert(key, known);
                    known
                }
            };
        }
        if let Some(c) = &mut self.drafting.draft {
            c.security = c.security.with_encrypt(all);
        }
    }

    pub fn draft_header(&self, name: &str) -> String {
        header_value(&self.draft_head(), name).unwrap_or_default()
    }
}
