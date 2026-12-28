//! What the index shows and in what order: sorting, threads (folding,
//! breaking, linking), labels, limits and searches.

use super::*;

/// A stable sort on a key worked out once per message; reversed, the
/// order of equal keys is kept, as a reversed comparison keeps it.
fn sort_cached<K: Ord>(msgs: &mut [Msg], rev: bool, key: impl Fn(&Msg) -> K) {
    match rev {
        true => msgs.sort_by_cached_key(|m| std::cmp::Reverse(key(m))),
        false => msgs.sort_by_cached_key(key),
    }
}

impl Session {
    /// Rebuild `visible` from the limit and collapsed threads, keeping
    /// the selection on the message at `keep` when still visible.
    pub fn rebuild_visible(&mut self, keep: Option<PathBuf>) {
        let mut visible = Vec::with_capacity(self.msgs.len());
        let positions = self.positions();
        for (i, pos) in positions.iter().enumerate() {
            let limit_ok = match &self.limit {
                Some((_, patterns)) => self.env_matches_at(patterns, &self.msgs[i].env, *pos, i),
                None => true,
            };
            if !limit_ok {
                continue;
            }
            if self.limit.is_none() && self.sort == SortKey::Threads && self.depth_of(i) > 0 {
                let root = self.root_of(i);
                if self.collapsed.contains(&self.msgs[root].env.file.path) {
                    continue;
                }
            }
            visible.push(i);
        }
        self.visible = visible;
        self.sel = keep
            .and_then(|p| {
                self.visible
                    .iter()
                    .position(|&i| self.msgs[i].env.file.path == p)
            })
            .unwrap_or_else(|| self.visible.len().saturating_sub(1));
    }

    pub fn apply_sort(&mut self) {
        let keep = self.selected_path();
        self.resort(keep);
    }

    pub(crate) fn resort(&mut self, keep: Option<PathBuf>) {
        if self.sort == SortKey::Threads {
            // mutt's $sort_aux: which end of a thread decides where
            // it sits, and which way round the threads go.
            let order = self
                .config
                .index
                .sort_aux
                .as_deref()
                .map(thread::ThreadOrder::parse)
                .unwrap_or_default();
            // mutt's $strict_threads / $sort_re: unless told otherwise,
            // a root whose subject repeats one already here joins it,
            // which is the only thing that threads mail sent without
            // References at all.
            let items = {
                let fallback =
                    (!self.config.index.strict_threads()).then(|| thread::SubjectFallback {
                        reply_re: &self.reply_re,
                        sort_re: self.config.index.sort_re(),
                    });
                let envs: Vec<&Envelope> = self.msgs.iter().map(|m| &m.env).collect();
                thread::thread_with(&envs, order, fallback.as_ref())
            };
            let mut old: Vec<Option<Msg>> = self.msgs.drain(..).map(Some).collect();
            let mut new_pos = vec![0usize; old.len()];
            for (pos, item) in items.iter().enumerate() {
                new_pos[item.index] = pos;
            }
            self.msgs = items
                .iter()
                .map(|item| {
                    old[item.index]
                        .take()
                        .expect("thread order is a permutation")
                })
                .collect();
            self.thread = items
                .iter()
                .map(|item| ThreadInfo {
                    depth: item.depth,
                    root: new_pos[item.root],
                    pseudo: item.pseudo,
                    ..ThreadInfo::default()
                })
                .collect();
            self.sort_rev = false;
            self.index_threads();
        } else {
            let (sort, rev) = (self.sort, self.sort_rev);
            let dir = |ord: std::cmp::Ordering| if rev { ord.reverse() } else { ord };
            // The keys that cost an allocation (lowercased, stripped)
            // are worked out once per message, not twice per
            // comparison; the cheap ones compare in place.
            match sort {
                SortKey::Date => self.msgs.sort_by(|a, b| dir(a.env.date.cmp(&b.env.date))),
                SortKey::From => sort_cached(&mut self.msgs, rev, |m| m.env.from.to_lowercase()),
                SortKey::Subject => {
                    sort_cached(&mut self.msgs, rev, |m| subject_key(&m.env.subject))
                }
                SortKey::Size => self
                    .msgs
                    .sort_by(|a, b| dir(a.env.file.size.cmp(&b.env.file.size))),
                // Unlabelled sorts last, as mutt has it.
                SortKey::Label => sort_cached(&mut self.msgs, rev, |m| {
                    let l = m.env.label.as_deref().unwrap_or_default().to_lowercase();
                    (l.is_empty(), l)
                }),
                SortKey::To => sort_cached(&mut self.msgs, rev, |m| {
                    m.env
                        .to
                        .first()
                        .map(|to| to.to_lowercase())
                        .unwrap_or_default()
                }),
                SortKey::Unsorted => self.msgs.sort_by(|a, b| {
                    dir(a
                        .env
                        .file
                        .path
                        .file_name()
                        .cmp(&b.env.file.path.file_name()))
                }),
                SortKey::Threads => unreachable!(),
            }
            self.thread = (0..self.msgs.len()).map(ThreadInfo::alone).collect();
            self.index_threads();
        }
        self.rebuild_visible(keep);
    }

