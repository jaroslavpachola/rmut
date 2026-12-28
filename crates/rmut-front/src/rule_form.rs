//! A saved rule being made (create-rule), minus the drawing: what it
//! matches by, its pattern, what it does and its name, with what is
//! wrong with it so far and how many messages it would take. The
//! window draws it as a dialog; the terminal asks for it a prompt at
//! a time ([`RuleForm::start`], [`answer_key`], [`answer_line`]).
//!
//! The ways to match are read from the selected message once, when
//! the form opens: mail arriving under it moves nothing.

use rmut_core::rules::{self, Action, Rule};
use rmut_session::{Choice, Key, RuleBy, RuleSeed, Session, expand_tilde};

use crate::prompt::{KeyKind, LineKind, Prompt};

/// What the rule does, without the mailbox or the word it needs: the
/// form keeps those as typed while another action is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Move,
    Delete,
    Flag,
    Read,
    Tag,
    Label,
}

impl ActionKind {
    /// Every action, in the order a choice lists them.
    pub const ALL: [ActionKind; 6] = [
        ActionKind::Move,
        ActionKind::Delete,
        ActionKind::Flag,
        ActionKind::Read,
        ActionKind::Tag,
        ActionKind::Label,
    ];

    /// The words a choice shows.
    pub fn label(self) -> &'static str {
        match self {
            ActionKind::Move => "Move",
            ActionKind::Delete => "Delete",
            ActionKind::Flag => "Flag",
            ActionKind::Read => "Mark read",
            ActionKind::Tag => "Tag",
            ActionKind::Label => "Label",
        }
    }

    /// The key that picks it at the terminal's question.
    fn key(self) -> char {
        match self {
            ActionKind::Move => 'm',
            ActionKind::Delete => 'd',
            ActionKind::Flag => 'f',
            ActionKind::Read => 'r',
            ActionKind::Tag => 't',
            ActionKind::Label => 'l',
        }
    }
}

/// The way to match for a choice: "Sender", or "Pattern as typed".
pub fn by_label(by: Option<RuleBy>) -> &'static str {
    match by {
        Some(RuleBy::List) => "List",
        Some(RuleBy::Sender) => "Sender",
        Some(RuleBy::Recipient) => "Recipient",
        Some(RuleBy::Subject) => "Subject",
        None => "Pattern as typed",
    }
}

fn by_key(by: Option<RuleBy>) -> char {
    match by {
        Some(RuleBy::List) => 'l',
        Some(RuleBy::Sender) => 's',
        Some(RuleBy::Recipient) => 'r',
        Some(RuleBy::Subject) => 'u',
        None => 'p',
    }
}

/// How the rule stands as it is ([`RuleForm::check`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// What is wrong with the pattern.
    pub pattern: Option<String>,
    /// Why the rule cannot be saved yet, the pattern's fault included.
    pub error: Option<String>,
    /// It can be saved, but not run in the open mailbox, and why.
    pub warning: Option<String>,
    /// How many messages here the pattern matches; None until counted.
    pub count: Option<usize>,
}

/// A mailbox the form offers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Folder {
    /// As it goes into the rule: `=name` under $folder.
    shown: String,
    /// As the session names it, which typing it out finds too.
    spec: String,
}

/// The rule being made, or an existing one being edited.
#[derive(Clone, Debug)]
pub struct RuleForm {
    /// The ways the selected message offers, as patterns.
    seeds: Vec<(RuleBy, RuleSeed)>,
    by: Option<RuleBy>,
    pub pattern: String,
    pub action: ActionKind,
    /// Where a move goes.
    pub mailbox: String,
    /// The word a label writes.
    pub word: String,
    name: String,
    /// The user named it: the name no longer follows the rest.
    named: bool,
    on: bool,
    /// The rule being edited: its place in the file, and the rule as
    /// it was read there.
    editing: Option<(usize, Rule)>,
    folders: Vec<Folder>,
    /// The rule and the mailbox's size `check` was worked out for.
    checked: Option<(Rule, usize)>,
    check: Check,
}

