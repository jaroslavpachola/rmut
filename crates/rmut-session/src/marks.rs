//! Tagging, marking and undo: which messages an operation acts on,
//! the marks themselves, and the steps undo walks back.

use super::*;
use std::fmt::Write as _;

impl Session {
    /// What a deletion has to respect: mutt's $flag_safe (a flagged
    /// message stays) and $delete_untag (the mark takes the tag off).
    pub fn delete_rules(&self) -> DeleteRules {
        DeleteRules {
            flag_safe: self.config.mail.flag_safe,
            untag: self.config.mail.delete_untag(),
        }
    }

    /// Apply `f` to every tagged message, marking them dirty.
    pub fn each_tagged(&mut self, what: &str, f: impl Fn(&mut Msg)) {
        let tagged: Vec<usize> = (0..self.msgs.len())
            .filter(|&i| self.msgs[i].env.tagged)
            .collect();
        self.push_undo(what, &tagged);
        for &i in &tagged {
            let m = &mut self.msgs[i];
            f(m);
            m.dirty = true;
        }
        self.note(format!("applied to {} tagged message(s)", tagged.len()));
    }

    /// The messages an operation applies to: the tagged set when `;`
    /// asked for it, otherwise the one under the cursor. Tagged means
    /// tagged anywhere, limit or no limit, like the other tagged ops.
    pub fn op_targets(&self, tagged: bool) -> Vec<usize> {
        if tagged {
            return (0..self.msgs.len())
                .filter(|&i| self.msgs[i].env.tagged)
                .collect();
        }
        self.visible.get(self.sel).copied().into_iter().collect()
    }

    /// Set one mark on message `i`, whatever the cursor and the tags
    /// say: the building block of anything that acts on a list of
    /// messages of its own (a rule's matches). A mark is set, never
    /// toggled, and no undo step is pushed: the caller takes one for
    /// the whole list first. Whether the message changed.
    pub fn set_mark(&mut self, i: usize, mark: &Mark) -> bool {
        let rules = self.delete_rules();
        let Some(m) = self.msgs.get_mut(i) else {
            return false;
        };
        match mark {
            // A tag is the session's own: nothing for the sync.
            Mark::Tag if !m.env.tagged => {
                m.env.tagged = true;
                return true;
            }
            Mark::Flag if !m.env.file.flags.flagged => {
                m.env.file.flags.flagged = true;
            }
            Mark::Read if !m.env.file.flags.seen || m.env.file.is_new => {
                m.env.file.flags.seen = true;
                m.env.file.is_new = false;
            }
            // A deletion or a move already pending stays as it is.
            Mark::Delete if !m.env.file.flags.deleted && rules.mark(m) => {}
            Mark::Move(to) if !m.env.file.flags.deleted && rules.mark(m) => {
                m.refile = Some(to.clone());
            }
            Mark::Flag | Mark::Read | Mark::Tag | Mark::Delete | Mark::Move(_) => return false,
        }
        m.dirty = true;
        true
    }

    /// Where a move to `to` would go from this mailbox, as
    /// [`Mark::Move`] wants it, or why it cannot: `=name` under
    /// $folder, then a local mailbox for a local one and a folder of
    /// the open account for an IMAP one, as a save has it, and never
    /// the open mailbox itself.
    pub fn move_target(&self, to: &str) -> Result<String, String> {
        let spec = self.expand_folder(to.trim());
        if spec.is_empty() {
            return Err("no mailbox given".into());
        }
        if spec.starts_with(['=', '+']) {
            return Err(format!("{spec} needs folder set in [mail]"));
        }
        match (remote::parse_spec(&spec), self.imap()) {
            (Some((account, folder)), Some(imap)) if imap.facts.account.name == account => {
                match folder == imap.facts.mailbox {
                    true => Err(format!("{spec} is the open mailbox")),
                    false => Ok(format!("imap:{account}/{folder}")),
                }
            }
            (Some(_), Some(_)) => Err("can only move to a folder of the open account".into()),
            (Some(_), None) => Err("a local mailbox moves to a local mailbox only".into()),
            (None, Some(_)) => {
                Err("an IMAP mailbox moves to a folder of its account (imap:account/folder)".into())
            }
            (None, None) => match expand_tilde(&spec) == self.dir || spec == self.title {
                true => Err(format!("{spec} is the open mailbox")),
                false => Ok(spec),
            },
        }
    }