    /// Parent, children and members from the depth-first layout: a
    /// message's parent is the last one before it a level up.
    pub(crate) fn index_threads(&mut self) {
        self.thread
            .resize_with(self.msgs.len(), ThreadInfo::default);
        for t in &mut self.thread {
            t.parent = None;
            t.children.clear();
            t.members.clear();
        }
        let mut last_at_depth: Vec<usize> = Vec::new();
        for i in 0..self.thread.len() {
            let ThreadInfo { depth, root, .. } = self.thread[i];
            last_at_depth.truncate(depth);
            if let Some(&p) = last_at_depth.last() {
                self.thread[i].parent = Some(p);
                self.thread[p].children.push(i);
            }
            last_at_depth.push(i);
            self.thread[root].members.push(i);
        }
    }

    /// A message's depth in its thread; 0 outside a threaded index.
    pub(crate) fn depth_of(&self, mi: usize) -> usize {
        self.thread.get(mi).map_or(0, |t| t.depth)
    }

    /// A message's thread root; the message itself outside a threaded
    /// index.
    pub(crate) fn root_of(&self, mi: usize) -> usize {
        self.thread.get(mi).map_or(mi, |t| t.root)
    }

    /// A message's parent in its thread, if it has one.
    pub(crate) fn parent_of(&self, mi: usize) -> Option<usize> {
        self.thread.get(mi).and_then(|t| t.parent)
    }

    /// Whether the thread of the visible row `pos` is folded: what
    /// collapse-thread there would do is unfold it.
    pub fn thread_folded(&self, pos: usize) -> bool {
        self.visible.get(pos).is_some_and(|&mi| {
            let root = self.root_of(mi);
            self.collapsed.contains(&self.msgs[root].env.file.path)
        })
    }

    /// Whether any thread is folded: collapse-all then unfolds them
    /// all rather than folding the rest.
    pub fn any_folded(&self) -> bool {
        !self.collapsed.is_empty()
    }

    pub fn toggle_collapse(&mut self, all: bool) {
        if self.sort != SortKey::Threads {
            self.error("folding needs thread sort (o t)");
            return;
        }
        let mut keep;
        if all {
            keep = self.selected_path();
            if self.collapsed.is_empty() {
                // mutt's $collapse_unread: a thread holding unread
                // mail can be left open when everything else folds.
                let fold_unread = self.config.index.collapse_unread();
                self.collapsed = (0..self.msgs.len())
                    .filter(|&i| self.thread.get(i).is_some_and(|t| t.depth == 0))
                    .filter(|&i| fold_unread || !self.thread_has_unread(i))
                    .map(|i| self.msgs[i].env.file.path.clone())
                    .collect();
            } else {
                self.collapsed.clear();
            }
        } else {
            let Some(&mi) = self.visible.get(self.sel) else {
                return;
            };
            let root = self.root_of(mi);
            let path = self.msgs[root].env.file.path.clone();
            let unfolding = self.collapsed.remove(&path);
            if !unfolding {
                self.collapsed.insert(path.clone());
            }
            keep = Some(path);
            // mutt's $uncollapse_jump: land on what has not been read.
            if unfolding && self.config.index.uncollapse_jump {
                keep = self.first_unread_in_thread(root).or(keep);
            }
        }
        self.rebuild_visible(keep);
    }

    /// The next/previous visible position from the selection; mutt's
    /// next-/previous-undeleted skips messages flagged for deletion.
    pub fn step_message(&self, dir: Direction, landing: Landing) -> Option<usize> {
        let mut pos = self.sel;
        loop {
            pos = match dir {
                Direction::Next => pos + 1,
                Direction::Prev => pos.checked_sub(1)?,
            };
            let &i = self.visible.get(pos)?;
            if landing == Landing::Any || !self.msgs[i].env.file.flags.deleted {
                return Some(pos);
            }
        }
    }

