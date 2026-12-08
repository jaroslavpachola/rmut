//! For the front ends' tests: an open mailbox made to behave as an
//! IMAP folder whose server answers only when the test says so, to
//! see what a front end does while a job is out.

use std::sync::mpsc::{Receiver, Sender};

use anyhow::{Result, anyhow};

use crate::{Backend, Done, Facts, Imap, Job, Session};

/// The server's side of the mailbox: the jobs the session asked for,
/// and a way to answer them.
pub struct Server {
    asked: Receiver<Job>,
    answer: Sender<Result<Done>>,
}

/// Put the session's mailbox behind a server answered by hand. Its
/// files stay where they are, as the cache of the folder.
pub fn answered_by_hand(session: &mut Session) -> Server {
    let facts = Facts {
        spec: "imap:test/INBOX".into(),
        account: rmut_core::config::Account::new("test", "jane"),
        mailbox: "INBOX".into(),
        cache: session.dir.clone(),
        pending_backfill: Vec::new(),
    };
    let (imap, asked, answer) = Imap::by_hand(facts);
    session.backend = Backend::Imap {
        imap: Box::new(imap),
        idle: None,
        backfill: None,
    };
    Server { asked, answer }
}

impl Server {
    /// The body search asked for, if the next job is one.
    pub fn body_search(&self) -> Option<String> {
        match self.asked.try_recv() {
            Ok(Job::SearchBody(term)) => Some(term),
            _ => None,
        }
    }

    /// Answer the job out with a failure: the session reads the copy
    /// it has instead.
    pub fn fail(&self) {
        let _ = self.answer.send(Err(anyhow!("not answered")));
    }
}