    /// Remember `indices` as they stand, so `z` can put them back.
    /// Steps with nothing in them are not worth a slot.
    pub fn push_undo(&mut self, what: &str, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        let marks = indices.iter().map(|&i| self.mark(i)).collect();
        self.push_undo_step(UndoStep {
            what: what.to_string(),
            marks,
            sel: self.selected_path(),
            created: Vec::new(),
            note: None,
            rewritten: Vec::new(),
        });
    }

    /// What undo would take back now, in a word or two for a menu: a
    /// held send first, as undo does, else the last step; None with
    /// nothing to undo.
    pub fn undo_what(&self) -> Option<String> {
        if !self.outbox.is_empty() {
            return Some("send".into());
        }
        self.undo.back().map(|step| step.what.clone())
    }

    pub fn push_undo_step(&mut self, step: UndoStep) {
        self.undo_marks += step.marks.len();
        self.undo.push_back(step);
        // Oldest first out, on either bound.
        while self.undo.len() > UNDO_MAX_STEPS
            || (self.undo.len() > 1 && self.undo_marks > UNDO_MAX_MARKS)
        {
            if let Some(old) = self.undo.pop_front() {
                self.undo_marks -= old.marks.len();
            }
        }
    }

    pub fn mark(&self, i: usize) -> MsgMark {
        let m = &self.msgs[i];
        MsgMark {
            path: m.env.file.path.clone(),
            flags: m.env.file.flags,
            is_new: m.env.file.is_new,
            tagged: m.env.tagged,
            dirty: m.dirty,
            purge: m.purge,
            refile: m.refile.clone(),
        }
    }

    /// Walk back the last step: the marks it saved go back onto the
    /// messages that still carry those paths, and any file it created
    /// is removed. Writing the mailbox drops the stack, so a step here
    /// is always one that has not reached disk.
    /// Walk back the last step on the stack.
    pub fn undo_last(&mut self) {
        let Some(step) = self.undo.pop_back() else {
            self.note("nothing to undo");
            return;
        };
        self.undo_marks -= step.marks.len();
        let mut restored = 0usize;
        let mut rewrite_failed = Vec::new();
        let mut resort = false;
        for (path, bytes) in &step.rewritten {
            let at = self.msgs.iter().position(|m| &m.env.file.path == path);
            let put_back = maildir::replace_content(path, bytes).and_then(|()| match at {
                Some(i) => self.reread(i, bytes.len() as u64),
                None => Ok(()),
            });
            match put_back {
                Ok(()) => resort = true,
                Err(err) => rewrite_failed.push(format!("{}: {err:#}", path.display())),
            }
        }
        if resort {
            let keep = step.sel.clone();
            self.resort(keep);
        }
        let by_path: HashMap<&Path, usize> = self
            .msgs
            .iter()
            .enumerate()
            .map(|(i, m)| (m.env.file.path.as_path(), i))
            .collect();
        let mut wanted: Vec<(usize, MsgMark)> = Vec::new();
        for mark in &step.marks {
            if let Some(&i) = by_path.get(mark.path.as_path()) {
                wanted.push((i, mark.clone()));
            }
        }
        for (i, mark) in wanted {
            let m = &mut self.msgs[i];
            m.env.file.flags = mark.flags;
            m.env.file.is_new = mark.is_new;
            m.env.tagged = mark.tagged;
            m.dirty = mark.dirty;
            m.purge = mark.purge;
            m.refile = mark.refile;
            restored += 1;
        }
        let mut failed = rewrite_failed;
        for path in &step.created {
            if let Err(err) = std::fs::remove_file(path) {
                failed.push(format!("{}: {err}", path.display()));
            }
        }
        if let Some(vi) = step.sel.and_then(|p| {
            self.visible
                .iter()
                .position(|&i| self.msgs[i].env.file.path == p)
        }) {
            self.sel = vi;
        }
        let mut note = format!("undone: {} ({restored} message(s))", step.what);
        if let Some(extra) = &step.note {
            let _ = write!(note, "; {extra}");
        }
        if !failed.is_empty() {
            self.error(format!("{note}; could not remove {}", failed.join("; ")));
        } else {
            self.note(note);
        }
    }