    /// The messages a thread operation applies to: the selected
    /// message's whole thread, or (a subthread) the selected message
    /// and its replies. None when the index is not thread-sorted,
    /// which is also when mutt refuses.
    pub(crate) fn thread_targets(&mut self, scope: ThreadScope) -> Option<Vec<usize>> {
        if self.sort != SortKey::Threads {
            self.error("thread operations need thread sort (o t)");
            return None;
        }
        let &mi = self.visible.get(self.sel)?;
        if scope == ThreadScope::Thread {
            let root = self.root_of(mi);
            return Some(
                (0..self.msgs.len())
                    .filter(|&i| self.root_of(i) == root)
                    .collect(),
            );
        }
        // Thread sort lays the messages out depth-first, so a
        // message's replies are the run after it that stays deeper.
        let depth = self.depth_of(mi);
        let mut out = vec![mi];
        for i in (mi + 1)..self.msgs.len() {
            if self.depth_of(i) <= depth {
                break;
            }
            out.push(i);
        }
        Some(out)
    }

    /// mutt's delete-thread / undelete-thread / tag-thread and their
    /// subthread halves: one keystroke, one undo step, however many
    /// messages hang off it.
    pub fn thread_mark(&mut self, scope: ThreadScope, op: ThreadOp) {
        if op != ThreadOp::Tag && self.deny_readonly() {
            return;
        }
        let Some(&mi) = self.visible.get(self.sel) else {
            return;
        };
        let Some(targets) = self.thread_targets(scope) else {
            return;
        };
        let scope = match scope {
            ThreadScope::Thread => "thread",
            ThreadScope::Subthread => "subthread",
        };
        let (what, verb) = match op {
            ThreadOp::Delete => (format!("delete {scope}"), "deleted"),
            ThreadOp::Undelete => (format!("undelete {scope}"), "undeleted"),
            ThreadOp::Read => (format!("read {scope}"), "marked read"),
            // mutt's tag-thread follows the message under the cursor:
            // the whole thread takes the opposite of its tag.
            ThreadOp::Tag if self.msgs[mi].env.tagged => (format!("untag {scope}"), "untagged"),
            ThreadOp::Tag => (format!("tag {scope}"), "tagged"),
        };
        self.push_undo(&what, &targets);
        let want_tag = !self.msgs[mi].env.tagged;
        let rules = self.delete_rules();
        for &i in &targets {
            match op {
                ThreadOp::Delete => {
                    if rules.mark(&mut self.msgs[i]) {
                        self.msgs[i].dirty = true;
                    }
                }
                ThreadOp::Undelete => {
                    self.msgs[i].undelete();
                }
                ThreadOp::Tag => self.msgs[i].env.tagged = want_tag,
                ThreadOp::Read => {
                    let m = &mut self.msgs[i];
                    if !m.env.file.flags.seen || m.env.file.is_new {
                        m.env.file.flags.seen = true;
                        m.env.file.is_new = false;
                        m.dirty = true;
                    }
                }
            }
        }
        self.note(format!("{} {verb}", targets.len()));
        // mutt's $resolve, which is what makes deleting thread after
        // thread one repeated key; a rescue stays where it is.
        if op == ThreadOp::Delete
            && let Some(pos) = self.step_message(Direction::Next, Landing::Undeleted)
        {
            self.sel = pos;
        }
    }

    /// mutt's parent-message / root-message. A parent folded away
    /// under its root is reached as the root, which is what is on
    /// screen.
    pub fn jump_parent(&mut self, root: bool) {
        if self.sort != SortKey::Threads {
            self.error("thread operations need thread sort (o t)");
            return;
        }
        let Some(&mi) = self.visible.get(self.sel) else {
            return;
        };
        let target = if root {
            self.thread.get(mi).map(|t| t.root).filter(|&r| r != mi)
        } else {
            self.parent_of(mi)
        };
        let Some(target) = target else {
            self.error(if root {
                "already the thread root"
            } else {
                "no parent message"
            });
            return;
        };
        let tr = self.root_of(target);
        let at = self
            .visible
            .iter()
            .position(|&i| i == target)
            .or_else(|| self.visible.iter().position(|&i| i == tr));
        match at {
            Some(vi) => self.select(vi),
            None => self.error("the parent is not in the current limit"),
        }
    }