impl RuleForm {
    fn empty() -> RuleForm {
        RuleForm {
            seeds: Vec::new(),
            by: None,
            pattern: String::new(),
            action: ActionKind::Move,
            mailbox: String::new(),
            word: String::new(),
            name: String::new(),
            named: false,
            on: true,
            editing: None,
            folders: Vec::new(),
            checked: None,
            check: Check::default(),
        }
    }

    /// A rule for mail like the selected message: by its list when it
    /// came through one, else by its sender. None with no message
    /// selected.
    pub fn from_message(session: &mut Session) -> Option<RuleForm> {
        session.visible.get(session.sel)?;
        let mut form = RuleForm::empty();
        form.seeds = seeds(session);
        form.set_by(form.seeds.first().map(|(by, _)| *by));
        form.load_folders(session);
        Some(form)
    }

    /// A rule with this pattern (the quick filter's), the selected
    /// message's ways to match still on offer.
    pub fn from_pattern(session: &mut Session, pattern: &str) -> RuleForm {
        let mut form = RuleForm::empty();
        form.seeds = seeds(session);
        form.pattern = pattern.to_string();
        form.follow_name();
        form.load_folders(session);
        form
    }

    /// The rule at `at` in the file, to be changed: saving puts it
    /// back in its place.
    pub fn edit(session: &mut Session, at: usize, rule: Rule) -> RuleForm {
        let mut form = RuleForm::empty();
        form.pattern.clone_from(&rule.pattern);
        form.name.clone_from(&rule.name);
        form.named = true;
        form.on = rule.on;
        match &rule.action {
            Action::Move(to) => {
                form.action = ActionKind::Move;
                form.mailbox.clone_from(to);
            }
            Action::Delete => form.action = ActionKind::Delete,
            Action::Flag => form.action = ActionKind::Flag,
            Action::Read => form.action = ActionKind::Read,
            Action::Tag => form.action = ActionKind::Tag,
            Action::Label(word) => {
                form.action = ActionKind::Label;
                form.word.clone_from(word);
            }
        }
        form.editing = Some((at, rule));
        form.load_folders(session);
        form
    }

    /// Whether an existing rule is being changed.
    pub fn is_edit(&self) -> bool {
        self.editing.is_some()
    }

    /// The ways to match on offer, the pattern as typed last.
    pub fn ways(&self) -> Vec<Option<RuleBy>> {
        self.seeds
            .iter()
            .map(|(by, _)| Some(*by))
            .chain([None])
            .collect()
    }

    /// The way chosen; None is the pattern as typed.
    pub fn by(&self) -> Option<RuleBy> {
        self.by
    }

    /// What a way to match stands for in this message: "From
    /// jane@example.com".
    pub fn words_for(&self, by: Option<RuleBy>) -> Option<&str> {
        let by = by?;
        self.seeds
            .iter()
            .find(|(b, _)| *b == by)
            .map(|(_, seed)| seed.words.as_str())
    }

    /// Match by this: the pattern is rewritten, and the name follows.
    /// The pattern as typed keeps what is there to be changed.
    pub fn set_by(&mut self, by: Option<RuleBy>) {
        match by.and_then(|by| self.seeds.iter().find(|(b, _)| *b == by)) {
            Some((by, seed)) => {
                self.by = Some(*by);
                self.pattern.clone_from(&seed.pattern);
            }
            None => self.by = None,
        }
        self.follow_name();
    }

