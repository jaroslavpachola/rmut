//! The saved rules in one place (`rules`), minus the drawing: a row a
//! rule, in the order they run, with whether it is on, what it does
//! and how many messages of the open mailbox it matches; what the
//! file could not give stands above them. Both front ends draw
//! [`RuleList::lines`] and hand it their keys.
//!
//! There is no Save: a key changes the file there and then, through
//! the session's `edit_rules`, which reads it again first, and the
//! list shows what was written. So another rmut, or an editor, may
//! change the file meanwhile.

use rmut_core::rules::Rule;
use rmut_session::Session;

use crate::prompt::{KeyKind, Prompt};
use crate::rule_form::{RuleForm, place_of};
use crate::rules::Line;
use crate::{KeyCode, KeyEvent, KeyModifiers};

/// The help bar's text for the screen. A key each where the two do
/// different things: a click on a hint sends its first key.
pub const HELP: &str =
    "q:Back j/k:Move t:On/Off e:Edit n:New d:Delete K:Up J:Down r:Run Space:Page -:Page back";

/// What a key asked for.
pub enum Step {
    Stay,
    /// Back to the index.
    Close,
    /// Leave, and run the rules (run-rules).
    Run,
    /// A rule to make or change, in the form; the list is read again
    /// ([`RuleList::reload_saved`]) once it is saved.
    Form(Box<RuleForm>),
    /// A question first, [`KeyKind::DeleteRule`].
    Ask(Prompt),
}

/// A rule, and how it stands in the open mailbox.
#[derive(Clone, Debug)]
struct Entry {
    rule: Rule,
    /// How many messages it matches, or what is wrong with its
    /// pattern.
    matches: Result<usize, String>,
    /// Why it cannot run in this mailbox, its pattern being right.
    elsewhere: Option<String>,
}

/// A rule as a front end with rows of its own draws it.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub on: bool,
    pub title: String,
    /// What it does, and its pattern.
    pub detail: String,
    /// "3 messages", or what is wrong with the pattern.
    pub count: String,
    /// It cannot run in this mailbox; the detail says why.
    pub elsewhere: bool,
    /// Its pattern is wrong: it runs nowhere.
    pub wrong: bool,
}

pub struct RuleList {
    entries: Vec<Entry>,
    /// Rules in the file that could not be understood.
    problems: Vec<String>,
    /// Why the file could not be read at all.
    error: Option<String>,
    /// What the counts are of: the mailbox's size and the limit.
    counted: (usize, Option<String>),
    /// The rule under the cursor.
    pub sel: usize,
    /// The first row in view.
    pub top: usize,
}