    /// Whether the selected message can have its threading headers
    /// rewritten: a threaded index, a mailbox that is written in
    /// place. IMAP and mbox keep the real message elsewhere, so the
    /// local copy is not the one to edit.
    pub(crate) fn can_rewrite(&mut self) -> bool {
        if self.deny_readonly() {
            return false;
        }
        if self.sort != SortKey::Threads {
            self.error("thread operations need thread sort (o t)");
            return false;
        }
        if self.is_mirror() {
            self.error("rewriting a message's threading is for local maildirs only");
            return false;
        }
        true
    }

    /// Write the message back with these threading headers, and read
    /// it again so the index sees the change. `broken` leaves
    /// rmut's break marker on the message, so the subject grouping
    /// keeps its hands off it. Returns the bytes it held before, for
    /// the undo.
    pub(crate) fn rewrite_thread(
        &mut self,
        i: usize,
        in_reply_to: Option<&str>,
        references: &[String],
        broken: bool,
    ) -> Result<Vec<u8>> {
        let path = self.msgs[i].env.file.path.clone();
        let old = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let new = message::with_thread_headers(&old, in_reply_to, references, broken);
        maildir::replace_content(&path, &new)?;
        self.reread(i, new.len() as u64)?;
        Ok(old)
    }

    /// Parse the message on disk again, keeping what is not in the
    /// file (the tag).
    pub(crate) fn reread(&mut self, i: usize, size: u64) -> Result<()> {
        let mut file = self.msgs[i].env.file.clone();
        file.size = size;
        let tagged = self.msgs[i].env.tagged;
        let mut env = message::envelope(file)?;
        env.tagged = tagged;
        self.msgs[i].env = env;
        Ok(())
    }

    /// mutt's break-thread: the selected message forgets its
    /// In-Reply-To and References, so the subthread under it becomes
    /// a thread of its own. The message is rewritten on disk, as
    /// mutt's mutt_break_thread has it rewritten on sync.
    pub fn break_thread(&mut self) {
        let Some(&mi) = self.visible.get(self.sel) else {
            return;
        };
        if !self.can_rewrite() {
            return;
        }
        // Nothing to break only when nothing holds it: a message the
        // subject grouping placed carries no References either, and
        // `#` is how it is taken out of that thread.
        if self.msgs[mi].env.references.is_empty() && !self.subject_threaded(mi) {
            self.note("already a thread of its own");
            return;
        }
        let path = self.msgs[mi].env.file.path.clone();
        let mut step = UndoStep {
            what: "break thread".into(),
            marks: vec![self.mark(mi)],
            sel: Some(path.clone()),
            created: Vec::new(),
            note: None,
            rewritten: Vec::new(),
        };
        match self.rewrite_thread(mi, None, &[], true) {
            Ok(old) => {
                step.rewritten.push((path.clone(), old));
                self.push_undo_step(step);
                self.resort(Some(path));
                self.note("thread broken");
            }
            Err(err) => self.error(format!("break thread: {err:#}")),
        }
    }

    /// mutt's link-threads: the tagged messages become replies to the
    /// selected one. As in mutt's link_threads, each child's headers
    /// are replaced by an In-Reply-To naming the parent, and the
    /// child is untagged.
    pub fn link_threads(&mut self) {
        let Some(&mi) = self.visible.get(self.sel) else {
            return;
        };
        if !self.can_rewrite() {
            return;
        }
        let Some(parent_id) = self.msgs[mi].env.msg_id.clone() else {
            self.error("no Message-ID to link to");
            return;
        };
        let kids: Vec<usize> = (0..self.msgs.len())
            .filter(|&i| i != mi && self.msgs[i].env.tagged)
            .collect();
        if kids.is_empty() {
            self.error("first tag the message(s) to link");
            return;
        }
        let keep = self.msgs[mi].env.file.path.clone();
        let mut step = UndoStep {
            what: "link threads".into(),
            marks: kids.iter().map(|&i| self.mark(i)).collect(),
            sel: Some(keep.clone()),
            created: Vec::new(),
            note: None,
            rewritten: Vec::new(),
        };
        let mut linked = 0usize;
        for &i in &kids {
            let path = self.msgs[i].env.file.path.clone();
            match self.rewrite_thread(i, Some(&parent_id), &[], false) {
                Ok(old) => {
                    step.rewritten.push((path, old));
                    self.msgs[i].env.tagged = false;
                    linked += 1;
                }
                Err(err) => self.error(format!("link threads: {err:#}")),
            }
        }
        if linked > 0 {
            self.push_undo_step(step);
            self.resort(Some(keep));
            self.note(format!("{linked} linked"));
        }
    }

