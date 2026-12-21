//! One index row: the `$index_format` text and the style its marks
//! and the `[[color_index]]` rules give it. Both front ends draw the
//! mailbox from here; only the selection marking is their own.

use std::collections::HashMap;
use std::fmt::Write as _;

use rmut_core::format::{self, IndexFields};
use rmut_core::pattern::{self, Pattern};
use rmut_core::{message, pattern::Position};
use rmut_session::Session;

use crate::pager::humanize_size;
use crate::style::Style;
use crate::theme::Theme;

/// How often each Message-ID occurs, for the `~=` (duplicate)
/// pattern in a color rule. Counted once per draw, and only when one
/// of `rules` asks: a big mailbox is milliseconds a frame.
pub fn id_counts<'a>(
    session: &'a Session,
    rules: &[(Vec<Pattern>, Style)],
) -> HashMap<&'a str, usize> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    if !rules
        .iter()
        .any(|(patterns, _)| pattern::mentions_duplicate(patterns))
    {
        return counts;
    }
    for m in &session.msgs {
        if let Some(id) = m.env.msg_id.as_deref() {
            *counts.entry(id).or_default() += 1;
        }
    }
    counts
}

/// mutt's $to_chars (" +TCFL") for how a message relates to me, the
/// third %Z slot when it is not tagged. Precedence is mutt's: sent by
/// me, then To (alone, or among others), then Cc, then a subscribed
/// list; ' ' for none of them.
pub fn recipient_mark(session: &Session, env: &message::Envelope) -> char {
    let me = session.me();
    if me.wrote(&env.from_full) {
        'F'
    } else if me.any(&env.to) {
        // mutt's '+' means sole recipient: one To and no Cc.
        if env.to.len() == 1 && env.cc.is_empty() {
            '+'
        } else {
            'T'
        }
    } else if me.any(&env.cc) {
        'C'
    } else if env
        .to
        .iter()
        .chain(&env.cc)
        .any(|a| session.subscribed.iter().any(|m| m.is_match(a)))
    {
        'L'
    } else {
        ' '
    }
}

/// Who the mail went to (`To Sam`) when I wrote it, for the author
/// column: mutt's `make_from` with `me` set. None for anyone else's
/// mail, and for mine with no recipient.
pub fn sent_to<'a>(session: &Session, env: &'a message::Envelope) -> Option<&'a str> {
    match session.me().wrote(&env.from_full) {
        true => env.addressee.as_deref(),
        false => None,
    }
}

/// What a recipient mark means, in words, for a front end that shows
/// it as a picture: None for ' '.
pub fn recipient_meaning(mark: char) -> Option<&'static str> {
    match mark {
        '+' => Some("to you alone"),
        'T' => Some("to you and others"),
        'C' => Some("cc to you"),
        'F' => Some("from you"),
        'L' => Some("to a list you are subscribed to"),
        _ => None,
    }
}