    /// After `pattern`, `action`, `mailbox` or `word` was changed: a
    /// pattern that is no longer the chosen way's is one as typed,
    /// and the name follows.
    pub fn changed(&mut self) {
        if let Some(by) = self.by
            && !self
                .seeds
                .iter()
                .any(|(b, seed)| *b == by && seed.pattern == self.pattern)
        {
            self.by = None;
        }
        self.follow_name();
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The user's own name for it, which stays from then on.
    pub fn set_name(&mut self, name: &str) {
        if name != self.name {
            self.name = name.to_string();
            self.named = true;
        }
    }

    fn follow_name(&mut self) {
        if self.named {
            return;
        }
        let pattern = self.pattern.trim();
        // What a message's pattern stands for reads better than it.
        let words = self
            .seeds
            .iter()
            .find(|(_, seed)| seed.pattern == pattern)
            .map_or(pattern, |(_, seed)| seed.words.as_str());
        self.name = match self.action() {
            // Not chosen yet: no "move to" with nothing after it.
            Action::Move(to) if to.is_empty() => format!("{words}: move"),
            action => rules::name_for(words, &action).trim_end().to_string(),
        };
    }

    fn action(&self) -> Action {
        match self.action {
            ActionKind::Move => Action::Move(self.mailbox.trim().to_string()),
            ActionKind::Delete => Action::Delete,
            ActionKind::Flag => Action::Flag,
            ActionKind::Read => Action::Read,
            ActionKind::Tag => Action::Tag,
            ActionKind::Label => Action::Label(self.word.trim().to_string()),
        }
    }

    /// The rule as it stands.
    pub fn rule(&self) -> Rule {
        Rule {
            name: self.name.trim().to_string(),
            pattern: self.pattern.trim().to_string(),
            action: self.action(),
            on: self.on,
        }
    }

    /// Whether the terminal's line for the action is a mailbox.
    pub fn takes_mailbox(&self) -> bool {
        self.action == ActionKind::Move
    }

    /// How the rule stands, worked out again only when it changed, or
    /// the mailbox did. A pattern that reads the messages' files (a
    /// body, a header off the index) is counted once `settled`: a
    /// pause in the typing, so a big mailbox is not read a letter.
    pub fn check(&mut self, session: &Session, settled: bool) -> &Check {
        let now = (self.rule(), session.msgs.len());
        if self.checked.as_ref() != Some(&now) {
            let (rule, len) = &now;
            let counted = self
                .checked
                .as_ref()
                .is_some_and(|(was, n)| was.pattern == rule.pattern && n == len);
            if !counted {
                self.check.count = None;
                // The pattern alone, whatever else is still missing.
                self.check.pattern = session
                    .check_rule(&Rule {
                        name: "x".into(),
                        action: Action::Flag,
                        ..rule.clone()
                    })
                    .err();
            }
            self.check.error = session.check_rule(rule).err();
            self.check.warning = match self.check.error {
                Some(_) => None,
                None => session.rule_runs_here(rule).err(),
            };
            self.checked = Some(now);
        }
        if self.waits(settled) {
            return &self.check;
        }
        if self.check.count.is_none() && self.check.pattern.is_none() {
            self.check.count = session.rule_matches(self.pattern.trim()).ok();
        }
        &self.check
    }

    fn waits(&self, settled: bool) -> bool {
        !settled
            && ["~b", "~B", "~h", "~e", "~X"]
                .iter()
                .any(|term| self.pattern.contains(term))
    }

    /// Read the mailboxes to offer. On IMAP the list may still be on
    /// its way: call it again when it lands
    /// ([`rmut_session::Request::FoldersChanged`]). Those the open
    /// mailbox can move to come first, and of them those under
    /// $folder.
    pub fn load_folders(&mut self, session: &mut Session) {
        let found = session.folder_candidates();
        let folder = session.config.mail.folder.clone();
        let mut folders: Vec<((bool, bool), Folder)> = Vec::new();
        for (spec, _) in found {
            let shown = short_folder(&spec, folder.as_deref());
            if !folders.iter().any(|(_, f)| f.shown == shown) {
                let elsewhere = session.move_target(&spec).is_err();
                let outside = !shown.starts_with('=');
                folders.push(((elsewhere, outside), Folder { shown, spec }));
            }
        }
        folders.sort_by_key(|(rank, _)| *rank);
        self.folders = folders.into_iter().map(|(_, f)| f).collect();
    }

    /// The mailboxes with what is typed in them, case aside; all of
    /// them while nothing is.
    pub fn suggestions(&self) -> Vec<&str> {
        let typed = self.mailbox.trim().to_lowercase();
        self.folders
            .iter()
            .filter(|f| {
                // The whole path only from its start: a word would
                // find the directory they are all in.
                f.shown.to_lowercase().contains(&typed) || f.spec.to_lowercase().starts_with(&typed)
            })
            .map(|f| f.shown.as_str())
            .collect()
    }

    /// Write the rule to the rules file: a new one after the others,
    /// an edited one in its place. What to say of it, or why it was
    /// not saved.
    pub fn save(&self, session: &Session) -> Result<String, String> {
        let rule = self.rule();
        session.check_rule(&rule)?;
        session
            .edit_rules(|rules| {
                let Some((at, was)) = &self.editing else {
                    rules.push(rule.clone());
                    return Ok(());
                };
                let at = place_of(rules, *at, was)?;
                rules[at] = rule.clone();
                Ok(())
            })
            .map_err(|err| format!("{err:#}"))?;
        let count = session.rule_matches(&rule.pattern).unwrap_or(0);
        let next = match session.rule_runs_here(&rule) {
            Ok(()) => "run-rules applies it".to_string(),
            Err(why) => format!("it does not run in this mailbox: {why}"),
        };
        Ok(format!(
            "rule saved: {} (matches {count} here); {next}",
            rule.name
        ))
    }
}

/// Where the rule `was`, last seen at `at`, is among `rules` as the
/// file has them now, which may have changed since it was read.
pub(crate) fn place_of(rules: &[Rule], at: usize, was: &Rule) -> Result<usize, String> {
    match rules.get(at) == Some(was) {
        true => Ok(at),
        false => rules
            .iter()
            .position(|r| r == was)
            .ok_or_else(|| format!("\"{}\" was changed in the file meanwhile", was.name)),
    }
}

/// What the selected message offers to match by.
fn seeds(session: &Session) -> Vec<(RuleBy, RuleSeed)> {
    RuleBy::ALL
        .into_iter()
        .filter_map(|by| Some((by, session.rule_seed(by)?)))
        .collect()
}

/// A mailbox as a rule names it: `=name` under $folder, else as it is.
fn short_folder(spec: &str, folder: Option<&str>) -> String {
    let whole = |s: &str| expand_tilde(s).display().to_string();
    folder
        .map(|f| whole(f.trim_end_matches('/')))
        .filter(|f| !f.is_empty())
        .and_then(|f| {
            let spec = whole(spec);
            let name = spec.strip_prefix(&f)?.strip_prefix('/')?;
            (!name.is_empty()).then(|| format!("={name}"))
        })
        .unwrap_or_else(|| spec.to_string())
}

/// "3 messages", for the count under the pattern.
pub fn matches_text(count: usize, limited: bool) -> String {
    let messages = match count {
        1 => "message",
        _ => "messages",
    };
    match limited {
        true => format!("matches {count} {messages} inside the limit"),
        false => format!("matches {count} {messages} in this mailbox"),
    }
}

// ---- the terminal's prompts ----

/// A one-key question about the rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStep {
    By,
    Action,
}