    /// mutt's edit-label: write X-Label on every target, one undo
    /// step, and re-sort (sort=label, %y and ~y all read it). Local
    /// maildirs only, like the thread rewrites. An empty value clears
    /// the header.
    pub fn edit_label(&mut self, value: &str, tagged: bool) {
        if !self.can_rewrite_here() {
            return;
        }
        let targets = self.op_targets(tagged);
        if targets.is_empty() {
            return;
        }
        let value = value.trim();
        let new = (!value.is_empty()).then_some(value);
        let done = self.label_messages(&targets, new);
        if done > 0 {
            self.note(match new {
                Some(_) => format!("labelled {done} message(s)"),
                None => format!("label cleared on {done} message(s)"),
            });
        }
    }

    /// Write (or, with None, clear) X-Label on `targets`, one undo
    /// step, and re-sort; how many were rewritten. The caller has
    /// made sure the mailbox can be rewritten.
    pub(crate) fn label_messages(&mut self, targets: &[usize], new: Option<&str>) -> usize {
        let keep = self.selected_path();
        let mut step = UndoStep {
            what: "edit label".into(),
            marks: targets.iter().map(|&i| self.mark(i)).collect(),
            sel: keep.clone(),
            created: Vec::new(),
            note: None,
            rewritten: Vec::new(),
        };
        let mut done = 0usize;
        for &i in targets {
            let path = self.msgs[i].env.file.path.clone();
            let old = match std::fs::read(&path) {
                Ok(b) => b,
                Err(err) => {
                    self.error(format!("edit label: {err}"));
                    continue;
                }
            };
            let bytes = message::with_header(&old, "X-Label", new);
            if let Err(err) = maildir::replace_content(&path, &bytes) {
                self.error(format!("edit label: {err:#}"));
                continue;
            }
            step.rewritten.push((path, old));
            let _ = self.reread(i, bytes.len() as u64);
            done += 1;
        }
        if done > 0 {
            self.push_undo_step(step);
            self.resort(keep);
        }
        done
    }

    /// mutt's delete-entry / undelete-entry in the attachment menu:
    /// mark (or unmark) the part at `index` of the message at `path`
    /// for deletion. Refused where the message cannot be rewritten,
    /// and inside encrypted or signed mail, as in mutt. False when
    /// refused.
    pub fn mark_part(&mut self, path: &Path, index: usize, on: bool) -> bool {
        if on {
            if self.deny_readonly() {
                return false;
            }
            if self.is_mirror() {
                self.error("deleting attachments is for local maildirs only");
                return false;
            }
            let crypto = std::fs::read(path)
                .map(|raw| pgp::classify(&raw))
                .unwrap_or_default();
            if crypto.encrypted || crypto.signed {
                self.error("cannot delete attachments from encrypted or signed mail");
                return false;
            }
            let inside = self
                .parts(path)
                .ok()
                .and_then(|parts| parts.get(index).map(|p| p.depth > 0));
            if inside == Some(true) {
                self.error(
                    "a part inside an attached message cannot be deleted; delete the message whole",
                );
                return false;
            }
        }
        let marks = match &mut self.part_marks {
            Some((p, marks)) if p == path => marks,
            _ => {
                &mut self
                    .part_marks
                    .insert((path.to_path_buf(), Default::default()))
                    .1
            }
        };
        match on {
            true => marks.insert(index),
            false => marks.remove(&index),
        };
        true
    }

    /// Whether the part at `index` of the message at `path` is marked
    /// for deletion, for the attachment menu's D.
    pub fn part_marked(&self, path: &Path, index: usize) -> bool {
        self.part_marks
            .as_ref()
            .is_some_and(|(p, marks)| p == path && marks.contains(&index))
    }

    /// Leaving the attachment menu: with parts marked, the question
    /// whether to delete them from the message; None when none are.
    pub fn ask_delete_parts(&mut self) -> Option<Ask> {
        let (path, marks) = self.part_marks.take()?;
        if marks.is_empty() {
            return None;
        }
        let n = marks.len();
        Some(Ask::key(
            format!(
                "Delete {n} attachment{} from the message?",
                if n == 1 { "" } else { "s" }
            ),
            "(y/n): ",
            KeyAsk::DeleteParts {
                path,
                indices: marks.into_iter().collect(),
            },
        ))
    }