/// The text and style of the row showing `visible[vi]` (message
/// `mi`), unpadded and unselected: the front end lays the cursor
/// over it.
pub fn row(
    session: &Session,
    theme: &Theme,
    rules: &[(Vec<Pattern>, Style)],
    id_counts: &HashMap<&str, usize>,
    vi: usize,
    mi: usize,
) -> (String, Style) {
    let msg = &session.msgs[mi];
    let env = &msg.env;
    let status = env.file.flags.status_char(env.file.is_new);
    let flagged = if env.file.flags.flagged { '!' } else { ' ' };
    // Third %Z slot, mutt-style: the tag mark, or how the mail
    // relates to me.
    let mark = match env.tagged {
        true => '*',
        false => recipient_mark(session, env),
    };
    let (depth, hidden) = session.thread_info(mi);
    let fmt = session
        .config
        .index
        .format
        .as_deref()
        .unwrap_or(format::DEFAULT_FORMAT);
    // mutt's $hide_thread_subject: a reply repeating its parent's
    // subject shows only the tree arrow.
    let mut subject = if session.subject_hidden(mi) {
        String::new()
    } else {
        env.subject.clone()
    };
    // The hidden count rides on the subject unless the format
    // places it itself with %M.
    if let Some(n) = hidden
        && !fmt.contains("%M")
        && !fmt.contains("?M?")
    {
        let _ = write!(subject, " ({n} hidden)");
    }
    if depth > 0 {
        // mutt stars the arrow of a message the subject fallback
        // placed, so a thread says which of it the senders meant.
        let arrow = if session.subject_threaded(mi) {
            "└*"
        } else {
            "└>"
        };
        subject = format!("{}{arrow}{subject}", "  ".repeat(depth - 1));
    }
    let text = format::render(
        fmt,
        &IndexFields {
            number: vi + 1,
            status,
            flag: flagged,
            mark,
            date: &message::format_index_date_with(
                env.date,
                session.config.index.date_format.as_deref(),
            ),
            from: &env.from,
            size: &humanize_size(env.file.size),
            lines: env.lines,
            list: env.list.as_deref(),
            addressee: sent_to(session, env),
            label: env.label.as_deref(),
            hidden,
            subject: &subject,
        },
    );
    let mut style = Style::new();
    if status == 'N' || status == 'O' {
        style = style.bold();
    }
    if status == 'D' {
        style = style.fg(theme.deleted);
    } else if env.tagged {
        style = style.fg(theme.tagged);
    } else if env.file.flags.flagged {
        style = style.fg(theme.flagged);
    }
    // The first matching [[color_index]] rule wins over the
    // built-in slot colors.
    let pos = Position {
        number: vi + 1,
        current: session.sel + 1,
        last: session.visible.len(),
        duplicate: env
            .msg_id
            .as_deref()
            .is_some_and(|id| id_counts.get(id).copied().unwrap_or(0) > 1),
    };
    if let Some((_, rule)) = rules
        .iter()
        .find(|(patterns, _)| pattern::matches_in(patterns, env, session.scope(pos), None))
    {
        style = style.patch(*rule);
    }
    (text, style)
}

/// mutt's number entry in the index: a run of digits, then Enter
/// goes to that message. Any other key ends the run and is handled as
/// usual; Esc just gives it up.
#[derive(Default)]
pub struct NumberJump(String);

impl NumberJump {
    /// Whether digits are being typed (a plain Esc then ends the run
    /// rather than starting mutt's Esc prefix).
    pub fn is_typing(&self) -> bool {
        !self.0.is_empty()
    }

