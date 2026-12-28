//! The review of a run of the saved rules, minus the drawing: what
//! could not run on top, then a row for each rule that found
//! something to do, with a tick, and under an opened rule a row for
//! each of its messages, with a tick of its own. Both front ends draw
//! [`Review::lines`] and hand it their keys.

use rmut_core::rules::Action;
use rmut_session::RuleRun;

use crate::{KeyCode, KeyEvent};

/// The help bar's text for the screen.
pub const HELP: &str = "q:Discard Enter:Apply t:Tick a:All v:Open j/k:Move Space/-:Page";

/// What a key asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    /// Apply what is ticked, and leave.
    Apply,
    /// Leave, applying nothing.
    Close,
}

/// One row of the screen.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Text(String),
    Heading(String),
    /// Entry `index` (a rule, or a message under an opened one), its
    /// tick and text, `selected` under the cursor.
    Item {
        index: usize,
        selected: bool,
        text: String,
    },
}

/// What an entry is: rule `0`, or message `1` of rule `0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Rule(usize),
    Message(usize, usize),
}

/// How much of an entry is ticked: a rule can be ticked in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    All,
    Some,
    None,
}

/// An entry as a front end with rows of its own draws it.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub entry: Entry,
    pub tick: Tick,
    /// The rule's name, or the message's sender.
    pub title: String,
    /// What the rule does, or the message's subject.
    pub detail: String,
    /// A rule's count ("3 of 14"); empty for a message.
    pub count: String,
}

pub struct Review {
    pub run: RuleRun,
    /// Which rules show their messages.
    open: Vec<bool>,
    /// The entry under the cursor.
    pub sel: usize,
    /// The first row in view.
    pub top: usize,
}

impl Review {
    pub fn new(run: RuleRun) -> Review {
        Review {
            open: vec![false; run.groups.len()],
            run,
            sel: 0,
            top: 0,
        }
    }

    /// The entries, top to bottom: each rule, and under an opened one
    /// its messages.
    pub fn entries(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        for (g, group) in self.run.groups.iter().enumerate() {
            out.push(Entry::Rule(g));
            if self.open.get(g).copied().unwrap_or(false) {
                out.extend((0..group.hits.len()).map(|h| Entry::Message(g, h)));
            }
        }
        out
    }

    /// How many messages there are, and how many are ticked.
    pub fn counts(&self) -> (usize, usize) {
        let all = self.run.groups.iter().map(|g| g.hits.len()).sum();
        let ticked = self.run.groups.iter().map(|g| g.accepted()).sum();
        (all, ticked)
    }

    /// The status line's text.
    pub fn status(&self) -> String {
        let (all, ticked) = self.counts();
        format!(
            "---rmut: rules [Rules:{} Messages:{all} Ticked:{ticked}]",
            self.run.groups.len()
        )
    }

    /// Entry `index` as a row of title, detail and count.
    pub fn row(&self, index: usize) -> Option<Row> {
        let entry = *self.entries().get(index)?;
        Some(match entry {
            Entry::Rule(g) => {
                let group = self.run.groups.get(g)?;
                let (ticked, all) = (group.accepted(), group.hits.len());
                Row {
                    entry,
                    tick: match ticked {
                        0 => Tick::None,
                        n if n == all => Tick::All,
                        _ => Tick::Some,
                    },
                    title: group.rule.clone(),
                    detail: match (&group.action, &group.target) {
                        (Action::Move(_), Some(to)) => format!("move to {to}"),
                        (action, _) => action.describe(),
                    },
                    count: format!("{ticked} of {all}"),
                }
            }
            Entry::Message(g, h) => {
                let hit = self.run.groups.get(g)?.hits.get(h)?;
                Row {
                    entry,
                    tick: match hit.accepted {
                        true => Tick::All,
                        false => Tick::None,
                    },
                    title: hit.from.clone(),
                    detail: hit.subject.clone(),
                    count: String::new(),
                }
            }
        })
    }