    /// The raw message on disk, fetched first when the IMAP cache
    /// holds headers only.
    pub fn message_bytes(&mut self, i: usize) -> Option<Vec<u8>> {
        let path = self.msgs.get(i)?.env.file.path.clone();
        if let Err(err) = self.fetch_body(&path) {
            self.error(format!("{err:#}"));
            return None;
        }
        match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(err) => {
                self.error(format!("cannot read message: {err}"));
                None
            }
        }
    }

    /// The selected message's raw bytes, completing a header-only IMAP
    /// cache file first. Failures land in the status line.
    pub fn full_message_bytes(&mut self) -> Option<Vec<u8>> {
        let &i = self.visible.get(self.sel)?;
        self.message_bytes(i)
    }

    /// mark-all-read (Alt+a): every unread message in the mailbox
    /// marked seen, one undo step. mutt spells this as tag-pattern
    /// gymnastics; here it is a function of its own.
    pub fn mark_all_read(&mut self) {
        if self.deny_readonly() {
            return;
        }
        let targets: Vec<usize> = (0..self.msgs.len())
            .filter(|&i| {
                let f = &self.msgs[i].env.file;
                !f.flags.seen || f.is_new
            })
            .collect();
        if targets.is_empty() {
            self.note("no unread messages");
            return;
        }
        self.push_undo("mark all read", &targets);
        for &i in &targets {
            let m = &mut self.msgs[i];
            m.env.file.flags.seen = true;
            m.env.file.is_new = false;
            m.dirty = true;
        }
        self.note(format!("{} marked read", targets.len()));
    }

    /// The messages the last new-mail announcement in this mailbox
    /// was about, handed over once: a front end keeps them with the
    /// desktop notice it shows.
    pub fn take_arrivals(&mut self) -> Vec<Arrival> {
        std::mem::take(&mut self.arrivals)
    }

    /// Mark these arrivals read, as one undo step: a desktop notice's
    /// "Mark read". One that has gone since (deleted, or the mailbox
    /// changed) is passed over.
    pub fn mark_arrivals_read(&mut self, arrivals: &[Arrival]) {
        if self.deny_readonly() {
            return;
        }
        let mut targets: Vec<usize> = arrivals
            .iter()
            .filter_map(|a| {
                self.msgs
                    .iter()
                    .position(|m| m.env.file.path == a.path)
                    .or_else(|| {
                        let id = a.msg_id.as_ref()?;
                        self.msgs
                            .iter()
                            .position(|m| m.env.msg_id.as_ref() == Some(id))
                    })
            })
            .filter(|&i| {
                let f = &self.msgs[i].env.file;
                !f.flags.seen || f.is_new
            })
            .collect();
        targets.sort_unstable();
        targets.dedup();
        if targets.is_empty() {
            self.note("nothing left to mark read");
            return;
        }
        self.push_undo("mark read", &targets);
        for &i in &targets {
            let m = &mut self.msgs[i];
            m.env.file.flags.seen = true;
            m.env.file.is_new = false;
            m.dirty = true;
        }
        self.note(format!("{} marked read", targets.len()));
    }

    /// Tag every visible message between the two positions
    /// (inclusive, either order): the pointer's range gesture
    /// (shift+click in the window). One undo step, like any sweep.
    pub fn tag_span(&mut self, a: usize, b: usize) {
        if self.visible.is_empty() {
            return;
        }
        let last = self.visible.len() - 1;
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        let (lo, hi) = (lo.min(last), hi.min(last));
        let targets: Vec<usize> = self.visible[lo..=hi].to_vec();
        self.push_undo("tag", &targets);
        for &i in &targets {
            self.msgs[i].env.tagged = true;
        }
        self.note(format!("{} tagged", targets.len()));
    }

    /// mutt's $mark_old (on by default): when leaving the mailbox,
    /// unread new mail ages to old: moved out of new/ without the
    /// seen flag, shown as O and no longer counted as new.
    pub fn mark_old_unread(&mut self) {
        if self.read_only || !self.config.mail.mark_old() {
            return;
        }
        for m in &mut self.msgs {
            if m.env.file.is_new
                && !m.env.file.flags.seen
                && !m.env.file.flags.deleted
                && let Ok(path) = maildir::store_flags(&m.env.file)
            {
                m.env.file.path = path;
                m.env.file.is_new = false;
            }
        }
    }
}
