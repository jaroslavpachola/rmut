//! The prompts at the bottom of the screen, as both front ends keep
//! them: what a line prompt is for ([`LineKind`]), the one-key
//! questions ([`KeyKind`]), the prompt itself ([`Prompt`]), and Tab
//! completion over addresses and mailboxes ([`tab`]). Each front end
//! draws the prompt and acts on the answer; what it is and how Tab
//! completes it live here once.

use rmut_core::alias;
use rmut_session::{KeyAsk, LineAsk, Session, Wants, expand_tilde};

use crate::editor::{Complete, LineEdit};
use crate::rule_form::{KeyStep, LineStep, RuleForm};

/// What a line prompt's answer is for.
#[derive(Clone)]
pub enum LineKind {
    /// A question the session asked, carried back untouched when it
    /// is answered. `wants` is its hint about what the answer is, for
    /// the history bucket and Tab completion.
    Ask {
        what: LineAsk,
        wants: Wants,
    },
    /// The pager's text search (`/` inside a message).
    PagerSearch,
    /// Folder browser: directory to list, and maildir to create.
    BrowseDir,
    CreateDir,
    /// Pipe the selected attachment part to a command.
    PipePart,
    /// The `Q` query menu's search term.
    Query,
    /// The notmuch query (`X`).
    Notmuch,
    /// The `:` prompt: one config command (mutt's enter-command).
    EnterCommand,
    /// Open another mailbox; `read_only` is mutt's Esc c.
    ChangeDir {
        read_only: bool,
    },
    /// Save the selected attachment part to this file.
    SavePart,
    /// The file browser's `c`: the directory to browse.
    FileChdir,
    /// Folder browser: the new name for the selected mailbox.
    RenameMailbox {
        from: String,
    },
    /// R131: Alt+a's "Alias as: ", making an alias of `expansion`;
    /// `back` is the address prompt it came from, given back as it
    /// was once the nick is answered or the question left.
    AliasAs {
        expansion: String,
        back: Box<Prompt>,
    },
    /// create-rule in the terminal: a line of the rule being made
    /// ([`crate::rule_form`]), which waits in the prompt.
    Rule {
        step: LineStep,
        form: Box<RuleForm>,
    },
}

impl LineKind {
    /// The kinds whose answer names a mailbox, so `=x` / `+x` expand
    /// before anything reads it. The same list as the "mailbox"
    /// history bucket.
    pub fn takes_mailbox(&self) -> bool {
        matches!(
            self,
            LineKind::ChangeDir { .. } | LineKind::BrowseDir | LineKind::CreateDir
        )
    }

    /// The prompts whose answer is a path: Some(it takes several
    /// files) for these, where Tab completes against the disk and
    /// opens the file browser (mutt's MUTT_FILE).
    pub fn file_prompt(&self) -> Option<bool> {
        match self {
            LineKind::Ask {
                wants: Wants::File,
                what,
            } => Some(matches!(what, LineAsk::AttachFile)),
            LineKind::SavePart | LineKind::FileChdir => Some(false),
            _ => None,
        }
    }

