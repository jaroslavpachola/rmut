//! Saved rules, run by hand: every rule's pattern over the open
//! mailbox, what each would do put up for review, and the ticked
//! part applied as one undo step.
//!
//! The rules are the user's own (`rmut_core::rules`), so unlike
//! triage's proposals they may delete and move. Nothing leaves the
//! mailbox by them all the same: a deletion is the deleted mark and a
//! move waits for the sync beside it ([`crate::Mark::Move`]), so `z`
//! walks a run back until `$`.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::PathBuf;

use rmut_core::rules::{self, Action};
use rmut_core::{message, pattern};

use crate::{Again, Mark, Request, Session};

/// One message a rule matched, with what the review shows of it.
#[derive(Clone, Debug)]
pub struct RuleHit {
    pub from: String,
    pub subject: String,
    /// Ticked on the review screen: applied when it is confirmed.
    pub accepted: bool,
    path: PathBuf,
    msg_id: Option<String>,
}

impl RuleHit {
    /// A hit about no message at all: for a front end's tests of its
    /// review screen. Applying it changes nothing.
    pub fn detached(from: &str, subject: &str) -> RuleHit {
        RuleHit {
            from: from.into(),
            subject: subject.into(),
            accepted: true,
            path: PathBuf::new(),
            msg_id: None,
        }
    }
}

/// A rule and the messages it would act on.
#[derive(Clone, Debug)]
pub struct RuleGroup {
    /// The rule's name.
    pub rule: String,
    pub action: Action,
    /// Where a move goes, as the mailbox takes it
    /// ([`Session::move_target`]); None for every other action.
    pub target: Option<String>,
    pub hits: Vec<RuleHit>,
}

impl RuleGroup {
    /// How many of its messages are ticked.
    pub fn accepted(&self) -> usize {
        self.hits.iter().filter(|h| h.accepted).count()
    }
}

/// A run of the rules, ready for review: a group for each rule that
/// found something to do, in the rules' order.
#[derive(Clone, Debug, Default)]
pub struct RuleRun {
    pub groups: Vec<RuleGroup>,
    /// Rules left out, and why: shown above the groups rather than
    /// dropped in silence.
    pub problems: Vec<String>,
}

/// What a rule made from a message matches by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleBy {
    /// The mailing list it came through (its List-Id).
    List,
    /// Who it is from.
    Sender,
    /// Who it was sent to (the first To address).
    Recipient,
    Subject,
}

impl RuleBy {
    /// Every way, in the order a choice lists them.
    pub const ALL: [RuleBy; 4] = [
        RuleBy::List,
        RuleBy::Sender,
        RuleBy::Recipient,
        RuleBy::Subject,
    ];

    /// The word a choice shows.
    pub fn label(self) -> &'static str {
        match self {
            RuleBy::List => "list",
            RuleBy::Sender => "sender",
            RuleBy::Recipient => "recipient",
            RuleBy::Subject => "subject",
        }
    }
}

/// A pattern made from a message, and what it matches in words, for
/// the rule's name: `~f "jane@example\.com"` and "From
/// jane@example.com".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSeed {
    pub pattern: String,
    pub words: String,
}

/// A rule as it runs here: compiled, and its move resolved.
struct Ready {
    name: String,
    action: Action,
    target: Option<String>,
    patterns: Vec<pattern::Pattern>,
}

impl Session {
    /// The file the rules are read from, if a place for it is known.
    pub fn rules_path(&self) -> Option<PathBuf> {
        rules::path_for(self.config.mail.rules_file.as_deref())
    }

    /// The saved rules as the file has them now, with what is wrong
    /// with the ones it could not read.
    pub fn rules(&self) -> anyhow::Result<rules::Rules> {
        match self.rules_path() {
            Some(path) => rules::load(&path),
            None => anyhow::bail!("no place for a rules file: set rules_file in [mail]"),
        }
    }