impl RuleList {
    /// The rules as the file has them, each counted.
    pub fn open(session: &Session) -> RuleList {
        let mut list = RuleList {
            entries: Vec::new(),
            problems: Vec::new(),
            error: None,
            counted: (0, None),
            sel: 0,
            top: 0,
        };
        list.read(session);
        list
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The rule under the cursor.
    pub fn selected(&self) -> Option<&Rule> {
        self.entries.get(self.sel).map(|e| &e.rule)
    }

    fn rules(&self) -> Vec<Rule> {
        self.entries.iter().map(|e| e.rule.clone()).collect()
    }

    fn read(&mut self, session: &Session) {
        match session.rules() {
            Ok(loaded) => {
                self.take(session, loaded.rules);
                self.problems = loaded.problems;
            }
            Err(err) => {
                self.take(session, Vec::new());
                self.error = Some(format!("{err:#}"));
            }
        }
    }

    /// Show these rules, which the file was read or written with. A
    /// pattern counted already keeps its count while the mailbox and
    /// the limit are the same: one that reads the messages' files is
    /// slow over a big mailbox.
    fn take(&mut self, session: &Session, rules: Vec<Rule>) {
        let now = (
            session.msgs.len(),
            session.limit.as_ref().map(|(text, _)| text.clone()),
        );
        let old = match self.counted == now {
            true => std::mem::take(&mut self.entries),
            false => Vec::new(),
        };
        self.entries = rules
            .into_iter()
            .map(|rule| {
                let matches = old
                    .iter()
                    .find(|e| e.rule.pattern == rule.pattern)
                    .map_or_else(
                        || session.rule_matches(&rule.pattern),
                        |e| e.matches.clone(),
                    );
                Entry {
                    elsewhere: match matches {
                        Ok(_) => session.rule_runs_here(&rule).err(),
                        Err(_) => None,
                    },
                    matches,
                    rule,
                }
            })
            .collect();
        self.counted = now;
        self.problems.clear();
        self.error = None;
        self.sel = self.sel.min(self.entries.len().saturating_sub(1));
    }

    /// Read the file again, the cursor staying on its rule.
    pub fn reload(&mut self, session: &Session, page: usize) {
        let was = self.selected().cloned();
        self.read(session);
        if let Some(was) = was
            && let Ok(at) = place_of(&self.rules(), self.sel, &was)
        {
            self.sel = at;
        }
        self.fit(page);
    }

    /// Read the file again after the form saved a rule: the cursor
    /// goes to the rule that was not there before.
    pub fn reload_saved(&mut self, session: &Session, page: usize) {
        let before = self.rules();
        self.reload(session, page);
        if let Some(at) = self.entries.iter().position(|e| !before.contains(&e.rule)) {
            self.sel = at;
            self.fit(page);
        }
    }

    /// Whether the file can be changed; read again first when it
    /// could not, as it may have been put right by hand since.
    fn writable(&mut self, session: &mut Session, page: usize) -> bool {
        let broken = |list: &RuleList| list.error.is_some() || !list.problems.is_empty();
        if broken(self) {
            self.reload(session, page);
        }
        if broken(self) {
            session.error("the rules file has to be put right by hand first");
            return false;
        }
        true
    }

    /// Change the rule `was`, last seen at `at`, in the file:
    /// `change` gets the rules and its place among them now, and says
    /// where the cursor goes. False when the file would not have it,
    /// the reason said and the list read again.
    fn change(
        &mut self,
        session: &mut Session,
        (at, was): (usize, &Rule),
        page: usize,
        change: impl FnOnce(&mut Vec<Rule>, usize) -> usize,
    ) -> bool {
        let mut to = at;
        let written = session.edit_rules(|rules| {
            let at = place_of(rules, at, was)?;
            to = change(rules, at);
            Ok(())
        });
        match written {
            Ok(rules) => {
                self.sel = to;
                self.take(session, rules);
                self.fit(page);
                true
            }
            Err(err) => {
                session.error(format!("rules not changed: {err:#}"));
                self.reload(session, page);
                false
            }
        }
    }

    /// The same for the rule under the cursor.
    fn change_selected(
        &mut self,
        session: &mut Session,
        page: usize,
        change: impl FnOnce(&mut Vec<Rule>, usize) -> usize,
    ) {
        if let Some(was) = self.selected().cloned() {
            self.change(session, (self.sel, &was), page, change);
        }
    }

    /// The question's yes: the rule taken out of the file.
    pub fn delete(&mut self, session: &mut Session, at: usize, rule: &Rule, page: usize) {
        let gone = self.change(session, (at, rule), page, |rules, at| {
            rules.remove(at);
            at
        });
        if gone {
            session.note(format!("rule deleted: {}", rule.name));
        }
    }

    fn on(&self) -> usize {
        self.entries.iter().filter(|e| e.rule.on).count()
    }

    /// The status line's text.
    pub fn status(&self) -> String {
        format!(
            "---rmut: saved rules [Rules:{} On:{}]",
            self.len(),
            self.on()
        )
    }

    /// "3 rules, 2 on", beside a screen's title.
    pub fn summary(&self) -> String {
        format!("{}, {} on", count_of(self.len(), "rule"), self.on())
    }

    /// The heading over the rules.
    fn heading(&self) -> String {
        let of = match self.counted.1 {
            Some(_) => "inside the limit",
            None => "in this mailbox",
        };
        format!("Saved rules, in the order they run, with what each matches {of}:")
    }

    /// Rule `index` as a row.
    pub fn row(&self, index: usize) -> Option<Row> {
        let Entry {
            rule,
            matches,
            elsewhere,
        } = self.entries.get(index)?;
        let does = rule.action.describe();
        let does = match elsewhere {
            Some(why) => format!("{does} (cannot run here: {why})"),
            None => does,
        };
        Some(Row {
            on: rule.on,
            title: rule.name.clone(),
            detail: format!("{does} \u{b7} {}", rule.pattern),
            count: match matches {
                Ok(count) => count_of(*count, "message"),
                Err(why) => why.clone(),
            },
            elsewhere: elsewhere.is_some(),
            wrong: matches.is_err(),
        })
    }

    /// What stands above the rules: what is wrong with the file.
    pub fn notes(&self) -> Vec<Line> {
        let mut out = Vec::new();
        if let Some(err) = &self.error {
            out.push(Line::Heading(
                "The rules file cannot be read. Put it right by hand:".into(),
            ));
            out.push(Line::Text(format!("  {err}")));
        }
        if !self.problems.is_empty() {
            out.push(Line::Heading(format!(
                "Not understood ({}). Put right or take out by hand, before the rules can be changed here:",
                self.problems.len()
            )));
            out.extend(self.problems.iter().map(|p| Line::Text(format!("  {p}"))));
        }
        if self.is_empty() && out.is_empty() {
            out.push(Line::Text(
                "No rules yet. n makes one, and so does create-rule on a message.".into(),
            ));
        } else if !out.is_empty() {
            out.push(Line::Text(String::new()));
        }
        out
    }

    /// Every row as text, top to bottom.
    pub fn lines(&self) -> Vec<Line> {
        let mut out = self.notes();
        if self.is_empty() {
            return out;
        }
        out.push(Line::Heading(self.heading()));
        for index in 0..self.len() {
            let Some(row) = self.row(index) else {
                continue;
            };
            let tick = match row.on {
                true => 'x',
                false => ' ',
            };
            out.push(Line::Item {
                index,
                selected: index == self.sel,
                // The count before the rest, which may be cut off.
                text: format!(
                    "[{tick}] {:<24.24} {:>12}  {}",
                    row.title, row.count, row.detail
                ),
            });
        }
        out
    }

    /// Bring the cursor into a view `page` rows high.
    fn fit(&mut self, page: usize) {
        let page = page.max(1);
        let lines = self.lines().len();
        let row = lines - self.len() + self.sel;
        if self.sel == 0 && row < page {
            // The first rule: what stands above it is in view too.
            self.top = 0;
        } else if row < self.top {
            self.top = row;
        } else if row >= self.top + page {
            self.top = row + 1 - page;
        }
        self.top = self.top.min(lines.saturating_sub(page));
    }

    /// Move the cursor by whole rows; past the first rule, or with
    /// none, the view alone goes on to what stands above.
    fn step(&mut self, by: usize, down: bool, page: usize) {
        let last = self.len().saturating_sub(1);
        if self.is_empty() || (!down && self.sel == 0) {
            let most = self.lines().len().saturating_sub(page.max(1));
            self.top = match down {
                true => (self.top + by).min(most),
                false => self.top.saturating_sub(by),
            };
            return;
        }
        self.sel = match down {
            true => (self.sel + by).min(last),
            false => self.sel.saturating_sub(by),
        };
        self.fit(page);
    }

    /// A click on rule `index`.
    pub fn select(&mut self, index: usize) {
        if index < self.len() {
            self.sel = index;
        }
    }

    pub fn key(&mut self, session: &mut Session, key: &KeyEvent, page: usize) -> Step {
        // A letter here writes to the file: only the letter itself.
        if key.modifiers.contains(KeyModifiers::CONTROL)
            || key.modifiers.contains(KeyModifiers::ALT)
        {
            return Step::Stay;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Step::Close,
            KeyCode::Char('r') => return Step::Run,
            KeyCode::Char('j') | KeyCode::Down => self.step(1, true, page),
            KeyCode::Char('k') | KeyCode::Up => self.step(1, false, page),
            KeyCode::Char(' ') | KeyCode::PageDown => self.step(page.max(1), true, page),
            KeyCode::Char('-') | KeyCode::PageUp => self.step(page.max(1), false, page),
            KeyCode::Home => {
                self.sel = 0;
                self.top = 0;
                self.fit(page);
            }
            KeyCode::End => self.step(self.len().max(self.lines().len()), true, page),
            KeyCode::Char('t') => self.change_selected(session, page, |rules, at| {
                rules[at].on = !rules[at].on;
                at
            }),
            KeyCode::Char('K') if self.sel > 0 => {
                self.change_selected(session, page, |rules, at| {
                    let to = at.saturating_sub(1);
                    rules.swap(at, to);
                    to
                });
            }
            KeyCode::Char('J') if self.sel + 1 < self.len() => {
                self.change_selected(session, page, |rules, at| {
                    let to = (at + 1).min(rules.len() - 1);
                    rules.swap(at, to);
                    to
                });
            }
            KeyCode::Char('e') | KeyCode::Enter => {
                if !self.is_empty()
                    && self.writable(session, page)
                    && let Some(rule) = self.selected().cloned()
                {
                    let form = RuleForm::edit(session, self.sel, rule);
                    return Step::Form(Box::new(form));
                }
            }
            KeyCode::Char('n') if self.writable(session, page) => {
                // From the selected message; with none, from nothing.
                let form = RuleForm::from_message(session)
                    .unwrap_or_else(|| RuleForm::from_pattern(session, ""));
                return Step::Form(Box::new(form));
            }
            KeyCode::Char('d') => {
                if !self.is_empty()
                    && self.writable(session, page)
                    && let Some(rule) = self.selected().cloned()
                {
                    let question = format!("Delete rule \"{}\"?", rule.name);
                    return Step::Ask(Prompt::Key {
                        label: format!("{question} (y/n): "),
                        question,
                        kind: KeyKind::DeleteRule { at: self.sel, rule },
                    });
                }
            }
            _ => {}
        }
        Step::Stay
    }
}

/// "1 message", "3 messages".
fn count_of(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        _ => format!("{n} {what}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::session;
    use rmut_core::rules::Action;

    fn rule(name: &str, pattern: &str, action: Action) -> Rule {
        Rule {
            name: name.into(),
            pattern: pattern.into(),
            action,
            on: true,
        }
    }

    /// Three messages, and three rules saved: one, two and all of
    /// them matched.
    fn three() -> (tempfile::TempDir, Session) {
        let (dir, s) = session(3);
        s.edit_rules(|rules| {
            rules.extend([
                rule("One", "~s m1", Action::Flag),
                rule("Two", "~s m[12]", Action::Move("/mail/News".into())),
                rule("All", "~A", Action::Delete),
            ]);
            Ok(())
        })
        .unwrap();
        (dir, s)
    }

    fn press(list: &mut RuleList, s: &mut Session, code: KeyCode) -> Step {
        list.key(s, &KeyEvent::new(code, KeyModifiers::NONE), 20)
    }

    fn names(rules: &[Rule]) -> Vec<&str> {
        rules.iter().map(|r| r.name.as_str()).collect()
    }

    fn saved(s: &Session) -> Vec<Rule> {
        s.rules().unwrap().rules
    }

    fn items(list: &RuleList) -> Vec<String> {
        list.lines()
            .into_iter()
            .filter_map(|line| match line {
                Line::Item { text, .. } => Some(text),
                Line::Text(_) | Line::Heading(_) => None,
            })
            .collect()
    }

    #[test]
    fn the_rules_are_listed_with_what_they_match() {
        let (_dir, mut s) = three();
        let list = RuleList::open(&s);
        assert_eq!(
            items(&list),
            [
                "[x] One                         1 message  flag \u{b7} ~s m1",
                "[x] Two                        2 messages  move to /mail/News \u{b7} ~s m[12]",
                "[x] All                        3 messages  delete \u{b7} ~A",
            ]
        );
        assert_eq!(list.status(), "---rmut: saved rules [Rules:3 On:3]");
        assert_eq!(list.summary(), "3 rules, 3 on");
        assert!(list.heading().ends_with("in this mailbox:"));
        // A pattern that is no regex says so in the count's place; a
        // move this mailbox cannot make says why.
        s.edit_rules(|rules| {
            rules[0].pattern = "~s \"[m\"".into();
            rules[1].action = Action::Move("imap:work/News".into());
            Ok(())
        })
        .unwrap();
        s.set_quick_limit(Some("~s m2")).unwrap();
        let list = RuleList::open(&s);
        let (bad, away, all) = (
            list.row(0).unwrap(),
            list.row(1).unwrap(),
            list.row(2).unwrap(),
        );
        assert!(bad.wrong && !bad.elsewhere);
        assert_eq!(bad.count, "\"[m\" is not a regular expression");
        assert!(away.elsewhere && !away.wrong);
        assert!(
            away.detail
                .starts_with("move to imap:work/News (cannot run here: a local mailbox"),
            "{}",
            away.detail
        );
        assert_eq!(away.count, "1 message", "counted all the same");
        assert_eq!(all.count, "1 message", "inside the limit");
        assert!(list.heading().ends_with("inside the limit:"));
    }

    #[test]
    fn a_rule_is_turned_off_and_on_in_the_file() {
        let (_dir, mut s) = three();
        let mut list = RuleList::open(&s);
        press(&mut list, &mut s, KeyCode::Char('j'));
        press(&mut list, &mut s, KeyCode::Char('t'));
        let on: Vec<bool> = saved(&s).iter().map(|r| r.on).collect();
        assert_eq!(on, [true, false, true]);
        assert_eq!(list.sel, 1, "the cursor stays");
        assert!(items(&list)[1].starts_with("[ ] Two"));
        assert_eq!(list.status(), "---rmut: saved rules [Rules:3 On:2]");
        press(&mut list, &mut s, KeyCode::Char('t'));
        assert!(saved(&s)[1].on);
        // Only the letter itself: a control key changes nothing.
        list.key(
            &mut s,
            &KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
            20,
        );
        assert!(saved(&s)[1].on);
    }

    #[test]
    fn a_rule_moves_with_the_cursor_and_stops_at_the_ends() {
        let (_dir, mut s) = three();
        let mut list = RuleList::open(&s);
        press(&mut list, &mut s, KeyCode::Char('K'));
        assert_eq!(names(&saved(&s)), ["One", "Two", "All"], "first already");
        press(&mut list, &mut s, KeyCode::Char('J'));
        assert_eq!(names(&saved(&s)), ["Two", "One", "All"]);
        assert_eq!(list.sel, 1);
        press(&mut list, &mut s, KeyCode::Char('J'));
        press(&mut list, &mut s, KeyCode::Char('J'));
        assert_eq!(names(&saved(&s)), ["Two", "All", "One"], "last already");
        assert_eq!(list.selected().unwrap().name, "One");
        press(&mut list, &mut s, KeyCode::Char('K'));
        assert_eq!(names(&saved(&s)), ["Two", "One", "All"]);
        assert_eq!(list.sel, 1);
    }

    #[test]
    fn a_rule_is_deleted_after_a_question() {
        let (_dir, mut s) = three();
        let mut list = RuleList::open(&s);
        press(&mut list, &mut s, KeyCode::End);
        let Step::Ask(Prompt::Key { label, kind, .. }) =
            press(&mut list, &mut s, KeyCode::Char('d'))
        else {
            panic!("d asks");
        };
        assert_eq!(label, "Delete rule \"All\"? (y/n): ");
        assert_eq!(saved(&s).len(), 3, "not before the answer");
        let KeyKind::DeleteRule { at, rule } = kind else {
            panic!("a delete question");
        };
        list.delete(&mut s, at, &rule, 20);
        assert_eq!(names(&saved(&s)), ["One", "Two"]);
        assert_eq!(list.sel, 1, "on what is left");
        // Gone already: said, and the others are left alone.
        list.delete(&mut s, at, &rule, 20);
        assert_eq!(saved(&s).len(), 2);
    }

    /// Another rmut, or an editor, changed the file under the list:
    /// a key acts on the rule it shows, wherever that is now, and on
    /// nothing when it is gone.
    #[test]
    fn a_change_behind_the_list_is_picked_up() {
        let (_dir, mut s) = three();
        let mut list = RuleList::open(&s);
        let behind = |s: &Session, change: &dyn Fn(&mut Vec<Rule>)| {
            s.edit_rules(|rules| {
                change(rules);
                Ok(())
            })
            .unwrap();
        };
        behind(&s, &|rules| {
            rules.insert(0, rule("New", "~U", Action::Read));
        });
        press(&mut list, &mut s, KeyCode::Char('t'));
        let now = saved(&s);
        assert_eq!(names(&now), ["New", "One", "Two", "All"]);
        assert!(now[0].on && !now[1].on, "One, not what is in its place");
        assert_eq!((list.len(), list.sel), (4, 1), "and the list shows it");
        behind(&s, &|rules| {
            rules.remove(1);
        });
        press(&mut list, &mut s, KeyCode::Char('t'));
        assert_eq!(names(&saved(&s)), ["New", "Two", "All"]);
        assert!(saved(&s).iter().all(|r| r.on), "nothing changed");
        assert_eq!(list.len(), 3, "read again");
    }

    #[test]
    fn a_file_with_a_problem_is_shown_and_left_alone() {
        let (_dir, mut s) = session(1);
        let path = s.rules_path().unwrap();
        let half = "[[rules]]\nname = \"Shred\"\npattern = \"~A\"\naction = \"shred\"\n\
                    [[rules]]\nname = \"Good\"\npattern = \"~A\"\naction = \"flag\"\n";
        std::fs::write(&path, half).unwrap();
        let mut list = RuleList::open(&s);
        let lines = list.lines();
        assert!(matches!(&lines[0], Line::Heading(h) if h.starts_with("Not understood (1).")));
        assert!(matches!(&lines[1], Line::Text(t) if t.starts_with("  Shred: unknown action")));
        assert_eq!(items(&list).len(), 1, "the rule that is right");
        for key in ['t', 'd', 'e', 'n'] {
            assert!(matches!(
                press(&mut list, &mut s, KeyCode::Char(key)),
                Step::Stay
            ));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), half, "{key}");
        }
        // Not TOML: nothing to list, and what is wrong.
        std::fs::write(&path, "[[rules]]\nname = \n").unwrap();
        list.reload(&s, 20);
        assert!(list.is_empty());
        let lines = list.lines();
        assert!(matches!(&lines[0], Line::Heading(h) if h.contains("cannot be read")));
        assert!(matches!(&lines[1], Line::Text(t) if t.contains("rules.toml")));
        // Put right by hand meanwhile, a key finds it so.
        std::fs::write(&path, "").unwrap();
        assert!(matches!(
            press(&mut list, &mut s, KeyCode::Char('n')),
            Step::Form(_)
        ));
    }