    /// History bucket, mutt-style: one shared list per input class.
    pub fn history_bucket(&self) -> &'static str {
        match self {
            // A session question says what its answer is; the buckets
            // are the same ones the front end's own prompts use.
            LineKind::Ask { wants, .. } => match wants {
                Wants::Mailbox => "mailbox",
                Wants::Pattern => "pattern",
                Wants::Address => "address",
                Wants::Command => "command",
                Wants::File => "file",
                Wants::Other => "other",
            },
            LineKind::PagerSearch => "pattern",
            LineKind::ChangeDir { .. }
            | LineKind::BrowseDir
            | LineKind::CreateDir
            | LineKind::RenameMailbox { .. } => "mailbox",
            LineKind::SavePart | LineKind::FileChdir => "file",
            LineKind::PipePart | LineKind::EnterCommand => "command",
            LineKind::AliasAs { .. } => "other",
            LineKind::Rule { step, form } => match step {
                LineStep::Pattern => "pattern",
                LineStep::Target if form.takes_mailbox() => "mailbox",
                LineStep::Target | LineStep::Name => "other",
            },
            LineKind::Notmuch => "notmuch",
            LineKind::Query => "other",
        }
    }

    /// What Tab completes at this prompt: addresses, mailboxes, or
    /// nothing (a file prompt completes against the disk instead).
    fn completes(&self) -> Option<Completes> {
        match self {
            LineKind::Ask {
                wants: Wants::Address,
                ..
            } => Some(Completes::Addresses),
            LineKind::Ask {
                wants: Wants::Mailbox,
                ..
            }
            | LineKind::ChangeDir { .. }
            | LineKind::BrowseDir => Some(Completes::Mailboxes),
            LineKind::Rule {
                step: LineStep::Target,
                form,
            } if form.takes_mailbox() => Some(Completes::Mailboxes),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Completes {
    Addresses,
    Mailboxes,
}

/// What a one-key prompt's answer is for.
#[derive(Clone)]
pub enum KeyKind {
    /// A one-key question the session asked.
    Ask(KeyAsk),
    /// Confirm printing the selected attachment part.
    PrintPart,
    /// Confirm deleting the selected mailbox.
    DeleteMailbox { spec: String },
    /// R132: purge the drafts marked in the recall list on leaving
    /// it; Enter is yes, as $delete's ask is.
    PurgeDrafts { paths: Vec<std::path::PathBuf> },
    /// R136: take an entry out of the address book; Enter is no.
    Forget(crate::book::Forget),
    /// create-rule in the terminal: a one-key question about the rule
    /// being made.
    Rule { step: KeyStep, form: Box<RuleForm> },
    /// Take this rule, seen at `at`, out of the rules file; Enter is
    /// no ([`crate::rule_list`]).
    DeleteRule {
        at: usize,
        rule: rmut_core::rules::Rule,
    },
}

impl KeyKind {
    /// The answers the question takes, for buttons: the session's for
    /// its own questions, y and n for the front end's.
    pub fn choices(&self) -> Vec<rmut_session::Choice> {
        let yes_no = |yes: &str| {
            vec![
                rmut_session::Choice {
                    key: rmut_session::Key::Char('y'),
                    label: yes.into(),
                    default: false,
                },
                rmut_session::Choice {
                    key: rmut_session::Key::Char('n'),
                    label: "Cancel".into(),
                    default: false,
                },
            ]
        };
        match self {
            KeyKind::Ask(what) => what.choices(),
            KeyKind::PrintPart => yes_no("Print"),
            KeyKind::DeleteMailbox { .. } | KeyKind::DeleteRule { .. } => yes_no("Delete"),
            KeyKind::Forget(crate::book::Forget::Address(_)) => yes_no("Forget"),
            KeyKind::Forget(crate::book::Forget::Alias(_)) => yes_no("Remove"),
            KeyKind::Rule { step, form } => form.choices(*step),
            KeyKind::PurgeDrafts { .. } => {
                let mut choices = yes_no("Purge");
                choices[0].default = true;
                choices
            }
        }
    }
}

/// The prompt on the bottom line.
#[derive(Clone)]
pub enum Prompt {
    Line {
        label: String,
        /// The text and the cursor, edited by the shared line editor.
        edit: LineEdit,
        kind: LineKind,
    },
    Key {
        label: String,
        /// The question in plain words, for a front end that offers
        /// the answers as buttons ([`KeyKind::choices`]).
        question: String,
        kind: KeyKind,
    },
}

impl Prompt {
    /// A paste at this prompt: into a line prompt at the cursor, as
    /// one line ([`crate::editor::paste_line`]; a list at an address
    /// prompt). Some(cut short) when a line took it, None at a
    /// one-key question, which takes no text.
    pub fn paste(&mut self, raw: &str) -> Option<bool> {
        match self {
            Prompt::Line { edit, kind, .. } => {
                let list = kind.completes() == Some(Completes::Addresses);
                let (line, cut_short) = crate::editor::paste_line(raw, list);
                edit.insert_str(&line);
                Some(cut_short)
            }
            Prompt::Key { .. } => None,
        }
    }

    /// What Ctrl+C copies: the selection in the line, or the whole of
    /// it with none. None at a one-key question.
    pub fn text(&self) -> Option<&str> {
        match self {
            Prompt::Line { edit, .. } => Some(edit.copy_text()),
            Prompt::Key { .. } => None,
        }
    }

    /// What Ctrl+X takes out: the selection, or with none the whole
    /// line, empty after it. None at a one-key question.
    pub fn take_text(&mut self) -> Option<String> {
        match self {
            Prompt::Line { edit, .. } => Some(edit.cut_text()),
            Prompt::Key { .. } => None,
        }
    }

    /// The line being typed, if this is a line prompt.
    pub fn edit_mut(&mut self) -> Option<&mut LineEdit> {
        match self {
            Prompt::Line { edit, .. } => Some(edit),
            Prompt::Key { .. } => None,
        }
    }

    /// A line prompt with the cursor at the end of the prefill.
    pub fn line(label: impl Into<String>, buf: String, kind: LineKind) -> Prompt {
        Prompt::Line {
            label: label.into(),
            edit: LineEdit::new(buf),
            kind,
        }
    }
}

/// What a Tab at the prompt comes to, for the front end to finish.
#[derive(Debug, PartialEq, Eq)]
pub enum Tab {
    /// Nothing to complete here, or the line changed with nothing to
    /// say.
    Nothing,
    /// The line changed; this goes on the message line.
    Note(String),
    /// Nothing completed, and why.
    Error(String),
    /// A file prompt: the front end completes against the disk (and
    /// opens its file browser).
    Files {
        buf: String,
        cursor: usize,
        multiple: bool,
    },
    /// Tab on an empty change-mailbox prompt: the prompt is gone, and
    /// the folder browser opens instead, as in mutt; read-only when
    /// the prompt was (Esc c), so what is picked keeps that.
    FolderBrowser { read_only: bool },
}

/// Tab at the prompt: the word before the cursor completed against
/// the aliases (and $query_command) at an address prompt, or the
/// known mailboxes at a mailbox one; a second Tab cycles the
/// candidates. `complete` is the cycle's state between Tabs.
pub fn tab(
    prompt: &mut Option<Prompt>,
    complete: &mut Option<Complete>,
    session: &mut Session,
) -> Tab {
    let Some(Prompt::Line { edit, kind, .. }) = prompt.as_mut() else {
        return Tab::Nothing;
    };
    let (buf, cursor) = (edit.buf.clone(), edit.cursor);
    if let Some(multiple) = kind.file_prompt() {
        return Tab::Files {
            buf,
            cursor,
            multiple,
        };
    }
    let Some(completes) = kind.completes() else {
        return Tab::Nothing;
    };
    if let LineKind::ChangeDir { read_only } = *kind
        && buf.trim().is_empty()
    {
        *prompt = None;
        *complete = None;
        return Tab::FolderBrowser { read_only };
    }
    let set = |edit: &mut LineEdit, (text, at): &(String, usize)| {
        edit.set(text);
        edit.cursor = *at;
    };
    if let Some(c) = complete
        && let Some((next, note)) = c.cycle(&buf)
    {
        set(edit, &next);
        return Tab::Note(note);
    }
    // create-alias's "Address: " carries the message's addresses.
    let offer: Vec<String> = match kind {
        LineKind::Ask {
            what: LineAsk::AliasAddress { offer, .. },
            ..
        } => offer.clone(),
        _ => Vec::new(),
    };
    *complete = None;
    let addresses = completes == Completes::Addresses;
    let (start, word) = Complete::token(&buf, cursor, addresses);
    if word.is_empty() && offer.is_empty() {
        return Tab::Error("nothing to complete".into());
    }
    let mut candidates: Vec<String> = offer
        .into_iter()
        .filter(|o| word.is_empty() || rmut_core::addresses::word_starts(o, &word))
        .collect();
    if !word.is_empty() {
        let found = match addresses {
            true => address_candidates(session, &word),
            false => mailbox_candidates(session, &word),
        };
        for c in found {
            if !candidates.contains(&c) {
                candidates.push(c);
            }
        }
    }
    if candidates.is_empty() {
        return Tab::Error(match addresses {
            true => no_address_matches(session, &word),
            false => format!("no matches for {word}"),
        });
    }
    let (state, next, note) = Complete::first(&buf, cursor, start, candidates);
    set(edit, &next);
    *complete = Some(state);
    note.map_or(Tab::Nothing, Tab::Note)
}

/// R142: Up/Down (`back` is Up) or Shift+Tab at a line prompt, over
/// the candidates a Tab put up: the previous or next one, as Tab
/// cycles. With none up, `start` (a list of suggestions is on the
/// screen, or Shift+Tab was pressed) starts as Tab does, Up and
/// Shift+Tab at the last candidate. None when the key is the
/// history's: no candidates up and nothing to start.
pub fn step(
    prompt: &mut Option<Prompt>,
    complete: &mut Option<Complete>,
    session: &mut Session,
    back: bool,
    start: bool,
) -> Option<Tab> {
    let Some(Prompt::Line { edit, .. }) = prompt.as_mut() else {
        return None;
    };
    if let Some(c) = complete
        && let Some(((text, at), note)) = c.step(&edit.buf, back)
    {
        edit.set(&text);
        edit.cursor = at;
        return Some(Tab::Note(note));
    }
    if !start {
        return None;
    }
    let first = tab(prompt, complete, session);
    match (back, &first) {
        (true, Tab::Note(_)) => step(prompt, complete, session, true, false).or(Some(first)),
        _ => Some(first),
    }
}

/// Tab at a file prompt, mutt's way: the path before the cursor
/// grows to what its directory's names agree on (`last` is what the
/// previous Tab filled in, so a second one can list them). Some(dir,
/// prefix) when the browser should open there instead.
pub fn file_tab(
    prompt: &mut Option<Prompt>,
    last: &mut Option<String>,
    buf: &str,
    cursor: usize,
) -> FileTab {
    let (head, tail) = buf.split_at(crate::editor::byte_at(buf, cursor));
    match crate::files::tab(head, last.as_deref()) {
        crate::files::Tab::Fill(line, n) => {
            if let Some(Prompt::Line { edit, .. }) = prompt {
                edit.set(&format!("{line}{tail}"));
                edit.cursor = line.chars().count();
            }
            *last = Some(line);
            match n > 1 {
                true => FileTab::Note(format!("{n} matches; Tab again lists them")),
                false => FileTab::Done,
            }
        }
        crate::files::Tab::NoMatch => {
            *last = None;
            FileTab::Error(format!("no matches for {head}"))
        }
        crate::files::Tab::Browse { dir, prefix } => FileTab::Browse { dir, prefix },
    }
}

/// What [`file_tab`] comes to.
pub enum FileTab {
    Done,
    Note(String),
    Error(String),
    /// Open the file browser here, the names starting with `prefix`
    /// first.
    Browse {
        dir: Option<std::path::PathBuf>,
        prefix: String,
    },
}

/// R131: Alt+a at an address prompt: an alias of the address before
/// the cursor (one Tab filled in, or typed whole), else of
/// `suggestion` (the window's first, for a word half typed). The
/// prompt is parked under "Alias as: ", the nick prefilled from the
/// address's local part. Err says why not, the prompt left alone.
pub fn alias_from_line(
    prompt: &mut Option<Prompt>,
    suggestion: Option<&str>,
) -> Result<(), String> {
    let Some(Prompt::Line { edit, kind, .. }) = prompt.as_ref() else {
        return Err("Alt+a makes an alias at an address prompt".into());
    };
    if kind.completes() != Some(Completes::Addresses) {
        return Err("Alt+a makes an alias at an address prompt".into());
    }
    let (_, word) = Complete::token(&edit.buf, edit.cursor, true);
    let whole = rmut_core::message::mailboxes(&word);
    let expansion = match whole.as_slice() {
        [one] if one.addr.contains('@') => word,
        _ => match suggestion {
            Some(s) => s.to_string(),
            None => {
                return Err(
                    "no address before the cursor to make an alias of (Tab completes one)".into(),
                );
            }
        },
    };
    let Some(back) = prompt.take() else {
        return Err("no prompt".into());
    };
    let nick = alias::nick_for(&expansion);
    *prompt = Some(Prompt::line(
        "Alias as: ",
        nick,
        LineKind::AliasAs {
            expansion,
            back: Box::new(back),
        },
    ));
    Ok(())
}

/// "Alias as: " answered: the alias made (the session says how it
/// went), and the prompt it came from, to be put back. None for any
/// other kind.
pub fn alias_answer(kind: LineKind, input: &str, session: &mut Session) -> Option<Prompt> {
    let LineKind::AliasAs { expansion, back } = kind else {
        return None;
    };
    if !input.trim().is_empty() {
        session.create_alias(input.trim(), &expansion);
    }
    Some(*back)
}

/// Esc at "Alias as: ": the address prompt under it back, as it was.
/// False when nothing was parked.
pub fn unpark(prompt: &mut Option<Prompt>) -> bool {
    match prompt.take() {
        Some(Prompt::Line {
            kind: LineKind::AliasAs { back, .. },
            ..
        }) => {
            *prompt = Some(*back);
            true
        }
        other => {
            *prompt = other;
            false
        }
    }
}

/// R130: what an address prompt suggests as it is typed, from the
/// second letter of the word before the cursor: the aliases and the
/// address history, as Tab offers them, but not $query_command (a
/// command run on every key). Empty at any other prompt, and when the
/// one suggestion is what is typed already.
pub fn suggestions(prompt: &Option<Prompt>, session: &Session) -> Vec<String> {
    let Some(Prompt::Line { edit, kind, .. }) = prompt else {
        return Vec::new();
    };
    if kind.completes() != Some(Completes::Addresses) {
        return Vec::new();
    }
    let (_, word) = Complete::token(&edit.buf, edit.cursor, true);
    if word.chars().count() < 2 {
        return Vec::new();
    }
    let found = candidates_for(session, &word, false);
    match found.as_slice() {
        [only] if *only == word => Vec::new(),
        _ => found,
    }
}

/// Aliases, then the address history, then $query_command's answers,
/// for a word at an address prompt.
fn address_candidates(session: &Session, word: &str) -> Vec<String> {
    candidates_for(session, word, true)
}

fn candidates_for(session: &Session, word: &str, query: bool) -> Vec<String> {
    let mail = &session.config.mail;
    let history = session
        .config
        .address_history_path()
        .map(|path| rmut_core::addresses::History::load(&path))
        .unwrap_or_default();
    alias::complete(
        word,
        &alias::load(mail.alias_file.as_deref()),
        &history,
        rmut_core::addresses::now(),
        mail.query_command.as_deref().filter(|_| query),
        mail.sort_alias.as_deref(),
    )
}

/// R135: what Tab says when nothing at an address prompt matches: with
/// nothing learned yet, how to learn, and while learning, that it is
/// under way.
fn no_address_matches(session: &Session, word: &str) -> String {
    let empty = session
        .config
        .address_history_path()
        .is_some_and(|path| rmut_core::addresses::History::load(&path).is_empty());
    match (session.learning(), empty) {
        (true, _) => format!("no matches for {word}; still learning addresses"),
        (false, true) => {
            format!("no matches for {word}; no addresses learned yet (:exec learn-addresses)")
        }
        (false, false) => format!("no matches for {word}"),
    }
}

/// The known mailboxes a word begins, as written or tilde-expanded,
/// so ~/Mail and /home/jane/Mail both hit.
fn mailbox_candidates(session: &mut Session, word: &str) -> Vec<String> {
    let expanded = expand_tilde(word).display().to_string();
    session
        .folder_candidates()
        .into_iter()
        .map(|(spec, _)| spec)
        .filter(|s| {
            s.starts_with(word) || expand_tilde(s).display().to_string().starts_with(&expanded)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::session;

    fn change_dir(buf: &str) -> Option<Prompt> {
        Some(Prompt::line(
            "Open mailbox: ",
            buf.into(),
            LineKind::ChangeDir { read_only: false },
        ))
    }

    fn line(prompt: &Option<Prompt>) -> String {
        match prompt {
            Some(Prompt::Line { edit, .. }) => edit.buf.clone(),
            _ => panic!("no line prompt"),
        }
    }

    /// A paste goes into a line prompt at the cursor, a list of
    /// addresses joined at an address prompt and as one line
    /// elsewhere; a one-key question takes none. Copy and cut take
    /// the whole line.
    #[test]
    fn a_paste_goes_into_the_line() {
        let mut to = Prompt::line(
            "To: ",
            "jane@example.com, ".into(),
            LineKind::Ask {
                what: LineAsk::Limit,
                wants: Wants::Address,
            },
        );
        assert_eq!(to.paste("sam@example.com\nalex@example.com\n"), Some(false));
        assert_eq!(
            to.text().unwrap(),
            "jane@example.com, sam@example.com, alex@example.com"
        );
        let mut search = Prompt::line("Search for: ", "".into(), LineKind::PagerSearch);
        assert_eq!(search.paste("two\nlines"), Some(false));
        assert_eq!(search.text(), Some("two lines"));
        assert_eq!(search.take_text().as_deref(), Some("two lines"));
        assert_eq!(search.text(), Some(""));
        let mut question = Prompt::Key {
            label: "Delete? ".into(),
            question: "Delete?".into(),
            kind: KeyKind::PrintPart,
        };
        assert_eq!(question.paste("y"), None);
        assert_eq!(question.text(), None);
        assert_eq!(question.take_text(), None);
    }

    /// Tab on an empty change-mailbox prompt opens the browser; on a
    /// word, completes it from the known mailboxes, and says when
    /// nothing matches.
    #[test]
    fn tab_completes_a_mailbox_or_opens_the_browser() {
        let (dir, mut s) = session(1);
        let work = dir.path().join("work");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(work.join(sub)).unwrap();
        }
        s.config.mail.mailboxes = vec![work.display().to_string()];
        let mut complete = None;
        let mut prompt = change_dir("");
        assert_eq!(
            tab(&mut prompt, &mut complete, &mut s),
            Tab::FolderBrowser { read_only: false }
        );
        assert!(prompt.is_none());
        let typed = format!("{}/wo", dir.path().display());
        let mut prompt = change_dir(&typed);
        tab(&mut prompt, &mut complete, &mut s);
        assert_eq!(line(&prompt), work.display().to_string());
        let mut prompt = change_dir("/nowhere/at-all");
        assert_eq!(
            tab(&mut prompt, &mut complete, &mut s),
            Tab::Error("no matches for /nowhere/at-all".into())
        );
    }

    /// R130: Tab at To finds a person written to before by part of
    /// their name, the alias first, and fills in the whole address.
    #[test]
    fn tab_finds_people_written_to_before() {
        let (dir, mut s) = session(1);
        let aliases = dir.path().join("aliases");
        std::fs::write(&aliases, "alias pn Petr Nemec <nemec@example.com>\n").unwrap();
        s.config.mail.alias_file = Some(aliases.display().to_string());
        let mut history = rmut_core::addresses::History::default();
        history.record(
            "Novák, Petr",
            "petr@example.com",
            rmut_core::addresses::now(),
        );
        history
            .save(
                &s.config.address_history_path().unwrap(),
                rmut_core::addresses::now(),
            )
            .unwrap();
        let to = |buf: &str| {
            Some(Prompt::line(
                "To: ",
                buf.into(),
                LineKind::Ask {
                    what: LineAsk::Limit,
                    wants: Wants::Address,
                },
            ))
        };
        let mut complete = None;
        let mut prompt = to("jane@example.com, nova");
        assert_eq!(tab(&mut prompt, &mut complete, &mut s), Tab::Nothing);
        assert_eq!(
            line(&prompt),
            "jane@example.com, \"Novák, Petr\" <petr@example.com>"
        );
        let mut complete = None;
        let mut prompt = to("petr");
        tab(&mut prompt, &mut complete, &mut s);
        assert_eq!(line(&prompt), "Petr Nemec <nemec@example.com>");
        let (candidates, _) = complete.as_ref().unwrap().candidates();
        assert_eq!(
            candidates,
            [
                "Petr Nemec <nemec@example.com>",
                "\"Novák, Petr\" <petr@example.com>"
            ]
        );
        // With the history off, only the alias.
        s.config.mail.address_history = Some(false);
        let mut complete = None;
        let mut prompt = to("nova");
        assert_eq!(
            tab(&mut prompt, &mut complete, &mut s),
            Tab::Error("no matches for nova".into())
        );
    }

    /// R135: Tab at an address prompt finding nothing in an empty
    /// history says how to fill it; once something is learned, or with
    /// the history off, it says only that nothing matched.
    #[test]
    fn tab_with_nothing_learned_says_how_to_learn() {
        let (dir, mut s) = session(1);
        // Never the user's own alias file.
        s.config.mail.alias_file = Some(dir.path().join("aliases").display().to_string());
        let to = |buf: &str| {
            Some(Prompt::line(
                "To: ",
                buf.into(),
                LineKind::Ask {
                    what: LineAsk::Limit,
                    wants: Wants::Address,
                },
            ))
        };
        let hint = "no matches for nova; no addresses learned yet (:exec learn-addresses)";
        let mut complete = None;
        let mut prompt = to("nova");
        assert_eq!(
            tab(&mut prompt, &mut complete, &mut s),
            Tab::Error(hint.into())
        );
        // An empty history file is still nothing learned.
        rmut_core::addresses::History::default()
            .save(
                &s.config.address_history_path().unwrap(),
                rmut_core::addresses::now(),
            )
            .unwrap();
        assert_eq!(
            tab(&mut to("nova"), &mut None, &mut s),
            Tab::Error(hint.into())
        );
        let mut history = rmut_core::addresses::History::default();
        let now = rmut_core::addresses::now();
        history.record("Sam Roe", "sam@example.com", now);
        history
            .save(&s.config.address_history_path().unwrap(), now)
            .unwrap();
        assert_eq!(
            tab(&mut to("nova"), &mut None, &mut s),
            Tab::Error("no matches for nova".into())
        );
        std::fs::remove_file(s.config.address_history_path().unwrap()).unwrap();
        s.config.mail.address_history = Some(false);
        assert_eq!(
            tab(&mut to("nova"), &mut None, &mut s),
            Tab::Error("no matches for nova".into())
        );
    }

    /// R131: Alt+a at an address prompt makes an alias of the address
    /// before the cursor (what Tab filled in), or of the suggestion the
    /// window shows; "Alias as: " parks the address prompt and gives
    /// it back as it was, whether the alias is saved or Esc'd.
    #[test]
    fn alt_a_makes_an_alias_and_gives_the_line_back() {
        let (dir, mut s) = session(1);
        let aliases = dir.path().join("aliases");
        s.config.mail.alias_file = Some(aliases.display().to_string());
        let to = |buf: &str| {
            Some(Prompt::line(
                "To: ",
                buf.into(),
                LineKind::Ask {
                    what: LineAsk::Limit,
                    wants: Wants::Address,
                },
            ))
        };
        let mut prompt = to("sam@example.com, Petr Novák <petr@example.com>");
        assert_eq!(alias_from_line(&mut prompt, None), Ok(()));
        match &prompt {
            Some(Prompt::Line { label, edit, .. }) => {
                assert_eq!((label.as_str(), edit.buf.as_str()), ("Alias as: ", "petr"));
            }
            _ => panic!("the nick question"),
        }
        let Some(Prompt::Line { kind, .. }) = prompt.take() else {
            panic!()
        };
        let back = alias_answer(kind, "pn", &mut s);
        assert_eq!(
            line(&back),
            "sam@example.com, Petr Novák <petr@example.com>",
            "the To line as it was"
        );
        assert!(
            std::fs::read_to_string(&aliases)
                .unwrap()
                .contains("alias pn Petr Novák <petr@example.com>")
        );
        // Esc at "Alias as: " gives the line back too.
        let mut prompt = to("sam@example.com");
        alias_from_line(&mut prompt, None).unwrap();
        assert!(unpark(&mut prompt));
        assert_eq!(line(&prompt), "sam@example.com");
        assert!(!unpark(&mut prompt), "nothing parked under To");
        // A half-typed word: the window's suggestion, or a refusal.
        let mut prompt = to("nov");
        assert!(alias_from_line(&mut prompt, None).is_err());
        assert_eq!(line(&prompt), "nov");
        alias_from_line(&mut prompt, Some("Petr Novák <petr@example.com>")).unwrap();
        assert!(matches!(&prompt, Some(Prompt::Line { label, .. }) if label == "Alias as: "));
        // Not an address prompt: nothing.
        let mut prompt = change_dir("x");
        assert!(alias_from_line(&mut prompt, None).is_err());
    }

    /// R142: the arrows and Shift+Tab move over the candidates up
    /// both ways; with none up the arrows are the history's, unless a
    /// list of suggestions is on the screen.
    #[test]
    fn the_arrows_and_shift_tab_step_the_candidates() {
        let (_dir, mut s) = session(1);
        let now = rmut_core::addresses::now();
        let mut history = rmut_core::addresses::History::default();
        history.record("Sam Doe", "sam@example.com", now);
        history.record("Sam Roe", "samr@example.com", now);
        history.record("Sam Moe", "samm@example.com", now);
        history
            .save(&s.config.address_history_path().unwrap(), now)
            .unwrap();
        let to = || {
            Some(Prompt::line(
                "To: ",
                "sa".into(),
                LineKind::Ask {
                    what: LineAsk::Limit,
                    wants: Wants::Address,
                },
            ))
        };
        let mut complete = None;
        let mut prompt = to();
        // Nothing up, no list on the screen: the history's key.
        assert_eq!(step(&mut prompt, &mut complete, &mut s, false, false), None);
        assert_eq!(line(&prompt), "sa");
        tab(&mut prompt, &mut complete, &mut s);
        let first = line(&prompt);
        let mut down =
            |prompt: &mut Option<Prompt>, back| step(prompt, &mut complete, &mut s, back, false);
        assert_eq!(
            down(&mut prompt, false),
            Some(Tab::Note("match 2/3".into()))
        );
        let second = line(&prompt);
        assert_ne!(second, first);
        assert_eq!(down(&mut prompt, true), Some(Tab::Note("match 1/3".into())));
        assert_eq!(line(&prompt), first);
        assert_eq!(down(&mut prompt, true), Some(Tab::Note("match 3/3".into())));
        // A list on the screen: Down takes the first, Up the last.
        let mut complete = None;
        let mut prompt = to();
        step(&mut prompt, &mut complete, &mut s, false, true);
        assert_eq!(line(&prompt), first);
        let mut complete = None;
        let mut prompt = to();
        assert_eq!(
            step(&mut prompt, &mut complete, &mut s, true, true),
            Some(Tab::Note("match 3/3".into()))
        );
    }

    /// R131: Tab on an empty "Address: " of create-alias lists the
    /// message's addresses, the first one mutt would pick first.
    #[test]
    fn tab_at_the_alias_address_offers_the_message() {
        let (_dir, mut s) = session(1);
        let offer = vec![
            "Sam Roe <sam@example.com>".to_string(),
            "jane@example.com".to_string(),
        ];
        let mut prompt = Some(Prompt::line(
            "Address: ",
            String::new(),
            LineKind::Ask {
                what: LineAsk::AliasAddress {
                    nick: Some("sam".into()),
                    offer: offer.clone(),
                },
                wants: Wants::Address,
            },
        ));
        let mut complete = None;
        tab(&mut prompt, &mut complete, &mut s);
        assert_eq!(line(&prompt), "Sam Roe <sam@example.com>");
        tab(&mut prompt, &mut complete, &mut s);
        assert_eq!(line(&prompt), "jane@example.com");
    }

    /// Tab on an empty read-only open (Esc c) opens the browser read
    /// only too, so what is picked there keeps the request.
    #[test]
    fn the_read_only_open_browses_read_only() {
        let (_dir, mut s) = session(1);
        let mut complete = None;
        let mut prompt = Some(Prompt::line(
            "Open mailbox read-only: ",
            String::new(),
            LineKind::ChangeDir { read_only: true },
        ));
        assert_eq!(
            tab(&mut prompt, &mut complete, &mut s),
            Tab::FolderBrowser { read_only: true }
        );
    }

    /// A file prompt is the front end's to complete against the disk;
    /// a prompt that completes nothing leaves the line alone.
    #[test]
    fn tab_hands_files_back_and_leaves_other_prompts_alone() {
        let (_dir, mut s) = session(1);
        let mut complete = None;
        let mut prompt = Some(Prompt::line(
            "Save to: ",
            "/tmp/x".into(),
            LineKind::SavePart,
        ));
        assert_eq!(
            tab(&mut prompt, &mut complete, &mut s),
            Tab::Files {
                buf: "/tmp/x".into(),
                cursor: 6,
                multiple: false
            }
        );
        let mut prompt = Some(Prompt::line("/", "abc".into(), LineKind::PagerSearch));
        assert_eq!(tab(&mut prompt, &mut complete, &mut s), Tab::Nothing);
        assert_eq!(line(&prompt), "abc");
    }
}