    /// Change the saved rules ([`rules::edit`]): read again, changed,
    /// written back whole. The rules as written come back.
    pub fn edit_rules(
        &self,
        change: impl FnOnce(&mut Vec<rules::Rule>) -> Result<(), String>,
    ) -> anyhow::Result<Vec<rules::Rule>> {
        match self.rules_path() {
            Some(path) => rules::edit(&path, change),
            None => anyhow::bail!("no place for a rules file: set rules_file in [mail]"),
        }
    }

    /// Whether `rule` may be saved, or why not: a name, a pattern that
    /// parses and whose strings are regular expressions, a mailbox
    /// for a move and one word for a label. What a rule needs to run
    /// in this mailbox is [`Session::rule_runs_here`]'s to say: the
    /// rules are for every mailbox, and one made for another account
    /// is not wrong.
    pub fn check_rule(&self, rule: &rules::Rule) -> Result<(), String> {
        if rule.name.trim().is_empty() {
            return Err("a rule needs a name".into());
        }
        if rule.pattern.trim().is_empty() {
            return Err("a rule needs a pattern (one that takes every message is ~A)".into());
        }
        let patterns = self
            .compile_search(&rule.pattern)
            .map_err(|err| format!("bad pattern: {err}"))?;
        if let Some(bad) = pattern::bad_regex(&patterns) {
            return Err(format!("\"{bad}\" is not a regular expression"));
        }
        match &rule.action {
            Action::Move(to) if to.trim().is_empty() => Err("a move needs a mailbox".into()),
            Action::Label(word) if word.trim().is_empty() => Err("a label needs a word".into()),
            Action::Label(word) if word.contains(char::is_whitespace) => {
                Err("a label is one word".into())
            }
            Action::Move(_)
            | Action::Label(_)
            | Action::Delete
            | Action::Flag
            | Action::Read
            | Action::Tag => Ok(()),
        }
    }

    /// Whether `rule` can run in the open mailbox, or why not (a move
    /// to a mailbox this one cannot move to, a label outside a local
    /// maildir): what a run would list under "Not run".
    pub fn rule_runs_here(&self, rule: &rules::Rule) -> Result<(), String> {
        self.ready_rule(rule).map(drop)
    }

    /// How many messages `pattern` matches in the open mailbox, inside
    /// the limit, with the view left alone: what a rule being written
    /// would take. Nothing is asked of the server for it, so on IMAP a
    /// body term counts what the cache holds.
    pub fn rule_matches(&self, pattern: &str) -> Result<usize, String> {
        if pattern.trim().is_empty() {
            return Err("no pattern".into());
        }
        let patterns = self
            .compile_search(pattern)
            .map_err(|err| format!("bad pattern: {err}"))?;
        if let Some(bad) = pattern::bad_regex(&patterns) {
            return Err(format!("\"{bad}\" is not a regular expression"));
        }
        Ok(self.pattern_hits(&patterns).len())
    }

    /// A pattern for the selected message's list, sender, recipient
    /// or subject, its text escaped so that an address's dots are
    /// dots; None when the message has no such thing (no List-Id, no
    /// To), or nothing is selected.
    pub fn rule_seed(&self, by: RuleBy) -> Option<RuleSeed> {
        let &i = self.visible.get(self.sel)?;
        let env = &self.msgs[i].env;
        let address = |header: &str| rmut_core::compose::addresses(header).into_iter().next();
        let text = |text: &str| {
            Some(text.trim())
                .filter(|t| !t.is_empty())
                .map(str::to_string)
        };
        match by {
            RuleBy::List => {
                // The id between the angle brackets, which is what
                // names the list; the envelope keeps only its display
                // name.
                let header = message::first_header(&env.file.path, "List-Id")?;
                let id = match header.rsplit_once('<') {
                    Some((_, rest)) => rest.split('>').next().unwrap_or(rest),
                    None => header.as_str(),
                };
                let id = text(id)?;
                let escaped = pattern::literal(&id);
                Some(RuleSeed {
                    // literal() quotes; the header's name goes inside.
                    pattern: format!("~h \"List-Id:.*{}", escaped.trim_start_matches('"')),
                    words: format!("List {id}"),
                })
            }
            RuleBy::Sender => {
                let from = address(&env.from_full)?;
                Some(RuleSeed {
                    pattern: format!("~f {}", pattern::literal(&from)),
                    words: format!("From {from}"),
                })
            }
            RuleBy::Recipient => {
                let to = env.to.iter().find_map(|to| address(to))?;
                Some(RuleSeed {
                    pattern: format!("~C {}", pattern::literal(&to)),
                    words: format!("To {to}"),
                })
            }
            RuleBy::Subject => {
                let mut subject = env.subject.trim();
                // A reply's subject is its thread's.
                while let Some(rest) = subject
                    .get(..3)
                    .filter(|head| head.eq_ignore_ascii_case("re:"))
                    .and_then(|_| subject.get(3..))
                {
                    subject = rest.trim_start();
                }
                let subject = text(subject)?;
                Some(RuleSeed {
                    pattern: format!("~s {}", pattern::literal(&subject)),
                    words: format!("Subject {subject}"),
                })
            }
        }
    }