    /// The marked parts out of the message on disk, each replaced by
    /// mutt's deleted-attachment stub, in one undo step.
    pub fn delete_parts(&mut self, path: &Path, indices: &[usize]) {
        let Some(i) = self.msgs.iter().position(|m| m.env.file.path == path) else {
            self.error("the message is gone");
            return;
        };
        let result = std::fs::read(path)
            .map_err(anyhow::Error::from)
            .and_then(|old| {
                let when = compose::rfc2822_now();
                let new = message::without_parts(&old, indices, &when)?;
                maildir::replace_content(path, &new)?;
                Ok((old, new.len() as u64))
            });
        match result {
            Ok((old, size)) => {
                let keep = self.selected_path();
                self.push_undo_step(UndoStep {
                    what: "delete attachments".into(),
                    marks: vec![self.mark(i)],
                    sel: keep,
                    created: Vec::new(),
                    note: None,
                    rewritten: vec![(path.to_path_buf(), old)],
                });
                let _ = self.reread(i, size);
                self.opened = None;
                let n = indices.len();
                self.note(format!(
                    "{n} attachment{} deleted",
                    if n == 1 { "" } else { "s" }
                ));
            }
            Err(err) => self.error(format!("cannot delete the attachments: {err:#}")),
        }
    }

    /// Like `can_rewrite`, but not tied to thread sort: edit-label
    /// works in any order.
    pub(crate) fn can_rewrite_here(&mut self) -> bool {
        if self.deny_readonly() {
            return false;
        }
        if self.is_mirror() {
            self.error("editing a label is for local maildirs only");
            return false;
        }
        true
    }

    /// True when the subject fallback, not a References chain, put
    /// this message under its parent: mutt draws a star in the tree
    /// where the arrow would be, and so does rmut.
    pub fn subject_threaded(&self, mi: usize) -> bool {
        self.thread.get(mi).is_some_and(|t| t.pseudo)
    }

    /// mutt's $hide_thread_subject: true when this message is a thread
    /// reply whose subject repeats its parent's, so the index blanks
    /// it. Off by default, where mutt has it on, so rmut keeps its
    /// look until asked.
    pub fn subject_hidden(&self, mi: usize) -> bool {
        if !self.config.index.hide_thread_subject() {
            return false;
        }
        let Some(parent) = self.parent_of(mi) else {
            return false;
        };
        match (self.msgs.get(mi), self.msgs.get(parent)) {
            (Some(m), Some(p)) => subject_key(&m.env.subject) == subject_key(&p.env.subject),
            _ => false,
        }
    }

    /// mutt's toggle-write (%): flip the mailbox's writable state for
    /// the session. The -R session flag cannot be turned off this
    /// way, as mutt refuses too.
    pub fn toggle_write(&mut self) {
        if self.read_only_session {
            self.error("mailbox is read-only for the whole session (-R)");
            return;
        }
        self.read_only = !self.read_only;
        if self.read_only {
            self.note("mailbox marked read-only");
        } else {
            self.note("mailbox marked writable");
        }
    }

    /// mutt's show-limit: the active limit pattern, or that there is
    /// none.
    pub fn show_limit(&mut self) {
        match &self.limit {
            Some((raw, _)) => self.note(format!("limit: {raw}")),
            None => self.note("no limit pattern (all messages shown)"),
        }
    }

    /// The subject a reply carries, under $reply_regexp.
    pub fn reply_subject(&self, orig: &str) -> String {
        compose::reply_subject(orig, &self.reply_re)
    }

    /// mutt's next-thread / previous-thread: the first message of the
    /// thread either side of this one.
    pub fn jump_thread(&mut self, forward: bool) {
        if self.sort != SortKey::Threads {
            self.error("thread operations need thread sort (o t)");
            return;
        }
        for (vi, wrapped) in wrap_order(self.visible.len(), self.sel, forward) {
            let mi = self.visible[vi];
            if self.depth_of(mi) == 0 {
                if wrapped {
                    self.note("wrapped around");
                }
                self.select(vi);
                return;
            }
        }
        self.error("no other thread");
    }