/// A line of the rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStep {
    Pattern,
    /// The move's mailbox, or the label's word.
    Target,
    Name,
}

impl RuleForm {
    /// The terminal's first question: what to match by, or with no
    /// choice of it the pattern.
    pub fn start(self) -> Prompt {
        match self.seeds.is_empty() {
            true => line(LineStep::Pattern, Box::new(self)),
            false => question(KeyStep::By, Box::new(self)),
        }
    }

    /// A one-key question's answers.
    pub fn choices(&self, step: KeyStep) -> Vec<Choice> {
        let choice = |key: char, label: &str, default: bool| Choice {
            key: Key::Char(key),
            label: label.to_string(),
            default,
        };
        match step {
            KeyStep::By => self
                .ways()
                .into_iter()
                .map(|by| choice(by_key(by), by_label(by), by == self.by))
                .collect(),
            KeyStep::Action => ActionKind::ALL
                .into_iter()
                .map(|kind| choice(kind.key(), kind.label(), kind == self.action))
                .collect(),
        }
    }
}

/// "(s)ender", "s(u)bject", "mark (r)ead": the label with its key
/// marked, at the start of a word where one starts with it.
fn marked(label: &str, key: char) -> String {
    let label = label.to_lowercase();
    let at = match label.starts_with(key) {
        true => Some(0),
        false => label
            .find(&format!(" {key}"))
            .map(|at| at + 1)
            .or_else(|| label.find(key)),
    };
    match at {
        Some(at) => {
            let (before, after) = label.split_at(at);
            format!("{before}({key}){}", after.get(1..).unwrap_or_default())
        }
        None => format!("({key}) {label}"),
    }
}