    /// The counts are made once: a body pattern reads every message,
    /// and a key must not wait for it. New mail counts again.
    #[test]
    fn a_count_is_kept_while_the_mailbox_is_the_same() {
        let (dir, mut s) = three();
        s.edit_rules(|rules| {
            rules[0].pattern = "~b \"body 1\"".into();
            Ok(())
        })
        .unwrap();
        let mut list = RuleList::open(&s);
        assert_eq!(list.row(0).unwrap().count, "1 message");
        // The body it matched is gone from the disk: a count made
        // now would be of nothing.
        let file = dir.path().join("cur/0001.x:2,S");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("body 1", "other")).unwrap();
        press(&mut list, &mut s, KeyCode::Char('j'));
        press(&mut list, &mut s, KeyCode::Char('k'));
        press(&mut list, &mut s, KeyCode::Char('t'));
        press(&mut list, &mut s, KeyCode::Char('J'));
        assert_eq!(list.row(1).unwrap().count, "1 message", "kept");
        assert_eq!(RuleList::open(&s).row(1).unwrap().count, "0 messages");
    }

    #[test]
    fn the_form_opens_on_the_rule_and_the_cursor_comes_back_to_it() {
        let (_dir, mut s) = three();
        let mut list = RuleList::open(&s);
        press(&mut list, &mut s, KeyCode::Char('j'));
        let Step::Form(mut form) = press(&mut list, &mut s, KeyCode::Enter) else {
            panic!("Enter edits");
        };
        assert!(form.is_edit());
        assert_eq!(form.pattern, "~s m[12]");
        form.pattern = "~s m0".into();
        form.changed();
        form.save(&s).unwrap();
        list.reload_saved(&s, 20);
        assert_eq!(list.sel, 1);
        assert_eq!(list.selected().unwrap().pattern, "~s m0");
        assert_eq!(list.row(1).unwrap().count, "1 message", "counted again");
        // A new one is made from the selected message, and goes last.
        let Step::Form(mut form) = press(&mut list, &mut s, KeyCode::Char('n')) else {
            panic!("n makes one");
        };
        assert!(!form.is_edit() && form.pattern.starts_with("~f "));
        form.action = crate::rule_form::ActionKind::Read;
        form.changed();
        form.save(&s).unwrap();
        list.reload_saved(&s, 20);
        assert_eq!((list.len(), list.sel), (4, 3));
        // With no message it starts empty; no rules say how to begin.
        let (_dir, mut s) = session(0);
        let mut list = RuleList::open(&s);
        assert!(matches!(&list.lines()[..], [Line::Text(t)] if t.starts_with("No rules yet.")));
        for code in [KeyCode::Char('t'), KeyCode::Char('d'), KeyCode::Enter] {
            assert!(matches!(press(&mut list, &mut s, code), Step::Stay));
        }
        let Step::Form(form) = press(&mut list, &mut s, KeyCode::Char('n')) else {
            panic!("n makes one");
        };
        assert_eq!(form.pattern, "");
        assert!(matches!(
            press(&mut list, &mut s, KeyCode::Char('r')),
            Step::Run
        ));
        assert!(matches!(
            press(&mut list, &mut s, KeyCode::Esc),
            Step::Close
        ));
    }

    #[test]
    fn the_view_follows_the_cursor() {
        let (_dir, mut s) = session(1);
        s.edit_rules(|rules| {
            rules.extend((0..10).map(|n| rule(&format!("r{n}"), "~A", Action::Flag)));
            Ok(())
        })
        .unwrap();
        let mut list = RuleList::open(&s);
        let mut press = |list: &mut RuleList, code: KeyCode| {
            list.key(&mut s, &KeyEvent::new(code, KeyModifiers::NONE), 4);
            (list.sel, list.top)
        };
        // A heading, then the rules: rule n is on row n + 1.
        assert_eq!(press(&mut list, KeyCode::Char(' ')), (4, 2));
        assert_eq!(press(&mut list, KeyCode::End), (9, 7));
        assert_eq!(press(&mut list, KeyCode::Char('j')), (9, 7), "no further");
        assert_eq!(press(&mut list, KeyCode::Char('-')), (5, 6));
        assert_eq!(press(&mut list, KeyCode::Home), (0, 0));
    }
}