    /// rmut's run-rules: every saved rule that is on, in the file's
    /// order, over the messages inside the limit. What they would do
    /// goes up for review (a [`Request::Rules`]); nothing changes
    /// until [`Session::apply_rules`].
    ///
    /// Marks add up, and the first rule that moves or deletes a
    /// message is the last one it meets. A rule proposes only what
    /// would change something: a message already flagged is not
    /// flagged again, and one already marked deleted is left to its
    /// deletion. The patterns see the mailbox as it stands, not as an
    /// earlier rule of the same run would leave it.
    pub fn run_rules(&mut self) {
        if self.deny_readonly() {
            return;
        }
        let Some(path) = self.rules_path() else {
            self.error("no place for a rules file: set rules_file in [mail]");
            return;
        };
        let loaded = match rules::load(&path) {
            Ok(loaded) => loaded,
            Err(err) => {
                self.error(format!("rules: {err:#}"));
                return;
            }
        };
        if loaded.rules.is_empty() && loaded.problems.is_empty() {
            self.error(format!(
                "no rules in {} (the manual's RULES says how to write one)",
                path.display()
            ));
            return;
        }
        let mut problems = loaded.problems;
        let mut ready: Vec<Ready> = Vec::new();
        for rule in loaded.rules.into_iter().filter(|rule| rule.on) {
            match self.ready_rule(&rule) {
                Ok(rule) => ready.push(rule),
                Err(why) => problems.push(format!("{}: {why}", rule.name)),
            }
        }
        // Body terms: the server is asked about the plain ones, one a
        // round, and this runs again from the top with each answer.
        for rule in &ready {
            if !self.body_terms_ready(&rule.patterns, Box::new(|session| session.run_rules())) {
                return;
            }
        }
        // What the server did not answer (a regex, a ~B) is read from
        // the cache, where a message may be headers only: those bodies
        // come first, or the rule would miss them without a word.
        let local = self.imap().is_some()
            && ready.iter().any(|rule| {
                pattern::mentions_whole(&rule.patterns)
                    || pattern::body_terms(&rule.patterns)
                        .iter()
                        .any(|term| !self.body_hits.contains_key(term))
            });
        if local {
            let all: Vec<PathBuf> = self.msgs.iter().map(|m| m.env.file.path.clone()).collect();
            if !self.have_bodies(&all, Again::RunRules) {
                return;
            }
        }
        let flag_safe = self.config.mail.flag_safe;
        // Messages a rule of this run takes out, and ones it flags
        // (which $flag_safe then keeps from a later rule's deletion).
        let mut ended: HashSet<usize> = HashSet::new();
        let mut flagged: HashSet<usize> = HashSet::new();
        let mut groups = Vec::new();
        for rule in &ready {
            let mut hits = Vec::new();
            for i in self.pattern_hits(&rule.patterns) {
                let m = &self.msgs[i];
                let file = &m.env.file;
                if file.flags.deleted || ended.contains(&i) {
                    continue;
                }
                let is_flagged = file.flags.flagged || flagged.contains(&i);
                let changes = match &rule.action {
                    Action::Flag => !file.flags.flagged,
                    Action::Read => !file.flags.seen || file.is_new,
                    Action::Tag => !m.env.tagged,
                    Action::Label(word) => m.env.label.as_deref() != Some(word.as_str()),
                    Action::Delete | Action::Move(_) => !(flag_safe && is_flagged),
                };
                if !changes {
                    continue;
                }
                match &rule.action {
                    Action::Flag => {
                        flagged.insert(i);
                    }
                    action if action.ends() => {
                        ended.insert(i);
                    }
                    _ => {}
                }
                hits.push(RuleHit {
                    from: m.env.from.clone(),
                    subject: m.env.subject.clone(),
                    accepted: true,
                    path: file.path.clone(),
                    msg_id: m.env.msg_id.clone(),
                });
            }
            if !hits.is_empty() {
                groups.push(RuleGroup {
                    rule: rule.name.clone(),
                    action: rule.action.clone(),
                    target: rule.target.clone(),
                    hits,
                });
            }
        }
        if groups.is_empty() {
            match problems.is_empty() {
                true => self.note(format!(
                    "rules: nothing to do ({} rule(s) run)",
                    ready.len()
                )),
                false => self.error(format!("rules: {}", problems.join("; "))),
            }
            return;
        }
        self.clear_notice();
        self.requests
            .push_back(Request::Rules(Box::new(RuleRun { groups, problems })));
    }