    /// Tab / Alt+Tab: jump to the next (previous) new-or-unread
    /// message, wrapping around with a note (mutt's
    /// next-new-then-unread).
    pub fn jump_new(&mut self, forward: bool) {
        let n = self.visible.len();
        if n == 0 {
            return;
        }
        for (vi, wrapped) in wrap_order(n, self.sel, forward) {
            let m = &self.msgs[self.visible[vi]];
            if m.env.file.is_new || !m.env.file.flags.seen {
                if wrapped {
                    self.note("search wrapped");
                }
                self.select(vi);
                return;
            }
        }
        self.error("no new or unread messages");
    }

    /// next-tagged / previous-tagged: the nearest tagged message, the
    /// way next-new finds unread ones, wrapping with a note. A walk
    /// over the tagged set without a `/~T` search, so the last search
    /// stays what it was.
    pub fn jump_tagged(&mut self, forward: bool) {
        let n = self.visible.len();
        if n == 0 {
            return;
        }
        for (vi, wrapped) in wrap_order(n, self.sel, forward) {
            if self.msgs[self.visible[vi]].env.tagged {
                if wrapped {
                    self.note("search wrapped");
                }
                self.select(vi);
                return;
            }
        }
        self.error("no tagged messages");
    }

    /// mutt's $simple_search: a bare one-word search (no `~`) expands
    /// through the template before parsing; anything with a `~` or
    /// more than one word is a pattern already and parses as typed.
    /// The config parse sites (color rules) do not go through here.
    pub fn compile_search(&self, input: &str) -> Result<Vec<Pattern>, String> {
        pattern::parse(&self.expand_simple(input))
    }

    pub(crate) fn expand_simple(&self, input: &str) -> String {
        let word = input.trim();
        if word.contains('~') || word.split_whitespace().count() != 1 {
            return input.to_string();
        }
        let template = self
            .config
            .mail
            .simple_search
            .as_deref()
            .unwrap_or("~f %s | ~s %s");
        template.replace("%s", word)
    }

    /// The messages `patterns` match within the active limit (members
    /// of folded threads included; folding is display only), in the
    /// mailbox's own order, with the view left as it is. The
    /// pattern's body terms are the caller's to have settled first.
    pub fn pattern_hits(&self, patterns: &[Pattern]) -> Vec<usize> {
        let positions = self.positions();
        let mut hits = Vec::new();
        for (i, pos) in positions.iter().enumerate() {
            let in_limit = match &self.limit {
                Some((_, l)) => self.env_matches_at(l, &self.msgs[i].env, *pos, i),
                None => true,
            };
            if in_limit && self.env_matches_at(patterns, &self.msgs[i].env, *pos, i) {
                hits.push(i);
            }
        }
        hits
    }

    /// Apply `op` to every message matching `input`, within the active
    /// limit (members of folded threads included; folding is display
    /// only), and report the count.
    pub fn apply_pattern(&mut self, input: &str, op: PatternOp) {
        let flag_safe = self.config.mail.flag_safe;
        let verb = op.verb();
        if input.is_empty() {
            return;
        }
        let patterns = match self.compile_search(input) {
            Ok(p) => p,
            Err(err) => {
                self.error(format!("bad pattern: {err}"));
                return;
            }
        };
        let redo_input = input.to_string();
        if !self.body_terms_ready(
            &patterns,
            Box::new(move |session| session.apply_pattern(&redo_input, op)),
        ) {
            return;
        }
        let hits = self.pattern_hits(&patterns);
        self.push_undo(&format!("{verb} by pattern"), &hits);
        for &i in &hits {
            op.apply(&mut self.msgs[i], flag_safe);
        }
        self.note(format!("{} {verb}", hits.len()));
    }

    pub fn search_next(&mut self) {
        let Some(patterns) = self.last_search.clone() else {
            self.error("no search pattern (use /)");
            return;
        };
        if self.visible.is_empty() {
            return;
        }
        // mutt's $wrap_search: without it, `n` stops at the last (or
        // first) match rather than looping to the other end.
        let wrap = self.config.mail.wrap_search();
        let positions = self.positions();
        for (vi, wrapped) in wrap_order(self.visible.len(), self.sel, !self.search_rev) {
            if wrapped && !wrap {
                break;
            }
            let mi = self.visible[vi];
            if self.env_matches_at(&patterns, &self.msgs[mi].env, positions[mi], mi) {
                if wrapped {
                    self.note("search wrapped");
                }
                self.sel = vi;
                return;
            }
        }
        self.error("not found");
    }
}