    /// The key, if it is the number entry's: true when it was taken
    /// (a digit, or the Enter or Esc that ends a run).
    pub fn key(&mut self, key: &crate::KeyEvent, session: &mut Session) -> bool {
        use crate::KeyCode;
        if let KeyCode::Char(c) = key.code
            && c.is_ascii_digit()
            && key.modifiers.is_empty()
        {
            self.0.push(c);
            session.note(format!("Jump to message: {}", self.0));
            return true;
        }
        if self.0.is_empty() {
            return false;
        }
        let typed = std::mem::take(&mut self.0);
        match key.code {
            KeyCode::Enter => {
                match typed.parse::<usize>() {
                    Ok(n) if n >= 1 && n <= session.visible.len() => {
                        session.select(n - 1);
                        session.note("");
                    }
                    _ => session.error(format!("no message {typed}")),
                }
                true
            }
            KeyCode::Esc => {
                session.note("");
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Color;
    use crate::testing::{session, session_with};

    fn theme() -> Theme {
        Theme::from_config(&rmut_core::config::Config::default()).0
    }

    /// The third %Z slot: a tag, then how the mail relates to me,
    /// in mutt's order.
    #[test]
    fn the_mark_says_how_the_mail_reaches_me() {
        let mut config = rmut_core::config::Config::default();
        config.ui.theme = None;
        config.identity.email = Some("sam@example.com".into());
        config.index.format = Some("%Z|%s".into());
        let (_dir, mut s) = session_with(1, config);
        let mark = |s: &Session| {
            let (text, _) = row(s, &theme(), &[], &HashMap::new(), 0, 0);
            text.chars().nth(2).unwrap()
        };
        assert_eq!(mark(&s), '+', "sole recipient");
        s.msgs[0].env.cc = vec!["pat@example.com".into()];
        assert_eq!(mark(&s), 'T', "To, among others");
        s.msgs[0].env.to = vec!["pat@example.com".into()];
        s.msgs[0].env.cc = vec!["sam@example.com".into()];
        assert_eq!(mark(&s), 'C');
        s.msgs[0].env.from_full = "Sam <sam@example.com>".into();
        assert_eq!(mark(&s), 'F', "sent by me first");
        s.msgs[0].env.tagged = true;
        assert_eq!(mark(&s), '*', "a tag before all");
    }

    /// Mail I wrote shows who it went to where the author would be,
    /// so a Sent folder is not a column of my own name (R162).
    #[test]
    fn my_mail_names_its_recipient() {
        let mut config = rmut_core::config::Config::default();
        config.ui.theme = None;
        config.identity.email = Some("sam@example.com".into());
        config.index.format = Some("%F|%L|%s".into());
        let (_dir, mut s) = session_with(1, config);
        s.msgs[0].env.addressee = Some("To Pat Doe".into());
        let text = |s: &Session| row(s, &theme(), &[], &HashMap::new(), 0, 0).0;
        let author = s.msgs[0].env.from.clone();
        assert!(text(&s).starts_with(&format!("{author}|{author}|")));
        s.msgs[0].env.from_full = "Sam <sam@example.com>".into();
        assert!(
            text(&s).starts_with("To Pat Doe|To Pat Doe|"),
            "{}",
            text(&s)
        );
    }

    /// New mail is bold, a deleted message wears the theme's color,
    /// and the first matching color rule goes over both.
    #[test]
    fn the_style_follows_flags_then_rules() {
        let (_dir, mut s) = session(2);
        let theme = theme();
        s.msgs[0].env.file.flags.seen = false;
        s.msgs[0].env.file.is_new = true;
        let (_, style) = row(&s, &theme, &[], &HashMap::new(), 0, 0);
        assert!(style.bold);
        s.msgs[1].env.file.flags.deleted = true;
        let (_, style) = row(&s, &theme, &[], &HashMap::new(), 1, 1);
        assert_eq!(style.fg, Some(theme.deleted));
        let rules = vec![(
            rmut_core::pattern::parse("~s m1").unwrap(),
            Style::new().fg(Color::Magenta),
        )];
        let (_, style) = row(&s, &theme, &rules, &HashMap::new(), 1, 1);
        assert_eq!(style.fg, Some(Color::Magenta));
    }

    /// Message-IDs are counted only for a rule with `~=` in it, and
    /// then a repeated one marks both rows.
    #[test]
    fn duplicates_are_counted_only_when_asked() {
        let (_dir, mut s) = session(3);
        s.msgs[1].env.msg_id = s.msgs[0].env.msg_id.clone();
        let plain = vec![(rmut_core::pattern::parse("~s m").unwrap(), Style::new())];
        assert!(id_counts(&s, &plain).is_empty());
        let dup = vec![(
            rmut_core::pattern::parse("~=").unwrap(),
            Style::new().fg(Color::Red),
        )];
        let counts = id_counts(&s, &dup);
        assert_eq!(counts.values().max(), Some(&2));
        let red = |vi: usize, mi: usize| row(&s, &theme(), &dup, &counts, vi, mi).1.fg;
        let dups = (0..3).filter(|&i| red(i, s.visible[i]) == Some(Color::Red));
        assert_eq!(dups.count(), 2);
    }
}