    /// A rule made ready for this mailbox, or why it cannot run here.
    fn ready_rule(&self, rule: &rules::Rule) -> Result<Ready, String> {
        let patterns = self
            .compile_search(&rule.pattern)
            .map_err(|err| format!("bad pattern: {err}"))?;
        // A search typed at a prompt lives with a regex that does not
        // compile (it is looked for as plain text); a rule kept in a
        // file would go on matching something else than was meant.
        if let Some(bad) = pattern::bad_regex(&patterns) {
            return Err(format!("\"{bad}\" is not a regular expression"));
        }
        let target = match &rule.action {
            Action::Move(to) => Some(self.move_target(to)?),
            Action::Label(_) if self.is_mirror() => {
                return Err("a label is written in local maildirs only".into());
            }
            Action::Delete | Action::Flag | Action::Read | Action::Tag | Action::Label(_) => None,
        };
        Ok(Ready {
            name: rule.name.clone(),
            action: rule.action.clone(),
            target,
            patterns,
        })
    }

    /// The message a review named, as the mailbox holds it now: by
    /// its file, or by its Message-ID once a sync has renamed it.
    pub(crate) fn find_message(
        &self,
        path: &std::path::Path,
        msg_id: Option<&str>,
    ) -> Option<usize> {
        self.msgs
            .iter()
            .position(|m| m.env.file.path == path)
            .or_else(|| {
                let id = msg_id?;
                self.msgs
                    .iter()
                    .position(|m| m.env.msg_id.as_deref() == Some(id))
            })
    }

