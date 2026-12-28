//! The IMAP connection, on a thread of its own.
//!
//! An IMAP conversation is one command at a time over one socket, and
//! every one of them can take as long as the network feels like. Run
//! on the thread that draws the screen, that is a freeze: no keys
//! read, nothing repainted, no way out. So the connection lives here
//! instead, behind a channel: the session sends a [`Job`], the thread
//! runs it, and the answer comes back as a [`Done`].
//!
//! What the session needs to know cheaply and constantly (which
//! account, which folder, where the cache is) is not down the
//! channel; it is in [`Facts`], kept beside the handle.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use anyhow::{Result, anyhow};
use rmut_core::config::Account;

use crate::Session;
use rmut_core::maildir::Flags;
use rmut_core::remote::{Progress, Remote};

/// What the session asks the connection to do.
pub enum Job {
    /// Complete the cached messages whose files hold headers only.
    FetchBodies(Vec<PathBuf>),
    /// Headers the open left to the backfill, wanted now.
    FetchHeaders(Vec<u32>),
    /// A `$` sync: flag changes first, then the purge.
    Sync {
        flags: Vec<(PathBuf, Flags)>,
        deletes: Vec<PathBuf>,
    },
    /// $trash: UID COPY before a purge.
    CopyToFolder {
        paths: Vec<PathBuf>,
        mailbox: String,
    },
    /// A pending move carried out at a purge: the marks that go with
    /// the messages first (never the deleted one), then UID MOVE, or
    /// UID COPY where the server has no MOVE.
    MoveToFolder {
        paths: Vec<PathBuf>,
        flags: Vec<(PathBuf, Flags)>,
        mailbox: String,
    },
    /// APPEND: into a named folder, or into the account's Sent when
    /// no name is given (an Fcc).
    Append {
        mailbox: Option<String>,
        flags: Flags,
        body: Vec<u8>,
    },
    /// Several APPENDs into one folder of the account (a tagged save),
    /// stopping at the first one refused.
    AppendAll {
        mailbox: String,
        messages: Vec<(Flags, Vec<u8>)>,
    },
    /// The poll tick: has anything happened on the server?
    CheckNew,
    /// The folder browser's list, with UNSEEN counts.
    Folders,
    /// The unread counts of these folders, for a sidebar.
    Unseen(Vec<String>),
    /// Server-side `~b`: which UIDs hold this text.
    SearchBody(String),
    /// Another folder of the same account, on this connection. With a
    /// config, the folder's cache is opened here too, once mirrored,
    /// and comes back as the mailbox (R153): an open of a big folder
    /// takes seconds, which the thread drawing the screen must not
    /// spend. Without one (going back after a failed take-over), the
    /// connection only moves.
    Switch {
        mailbox: String,
        config: Option<Box<rmut_core::config::Config>>,
    },
    /// mutt's folder management on the open account.
    Manage(Manage),
}

/// One folder-management action, its folder names already stripped of
/// the `imap:account/` prefix.
#[derive(Clone)]
pub enum Manage {
    Create(String),
    Delete(String),
    Rename(String, String),
    Subscribe(String, bool),
}

impl Job {
    /// What to say while it runs, and in anything that goes wrong.
    pub fn what(&self) -> &'static str {
        match self {
            Job::FetchBodies(paths) => match paths.len() {
                1 => "fetching the message",
                _ => "fetching the messages",
            },
            Job::FetchHeaders(_) => "fetching message headers",
            Job::Sync { .. } => "syncing",
            Job::CopyToFolder { .. } => "copying to the trash",
            Job::MoveToFolder { .. } => "moving to another folder",
            Job::Append { .. } | Job::AppendAll { .. } => "saving to the server",
            Job::CheckNew => "checking for new mail",
            Job::Folders => "listing folders",
            Job::Manage(_) => "managing folders",
            Job::Unseen(_) => "counting unread",
            Job::SearchBody(_) => "searching on the server",
            Job::Switch { .. } => "opening the folder",
        }
    }
}