fn question(step: KeyStep, form: Box<RuleForm>) -> Prompt {
    let question = match (step, form.check.count) {
        (KeyStep::By, _) => "Match mail by".to_string(),
        (KeyStep::Action, Some(count)) => format!("{count} match here. Rule's action"),
        (KeyStep::Action, None) => "Rule's action".to_string(),
    };
    let keys: Vec<String> = form
        .choices(step)
        .iter()
        .filter_map(|c| match c.key {
            // "pattern" is enough on a line.
            Key::Char('p') => Some("(p)attern".to_string()),
            Key::Char(key) => Some(marked(&c.label, key)),
            Key::Enter | Key::Other => None,
        })
        .collect();
    Prompt::Key {
        label: format!("{question}: {}: ", keys.join(" ")),
        question,
        kind: KeyKind::Rule { step, form },
    }
}

fn line(step: LineStep, form: Box<RuleForm>) -> Prompt {
    let (label, text) = match (step, form.action) {
        (LineStep::Pattern, _) => ("Rule's pattern: ", form.pattern.clone()),
        (LineStep::Target, ActionKind::Label) => ("Label with: ", form.word.clone()),
        (LineStep::Target, _) => ("Move to mailbox: ", form.mailbox.clone()),
        (LineStep::Name, _) => ("Rule's name: ", form.name.clone()),
    };
    Prompt::line(label, text, LineKind::Rule { step, form })
}

/// A key at one of the form's questions: the next prompt, or None
/// when it was called off. A key that is no answer asks again.
pub fn answer_key(
    step: KeyStep,
    mut form: Box<RuleForm>,
    key: Key,
    session: &Session,
) -> Option<Prompt> {
    let picked = match key {
        Key::Other => return None,
        Key::Enter => form.choices(step).into_iter().find(|c| c.default),
        Key::Char(c) => {
            let key = Key::Char(c.to_ascii_lowercase());
            form.choices(step).into_iter().find(|c| c.key == key)
        }
    };
    let Some(picked) = picked else {
        return Some(question(step, form));
    };
    match step {
        KeyStep::By => {
            let by = form
                .ways()
                .into_iter()
                .find(|by| Key::Char(by_key(*by)) == picked.key)
                .flatten();
            form.set_by(by);
            if by.is_none() {
                // A pattern of one's own starts from the limit, which
                // is how one is tried out.
                form.pattern = session
                    .limit
                    .as_ref()
                    .map(|(text, _)| text.clone())
                    .unwrap_or_default();
                form.changed();
            }
            Some(line(LineStep::Pattern, form))
        }
        KeyStep::Action => {
            if let Some(kind) = ActionKind::ALL
                .into_iter()
                .find(|kind| Key::Char(kind.key()) == picked.key)
            {
                form.action = kind;
                form.changed();
            }
            Some(match form.action {
                ActionKind::Move | ActionKind::Label => line(LineStep::Target, form),
                ActionKind::Delete | ActionKind::Flag | ActionKind::Read | ActionKind::Tag => {
                    line(LineStep::Name, form)
                }
            })
        }
    }
}

