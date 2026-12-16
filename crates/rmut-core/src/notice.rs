//! What an operation has to say for itself.
//!
//! Operations used to write their outcome into the TUI's status
//! field, which made every one of them a piece of the TUI. A notice
//! is that outcome as a value: the operation emits it, and whoever
//! installed the sink decides what it looks like. A terminal draws it
//! on the message line; a test reads it.

/// One thing worth telling the user, in the operation's own terms.
///
/// `Info` and `Error` carry prose, which is all most outcomes are.
/// A variant earns its own shape when something other than a person
/// wants to read it: a test asserting on what a sync did should not
/// have to parse a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Error(String),
    /// A mailbox sync that got through: messages purged, and flag
    /// changes written back.
    Synced {
        deleted: usize,
        updated: usize,
    },
    /// Mail has arrived, where the prose says. A front end asked for
    /// mutt's $beep_new needs to know that without reading the
    /// sentence, which is what earns this its own shape.
    NewMail(String),
}

impl Notice {
    /// Whether this is bad news: the front end colours it, and rings
    /// the bell if the user asked for one.
    pub fn is_error(&self) -> bool {
        matches!(self, Notice::Error(_))
    }

    /// Whether mail has just arrived: $beep_new rings for it.
    pub fn is_new_mail(&self) -> bool {
        matches!(self, Notice::NewMail(_))
    }

    /// The prose for a front end with a line to spare.
    pub fn text(&self) -> String {
        match self {
            Notice::Info(msg) | Notice::Error(msg) | Notice::NewMail(msg) => msg.clone(),
            Notice::Synced { deleted, updated } => {
                format!("synced: {deleted} deleted, {updated} updated")
            }
        }
    }
}

/// Where notices go. The front end installs one and reads it back
/// however it likes.
pub trait NoticeSink: Send {
    fn notice(&mut self, notice: Notice);
    /// The last notice, or nothing since the last `clear`. A copy, so
    /// a sink behind a lock can answer it.
    fn latest(&self) -> Option<Notice>;
    /// Forget it: a new key means the old message has been read.
    fn clear(&mut self);
    /// Ring the bell: mutt's $beep on an error, $beep_new on new
    /// mail. The session decides when; a sink with no bell to ring (a
    /// window, a script writing to stdout) keeps quiet.
    fn bell(&mut self) {}
}

/// The message line both front ends keep: mutt's says one thing at a
/// time, so the last notice is the only one worth keeping, and it
/// goes on the next key, once the user has had their chance to read
/// it. Cloned, it is a second handle on the same line, so the front
/// end and the session it drives write to one place.
#[derive(Clone, Default)]
pub struct MessageLine {
    line: std::sync::Arc<std::sync::Mutex<LineState>>,
    /// What rings the bell, where there is one to ring.
    bell: Option<fn()>,
}

#[derive(Default)]
struct LineState {
    latest: Option<Notice>,
    /// How many notices have been given, so a repeat of the same words
    /// still reads as a new one.
    given: u64,
}

impl MessageLine {
    /// A line whose bell is `bell` (a terminal's BEL, say).
    pub fn with_bell(bell: fn()) -> MessageLine {
        MessageLine {
            bell: Some(bell),
            ..MessageLine::default()
        }
    }

    /// The last notice and how many have been given in all.
    pub fn latest_given(&self) -> (Option<Notice>, u64) {
        let line = self.line.lock().unwrap_or_else(|e| e.into_inner());
        (line.latest.clone(), line.given)
    }
}

impl NoticeSink for MessageLine {
    fn notice(&mut self, notice: Notice) {
        let mut line = self.line.lock().unwrap_or_else(|e| e.into_inner());
        line.latest = Some(notice);
        line.given += 1;
    }

    fn latest(&self) -> Option<Notice> {
        self.latest_given().0
    }

    fn clear(&mut self) {
        self.line.lock().unwrap_or_else(|e| e.into_inner()).latest = None;
    }

    fn bell(&mut self) {
        if let Some(bell) = self.bell {
            bell();
        }
    }
}

/// The sink a test wants: every notice, in order, behind a handle, so
/// the test can read what was said while whatever it is driving holds
/// a handle of its own.
#[derive(Debug, Clone, Default)]
pub struct Log(std::sync::Arc<std::sync::Mutex<Vec<Notice>>>);

impl Log {
    /// Everything said since the last `clear`, oldest first.
    pub fn notices(&self) -> Vec<Notice> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The prose of the last thing said, empty when nothing was.
    pub fn last_text(&self) -> String {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last()
            .map(Notice::text)
            .unwrap_or_default()
    }

    /// Whether anything said matches; the usual test question.
    pub fn said(&self, needle: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|n| n.text().contains(needle))
    }
}

impl NoticeSink for Log {
    fn notice(&mut self, notice: Notice) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(notice);
    }

    fn latest(&self) -> Option<Notice> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last()
            .cloned()
    }

    fn clear(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_reads_as_prose() {
        let notice = Notice::Synced {
            deleted: 2,
            updated: 3,
        };
        assert_eq!(notice.text(), "synced: 2 deleted, 3 updated");
        assert!(!notice.is_error());
    }

    #[test]
    fn new_mail_is_prose_a_bell_can_recognize() {
        let notice = Notice::NewMail("new mail in inbox (+2)".into());
        assert_eq!(notice.text(), "new mail in inbox (+2)");
        assert!(notice.is_new_mail() && !notice.is_error());
        assert!(!Notice::Info("x".into()).is_new_mail());
    }

    #[test]
    fn a_log_keeps_the_order_and_a_handle_reads_it() {
        let log = Log::default();
        let mut handle = log.clone();
        handle.notice(Notice::Info("first".into()));
        handle.notice(Notice::Error("second".into()));
        assert_eq!(log.notices().len(), 2);
        assert_eq!(log.last_text(), "second");
        assert!(log.said("fir"));
        handle.clear();
        assert_eq!(log.notices(), vec![]);
    }
}