/// What a job left behind.
pub enum Done {
    /// Nothing to report but success.
    Nothing,
    /// The trash filed, or a pending move: true when by UID MOVE, which took the
    /// messages out of the folder already, false when by UID COPY.
    Moved(bool),
    /// How many messages arrived (a check, or a switch).
    Arrived(usize),
    /// The folders with their unread counts, and the subscribed ones
    /// (None when LSUB failed).
    Folders(Vec<(String, usize)>, Option<Vec<String>>),
    /// The counts asked for, in the order they were asked for.
    Counts(Vec<usize>),
    Uids(Vec<u32>),
    /// Where an append landed.
    Folder(String),
    /// How far an AppendAll got: one outcome per message tried, in
    /// order, the last an error when it stopped early.
    Appended(Vec<Result<(), String>>),
    /// A switch: the facts that came with the new folder (boxed, since
    /// an Account is far bigger than a count), and the folder opened
    /// over its cache when the switch asked for that.
    Switched {
        facts: Box<Facts>,
        opened: Option<Box<Opened>>,
    },
}

/// A mailbox opened, with the warnings its open had, or why it did
/// not open.
pub type Opened = Result<(Session, Vec<String>)>;

/// What the session knows about the open folder without asking the
/// connection. Cheap, and unchanged while a job is in flight.
#[derive(Clone)]
pub struct Facts {
    /// `imap:account/mailbox`, for the status line and the browser.
    pub spec: String,
    pub account: Account,
    pub mailbox: String,
    pub cache: PathBuf,
    /// Older UIDs a huge folder left unfetched at open; the session
    /// hands them to the background backfill.
    pub pending_backfill: Vec<u32>,
}

impl Facts {
    fn of(remote: &Remote) -> Facts {
        Facts {
            spec: remote.spec.clone(),
            account: remote.account.clone(),
            mailbox: remote.mailbox.clone(),
            cache: remote.cache.clone(),
            pending_backfill: remote.pending_backfill.clone(),
        }
    }
}

/// A handle on the connection: the facts, and the thread doing the
/// talking.
pub struct Imap {
    pub facts: Facts,
    jobs: Sender<Job>,
    answers: Receiver<Result<Done>>,
    thread: Option<JoinHandle<()>>,
    /// What the connection last said it was doing, written from the
    /// thread and read whenever the session gets round to it.
    progress: Arc<Mutex<Option<String>>>,
    /// The job in flight, if any: what it is, for anyone drawing a
    /// status line.
    busy: Option<&'static str>,
    /// Whether the job in flight is a switch that opens the folder
    /// over its cache: nothing the server has to hear, so a session
    /// leaving cuts it rather than waits out its read of the headers.
    opening: bool,
    /// A way to cut the socket short, for mutt's Ctrl+G.
    cutoff: rmut_core::net::Cutoff,
}

impl Imap {
    /// A handle whose thread has gone, as after a panic on it: every
    /// job it is given is refused. For tests of what the session does
    /// then.
    #[cfg(test)]
    pub(crate) fn gone(facts: Facts) -> Imap {
        let (jobs, _) = channel::<Job>();
        let (_, answers) = channel::<Result<Done>>();
        Imap {
            facts,
            jobs,
            answers,
            thread: None,
            progress: Arc::new(Mutex::new(None)),
            busy: None,
            opening: false,
            cutoff: rmut_core::net::Cutoff::default(),
        }
    }