/// A line of the form answered: the next prompt, the same one when
/// the answer will not do (the session says why), or None once the
/// rule is saved.
pub fn answer_line(
    step: LineStep,
    mut form: Box<RuleForm>,
    input: &str,
    session: &mut Session,
) -> Option<Prompt> {
    let input = input.trim();
    match (step, form.action) {
        (LineStep::Pattern, _) => form.pattern = input.to_string(),
        (LineStep::Target, ActionKind::Label) => form.word = input.to_string(),
        (LineStep::Target, _) => form.mailbox = input.to_string(),
        (LineStep::Name, _) => form.set_name(input),
    }
    form.changed();
    let check = form.check(session, true).clone();
    let wrong = match step {
        LineStep::Pattern => check.pattern,
        LineStep::Target | LineStep::Name => check.error,
    };
    if let Some(why) = wrong {
        session.error(why);
        return Some(line(step, form));
    }
    match step {
        LineStep::Pattern => Some(question(KeyStep::Action, form)),
        LineStep::Target => Some(line(LineStep::Name, form)),
        LineStep::Name => {
            match form.save(session) {
                Ok(said) => session.note(said),
                Err(why) => session.error(format!("rule not saved: {why}")),
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{session, session_with};
    use rmut_core::config::Config;

    fn add_message(dir: &std::path::Path, name: &str, headers: &str) {
        let text = format!("{headers}Date: Mon, 1 Apr 2024 10:00:00 +0000\n\nbody\n");
        std::fs::write(dir.join("cur").join(format!("{name}.x:2,S")), text).unwrap();
    }

    /// The fixture opened again, a list message and folders added.
    fn with_list(folder: bool) -> (tempfile::TempDir, Session) {
        let (dir, old) = session(2);
        add_message(
            dir.path(),
            "0009",
            "From: dev@example.com\nTo: talk@example.com\nSubject: list mail\n\
             List-Id: Talk <talk.example.com>\nMessage-ID: <l@example.com>\n",
        );
        for name in ["News", "Archive"] {
            for sub in ["cur", "new", "tmp"] {
                std::fs::create_dir_all(dir.path().join(name).join(sub)).unwrap();
            }
        }
        let mut config = old.config.clone();
        drop(old);
        if folder {
            config.mail.folder = Some(dir.path().display().to_string());
        }
        config.mail.mailboxes = vec![
            dir.path().join("News").display().to_string(),
            dir.path().join("Archive").display().to_string(),
            "imap:work/News".into(),
        ];
        let (session, _) = Session::open(dir.path(), config).unwrap();
        (dir, session)
    }

    #[test]
    fn a_message_fills_the_form_in_and_the_name_follows() {
        let (_dir, mut s) = session(2);
        let mut form = RuleForm::from_message(&mut s).unwrap();
        assert_eq!(form.by(), Some(RuleBy::Sender), "no list: the sender");
        assert_eq!(form.pattern, r#"~f "jane@example\.com""#);
        assert_eq!(form.name(), "From jane@example.com: move");
        assert_eq!(
            form.ways(),
            [
                Some(RuleBy::Sender),
                Some(RuleBy::Recipient),
                Some(RuleBy::Subject),
                None
            ]
        );
        let check = form.check(&s, false);
        assert_eq!(check.count, Some(2));
        assert_eq!(check.pattern, None);
        assert_eq!(check.error.as_deref(), Some("a move needs a mailbox"));
        form.mailbox = "=News".into();
        form.changed();
        assert_eq!(form.name(), "From jane@example.com: move to =News");
        form.set_by(Some(RuleBy::Recipient));
        assert_eq!(form.pattern, r#"~C "sam@example\.com""#);
        assert_eq!(form.name(), "To sam@example.com: move to =News");
        // Typed over, it is a pattern as typed and named by it.
        form.pattern = "~s m1".into();
        form.changed();
        assert_eq!(form.by(), None);
        assert_eq!(form.name(), "~s m1: move to =News");
        assert_eq!(form.check(&s, false).count, Some(1));
        // A name of the user's stays.
        form.set_name("Mine");
        form.action = ActionKind::Delete;
        form.changed();
        form.set_by(Some(RuleBy::Sender));
        assert_eq!(form.name(), "Mine");
        assert_eq!(form.rule().action, Action::Delete);
    }

    #[test]
    fn a_bad_pattern_is_said_and_a_slow_one_waits() {
        let (_dir, mut s) = session(2);
        let mut form = RuleForm::from_pattern(&mut s, "~s \"[ci\"");
        assert_eq!(form.by(), None);
        let check = form.check(&s, true);
        assert_eq!(
            check.pattern.as_deref(),
            Some("\"[ci\" is not a regular expression")
        );
        assert_eq!(check.count, None);
        // A body term reads every file: not at each letter.
        form.pattern = "~b \"body 1\"".into();
        form.changed();
        assert_eq!(form.check(&s, false).count, None);
        assert_eq!(form.check(&s, false).pattern, None);
        assert_eq!(form.check(&s, true).count, Some(1));
        assert_eq!(form.check(&s, false).count, Some(1), "kept");
        // No message: nothing to make one from, a pattern still does.
        let (_dir, mut s) = session(0);
        assert!(RuleForm::from_message(&mut s).is_none());
        assert_eq!(RuleForm::from_pattern(&mut s, "~U").ways(), [None]);
    }

    #[test]
    fn folders_are_offered_by_what_is_typed() {
        let (dir, mut s) = with_list(true);
        s.select(usize::MAX);
        let mut form = RuleForm::from_message(&mut s).unwrap();
        assert_eq!(form.by(), Some(RuleBy::List), "a list message: its list");
        assert_eq!(form.name(), "List talk.example.com: move");
        let all = form.suggestions();
        assert!(all.contains(&"=News") && all.contains(&"=Archive"));
        assert!(
            all.iter().position(|f| *f == "imap:work/News")
                > all.iter().position(|f| *f == "=Archive"),
            "what this mailbox cannot move to comes last: {all:?}"
        );
        form.mailbox = "nEWS".into();
        assert_eq!(form.suggestions(), ["=News", "imap:work/News"]);
        // For another account: it can be saved, and says so.
        form.mailbox = "imap:work/News".into();
        form.changed();
        let check = form.check(&s, true);
        assert_eq!(check.error, None);
        assert!(check.warning.is_some());
        // No $folder: the mailbox as it is.
        let (dir2, mut s) = with_list(false);
        let mut form = RuleForm::from_message(&mut s).unwrap();
        form.mailbox = "arch".into();
        assert_eq!(
            form.suggestions(),
            [dir2.path().join("Archive").display().to_string()]
        );
        drop(dir);
    }

    #[test]
    fn saving_appends_and_an_edit_goes_back_in_its_place() {
        let (_dir, mut s) = session(3);
        for (by, kind) in [
            (RuleBy::Sender, ActionKind::Flag),
            (RuleBy::Subject, ActionKind::Read),
        ] {
            let mut form = RuleForm::from_message(&mut s).unwrap();
            assert!(form.save(&s).is_err(), "no mailbox yet");
            form.set_by(Some(by));
            form.action = kind;
            form.changed();
            let said = form.save(&s).unwrap();
            assert!(said.starts_with("rule saved: "), "{said}");
            assert!(said.ends_with("here); run-rules applies it"), "{said}");
        }
        let saved = s.rules().unwrap().rules;
        assert_eq!(saved.len(), 2);
        let mut off = saved[0].clone();
        off.on = false;
        s.edit_rules(|rules| {
            rules[0] = off.clone();
            Ok(())
        })
        .unwrap();
        // The first one edited; a rule put before it meanwhile moves
        // its place, not what is replaced.
        let mut form = RuleForm::edit(&mut s, 0, off.clone());
        assert!(form.is_edit());
        assert_eq!(form.rule(), off);
        form.action = ActionKind::Label;
        form.word = "friends".into();
        form.changed();
        assert_eq!(form.name(), off.name, "it has its name");
        s.edit_rules(|rules| {
            rules.insert(0, saved[1].clone());
            Ok(())
        })
        .unwrap();
        form.save(&s).unwrap();
        let now = s.rules().unwrap().rules;
        assert_eq!(now.len(), 3);
        assert_eq!(now[1].action, Action::Label("friends".into()));
        assert!(!now[1].on, "still off");
        assert_eq!((&now[0], &now[2]), (&saved[1], &saved[1]));
        // Gone from the file: refused, nothing written.
        assert!(form.save(&s).unwrap_err().contains("meanwhile"));
        assert_eq!(s.rules().unwrap().rules, now);
    }

    fn text(prompt: &Option<Prompt>) -> (String, String) {
        match prompt {
            Some(Prompt::Line { label, edit, .. }) => (label.clone(), edit.buf.clone()),
            Some(Prompt::Key { label, .. }) => (label.clone(), String::new()),
            None => panic!("no prompt"),
        }
    }

    fn type_key(prompt: Option<Prompt>, key: Key, s: &Session) -> Option<Prompt> {
        let Some(Prompt::Key {
            kind: KeyKind::Rule { step, form },
            ..
        }) = prompt
        else {
            panic!("not a question");
        };
        answer_key(step, form, key, s)
    }

    fn type_line(prompt: Option<Prompt>, input: &str, s: &mut Session) -> Option<Prompt> {
        let Some(Prompt::Line {
            kind: LineKind::Rule { step, form },
            ..
        }) = prompt
        else {
            panic!("not a line");
        };
        answer_line(step, form, input, s)
    }

    /// The terminal's chain: each answer brings the next prompt, one
    /// that will not do the same one, and the last saves.
    #[test]
    fn the_prompts_make_a_rule() {
        let config = Config::default();
        let (_dir, mut s) = session_with(2, config);
        let p = Some(RuleForm::from_message(&mut s).unwrap().start());
        assert_eq!(
            text(&p).0,
            "Match mail by: (s)ender (r)ecipient s(u)bject (p)attern: "
        );
        // Not an answer (this message has no list): asked again.
        let p = type_key(p, Key::Char('l'), &s);
        assert!(text(&p).0.starts_with("Match mail by"));
        let p = type_key(p, Key::Enter, &s);
        assert_eq!(
            text(&p),
            (
                "Rule's pattern: ".into(),
                r#"~f "jane@example\.com""#.into()
            )
        );
        let p = type_line(p, "~s \"[m\"", &mut s);
        assert_eq!(text(&p), ("Rule's pattern: ".into(), "~s \"[m\"".into()));
        let p = type_line(p, "~s m1", &mut s);
        assert_eq!(
            text(&p).0,
            "1 match here. Rule's action: (m)ove (d)elete (f)lag mark (r)ead (t)ag (l)abel: "
        );
        let p = type_key(p, Key::Char('L'), &s);
        assert_eq!(text(&p).0, "Label with: ");
        let p = type_line(p, "two words", &mut s);
        assert_eq!(text(&p).0, "Label with: ", "one word only");
        let p = type_line(p, "friends", &mut s);
        assert_eq!(
            text(&p),
            ("Rule's name: ".into(), "~s m1: label friends".into())
        );
        assert!(type_line(p, "Friends", &mut s).is_none());
        let saved = s.rules().unwrap().rules;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "Friends");
        assert_eq!(saved[0].action, Action::Label("friends".into()));
        // Esc at a question ends it; the mailbox's line completes.
        let p = Some(RuleForm::from_message(&mut s).unwrap().start());
        assert!(type_key(p, Key::Other, &s).is_none());
        let p = Some(RuleForm::from_message(&mut s).unwrap().start());
        let p = type_key(p, Key::Char('u'), &s);
        let p = type_line(p, "~s m1", &mut s);
        let p = type_key(p, Key::Enter, &s);
        let Some(Prompt::Line { label, kind, .. }) = &p else {
            panic!("a line");
        };
        assert_eq!(label, "Move to mailbox: ");
        assert_eq!(kind.history_bucket(), "mailbox");
        assert_eq!(s.rules().unwrap().rules.len(), 1, "nothing more saved");
    }

    /// A pattern of one's own starts from the limit in force.
    #[test]
    fn a_typed_pattern_starts_from_the_limit() {
        let (_dir, mut s) = session(3);
        s.set_quick_limit(Some("~s m2")).unwrap();
        let p = Some(RuleForm::from_message(&mut s).unwrap().start());
        let p = type_key(p, Key::Char('p'), &s);
        assert_eq!(text(&p).1, "~s m2");
    }
}