    /// Apply the ticked part of a run: the marks, deletions and moves
    /// as one undo step, then the labels (each word a step of its
    /// own, as edit-label's are). What was done goes to the rules
    /// log.
    pub fn apply_rules(&mut self, run: &RuleRun) {
        if self.deny_readonly() {
            return;
        }
        // (group, message): found again, since the list may have
        // moved while the review was up.
        let mut wanted: Vec<(usize, usize)> = Vec::new();
        for (g, group) in run.groups.iter().enumerate() {
            for hit in group.hits.iter().filter(|hit| hit.accepted) {
                if let Some(i) = self.find_message(&hit.path, hit.msg_id.as_deref()) {
                    wanted.push((g, i));
                }
            }
        }
        let is_label = |g: usize| matches!(run.groups[g].action, Action::Label(_));
        let mut marked: Vec<usize> = wanted
            .iter()
            .filter(|&&(g, _)| !is_label(g))
            .map(|&(_, i)| i)
            .collect();
        marked.sort_unstable();
        marked.dedup();
        self.push_undo("rules", &marked);
        let (mut moved, mut deleted, mut flagged, mut read, mut tagged) = (0, 0, 0, 0, 0);
        let mut log: Vec<String> = Vec::new();
        for &(g, i) in &wanted {
            let group = &run.groups[g];
            let (mark, count) = match (&group.action, &group.target) {
                (Action::Move(_), Some(to)) => (Mark::Move(to.clone()), &mut moved),
                (Action::Delete, _) => (Mark::Delete, &mut deleted),
                (Action::Flag, _) => (Mark::Flag, &mut flagged),
                (Action::Read, _) => (Mark::Read, &mut read),
                (Action::Tag, _) => (Mark::Tag, &mut tagged),
                (Action::Label(_) | Action::Move(_), _) => continue,
            };
            if self.set_mark(i, &mark) {
                *count += 1;
                log.push(self.log_line(group, i));
            }
        }
        // Labels rewrite the message, which only a local maildir can
        // have done to it; one rule's word at a time.
        let mut labelled = 0;
        for (g, group) in run.groups.iter().enumerate() {
            let Action::Label(word) = &group.action else {
                continue;
            };
            if self.is_mirror() {
                continue;
            }
            let list: Vec<usize> = group
                .hits
                .iter()
                .filter(|hit| hit.accepted)
                .filter_map(|hit| self.find_message(&hit.path, hit.msg_id.as_deref()))
                .collect();
            if list.is_empty() {
                continue;
            }
            let lines: Vec<String> = list
                .iter()
                .map(|&i| self.log_line(&run.groups[g], i))
                .collect();
            let done = self.label_messages(&list, Some(word));
            labelled += done;
            if done == list.len() {
                log.extend(lines);
            }
        }
        let mut done = Vec::new();
        for (n, what) in [
            (moved, "to move"),
            (deleted, "deleted"),
            (flagged, "flagged"),
            (read, "marked read"),
            (tagged, "tagged"),
            (labelled, "labelled"),
        ] {
            if n > 0 {
                done.push(format!("{n} {what}"));
            }
        }
        let mut note = match done.is_empty() {
            true => "rules: nothing to change".to_string(),
            false => format!("rules: {}", done.join(", ")),
        };
        if moved + deleted > 0 {
            // The moves and deletions are marks until the purge.
            note.push_str("; $ carries it out, z takes it back");
        }
        let keep = self.selected_path();
        self.rebuild_visible(keep);
        match self.write_rules_log(&log) {
            Ok(()) => self.note(note),
            Err(err) => self.error(format!("{note}; the rules log was not written: {err:#}")),
        }
    }

    /// One line of the log: when, the rule, what it did, and the
    /// message by sender, subject and Message-ID, tab-separated.
    fn log_line(&self, group: &RuleGroup, i: usize) -> String {
        let env = &self.msgs[i].env;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            message::format_index_date_with(now, Some("%Y-%m-%d %H:%M:%S")),
            clean(&group.rule),
            clean(&match &group.target {
                Some(to) => format!("move to {to}"),
                None => group.action.describe(),
            }),
            clean(&env.from),
            clean(&env.subject),
            clean(env.msg_id.as_deref().unwrap_or("")),
        )
    }

    /// Where what the rules did is written down: `rules.log` in
    /// rmut's data directory, a line a message, newest last.
    pub fn rules_log_path(&self) -> PathBuf {
        self.config.data_base().join("rules.log")
    }

    fn write_rules_log(&self, lines: &[String]) -> anyhow::Result<()> {
        use anyhow::Context as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        if lines.is_empty() {
            return Ok(());
        }
        let path = self.rules_log_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path)
            .with_context(|| path.display().to_string())?;
        let mut text = lines.join("\n");
        text.push('\n');
        file.write_all(text.as_bytes())
            .with_context(|| path.display().to_string())
    }
}