    /// A handle with no server behind it: its jobs go to the test
    /// holding the receiver, and the test sends the answers, when it
    /// likes. For tests of what the session does while a job is out.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn by_hand(facts: Facts) -> (Imap, Receiver<Job>, Sender<Result<Done>>) {
        let (jobs, asked) = channel::<Job>();
        let (answer, answers) = channel::<Result<Done>>();
        let imap = Imap {
            facts,
            jobs,
            answers,
            thread: None,
            progress: Arc::new(Mutex::new(None)),
            busy: None,
            opening: false,
            cutoff: rmut_core::net::Cutoff::default(),
        };
        (imap, asked, answer)
    }

    /// Take an open connection onto a thread of its own.
    pub fn new(remote: Remote) -> Imap {
        let facts = Facts::of(&remote);
        let cutoff = remote.cutoff();
        let (jobs, inbox) = channel::<Job>();
        let (outbox, answers) = channel::<Result<Done>>();
        let progress = Arc::new(Mutex::new(None));
        let thread = std::thread::spawn({
            let progress = progress.clone();
            move || run(remote, inbox, outbox, progress)
        });
        Imap {
            facts,
            jobs,
            answers,
            thread: Some(thread),
            progress,
            busy: None,
            opening: false,
            cutoff,
        }
    }

    /// mutt's Ctrl+G: cut the job in flight short. The socket goes
    /// down, whatever was blocked on it fails, and the next job
    /// reconnects. Does nothing when nothing is running.
    pub fn abort(&self) {
        if self.busy.is_some() {
            self.cutoff.cut();
        }
    }

    /// A progress callback that writes where `Imap::progress` can
    /// read it, for the open that happens before there is a thread.
    pub fn progress_sink(slot: &Arc<Mutex<Option<String>>>) -> Progress {
        let slot = slot.clone();
        Box::new(move |line: &str| {
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(line.to_string());
            }
        })
    }

    /// The last thing the connection said it was doing, taken.
    pub fn take_progress(&mut self) -> Option<String> {
        self.progress.lock().ok().and_then(|mut slot| slot.take())
    }

    /// What the connection is doing, if anything.
    pub fn busy(&self) -> Option<&'static str> {
        self.busy
    }

    /// Send a job off, to be collected later.
    pub fn start(&mut self, job: Job) -> Result<()> {
        let what = job.what();
        let job_opens = matches!(
            job,
            Job::Switch {
                config: Some(_),
                ..
            }
        );
        self.jobs
            .send(job)
            .map_err(|_| anyhow!("the connection is gone"))?;
        self.opening = job_opens;
        self.busy = Some(what);
        Ok(())
    }

    /// The answer, if the job is done; None while it is still running.
    pub fn collect(&mut self) -> Option<Result<Done>> {
        match self.answers.try_recv() {
            Ok(done) => {
                self.busy = None;
                self.opening = false;
                Some(self.remember(done))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.busy = None;
                self.opening = false;
                Some(Err(anyhow!("the connection is gone")))
            }
        }
    }

    /// Run a job and wait for it, the way the operations did when they
    /// held the connection themselves. Two callers are left, neither
    /// on a screen's path: `rmut --export`, which has no screen to
    /// keep drawing, and `fetch_body`, the fallback for a read that
    /// finds a body missing although every operation the fronts start
    /// fetches through `have_bodies` first.
    pub fn blocking(&mut self, job: Job) -> Result<Done> {
        self.start(job)?;
        self.wait()
    }

    /// Wait for the job in flight. The session uses this to settle
    /// what it started before asking for something else: one
    /// connection, one conversation.
    pub fn wait(&mut self) -> Result<Done> {
        let done = match self.answers.recv() {
            Ok(done) => done,
            Err(RecvError) => Err(anyhow!("the connection is gone")),
        };
        self.busy = None;
        self.opening = false;
        self.remember(done)
    }

    /// Whether the job in flight is a switch opening the folder (see
    /// `opening`).
    pub fn opening(&self) -> bool {
        self.opening
    }

    /// A switch changes the facts; keep them in step.
    fn remember(&mut self, done: Result<Done>) -> Result<Done> {
        if let Ok(Done::Switched { facts, .. }) = &done {
            self.facts = (**facts).clone();
        }
        done
    }

    /// The backfill takes the UIDs the open left over; they are only
    /// handed out once.
    pub fn take_backfill(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.facts.pending_backfill)
    }
}