    /// Every row, top to bottom.
    pub fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        if !self.run.problems.is_empty() {
            out.push(Line::Heading(format!(
                "Not run ({}):",
                self.run.problems.len()
            )));
            out.extend(
                self.run
                    .problems
                    .iter()
                    .map(|p| Line::Text(format!("  {p}"))),
            );
            out.push(Line::Text(String::new()));
        }
        out.push(Line::Heading(format!(
            "Rules with something to do ({}): t ticks, v opens, Enter applies what is ticked",
            self.run.groups.len()
        )));
        for index in 0..self.entries().len() {
            let Some(row) = self.row(index) else {
                continue;
            };
            let tick = match row.tick {
                Tick::All => 'x',
                Tick::Some => '-',
                Tick::None => ' ',
            };
            let text = match row.entry {
                Entry::Rule(_) => format!(
                    "[{tick}] {:<24.24} {}  ({} messages)",
                    row.title, row.detail, row.count
                ),
                Entry::Message(..) => {
                    format!("      [{tick}] {:<20.20} {}", row.title, row.detail)
                }
            };
            out.push(Line::Item {
                index,
                selected: index == self.sel,
                text,
            });
        }
        out
    }

    /// The row entry `index` sits on.
    fn row_of(&self, index: usize) -> usize {
        self.lines().len() - self.entries().len() + index
    }

    /// Bring the cursor into a view `page` rows high.
    fn fit(&mut self, page: usize) {
        let row = self.row_of(self.sel);
        let page = page.max(1);
        if row < self.top {
            self.top = row;
        } else if row >= self.top + page {
            self.top = row + 1 - page;
        }
    }

    /// The most `top` may be with `page` rows in view.
    fn max_top(&self, page: usize) -> usize {
        self.lines().len().saturating_sub(page.max(1))
    }

    /// Tick or untick entry `index` (a click on its row): a rule
    /// takes all its messages with it, ticked unless they all were.
    pub fn toggle(&mut self, index: usize) {
        let Some(&entry) = self.entries().get(index) else {
            return;
        };
        match entry {
            Entry::Rule(g) => {
                if let Some(group) = self.run.groups.get_mut(g) {
                    let on = group.accepted() < group.hits.len();
                    for hit in &mut group.hits {
                        hit.accepted = on;
                    }
                }
            }
            Entry::Message(g, h) => {
                if let Some(hit) = self.run.groups.get_mut(g).and_then(|g| g.hits.get_mut(h)) {
                    hit.accepted = !hit.accepted;
                }
            }
        }
        self.sel = index;
    }

    /// Show or hide the messages of the rule entry `index` belongs
    /// to; the cursor goes to the rule's own row.
    pub fn open_or_close(&mut self, index: usize) {
        let Some(&entry) = self.entries().get(index) else {
            return;
        };
        let g = match entry {
            Entry::Rule(g) | Entry::Message(g, _) => g,
        };
        if let Some(open) = self.open.get_mut(g) {
            *open = !*open;
        }
        if let Some(at) = self.entries().iter().position(|e| *e == Entry::Rule(g)) {
            self.sel = at;
        }
    }

    pub fn key(&mut self, key: &KeyEvent, page: usize) -> Step {
        let n = self.entries().len();
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Step::Close,
            KeyCode::Enter => return Step::Apply,
            KeyCode::Char('j') | KeyCode::Down if n > 0 => {
                self.sel = (self.sel + 1).min(n - 1);
                self.fit(page);
            }
            KeyCode::Char('k') | KeyCode::Up if n > 0 => {
                self.sel = self.sel.saturating_sub(1);
                self.fit(page);
            }
            // mutt's t: toggle, then move on.
            KeyCode::Char('t') if n > 0 => {
                self.toggle(self.sel);
                self.sel = (self.sel + 1).min(n - 1);
                self.fit(page);
            }
            // The rule's messages, shown or hidden.
            KeyCode::Char('v') | KeyCode::Right | KeyCode::Left if n > 0 => {
                self.open_or_close(self.sel);
                self.fit(page);
            }
            // All ticked, or none if they all were.
            KeyCode::Char('a') => {
                let (all, ticked) = self.counts();
                let on = ticked < all;
                for group in &mut self.run.groups {
                    for hit in &mut group.hits {
                        hit.accepted = on;
                    }
                }
            }
            KeyCode::Char(' ') | KeyCode::PageDown => {
                self.top = (self.top + page.max(1)).min(self.max_top(page));
            }
            KeyCode::Char('-') | KeyCode::PageUp => {
                self.top = self.top.saturating_sub(page.max(1));
            }
            KeyCode::Home => self.top = 0,
            KeyCode::End => self.top = self.max_top(page),
            _ => {}
        }
        Step::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KeyModifiers;
    use rmut_session::{RuleGroup, RuleHit};

    fn review() -> Review {
        let group = |rule: &str, action: Action, target: Option<&str>, n: usize| RuleGroup {
            rule: rule.into(),
            action,
            target: target.map(str::to_string),
            hits: (1..=n)
                .map(|i| RuleHit::detached("Jane", &format!("{rule} {i}")))
                .collect(),
        };
        Review::new(RuleRun {
            groups: vec![
                group("News", Action::Move("=News".into()), Some("/mail/News"), 3),
                group("CI", Action::Delete, None, 2),
            ],
            problems: vec!["Bad: \"[ci\" is not a regular expression".into()],
        })
    }

    fn press(r: &mut Review, c: char, page: usize) -> Step {
        r.key(&KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), page)
    }

    fn items(r: &Review) -> Vec<String> {
        r.lines()
            .into_iter()
            .filter_map(|line| match line {
                Line::Item { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_rules_are_listed_with_what_they_would_do() {
        let r = review();
        let lines = r.lines();
        assert_eq!(lines[0], Line::Heading("Not run (1):".into()));
        assert_eq!(
            lines[1],
            Line::Text("  Bad: \"[ci\" is not a regular expression".into())
        );
        assert_eq!(
            items(&r),
            [
                "[x] News                     move to /mail/News  (3 of 3 messages)",
                "[x] CI                       delete  (2 of 2 messages)",
            ]
        );
        assert_eq!(r.status(), "---rmut: rules [Rules:2 Messages:5 Ticked:5]");
        let Some(Line::Item { selected, .. }) = lines.get(4) else {
            panic!("an item");
        };
        assert!(*selected, "the cursor starts on the first rule");
    }

    #[test]
    fn a_rule_opens_on_its_messages_and_each_has_a_tick() {
        let mut r = review();
        assert_eq!(press(&mut r, 'v', 20), Step::Stay);
        assert_eq!(
            r.entries(),
            [
                Entry::Rule(0),
                Entry::Message(0, 0),
                Entry::Message(0, 1),
                Entry::Message(0, 2),
                Entry::Rule(1),
            ]
        );
        // Down onto the second message, and t unticks it and moves on.
        press(&mut r, 'j', 20);
        press(&mut r, 'j', 20);
        press(&mut r, 't', 20);
        assert_eq!(r.sel, 3);
        assert!(!r.run.groups[0].hits[1].accepted);
        let shown = items(&r);
        assert!(shown[0].starts_with("[-] News") && shown[0].contains("(2 of 3 messages)"));
        assert_eq!(shown[2], "      [ ] Jane                 News 2");
        assert_eq!(r.row(0).unwrap().tick, Tick::Some);
        assert_eq!(r.row(2).unwrap().detail, "News 2");
        // v on a message closes its rule, the cursor back on the rule.
        press(&mut r, 'v', 20);
        assert_eq!(r.entries(), [Entry::Rule(0), Entry::Rule(1)]);
        assert_eq!(r.sel, 0);
        // t on a rule ticked in part ticks it whole; again, unticks it.
        press(&mut r, 't', 20);
        assert_eq!(r.run.groups[0].accepted(), 3);
        assert_eq!(r.sel, 1);
        r.toggle(0);
        assert_eq!(r.run.groups[0].accepted(), 0);
        assert_eq!(r.sel, 0, "a click puts the cursor on its row");
        // a ticks everything while something is not, then nothing.
        press(&mut r, 'a', 20);
        assert_eq!(r.counts(), (5, 5));
        press(&mut r, 'a', 20);
        assert_eq!(r.counts(), (5, 0));
    }

    #[test]
    fn the_view_follows_the_cursor_and_q_discards() {
        let mut r = review();
        press(&mut r, 'v', 3);
        for _ in 0..4 {
            press(&mut r, 'j', 3);
        }
        assert_eq!(r.sel, 4, "the last entry");
        // Rows: heading, problem, blank, heading, then five entries.
        assert_eq!(r.top, 6, "row 8 at the bottom of a view of 3");
        press(&mut r, 'j', 3);
        assert_eq!(r.sel, 4, "no further");
        press(&mut r, '-', 3);
        assert_eq!(r.top, 3);
        assert_eq!(press(&mut r, 'q', 3), Step::Close);
        assert_eq!(
            r.key(&KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), 3),
            Step::Apply
        );
    }
}