impl Drop for Imap {
    fn drop(&mut self) {
        // Closing the channel ends the loop after whatever it is in
        // the middle of; the LOGOUT is the connection's own Drop. A
        // job still running is cut short first (as Ctrl+G would), so
        // the join below does not wait a slow server out on the
        // thread that draws the screen. An idle connection is left
        // whole, for its LOGOUT.
        self.abort();
        let (jobs, _) = channel();
        let _ = std::mem::replace(&mut self.jobs, jobs);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread: one job at a time, in the order they were asked for.
fn run(
    mut remote: Remote,
    jobs: Receiver<Job>,
    answers: Sender<Result<Done>>,
    progress: Arc<Mutex<Option<String>>>,
) {
    remote.set_progress(Imap::progress_sink(&progress));
    while let Ok(job) = jobs.recv() {
        let what = job.what();
        let done = do_job(&mut remote, job).map_err(|err| err.context(what));
        if let Ok(mut slot) = progress.lock() {
            *slot = None;
        }
        if answers.send(done).is_err() {
            break; // nobody is listening any more
        }
    }
}

fn do_job(remote: &mut Remote, job: Job) -> Result<Done> {
    match job {
        Job::FetchBodies(paths) => {
            remote.fetch_bodies(&paths)?;
            Ok(Done::Nothing)
        }
        Job::FetchHeaders(uids) => {
            remote.fetch_headers(&uids)?;
            Ok(Done::Nothing)
        }
        Job::Sync { flags, deletes } => {
            for (path, flags) in &flags {
                remote.push_flags(path, *flags)?;
            }
            if !deletes.is_empty() {
                remote.delete(&deletes)?;
            }
            Ok(Done::Nothing)
        }
        Job::CopyToFolder { paths, mailbox } => {
            Ok(Done::Moved(remote.move_to_folder(&paths, &mailbox)?))
        }
        Job::MoveToFolder {
            paths,
            flags,
            mailbox,
        } => {
            for (path, flags) in &flags {
                remote.push_flags(path, *flags)?;
            }
            Ok(Done::Moved(remote.move_to_folder(&paths, &mailbox)?))
        }
        Job::Append {
            mailbox,
            flags,
            body,
        } => {
            let folder = match &mailbox {
                Some(mailbox) => remote.append_to(mailbox, flags, &body)?,
                None => remote.append_sent(&body)?,
            };
            Ok(Done::Folder(folder))
        }
        Job::AppendAll { mailbox, messages } => {
            let mut outcomes = Vec::new();
            for (flags, body) in &messages {
                let outcome = remote.append_to(&mailbox, *flags, body);
                let failed = outcome.is_err();
                outcomes.push(outcome.map(drop).map_err(|err| format!("{err:#}")));
                // After a refusal or an abort the rest are not tried:
                // a reconnect behind Ctrl+G's back is not what was asked.
                if failed {
                    break;
                }
            }
            Ok(Done::Appended(outcomes))
        }
        Job::CheckNew => Ok(Done::Arrived(remote.check_new()?)),
        Job::Folders => {
            let folders = remote.folders()?;
            Ok(Done::Folders(folders, remote.subscribed().ok()))
        }
        Job::Unseen(folders) => Ok(Done::Counts(
            folders.iter().map(|f| remote.unseen(f)).collect(),
        )),
        Job::SearchBody(term) => Ok(Done::Uids(remote.search_body(&term)?)),
        Job::Switch {
            mailbox,
            config: None,
        } => {
            remote.switch(&mailbox)?;
            Ok(Done::Switched {
                facts: Box::new(Facts::of(remote)),
                opened: None,
            })
        }
        // The open reads the folder's headers here, minutes off a
        // spinning disk with no cache yet; Ctrl+G, or the session
        // going, stops it and undoes the switch.
        Job::Switch {
            mailbox,
            config: Some(config),
        } => {
            let opened = remote.switch_then(&mailbox, |cache, progress, stop| {
                Session::open_with(cache, *config, progress, stop)
            })?;
            Ok(Done::Switched {
                facts: Box::new(Facts::of(remote)),
                opened: Some(Box::new(opened)),
            })
        }
        Job::Manage(action) => {
            match action {
                Manage::Create(name) => remote.create_folder(&name)?,
                Manage::Delete(name) => remote.delete_folder(&name)?,
                Manage::Rename(from, to) => remote.rename_folder(&from, &to)?,
                Manage::Subscribe(name, on) => remote.subscribe_folder(&name, on)?,
            }
            Ok(Done::Nothing)
        }
    }
}
