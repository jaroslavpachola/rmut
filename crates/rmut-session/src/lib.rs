//! rmut's mail session: an open mailbox and the operations over it.
//!
//! Everything here works without a screen. A front end owns the menus,
//! the keys and the drawing, and drives a [`Session`] for the rest:
//! what is in the mailbox, what is selected, what a mark or a sync
//! did. Outcomes leave as [`Notice`]s through the sink the front end
//! installs, so an operation never has to know how it will be shown.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write as _;
use std::mem;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use rmut_core::config::{Account, Config, Quad};
use rmut_core::message::Envelope;
use rmut_core::notice::{Notice, NoticeSink};
use rmut_core::pattern::{self, Pattern};
use rmut_core::remote::{self, Remote};
use rmut_core::{alias, compose, hdrcache, maildir, mbox, message, pgp, smtp, thread};

mod ask;
mod commands;
mod copy;
mod drafts;
pub mod export;
mod folders;
mod function;
mod identity;
mod index;
mod learn;
mod marks;
mod network;
mod outbox;
mod postponed;
mod reading;
mod rules;
mod send;
mod sync;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
#[cfg(test)]
mod tests;
mod triage;
mod worker;

pub use ask::{Answer, Ask, Choice, Key, KeyAsk, LineAsk, PatternOp, Request, Wants};
pub use commands::CommandRun;
pub use folders::FolderOp;
pub use function::{FrontOp, Function, Outcome, PageSpot, SidebarOp};
pub use learn::Learned;
pub use rules::{RuleBy, RuleGroup, RuleHit, RuleRun, RuleSeed};
pub use triage::{Action as TriageAction, Proposal, Triage};
pub use worker::{Done, Facts, Imap, Job, Manage};

/// How many undo steps to keep, and how many message snapshots in
/// total: a pattern delete over a huge mailbox is one step but very
/// many marks, so both are bounded and the oldest steps go first.
const UNDO_MAX_STEPS: usize = 32;
const UNDO_MAX_MARKS: usize = 100_000;

pub struct Msg {
    pub env: message::Envelope,
    /// Flags changed since the last sync (rename pending).
    pub dirty: bool,
    /// mutt's purge-message: deleted without the detour through
    /// $trash. Meaningless unless deleted; undelete clears it.
    pub purge: bool,
    /// A move that waits for the sync (a rule's): the mailbox the
    /// message goes to when the deleted ones are purged, in place of
    /// $trash. Set with the deleted mark and gone with it, so undo
    /// and undelete take the move back as they take a deletion back.
    pub refile: Option<String>,
}

impl Msg {
    pub fn pending(&self) -> bool {
        self.dirty || self.env.file.flags.deleted
    }

    /// Take the deletion off, and the purge mark with it, so a later
    /// plain delete goes through $trash again. Every undelete (the
    /// function, by pattern, by thread, the pager's) is this one.
    /// Whether the message changed; a change is marked for the sync.
    pub fn undelete(&mut self) -> bool {
        let changed = self.env.file.flags.deleted || self.purge || self.refile.is_some();
        if changed {
            self.env.file.flags.deleted = false;
            self.purge = false;
            self.refile = None;
            self.dirty = true;
        }
        changed
    }
}

/// One message's state before a step touched it. The path is the
/// identity: it only changes when the mailbox is written, and a write
/// drops the whole stack.
#[derive(Clone)]
pub struct MsgMark {
    pub path: PathBuf,
    pub flags: maildir::Flags,
    pub is_new: bool,
    pub tagged: bool,
    pub dirty: bool,
    /// purge-message's mark, which an undo puts back with the
    /// deletion it restores.
    pub purge: bool,
    /// Where a pending move was going, put back the same way.
    pub refile: Option<String>,
}

/// One undoable step: what it was, the messages as they stood before
/// it, and where the cursor was.
pub struct UndoStep {
    pub what: String,
    pub marks: Vec<MsgMark>,
    /// The message the cursor was on, by path: a resort or a limit
    /// can move it, so the position alone would not find it again.
    pub sel: Option<PathBuf>,
    /// Files the step created (a save or copy's delivered message),
    /// removed again when it is undone.
    pub created: Vec<PathBuf>,
    /// Something the undo cannot take back, said out loud when it
    /// runs (a copy that went to an IMAP folder).
    pub note: Option<String>,
    /// Messages the step rewrote on disk (break-thread, link-threads),
    /// with the bytes they held before, put back when it is undone.
    pub rewritten: Vec<(PathBuf, Vec<u8>)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Date,
    From,
    Subject,
    Size,
    Threads,
    /// mutt's sort=label: by X-Label, unlabelled last.
    Label,
    /// mutt's sort=to: by the first To address.
    To,
    /// mutt's sort=mailbox-order: unsorted, the order on disk (by
    /// file name, which is stable across a rescan).
    Unsorted,
}

impl SortKey {
    pub fn name(self) -> &'static str {
        match self {
            SortKey::Date => "date",
            SortKey::From => "from",
            SortKey::Subject => "subject",
            SortKey::Size => "size",
            SortKey::Threads => "threads",
            SortKey::Label => "label",
            SortKey::To => "to",
            SortKey::Unsorted => "unsorted",
        }
    }
}

/// What a thread operation covers: the selected message's whole
/// thread, or mutt's subthread (the message and its replies).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThreadScope {
    Thread,
    Subthread,
}

/// Which way a step through the index goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Next,
    Prev,
}

/// Which messages a step stops on: any, or mutt's next-undeleted /
/// previous-undeleted, which pass over the ones marked deleted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Landing {
    Any,
    Undeleted,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThreadOp {
    Delete,
    Undelete,
    Tag,
    /// mutt's read-thread / read-subthread.
    Read,
}

/// Whether a save target is a mailbox that already holds mail, for
/// mutt's $confirmappend. An `imap:` spec is one; a local path is one
/// when it looks like a maildir.
fn mailbox_exists(spec: &str) -> bool {
    match remote::parse_spec(spec) {
        Some(_) => true,
        None => expand_tilde(spec).join("cur").is_dir(),
    }
}

/// A compiled hook: the pattern its message must match, and what the
/// hook carries (an enter-command line, or an Fcc mailbox).
pub struct Hook {
    patterns: Vec<Pattern>,
    /// The command line to run, or the mailbox to file the copy in.
    pub value: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ComposeKind {
    New,
    Reply,
    GroupReply,
    /// mutt's list-reply: the mailing list is the only recipient.
    ListReply,
    Forward,
}

/// Snapshot of the message being replied to / forwarded, taken when the
/// compose flow starts.
pub struct ComposeBase {
    pub path: PathBuf,
    pub reply_to: String,
    /// The From header as written, the reply target when the
    /// Reply-To question is answered no.
    pub from_hdr: String,
    /// The message has a Reply-To differing from From, worth the
    /// mutt $reply_to (ask-yes) question.
    pub has_reply_to: bool,
    pub orig_to: String,
    pub orig_cc: String,
    /// List-Post's posting address, when the list published one.
    pub list_post: Option<String>,
    /// Mail-Followup-To as the sender wrote it, honored by a group
    /// reply (mutt does the same).
    pub followup_to: String,
    /// Bare author address, for the forward subject's %a.
    pub from_addr: String,
    pub from_display: String,
    pub subject: String,
    pub date: i64,
    pub msg_id: Option<String>,
    pub references: Vec<String>,
}

pub struct ComposeSetup {
    pub kind: ComposeKind,
    pub base: Option<ComposeBase>,
    pub to: Option<String>,
    /// mutt's $askcc / $askbcc, once answered.
    pub cc: Option<String>,
    pub bcc: Option<String>,
    /// What the Subject prompt will offer, worked out when To was
    /// answered and parked while the copies are asked about.
    pub subject_prefill: Option<String>,
    /// Parked here while the include-original question is up.
    pub subject: Option<String>,
    /// mime_forward = "ask": the question's answer, once given.
    pub fwd_attach: Option<bool>,
    /// A forward from the attachment menu: the part it forwards.
    pub part: Option<usize>,
    /// mutt's mail-key: the Attach line carrying the exported key,
    /// and the subject the prompt offers.
    pub mail_key: Option<(String, String)>,
}

/// mutt's save versus copy: a save marks the originals deleted
/// afterwards (s), a copy leaves them be (C).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyOp {
    Copy,
    Save,
}

impl CopyOp {
    /// The word the report and the undo step use.
    pub(crate) fn verb(self) -> &'static str {
        match self {
            CopyOp::Copy => "copy",
            CopyOp::Save => "save",
        }
    }
}

/// A write refused because the mailbox is open read-only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadOnly;

impl std::fmt::Display for ReadOnly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // mutt's own words for it.
        f.write_str("Mailbox is read-only.")
    }
}

impl std::error::Error for ReadOnly {}

/// What a save or copy delivers: the message as it is, decoded as the
/// pager shows it (decode-save), or with its encryption opened
/// (decrypt-save).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyForm {
    Raw,
    Decoded,
    Decrypted,
}

/// PGP treatment for an outgoing draft, chosen at the send prompt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Security {
    None,
    Sign,
    Encrypt,
    Both,
}

impl Security {
    pub fn label(self) -> &'static str {
        match self {
            Security::None => "",
            Security::Sign => "sign",
            Security::Encrypt => "encrypt",
            Security::Both => "sign+encrypt",
        }
    }

    pub fn encrypts(self) -> bool {
        matches!(self, Security::Encrypt | Security::Both)
    }

    /// The same signing, with encryption on or off.
    fn with_encrypt(self, on: bool) -> Security {
        let sign = matches!(self, Security::Sign | Security::Both);
        Session::combine(sign, on)
    }
}

/// A draft file going through editor → send/postpone/discard.
/// A message that arrived, as a later look finds it again: by its
/// file, or by its Message-ID once a sync has renamed the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    pub path: PathBuf,
    pub msg_id: Option<String>,
}

pub struct Compose {
    pub path: PathBuf,
    /// Postponed original to delete once the message is sent.
    pub recall_source: Option<PathBuf>,
    pub security: Security,
    /// Original message to attach as message/rfc822 (forward =
    /// "attach", mutt's mime_forward).
    pub attach: Option<PathBuf>,
    /// Header block withheld from the editor (edit_headers = false);
    /// draft_full puts it back for send/postpone/attachments.
    pub hidden_head: Option<String>,
    /// Fcc chosen in the compose menu (`f`): None = the default sent
    /// copy, Some("") = keep no copy, Some(path) = that maildir.
    pub fcc: Option<String>,
    /// mutt's $crypt_opportunistic_encrypt for this draft: encryption
    /// follows whether gpg has a key for every recipient. Off once
    /// the security menu is used, and for a draft that started out
    /// encrypted anyway.
    pub opportunistic: bool,
}

impl Compose {
    /// The compose menu's Security line.
    pub fn security_label(&self) -> &'static str {
        match (self.security, self.opportunistic) {
            (Security::None, true) => "none (auto)",
            (Security::Sign, true) => "sign (auto)",
            (Security::Encrypt, true) => "encrypt (auto)",
            (Security::Both, true) => "sign+encrypt (auto)",
            (security, false) => security.label(),
        }
    }
}

/// A message that has been sent but is waiting out $undo_send before
/// it goes anywhere. The finalized text is ready to transmit; the
/// draft it came from is kept whole, so cancelling puts the compose
/// menu back exactly as it was.
pub struct Held {
    pub state: Compose,
    /// The message as it goes out: bytes, since a forwarded original
    /// keeps whatever charset it came in.
    pub text: Vec<u8>,
    /// The Fcc target as it was decided at send time (menu, then
    /// fcc-hook); None means the default sent copy.
    pub fcc: Option<String>,
    /// The copy to keep, when it is not `text`: mutt's $fcc_attach
    /// said no, or $fcc_clear keeps it unsigned and unencrypted.
    pub fcc_text: Option<Vec<u8>>,
    /// What the status line calls it: the subject, or the recipients.
    pub label: String,
    pub due: Instant,
}

/// A mark [`Session::set_mark`] sets on a message it is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Flag,
    Read,
    /// The tag, as `t` sets it: nothing the sync writes.
    Tag,
    /// The deleted mark, as `d` sets it.
    Delete,
    /// The deleted mark with a mailbox to go to first, when the
    /// deleted messages are purged: a move that waits for the sync.
    /// The mailbox is one [`Session::move_target`] gave.
    Move(String),
}

/// How a message is marked for deletion: mutt's $flag_safe and
/// $delete_untag, read once per operation.
#[derive(Clone, Copy)]
pub struct DeleteRules {
    pub flag_safe: bool,
    pub untag: bool,
}

impl DeleteRules {
    /// Mark `m` deleted the way mutt_set_flag(MUTT_DELETE) does:
    /// refused for a flagged message under flag_safe, and the tag
    /// comes off under delete_untag. Whether the message changed.
    pub fn mark(self, m: &mut Msg) -> bool {
        if self.flag_safe && m.env.file.flags.flagged {
            return false;
        }
        m.env.file.flags.deleted = true;
        if self.untag {
            m.env.tagged = false;
        }
        true
    }
}

/// An operation that has asked the connection for something and is
/// waiting to be carried on. The front end keeps drawing meanwhile,
/// and calls [`Session::poll_network`] until the answer lands.
enum Pending {
    /// The poll tick's look at the server.
    CheckNew,
    /// A `$` sync: the server has taken the flag changes and the
    /// purge, and the local half follows, for what was sent alone.
    Sync { purge: bool, sent: Sent },
    /// $trash's copy before a purge: the sync follows once the server
    /// has it, and a failed copy purges nothing. `filed`: the messages
    /// sent to the trash, which a UID MOVE has taken out of the
    /// folder already.
    Trash {
        purge: bool,
        filed: Vec<PathBuf>,
        /// What the moves before it took out of the folder.
        gone: Vec<PathBuf>,
    },
    /// A purge's pending moves, one folder at a time: these messages
    /// are on their way to one, the sync goes on to the next (then to
    /// $trash) once the server has them, and a failed move purges
    /// nothing. `gone`: what earlier moves took out of the folder.
    Refile {
        paths: Vec<PathBuf>,
        gone: Vec<PathBuf>,
    },
    /// The bodies an operation needed are here: run it again, and
    /// this time it finds everything it wants on disk. The paths are
    /// the ones fetched.
    Again(Again, Vec<PathBuf>),
    /// The unread counts of these mailboxes, in this order.
    Counts(Vec<String>),
    /// Anything else: the answer goes to `then`. With `hold` the user
    /// is waiting on it, so the keys typed meanwhile wait too.
    Then { hold: bool, then: Then },
}

impl Pending {
    /// Whether the keys typed meanwhile wait for it. Every kind is
    /// named, so a new one has to say.
    fn holds(&self) -> bool {
        match self {
            Pending::Then { hold, .. } => *hold,
            Pending::Trash { .. } | Pending::Refile { .. } => true,
            Pending::Again(again, _) => again.holds(),
            // A sync runs behind the user's back, as the poll and the
            // sidebar's counts do.
            Pending::Sync { .. } | Pending::CheckNew | Pending::Counts(_) => false,
        }
    }
}

/// What a sync handed the server: the flags each message went with,
/// and the messages it expunged. A change made while the sync was out
/// is not among them, and stays pending for the next one.
#[derive(Default)]
struct Sent {
    flags: HashMap<PathBuf, maildir::Flags>,
    deletes: std::collections::HashSet<PathBuf>,
}

/// What a job's answer is handed to, for an operation that is one of
/// a kind rather than a whole [`Again`].
type Then = Box<dyn FnOnce(&mut Session, Result<Done>) + Send>;

/// Work waiting for the connection to come free, oldest first.
enum Deferred {
    /// An operation that wanted bodies: it runs again from the top.
    Again(Again),
    /// A job, sent as it stands.
    Job(Job, Pending),
}

impl Deferred {
    fn holds(&self) -> bool {
        match self {
            Deferred::Again(again) => again.holds(),
            Deferred::Job(_, pending) => pending.holds(),
        }
    }

    /// Whether a Ctrl+G leaves it be: a copy kept in the background
    /// (an Fcc) is nobody's wait, so giving up on a wait spares it.
    fn outlives_abort(&self) -> bool {
        matches!(self, Deferred::Job(_, Pending::Then { hold: false, .. }))
    }
}

/// A mailbox opened and waiting to take over: see [`Session::become_`].
struct Arriving {
    next: Session,
    warnings: Vec<String>,
    read_only: bool,
    /// Leaving asked for a sync: if it fails, the flag changes it was
    /// to write are still here, and so is the user.
    synced: bool,
}

/// A mailbox opening on a thread of its own: another account, or the
/// same one after its connection refused the switch.
struct Opening {
    spec: String,
    read_only: bool,
    answer: Receiver<Result<(Session, Vec<String>)>>,
    progress: Arc<Mutex<Option<String>>>,
    /// The opening connection's socket, for Ctrl+G to cut.
    cutoff: rmut_core::net::Cutoff,
}

/// What a save or copy did, for the half that reports it.
struct Copied {
    /// The messages that went, by index.
    copied: Vec<usize>,
    errors: Vec<String>,
    /// Files delivered locally, which undo removes.
    created: Vec<PathBuf>,
    /// Where they went, as the report names it.
    target: String,
    /// What undo has to say about what it cannot take back.
    note: Option<String>,
    op: CopyOp,
    tagged: bool,
}

/// An operation that asked for message bodies before it could run.
/// It carries what it was told, since the front end has moved on.
enum Again {
    /// Open the selected message.
    View,
    Copy {
        input: String,
        op: CopyOp,
        tagged: bool,
        form: CopyForm,
    },
    Pipe {
        command: String,
        tagged: bool,
    },
    Print {
        tagged: bool,
    },
    Bounce {
        to: String,
        tagged: bool,
    },
    ExtractKeys {
        tagged: bool,
    },
    /// The visible messages, for `$triage_command`.
    Triage,
    /// The saved rules, whose body patterns had to read the mail.
    RunRules,
    /// An index function that reads the selected message (urls,
    /// copy-body, resend, edit, list-action): run again, and what it
    /// hands back goes to the front as a request.
    Function(Function),
    /// A reply or forward, whose first question comes back as
    /// [`Request::Ask`].
    Compose {
        kind: ComposeKind,
        base: Box<ComposeBase>,
        part: Option<usize>,
    },
}

impl Again {
    /// Whether the user is waiting on it, so the keys typed meanwhile
    /// wait too, as when mutt fetched in place. Whatever acts on the
    /// selected or tagged messages holds them: it runs again on the
    /// selection as it stands when the body lands, and a `j` let
    /// through first would move it onto another message (a save would
    /// then copy and delete that one). A reply's first question is
    /// coming, and what is typed ahead is its answer. Opening a
    /// message only reads it, so the screen stays free to move on (to
    /// switch mailbox, to write a message) while a slow body comes;
    /// triage reads every visible message, and its answer has a screen
    /// of its own, as a run of the rules has.
    fn holds(&self) -> bool {
        match self {
            Again::Copy { .. }
            | Again::Pipe { .. }
            | Again::Print { .. }
            | Again::Bounce { .. }
            | Again::ExtractKeys { .. }
            | Again::Function(_)
            | Again::Compose { .. } => true,
            Again::View | Again::Triage | Again::RunRules => false,
        }
    }
}

/// The draft in hand and the compose flow around it: what is
/// answered about it, and what has been asked already.
#[derive(Default)]
struct Drafting {
    /// The compose flow in progress: what is being answered about
    /// the draft that has not been written yet.
    setup: Option<ComposeSetup>,
    /// The draft in hand: written, and being looked at. A front end
    /// shows it however it shows drafts; the session owns what it
    /// says.
    draft: Option<Compose>,
    /// The draft file as it was staged, for mutt's $abort_unmodified:
    /// if the first editor pass hands back exactly this, there is no
    /// message to send. Cleared as soon as it has been compared.
    staged: Option<(PathBuf, String)>,
    /// A forward's draft, built, while $forward_edit asks whether it
    /// goes to the editor.
    parked_forward: Option<Compose>,
    /// The To: a new message starts with (the query menu's pick), kept
    /// past the $recall question for the To: prompt that follows it.
    to_seed: Option<String>,
    /// $fcc_attach asked, and answered, for the send in progress.
    fcc_attach_answer: Option<bool>,
    /// $forward_decrypt asked, and answered, for the send in progress.
    forward_decrypt_answer: Option<bool>,
    /// The attachment reminder has been answered for this draft: the
    /// next send goes through without asking again.
    attach_confirmed: bool,
    /// The "you could not read your copy" warning has been answered
    /// for this draft.
    unreadable_confirmed: bool,
}

/// What the session has out on its connection, and what waits.
#[derive(Default)]
struct Network {
    /// The operation waiting for the connection to come back, if
    /// any: at most one, because there is one connection.
    pending: Option<Pending>,
    /// Operations that wanted the connection while something else
    /// held it. They go next, ahead of anything the tick would start,
    /// without the front end blocking on the tick.
    deferred: std::collections::VecDeque<Deferred>,
    /// A mailbox being opened in the background; this session stays
    /// on screen until it is ready.
    opening: Option<Opening>,
    /// A mailbox ready to take over, waiting for what this one still
    /// has out on the server (a sync, a copy kept) to finish.
    arriving: Option<Box<Arriving>>,
    /// Mail out on a thread of its own: one send at a time.
    sending: Option<outbox::Sending>,
    /// Whether the message line is showing a progress line, so it can
    /// be taken back down when the job it belongs to is done.
    progress_noted: bool,
    /// That progress line, without its abort hint.
    progress_line: String,
    /// Whether the message line holds something the user was told
    /// and has not moved past: a progress line does not cover it.
    /// Kept here, since a sink need not say what it shows.
    spoken: bool,
    /// Set by Ctrl+G: the answer that comes back is the abort, not
    /// something to complain about.
    aborted: bool,
}

/// One open mailbox and everything rmut knows about it.
pub struct Session {
    /// The maildir on disk: the mailbox itself, or the cache mirror of
    /// an IMAP folder or an mbox file.
    pub dir: PathBuf,
    /// What this mailbox is called: the path for local maildirs, the
    /// `imap:account/folder` spec for remote ones.
    pub title: String,
    /// What lies under `dir`: a maildir of the user's own, or the
    /// mirror of an mbox file or an IMAP folder.
    backend: Backend,
    pub msgs: Vec<Msg>,
    /// Indices into `msgs` after applying limit and thread folding.
    pub visible: Vec<usize>,
    /// Selection, as an index into `visible`.
    pub sel: usize,
    pub sort: SortKey,
    pub sort_rev: bool,
    pub limit: Option<(String, Vec<Pattern>)>,
    /// A quick filter's limit waiting on an IMAP body search: what
    /// the window's bar asked for and is still to come. Any other
    /// limit set meanwhile makes it stale, and its answer is dropped.
    pub quick_waiting: Option<String>,
    pub last_search: Option<Vec<Pattern>>,
    /// Which way the last index search went, so `n` repeats in the
    /// same direction (mutt's search / search-reverse pair).
    pub search_rev: bool,
    /// Each message's place in its thread, aligned with `msgs` (every
    /// message its own root when the index is not threaded).
    pub thread: Vec<ThreadInfo>,
    /// Paths of collapsed thread roots.
    pub collapsed: HashSet<PathBuf>,
    /// Undo stack, oldest first: delete/flag/tag/read marks and the
    /// copies a save made, back to the state before each step.
    undo: VecDeque<UndoStep>,
    /// The marks the undo stack holds, all steps together, kept as
    /// the stack changes rather than summed on every push.
    undo_marks: usize,
    pub config: Config,
    /// My own addresses (identity, accounts, $EMAIL), lowercase; the
    /// exact half of `me()`, which adds `alternates` on top.
    pub my_addresses: Vec<String>,
    /// Compiled `mail.lists` + `mail.subscribed`, for `~l`, the `L`
    /// list-reply target, and Mail-Followup-To.
    pub lists: Vec<pattern::Matcher>,
    /// The subscribed half on its own: only it drops my address from
    /// a Mail-Followup-To.
    pub subscribed: Vec<pattern::Matcher>,
    /// Compiled `mail.alternates`: my other addresses, joined to `me`
    /// wherever rmut asks whether an address is mine.
    pub alternates: Vec<pattern::Matcher>,
    /// Server-side `~b` results: term -> matching UIDs, filled when a
    /// limit/search pattern with body terms is submitted on IMAP.
    body_hits: HashMap<String, HashSet<u32>>,
    /// `~b` terms the server would not search: read locally.
    body_local: HashSet<String>,
    /// The open account's folders as the server last listed them,
    /// for the browser and mailbox completion.
    server_folders: Option<Vec<(String, usize)>>,
    /// The open account's subscribed folders from the same listing
    /// (LSUB); None until it lands, or when the server refused it.
    server_subscribed: Option<HashSet<String>>,
    /// The browser lists only the subscribed folders: mutt's
    /// $imap_list_subscribed to start with, `T` toggles it.
    pub subscribed_only: bool,
    /// A LIST is on its way, so asking again waits for it.
    listing: bool,
    /// New-mail counts of the other configured mailboxes at the last
    /// poll, to notice growth (mutt's `mailboxes` awareness).
    mailbox_new: HashMap<String, usize>,
    /// mutt's error history: the last $error_history complaints, for
    /// the error-history screen.
    error_history: std::collections::VecDeque<String>,
    /// The mailboxes announced under $mail_check_recent = false, so
    /// each is said once while it holds new mail.
    mailbox_announced: HashSet<String>,
    /// The messages the last new-mail announcement in this mailbox
    /// was about, until a front end takes them (a desktop notice's
    /// "Mark read" acts on these, and on nothing older).
    arrivals: Vec<Arrival>,
    /// Unread counts of the open account's folders, as of the last
    /// time the connection was free to count them.
    unseen: HashMap<String, usize>,
    /// `rmut -R`: nothing is ever written, not even read marks.
    pub read_only: bool,
    /// `-R`: the whole session is read-only, so a mailbox switch
    /// cannot quietly make it writable again. Alt+c sets `read_only`
    /// for one mailbox without touching this.
    pub read_only_session: bool,
    /// mtimes of new/ and cur/ used for new-mail detection.
    pub(crate) dir_mtimes: (Option<SystemTime>, Option<SystemTime>),
    /// Compiled hook tables (patterns plus the line or mailbox each
    /// carries). The front end still runs a hook's command line,
    /// because one can rebind a key; which hooks match a message is
    /// the session's answer to give.
    pub message_hooks: Vec<Hook>,
    pub reply_hooks: Vec<Hook>,
    fcc_hooks: Vec<Hook>,
    crypt_hooks: Vec<(pattern::Matcher, String)>,
    /// ignore/unignore/hdr_order and the `[filters]` table: how a
    /// message's parts turn into the text a reader sees.
    pub display: message::Display,
    /// The mailcap files, in search order: `$MAILCAPS` or mutt's
    /// list, read once at open (see [`Session::set_mailcaps`]).
    mailcaps: Vec<PathBuf>,
    /// The last message opened by PGP, as it reads decrypted. Replies,
    /// forwards and the attachment menu read it from here instead of
    /// asking gpg again. Kept in memory only.
    opened: Option<Decrypted>,
    /// Parts marked in the attachment menu for deletion (mutt's
    /// delete-entry): the message and the leaf indices.
    part_marks: Option<(PathBuf, std::collections::BTreeSet<usize>)>,
    /// Whether gpg has an encryption key for a recipient, as asked for
    /// opportunistic encryption; forgotten when keys are imported.
    key_known: HashMap<String, bool>,
    /// The decrypted text body of every message opened this session,
    /// by mail_key, for `~b` and `~B`: a search does not run gpg, but
    /// what the reader has seen decrypted can be found. Memory only.
    decrypted: HashMap<String, String>,
    /// Messages sent but still inside their $undo_send window, oldest
    /// first. They go out when the timer runs out or rmut leaves.
    outbox: VecDeque<Held>,
    /// Compiled $quote_regexp classifying quoted body lines: a pager
    /// colours by it, and the attachment reminder skips them.
    pub quote_re: regex_lite::Regex,
    /// Compiled $reply_regexp, for the subject a reply carries.
    pub reply_re: regex_lite::Regex,
    /// Compiled $abort_noattach_regex, for the attachment reminder.
    attach_re: regex_lite::Regex,
    /// The connection's bookkeeping: what is out on it, what waits
    /// its turn, and what the message line says about it.
    net: Network,
    /// What Enter means at the quit question, from $quit's ask-yes or
    /// ask-no.
    quit_default: bool,
    /// The draft and the compose flow around it.
    drafting: Drafting,
    /// `$triage_command` at work on its own thread.
    triage_run: Option<triage::Running>,
    /// R135: learn-addresses on its thread, until it answers.
    learning: Option<learn::Learning>,
    /// The config as it was before the active message-hooks changed
    /// it, so leaving the message puts every setting back.
    hook_base: Option<Box<Config>>,
    /// Which message-hooks are in force right now, by index; a change
    /// here is what triggers restore-and-reapply.
    active_message_hooks: Vec<usize>,
    /// What the session wants the front end to do, oldest first.
    requests: VecDeque<Request>,
    /// Where outcomes go. Nothing is kept until a front end installs
    /// a sink, so a session used as a library is silent by default.
    notices: Box<dyn NoticeSink>,
}

/// What lies under the maildir a session reads.
enum Backend {
    /// A maildir of the user's own.
    Maildir,
    /// The mirror of an mbox file; sync writes back into it.
    Mbox(mbox::Mbox),
    /// The cache maildir of an IMAP folder: the connection on a thread
    /// of its own, the IDLE watcher on a second one, and the header
    /// mirror for the tail of a huge folder.
    Imap {
        imap: Box<Imap>,
        idle: Option<remote::IdleWatch>,
        backfill: Option<remote::Backfill>,
    },
}

impl Session {
    /// The IMAP connection, when the mailbox is an IMAP folder.
    fn imap(&self) -> Option<&Imap> {
        match &self.backend {
            Backend::Imap { imap, .. } => Some(imap.as_ref()),
            Backend::Maildir | Backend::Mbox(_) => None,
        }
    }

    fn imap_mut(&mut self) -> Option<&mut Imap> {
        match &mut self.backend {
            Backend::Imap { imap, .. } => Some(imap.as_mut()),
            Backend::Maildir | Backend::Mbox(_) => None,
        }
    }

    /// Whether the mailbox is an mbox file, read through its mirror.
    pub fn is_mbox(&self) -> bool {
        matches!(self.backend, Backend::Mbox(_))
    }

    /// Whether `dir` mirrors something else (an mbox file, an IMAP
    /// folder) rather than being the user's own maildir.
    fn is_mirror(&self) -> bool {
        !matches!(self.backend, Backend::Maildir)
    }
}

/// One message's place in its thread: how deep, under which root,
/// and its neighbours in the tree. The tree is read off the
/// depth-first layout, for the `~(`, `~<` and `~>` patterns,
/// parent-message and read-thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadInfo {
    pub depth: usize,
    /// The thread's root, as an index into `msgs`.
    pub root: usize,
    /// Placed by the subject fallback rather than its own References
    /// (mutt's fake_thread): the index stars it.
    pub pseudo: bool,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// For a root, every message of its thread in layout order; empty
    /// elsewhere.
    pub members: Vec<usize>,
}

impl ThreadInfo {
    /// Message `i` as a thread of one: its own root and only member.
    fn alone(i: usize) -> ThreadInfo {
        ThreadInfo {
            root: i,
            members: vec![i],
            ..ThreadInfo::default()
        }
    }
}

/// A message as it reads decrypted, and which file it was: the file
/// is known by its mail_key, size and mtime, so a changed one is
/// opened again rather than read stale.
struct Decrypted {
    key: String,
    size: u64,
    mtime: Option<SystemTime>,
    bytes: Vec<u8>,
}

/// The sink a session starts with: nothing said, nothing kept.
struct Silence;

impl NoticeSink for Silence {
    fn notice(&mut self, _notice: Notice) {}

    fn latest(&self) -> Option<Notice> {
        None
    }

    fn clear(&mut self) {}
}

impl Session {
    /// Open a maildir.
    ///
    /// Warnings come back rather than going out as notices: at this
    /// point no front end has installed a sink, and they are its to
    /// show together with whatever its own setup had to say.
    pub fn open(dir: &Path, config: Config) -> Result<(Session, Vec<String>)> {
        Session::open_with(dir, config, &mut |_| {}, &|| false)
    }

    /// [`Session::open`] on the connection's thread, where a folder
    /// whose header cache is missing (a first open, a new rmut) takes
    /// minutes to read off a spinning disk: `progress` hears how far
    /// it has got, and `stop` gives up on it, keeping what was read
    /// for the next open (the error is then
    /// [`hdrcache::Stopped`]).
    pub fn open_with(
        dir: &Path,
        config: Config,
        progress: &mut dyn FnMut(&str),
        stop: &dyn Fn() -> bool,
    ) -> Result<(Session, Vec<String>)> {
        // The header cache spares re-parsing every message on open.
        let (envelopes, skipped) = hdrcache::load_envelopes_with(
            dir,
            &config.cache_base(),
            &mut |n, total| progress(&format!("reading message headers... {n}/{total}")),
            stop,
        )?;
        let mut msgs: Vec<Msg> = envelopes
            .into_iter()
            .map(|env| Msg {
                env,
                dirty: false,
                purge: false,
                refile: None,
            })
            .collect();
        // Mutt's default sort: date, oldest first.
        msgs.sort_by_key(|m| m.env.date);
        let visible: Vec<usize> = (0..msgs.len()).collect();
        // Like mutt: start on the first new message, else the last.
        let sel = msgs
            .iter()
            .position(|m| m.env.file.is_new)
            .unwrap_or(visible.len().saturating_sub(1));
        let mut warnings = Vec::new();
        if skipped > 0 {
            warnings.push(format!("{skipped} unreadable message(s) skipped"));
        }
        let count = msgs.len();
        let mut me: Vec<String> = config
            .identity
            .email
            .iter()
            .chain(config.accounts.iter().map(|a| &a.user))
            .chain(
                config
                    .accounts
                    .iter()
                    .filter_map(|a| a.identity.as_ref().and_then(|i| i.email.as_ref())),
            )
            .chain(config.identities.iter().filter_map(|r| r.email.as_ref()))
            .map(|a| a.to_lowercase())
            .collect();
        if let Ok(email) = std::env::var("EMAIL") {
            me.push(email.to_lowercase());
        }
        // IMAP folders named in the server's modified UTF-7 (a config
        // written for mutt) read as text, the way LIST names now do,
        // so the two spellings are one folder.
        let mut config = config;
        for spec in config
            .mail
            .mailboxes
            .iter_mut()
            .chain(config.mail.trash.as_mut())
            .chain(config.mail.postponed.as_mut())
        {
            *spec = remote::canonical_spec(spec);
        }
        let mailcaps = rmut_core::mailcap::paths();
        let mut session = Session {
            dir: dir.to_path_buf(),
            title: dir.display().to_string(),
            backend: Backend::Maildir,
            msgs,
            visible,
            sel,
            sort: SortKey::Date,
            sort_rev: false,
            limit: None,
            quick_waiting: None,
            last_search: None,
            search_rev: false,
            thread: (0..count).map(ThreadInfo::alone).collect(),
            collapsed: HashSet::new(),
            undo: VecDeque::new(),
            undo_marks: 0,
            lists: config.list_matchers(),
            subscribed: config.subscribed_matchers(),
            alternates: config.alternate_matchers(),
            my_addresses: me,
            body_hits: HashMap::new(),
            body_local: HashSet::new(),
            server_folders: None,
            server_subscribed: None,
            subscribed_only: config.mail.imap_list_subscribed,
            listing: false,
            mailbox_new: HashMap::new(),
            error_history: std::collections::VecDeque::new(),
            mailbox_announced: HashSet::new(),
            arrivals: Vec::new(),
            unseen: HashMap::new(),
            read_only: false,
            read_only_session: false,
            dir_mtimes: dir_mtimes(dir),
            message_hooks: Vec::new(),
            reply_hooks: Vec::new(),
            fcc_hooks: Vec::new(),
            crypt_hooks: Vec::new(),
            display: display_from_config(&config, &mailcaps),
            mailcaps,
            opened: None,
            decrypted: HashMap::new(),
            key_known: HashMap::new(),
            part_marks: None,
            outbox: VecDeque::new(),
            quote_re: default_quote_re(),
            reply_re: compose::default_reply_regexp(),
            attach_re: default_attach_re(),
            config,
            net: Network::default(),
            quit_default: true,
            drafting: Drafting::default(),
            triage_run: None,
            learning: None,
            hook_base: None,
            active_message_hooks: Vec::new(),
            requests: VecDeque::new(),
            notices: Box::new(Silence),
        };
        session.apply_timeouts();
        let mut hook_warnings = Vec::new();
        session.quote_re = quote_re_from_config(&session.config, &mut hook_warnings);
        session.reply_re = reply_re_from_config(&session.config, &mut hook_warnings);
        session.attach_re = attach_re_from_config(&session.config, &mut hook_warnings);
        session.compile_hooks_from_config(&mut hook_warnings);
        hook_warnings.append(&mut warnings);
        let mut warnings = hook_warnings;
        if let Some(spec) = session.config.index.sort.clone() {
            match parse_sort(&spec) {
                Some((sort, rev)) => {
                    session.sort = sort;
                    session.sort_rev = rev;
                    session.resort(None);
                }
                None => warnings.push(format!("unknown sort {spec:?} in config")),
            }
        }
        Ok((session, warnings))
    }

    /// Open a mailbox by spec: an `imap:account[/folder]` string (the
    /// folder is mirrored into a cache maildir) or a local path.
    ///
    /// `progress` is how the front end shows slow network work; a
    /// library caller that has nothing to show passes a closure that
    /// throws the lines away.
    pub fn open_spec(
        spec: &str,
        config: Config,
        mut progress: remote::Progress,
    ) -> Result<(Session, Vec<String>)> {
        // Before the first connection, not after: an unreachable
        // server is exactly what the config's patience is for.
        rmut_core::net::set_timeouts(config.net.connect_timeout, config.net.timeout);
        rmut_core::net::set_trust(
            config.net.system_cas,
            config.net.certificate_file.as_deref().map(expand_tilde),
        );
        match remote::parse_spec(spec) {
            Some((account_name, mailbox)) => {
                let account = config
                    .account(account_name)
                    .with_context(|| format!("no account {account_name} in config"))?
                    .clone();
                let password = account_password_saying(&account, &mut progress)?;
                let cutoff = rmut_core::net::Cutoff::default();
                Session::open_remote(&account, mailbox, &password, config, progress, cutoff, true)
            }
            None => {
                let path = expand_tilde(spec);
                if path.is_file() {
                    return Session::open_mbox(&path, config);
                }
                Session::open(&path, config)
            }
        }
    }

    /// The network half of opening an `imap:` spec: connect, log in,
    /// mirror the folder, and put the connection on its thread. The
    /// password is already in hand, since asking for it may need the
    /// terminal and this may run on a thread of its own. `idle` says
    /// whether new mail is watched for on a second connection, which
    /// a session opened only to be read once (R135) does without.
    fn open_remote(
        account: &Account,
        mailbox: &str,
        password: &str,
        config: Config,
        progress: remote::Progress,
        cutoff: rmut_core::net::Cutoff,
        idle: bool,
    ) -> Result<(Session, Vec<String>)> {
        let mut remote = Remote::open_cut(account, mailbox, password, progress, cutoff)?;
        // Ctrl+G or a quit stops a long read of the headers too: the
        // thread ends soon, and keeps what it read for the next open.
        let (mut session, warnings) = remote
            .locally(|cache, progress, stop| Session::open_with(cache, config, progress, stop))?;
        session.title = remote.spec.clone();
        // IDLE on a second connection; NOOP polling stays as
        // the fallback when the server doesn't support it.
        session.backend = Backend::Imap {
            idle: idle.then(|| remote::idle_watch(account, &remote.mailbox, password)),
            imap: Box::new(Imap::new(remote)),
            backfill: None,
        };
        Ok((session, warnings))
    }

    /// Open an mbox file (e.g. /var/mail/$USER) through its cache
    /// mirror; `$` sync writes changes back into the file.
    pub fn open_mbox(path: &Path, config: Config) -> Result<(Session, Vec<String>)> {
        let mbox = mbox::Mbox::open(path)?;
        let cache = mbox.cache.clone();
        let (mut session, warnings) = Session::open(&cache, config)?;
        session.title = path.display().to_string();
        session.backend = Backend::Mbox(mbox);
        Ok((session, warnings))
    }

    /// Every entry of the session's mailcap files, in search order,
    /// for a viewer to look a type up in.
    pub fn mailcap(&self) -> Vec<rmut_core::mailcap::Entry> {
        rmut_core::mailcap::load(&self.mailcaps)
    }

    /// Read mailcap entries from these files instead, and take the
    /// auto_view commands they give from them too. The environment is
    /// read once, at open; a test hands its own file in here rather
    /// than setting `MAILCAPS` under the other tests' feet.
    pub fn set_mailcaps(&mut self, paths: Vec<PathBuf>) {
        self.mailcaps = paths;
        self.display = display_from_config(&self.config, &self.mailcaps);
    }

    /// Recompile what the session derives from the config, after a
    /// command changed it.
    pub fn recompile(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        self.apply_timeouts();
        self.display = display_from_config(&self.config, &self.mailcaps);
        self.quote_re = quote_re_from_config(&self.config, &mut warnings);
        self.reply_re = reply_re_from_config(&self.config, &mut warnings);
        self.attach_re = attach_re_from_config(&self.config, &mut warnings);
        self.compile_hooks_from_config(&mut warnings);
        self.lists = self.config.list_matchers();
        self.subscribed = self.config.subscribed_matchers();
        self.alternates = self.config.alternate_matchers();
        warnings
    }

    /// Hand the network layer the config's patience. It is process
    /// wide, because the connections are made from threads that have
    /// an account but not a config.
    fn apply_timeouts(&self) {
        rmut_core::net::set_timeouts(self.config.net.connect_timeout, self.config.net.timeout);
        rmut_core::net::set_trust(
            self.config.net.system_cas,
            self.config
                .net
                .certificate_file
                .as_deref()
                .map(expand_tilde),
        );
    }

    /// The hook tables, compiled from the config; a bad pattern warns
    /// and drops rather than failing the whole table.
    fn compile_hooks_from_config(&mut self, warnings: &mut Vec<String>) {
        self.message_hooks = compile_hooks(
            "message-hook",
            self.config
                .message_hooks
                .iter()
                .map(|h| (&h.pattern, &h.command)),
            warnings,
        );
        self.reply_hooks = compile_hooks(
            "reply-hook",
            self.config
                .reply_hooks
                .iter()
                .map(|h| (&h.pattern, &h.command)),
            warnings,
        );
        self.fcc_hooks = compile_hooks(
            "fcc-hook",
            self.config
                .fcc_hooks
                .iter()
                .map(|h| (&h.pattern, &h.mailbox)),
            warnings,
        );
        self.crypt_hooks = self
            .config
            .crypt_hooks
            .iter()
            .map(|h| (pattern::Matcher::new(&h.address), h.key.clone()))
            .collect();
    }

    /// Open another mailbox in place: the same session, pointed
    /// somewhere else.
    ///
    /// The config, the `-R` flag and the notice sink stay; everything
    /// about the old mailbox goes. A local mailbox opens on the spot.
    /// One on the server opens in the background while this one stays
    /// on screen: another folder of the open account reuses the live
    /// connection (a SELECT) instead of a fresh connect and login, and
    /// anything else, or a SELECT that fails, connects on a thread of
    /// its own. Keys typed meanwhile wait ([`Session::holding`]), and
    /// Ctrl+G gives up. Either way the front end hears
    /// [`Request::Opened`] with the warnings to show, or an error.
    ///
    /// `read_only` is mutt's Alt+c: the mailbox opens, and refuses to
    /// be written to.
    pub fn switch_to(&mut self, spec: &str, read_only: bool) {
        if self.holding() {
            self.error("still opening the last one (Ctrl+G gives up on it)");
            return;
        }
        let Some((account, mailbox)) = remote::parse_spec(spec) else {
            let config = self.config.clone();
            match Session::open_spec(spec, config, Box::new(|_| {})) {
                Ok((next, warnings)) => self.become_(next, warnings, read_only),
                Err(err) => self.error(format!("cannot open {spec}: {err:#}")),
            }
            return;
        };
        let same_account = self
            .imap()
            .is_some_and(|imap| imap.facts.account.name == account);
        if !same_account {
            self.open_in_background(spec, read_only);
            return;
        }
        let spec = spec.to_string();
        self.send_then(
            Job::Switch {
                mailbox: mailbox.into(),
                config: Some(Box::new(self.config.clone())),
            },
            true,
            Box::new(move |session, done| match done {
                Ok(Done::Switched {
                    opened: Some(opened),
                    ..
                }) => session.switched(read_only, *opened),
                // A session the server gave up on: the full open,
                // with a connection of its own.
                _ => session.open_in_background(&spec, read_only),
            }),
        );
    }

    /// Whether a mailbox is being opened: the keys typed meanwhile
    /// are for the mailbox that is coming, so a front end holds them
    /// until this is false. Ctrl+G still goes through, to give up.
    pub fn holding(&self) -> bool {
        self.net.opening.is_some()
            || self.net.arriving.is_some()
            || self.net.pending.as_ref().is_some_and(Pending::holds)
            || self.net.deferred.iter().any(Deferred::holds)
    }

    /// The connection has SELECTed the new folder, mirrored it and
    /// opened the session over its cache (`opened`, built on the
    /// connection's thread): take the connection along to it.
    fn switched(&mut self, read_only: bool, opened: Result<(Session, Vec<String>)>) {
        if !matches!(self.backend, Backend::Imap { .. }) {
            return;
        }
        // The connection moves to the new session; the old IDLE
        // watcher and backfill stop with the old folder.
        let Backend::Imap { imap, .. } = mem::replace(&mut self.backend, Backend::Maildir) else {
            return;
        };
        match opened {
            Ok((mut next, warnings)) => {
                next.title = imap.facts.spec.clone();
                // A second connection for IDLE, as the first open makes.
                let idle = account_password(&imap.facts.account).ok().map(|password| {
                    remote::idle_watch(&imap.facts.account, &imap.facts.mailbox, &password)
                });
                next.backend = Backend::Imap {
                    imap,
                    idle,
                    backfill: None,
                };
                // The copies kept in the background ride the same
                // connection; they are not the old mailbox's business.
                next.net.deferred = mem::take(&mut self.net.deferred)
                    .into_iter()
                    .filter(Deferred::outlives_abort)
                    .collect();
                self.become_(next, warnings, read_only);
            }
            Err(err) => {
                self.error(format!("cannot open {}: {err:#}", imap.facts.spec));
                // This mailbox stays, and so does the connection: put
                // back, and sent back to this folder before anything
                // else runs on it, since the server has the other one
                // selected now. A maildir over the cache would write
                // flag changes and purges nowhere but here.
                self.backend = Backend::Imap {
                    imap,
                    idle: None,
                    backfill: None,
                };
                if let Some((_, mailbox)) = remote::parse_spec(&self.title) {
                    self.send_then(
                        Job::Switch {
                            mailbox: mailbox.into(),
                            config: None,
                        },
                        true,
                        Box::new(|session, done| {
                            if let Err(err) = done {
                                session.error(format!("back to the open folder: {err:#}"));
                            }
                        }),
                    );
                }
            }
        }
    }

    /// Connect to `spec` on a thread of its own, the password asked
    /// for here first. The result lands in [`Session::poll_network`].
    fn open_in_background(&mut self, spec: &str, read_only: bool) {
        let Some((account_name, mailbox)) = remote::parse_spec(spec) else {
            return;
        };
        let prepared = self
            .config
            .account(account_name)
            .with_context(|| format!("no account {account_name} in config"))
            .cloned()
            .and_then(|account| account_password(&account).map(|password| (account, password)));
        let (account, password) = match prepared {
            Ok(prepared) => prepared,
            Err(err) => {
                self.error(format!("cannot open {spec}: {err:#}"));
                return;
            }
        };
        let progress = Arc::new(Mutex::new(None));
        let (tell, answer) = std::sync::mpsc::channel();
        let config = self.config.clone();
        let mailbox = mailbox.to_string();
        let sink = Imap::progress_sink(&progress);
        let cutoff = rmut_core::net::Cutoff::default();
        // Not joined: Ctrl+G cuts the socket, so the open fails soon
        // after and the thread ends with nobody to tell.
        std::thread::spawn({
            let cutoff = cutoff.clone();
            move || {
                let opened =
                    Session::open_remote(&account, &mailbox, &password, config, sink, cutoff, true);
                // Nobody listening means Ctrl+G: the connection just goes.
                let _ = tell.send(opened);
            }
        });
        self.note_progress("opening the folder...".into());
        self.net.opening = Some(Opening {
            spec: spec.to_string(),
            read_only,
            answer,
            progress,
            cutoff,
        });
    }

    /// Hand over to the session for the mailbox just opened. What
    /// belongs to the user rather than to the mailbox comes along:
    /// the notice sink, `-R`, and the mail still inside its
    /// $undo_send window, which leaving a mailbox must not cancel.
    fn become_(&mut self, next: Session, warnings: Vec<String>, read_only: bool) {
        let synced = self.sync_queued();
        // What this mailbox still has out on the server goes first: the
        // sync leaving asked for, a $trash copy, an Fcc kept in the
        // background, which would go with the connection. The screen
        // does not wait for it: the next mailbox does, keys held, and
        // takes over in `arrive` once the connection is free. A read
        // or a poll queued for this screen is not worth waiting for.
        if self.net.sending.is_some()
            || (self.imap().is_some()
                && (self.net.pending.is_some() || !self.net.deferred.is_empty()))
        {
            let kept = |p: &Pending| {
                matches!(
                    p,
                    Pending::Sync { .. }
                        | Pending::Trash { .. }
                        | Pending::Refile { .. }
                        | Pending::Then { hold: false, .. }
                )
            };
            self.net
                .deferred
                .retain(|d| matches!(d, Deferred::Job(_, p) if kept(p)));
            // A read in flight is cut, as Ctrl+G would, and quietly:
            // its error is the leaving, not news.
            if self.net.pending.as_ref().is_some_and(|p| !kept(p))
                && let Backend::Imap { imap, .. } = &self.backend
            {
                imap.abort();
                self.net.aborted = true;
            }
            self.net.arriving = Some(Box::new(Arriving {
                next,
                warnings,
                read_only,
                synced,
            }));
            self.arrive();
            return;
        }
        // Without a connection a sync runs in place, as it always has.
        if synced {
            self.wind_down();
        }
        self.take_over(next, warnings, read_only, synced);
    }

    /// The mailbox waiting in `arriving` takes over once nothing is
    /// out on the server: from `poll_network`, each time it runs.
    pub(crate) fn arrive(&mut self) {
        if self.net.sending.is_some() || self.net.pending.is_some() || !self.net.deferred.is_empty()
        {
            return;
        }
        if let Some(arriving) = self.net.arriving.take() {
            let Arriving {
                next,
                warnings,
                read_only,
                synced,
            } = *arriving;
            self.take_over(next, warnings, read_only, synced);
        }
    }

    fn take_over(
        &mut self,
        mut next: Session,
        warnings: Vec<String>,
        read_only: bool,
        synced: bool,
    ) {
        // If the server refused the sync, the flag changes are still
        // here and so is the user.
        if synced && self.pending_count() > 0 {
            return; // the sync's own error is on the message line
        }
        // A -R session stays read-only whatever it opens; Alt+c sets
        // read_only for one mailbox and does not survive the switch.
        next.read_only_session = self.read_only_session;
        next.read_only = self.read_only_session || read_only;
        next.notices = mem::replace(&mut self.notices, Box::new(Silence));
        next.outbox = mem::take(&mut self.outbox);
        next.learning = self.learning.take();
        *self = next;
        // A huge IMAP folder mirrors its tail in the background.
        self.maybe_backfill();
        self.requests.push_back(Request::Opened(warnings));
    }

    /// Hand the session the front end's notice sink. Until this is
    /// called nothing said is kept.
    pub fn install_notices(&mut self, sink: Box<dyn NoticeSink>) {
        self.notices = sink;
    }

    /// Forget the last notice: the front end has shown it, or the
    /// user has moved on.
    pub fn clear_notice(&mut self) {
        self.notices.clear();
        // Whatever was up went with it.
        self.net.progress_noted = false;
        self.net.spoken = false;
    }

    pub fn new_count(&self) -> usize {
        self.msgs.iter().filter(|m| m.env.file.is_new).count()
    }

    pub fn deleted_count(&self) -> usize {
        self.msgs
            .iter()
            .filter(|m| m.env.file.flags.deleted)
            .count()
    }

    pub fn pending_count(&self) -> usize {
        self.msgs.iter().filter(|m| m.pending()).count()
    }

    /// Whether the thread rooted at `root` holds anything unread.
    fn thread_has_unread(&self, root: usize) -> bool {
        self.thread
            .iter()
            .enumerate()
            .filter(|(_, t)| t.root == root)
            .any(|(i, _)| !self.msgs[i].env.file.flags.seen)
    }

    /// The first unread message of a thread, by path, for the cursor
    /// to land on when it unfolds.
    fn first_unread_in_thread(&self, root: usize) -> Option<PathBuf> {
        self.thread
            .iter()
            .enumerate()
            .filter(|(_, t)| t.root == root)
            .map(|(i, _)| i)
            .find(|&i| !self.msgs[i].env.file.flags.seen)
            .map(|i| self.msgs[i].env.file.path.clone())
    }

    /// (depth, hidden-count-if-collapsed-root) for the index display.
    pub fn thread_info(&self, mi: usize) -> (usize, Option<usize>) {
        if self.sort != SortKey::Threads {
            return (0, None);
        }
        let depth = self.depth_of(mi);
        if depth == 0 && self.collapsed.contains(&self.msgs[mi].env.file.path) {
            let hidden = self
                .thread
                .iter()
                .enumerate()
                .filter(|(j, t)| t.root == mi && *j != mi)
                .count();
            if hidden > 0 {
                return (0, Some(hidden));
            }
        }
        (depth, None)
    }

    /// mutt's -R: this mailbox, and every one opened after it,
    /// read-only.
    pub fn set_read_only_session(&mut self, on: bool) {
        self.read_only = on;
        self.read_only_session = on;
    }

    /// The open mailbox is a notmuch query's mirror: named by the
    /// query, and never written through its symlinks.
    pub fn as_notmuch_result(&mut self, query: &str) {
        self.read_only = true;
        self.title = format!("notmuch: {query}");
    }

    pub fn select(&mut self, index: usize) {
        if self.visible.is_empty() {
            return;
        }
        self.sel = index.min(self.visible.len() - 1);
    }

    pub fn cur_mut(&mut self) -> Option<&mut Msg> {
        let i = self.visible.get(self.sel).copied()?;
        self.msgs.get_mut(i)
    }

    pub fn selected_path(&self) -> Option<PathBuf> {
        self.visible
            .get(self.sel)
            .map(|&i| self.msgs[i].env.file.path.clone())
    }

    /// Whether the mailbox may be written, and if not the refusal,
    /// for the caller to say (`rmut -R`, or mutt's toggle-write).
    pub fn writable(&self) -> Result<(), ReadOnly> {
        match self.read_only {
            true => Err(ReadOnly),
            false => Ok(()),
        }
    }

    /// [`Session::writable`] for the operations that stop at the
    /// refusal: true, with the refusal on the message line, when the
    /// operation must not go on.
    pub fn deny_readonly(&mut self) -> bool {
        match self.writable() {
            Ok(()) => false,
            Err(refused) => {
                self.error(refused.to_string());
                true
            }
        }
    }

    pub fn mark_read(&mut self) {
        if self.read_only {
            return;
        }
        if let Some(m) = self.cur_mut()
            && (m.env.file.is_new || !m.env.file.flags.seen)
        {
            m.env.file.is_new = false;
            m.env.file.flags.seen = true;
            m.dirty = true;
        }
    }

    /// What the pattern engine needs beyond one message: my addresses,
    /// the configured mailing lists, and the place in the list.
    pub fn scope(&self, position: pattern::Position) -> pattern::Scope<'_> {
        pattern::Scope {
            me: self.me(),
            lists: &self.lists,
            subscribed: &self.subscribed,
            position,
            thread: None,
        }
    }

    /// The scope with the message's place in its thread filled in, for
    /// the thread terms. Only a threaded index has threads; elsewhere
    /// `~(P)` reads as P and the rest are false, as documented.
    pub fn scope_at(&self, position: pattern::Position, mi: usize) -> pattern::Scope<'_> {
        let thread = (self.sort == SortKey::Threads && mi < self.msgs.len()).then(|| {
            let root = self.root_of(mi);
            pattern::ThreadView {
                members: self
                    .thread
                    .get(root)
                    .map_or(&[][..], |t| t.members.as_slice()),
                parent: self.parent_of(mi),
                children: self
                    .thread
                    .get(mi)
                    .map_or(&[][..], |t| t.children.as_slice()),
                collapsed: self.thread.get(mi).is_some_and(|t| t.depth == 0)
                    && self.collapsed.contains(&self.msgs[mi].env.file.path),
                envs: self,
            }
        });
        pattern::Scope {
            thread,
            ..self.scope(position)
        }
    }

    /// Which addresses are mine: the identity ones plus `alternates`.
    pub fn me(&self) -> pattern::Me<'_> {
        pattern::Me::new(&self.my_addresses, &self.alternates)
    }

    /// Server-aware pattern match: `~b` terms resolved by UID SEARCH
    /// (when `resolve_body_terms` filled the sets) instead of local
    /// body reads, and the message's place in the list carried along
    /// for `~m` and `~=`.
    fn env_matches_at(
        &self,
        patterns: &[Pattern],
        env: &Envelope,
        pos: pattern::Position,
        mi: usize,
    ) -> bool {
        pattern::matches_in(
            patterns,
            env,
            self.scope_at(pos, mi),
            Some(&|env: &Envelope, m: &pattern::Matcher| {
                if let Some(body) = self.decrypted.get(&mail_key(&env.file.path)) {
                    return Some(m.is_match(body));
                }
                let set = self.body_hits.get(m.raw())?;
                let uid = remote::uid_of(&env.file.path)?;
                Some(set.contains(&uid))
            }),
        )
    }

    /// `~m` numbering and `~=` duplicate flags for every message, as
    /// the index stands right now: numbers are the ones on screen, so
    /// a range means what the user can actually see, and messages
    /// hidden by the current limit carry number 0 (never in range).
    fn positions(&self) -> Vec<pattern::Position> {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for m in &self.msgs {
            if let Some(id) = m.env.msg_id.as_deref() {
                *seen.entry(id).or_default() += 1;
            }
        }
        let mut numbers = vec![0usize; self.msgs.len()];
        for (n, &mi) in self.visible.iter().enumerate() {
            if let Some(slot) = numbers.get_mut(mi) {
                *slot = n + 1;
            }
        }
        let current = self
            .visible
            .get(self.sel)
            .and_then(|&mi| numbers.get(mi).copied())
            .unwrap_or(0);
        let last = self.visible.len();
        (0..self.msgs.len())
            .map(|i| pattern::Position {
                number: numbers[i],
                current,
                last,
                duplicate: self.msgs[i]
                    .env
                    .msg_id
                    .as_deref()
                    .is_some_and(|id| seen.get(id).copied().unwrap_or(0) > 1),
            })
            .collect()
    }

    /// On IMAP, the pattern's `~b` terms asked of the server before
    /// it runs. Only plain substrings go (regex or non-ASCII terms stay
    /// local; a server search is a literal match), and a term the
    /// server would not search is read locally instead.
    ///
    /// True when every term is settled and the caller can carry on.
    /// False when a search went off: the caller stops, and `redo`
    /// runs it again from the top once the answer is in, with the
    /// keys typed meanwhile held back for it.
    fn body_terms_ready(
        &mut self,
        patterns: &[Pattern],
        redo: Box<dyn FnOnce(&mut Session) + Send>,
    ) -> bool {
        if self.imap().is_none() {
            return true;
        }
        let Some(term) = pattern::body_terms(patterns).into_iter().find(|term| {
            let simple = !term
                .chars()
                .any(|c| r".*+?[](){}|^$\".contains(c) || !c.is_ascii());
            simple && !self.body_hits.contains_key(term) && !self.body_local.contains(term)
        }) else {
            return true;
        };
        self.send_then(
            Job::SearchBody(term.clone()),
            true,
            Box::new(move |session, done| {
                match done {
                    Ok(Done::Uids(uids)) => {
                        session.body_hits.insert(term, uids.into_iter().collect());
                    }
                    _ => {
                        session.body_local.insert(term);
                    }
                }
                redo(session);
            }),
        );
        false
    }

    pub fn error(&mut self, msg: impl Into<String>) {
        self.notify(Notice::Error(msg.into()));
    }

    /// Something worth saying that is not a complaint.
    pub fn note(&mut self, msg: impl Into<String>) {
        self.notify(Notice::Info(msg.into()));
    }

    /// Emit, and ring the bell on an error if the user wants one.
    /// The bell belongs to the front end, not to the notice: $beep
    /// can be set from a command mid-session, so it is read here
    /// rather than remembered by the sink.
    fn notify(&mut self, notice: Notice) {
        if let Notice::Error(text) = &notice {
            let keep = self.config.ui.error_history;
            self.error_history.push_back(text.clone());
            while self.error_history.len() > keep {
                self.error_history.pop_front();
            }
        }
        // mutt's $beep_new rings for an arrival the same way $beep
        // rings for a complaint, and is off by default. The ringing
        // is the sink's: a terminal has a bell, a window and a script
        // writing to stdout do not.
        if (notice.is_error() && self.config.ui.beep)
            || (notice.is_new_mail() && self.config.ui.beep_new)
        {
            self.notices.bell();
        }
        self.notices.notice(notice);
        self.net.spoken = true;
    }

    /// The last thing said, for the message line and for the callers
    /// that only speak up when nothing else has.
    pub fn notice(&self) -> Option<Notice> {
        self.notices.latest()
    }
}

/// Sort key for subjects: case-insensitive, Re:/Fwd: prefixes stripped.
fn subject_key(subject: &str) -> String {
    let mut key = subject.trim().to_lowercase();
    loop {
        let stripped = key
            .strip_prefix("re:")
            .or_else(|| key.strip_prefix("fwd:"))
            .or_else(|| key.strip_prefix("fw:"))
            .map(|rest| rest.trim_start().to_string());
        match stripped {
            Some(next) => key = next,
            None => break,
        }
    }
    key
}

/// "[reverse-]date|from|subject|size|threads" from the config.
pub fn parse_sort(spec: &str) -> Option<(SortKey, bool)> {
    let rmut_core::config::SortSpec {
        reverse: rev,
        last,
        key: name,
    } = rmut_core::config::SortSpec::parse(spec);
    // `last-` is $sort_aux's alone.
    if last {
        return None;
    }
    let key = match name {
        "date" | "date-sent" | "date-received" => SortKey::Date,
        "from" => SortKey::From,
        "subject" => SortKey::Subject,
        "size" => SortKey::Size,
        "threads" => SortKey::Threads,
        "label" => SortKey::Label,
        "to" => SortKey::To,
        "unsorted" | "mailbox-order" => SortKey::Unsorted,
        _ => return None,
    };
    // Thread sort has no reverse variant.
    Some((key, rev && key != SortKey::Threads))
}

impl pattern::EnvSource for Session {
    fn envelope(&self, i: usize) -> Option<&Envelope> {
        self.msgs.get(i).map(|m| &m.env)
    }
}

fn dir_mtimes(dir: &Path) -> (Option<SystemTime>, Option<SystemTime>) {
    let mtime = |p: PathBuf| p.metadata().and_then(|m| m.modified()).ok();
    (mtime(dir.join("new")), mtime(dir.join("cur")))
}

/// Run the account's password command once per session. OAuth tokens
/// expire, so those are fetched fresh for every connection instead.
pub fn account_password(account: &Account) -> Result<String> {
    account_password_saying(account, &mut |_: &str| {})
}

/// [`account_password`], saying first when a command is about to run
/// for it: `pass` may wait on a passphrase prompt (a desktop dialog
/// behind the window, or the terminal), and a wait with no name on
/// it reads as a hang.
fn account_password_saying(account: &Account, say: &mut dyn FnMut(&str)) -> Result<String> {
    if account.auth_kind() != rmut_core::config::AuthKind::Password {
        if account.token_command.is_some() {
            say(&format!("{}: running token_command...", account.name));
        }
        return account.secret();
    }
    static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut cache = CACHE
        .lock()
        .expect("no thread panics holding the password cache");
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(password) = map.get(&account.name) {
        return Ok(password.clone());
    }
    if account.password_command.is_some() {
        say(&format!(
            "{}: running password_command (a passphrase prompt may be waiting)...",
            account.name
        ));
    }
    let password = account.password()?;
    map.insert(account.name.clone(), password.clone());
    Ok(password)
}

/// Visit order for a wrapping scan over `n` entries starting after
/// (before, when backwards) `sel`: each index paired with a flag set
/// once the walk passed the end (start). The starting index comes
/// last, so a lone match under the cursor still counts as a wrap.
pub fn wrap_order(n: usize, sel: usize, forward: bool) -> Vec<(usize, bool)> {
    (1..=n)
        .map(|step| {
            if forward {
                ((sel + step) % n, sel + step >= n)
            } else {
                ((sel + n - (step % n)) % n, step > sel)
            }
        })
        .collect()
}

/// mutt's $sort_browser over browser entries of (spec, new count):
/// alpha (the default), count / unread (by the count), date (by the
/// maildir's change time; IMAP folders have none and sort first),
/// unsorted (as given), with a "reverse-" prefix flipping any. size
/// reads as alpha: a maildir's size is not worth a walk.
pub fn sort_browser(dirs: &mut [(String, usize)], how: Option<&str>) {
    let how = how.unwrap_or("alpha");
    let rmut_core::config::SortSpec { reverse, key, .. } = rmut_core::config::SortSpec::parse(how);
    match key {
        "unsorted" => {}
        "count" | "unread" => dirs.sort_by_key(|(_, count)| *count),
        "date" => dirs.sort_by_cached_key(|(spec, _)| {
            if spec.starts_with("imap:") {
                return std::time::SystemTime::UNIX_EPOCH;
            }
            let dir = expand_tilde(spec);
            ["new", "cur"]
                .iter()
                .filter_map(|sub| std::fs::metadata(dir.join(sub)).ok())
                .filter_map(|m| m.modified().ok())
                .max()
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        }),
        _ => dirs.sort_by(|a, b| a.0.cmp(&b.0)),
    }
    if reverse {
        dirs.reverse();
    }
}

/// A path with a leading `~` expanded, as mutt does everywhere it
/// takes one.
pub fn expand_tilde(input: &str) -> PathBuf {
    if let Some(rest) = input.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return Path::new(&home).join(rest);
    }
    PathBuf::from(input)
}

pub fn send_via_smtp(account: &Account, text: &[u8], envelope: &smtp::Envelope) -> Result<()> {
    let from = compose::from_address(text).context("cannot parse the From address")?;
    let (rcpts, text) = compose::smtp_envelope(text)?;
    anyhow::ensure!(!rcpts.is_empty(), "no recipient addresses");
    let password = account_password(account)?;
    smtp::send(account, &password, &from, &rcpts, &text, envelope)
}

impl Session {
    /// Open a URL with `[ui] url_command` (xdg-open, or open on
    /// macOS), the URL its last argument or in place of a `%s`. No
    /// shell, so nothing in the URL is ever run; the opener is left
    /// to itself and reaped on a thread of its own.
    pub fn open_url(&mut self, url: &str) {
        match spawn_url_opener(self.config.ui.url_command.as_deref(), url) {
            Ok(()) => self.note(format!("opening {url}")),
            Err(err) => self.error(format!("{err:#}")),
        }
    }
}

/// `[ui] url_command` over a URL, as [`Session::open_url`] runs it,
/// for a front end that has a URL but not the session to hand.
pub fn spawn_url_opener(command: Option<&str>, url: &str) -> Result<()> {
    let default = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let command = command.filter(|c| !c.trim().is_empty()).unwrap_or(default);
    let mut words: Vec<String> = command.split_whitespace().map(String::from).collect();
    match words.iter_mut().find(|w| w.contains("%s")) {
        Some(word) => *word = word.replace("%s", url),
        None => words.push(url.to_string()),
    }
    let mut child = Command::new(&words[0])
        .args(&words[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot run {}", words[0]))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Run a shell command with `bytes` on its stdin.
pub fn pipe_to(command: &str, bytes: &[u8]) -> Result<()> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("running {command}"))?;
    // A command that ignores stdin and exits (grep -q, printf) can
    // close the pipe before we finish writing; that BrokenPipe is not
    // a failure, so let the exit status be the verdict.
    {
        let mut stdin = child.stdin.take().context("no stdin on the child")?;
        if let Err(err) = stdin.write_all(bytes)
            && err.kind() != std::io::ErrorKind::BrokenPipe
        {
            return Err(err.into());
        }
    }
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "{command} exited with {status}");
    Ok(())
}

/// With `rcpts` the addresses go on the command line (a bounce keeps
/// its Resent-To out of -t's reach); otherwise -t reads To/Cc/Bcc.
/// The envelope becomes mutt's `-f`, `-N` and `-R`.
pub fn run_sendmail(
    bytes: &[u8],
    configured: Option<&str>,
    rcpts: Option<&[String]>,
    envelope: &smtp::Envelope,
) -> Result<()> {
    let command = std::env::var("RMUT_SENDMAIL")
        .ok()
        .or_else(|| configured.map(String::from));
    let (prog, mut args) = match command {
        Some(v) => {
            let mut it = v.split_whitespace().map(String::from);
            let p = it.next().context("sendmail command is empty")?;
            (p, it.collect::<Vec<_>>())
        }
        None => {
            let p = if Path::new("/usr/sbin/sendmail").exists() {
                "/usr/sbin/sendmail".to_string()
            } else {
                "sendmail".to_string()
            };
            (p, Vec::new())
        }
    };
    if let Some(sender) = &envelope.sender {
        args.extend(["-f".into(), sender.clone()]);
    }
    if let Some(notify) = &envelope.notify {
        args.extend(["-N".into(), notify.clone()]);
    }
    if let Some(ret) = &envelope.ret {
        args.extend(["-R".into(), ret.clone()]);
    }
    match rcpts {
        Some(rcpts) => {
            // "--" as mutt passes it: an address that starts with a
            // dash is still an address, not an option.
            args.extend(["-oi".into(), "--".into()]);
            args.extend(rcpts.iter().cloned());
        }
        None => args.extend(["-t".into(), "-oi".into()]),
    }
    let mut child = Command::new(&prog)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("running {prog}"))?;
    child
        .stdin
        .take()
        .context("no stdin on sendmail child")?
        .write_all(bytes)?;
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "{prog} exited with {status}");
    Ok(())
}

pub fn default_from(hostname: &str) -> String {
    if let Ok(email) = std::env::var("EMAIL") {
        return email;
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    format!("{user}@{hostname}")
}

/// neomutt's $abort_noattach_regex default: the words that make a
/// draft look like it should have carried a file.
const DEFAULT_ATTACH_KEYWORD: &str = r"\b(attach|attached|attaching|attachment|attachments)\b";

/// mutt's $abort_noattach_regex, compiled; a bad one warns and the
/// default stands.
fn attach_re_from_config(config: &Config, warnings: &mut Vec<String>) -> regex_lite::Regex {
    let spec = config
        .mail
        .attach_keyword
        .clone()
        .unwrap_or_else(|| DEFAULT_ATTACH_KEYWORD.to_string());
    match regex_lite::Regex::new(&format!("(?i){spec}")) {
        Ok(re) => re,
        Err(err) => {
            warnings.push(format!("bad attach_keyword {spec:?}: {err}"));
            default_attach_re()
        }
    }
}

fn default_attach_re() -> regex_lite::Regex {
    regex_lite::Regex::new(&format!("(?i){DEFAULT_ATTACH_KEYWORD}")).expect("the default compiles")
}

/// mutt's $reply_regexp, compiled; a bad one warns and the default
/// stands in.
fn reply_re_from_config(config: &Config, warnings: &mut Vec<String>) -> regex_lite::Regex {
    match &config.mail.reply_regexp {
        Some(spec) => match compose::reply_regexp(spec) {
            Ok(re) => re,
            Err(err) => {
                warnings.push(format!("bad reply_regexp {spec:?}: {err}"));
                compose::default_reply_regexp()
            }
        },
        None => compose::default_reply_regexp(),
    }
}

/// mutt's $quote_regexp, compiled; a bad one warns and the default
/// stands.
fn quote_re_from_config(config: &Config, warnings: &mut Vec<String>) -> regex_lite::Regex {
    match &config.pager.quote_regexp {
        Some(spec) => match regex_lite::Regex::new(spec) {
            Ok(re) => re,
            Err(err) => {
                warnings.push(format!("bad quote_regexp {spec:?}: {err}"));
                default_quote_re()
            }
        },
        None => default_quote_re(),
    }
}

/// What the pager needs from the config: the header rules and the
/// auto_view filter table.
fn display_from_config(config: &Config, mailcaps: &[PathBuf]) -> message::Display {
    // [pager] ignore/unignore/hdr_order override the classic
    // five-header view field by field; entries are lowercased and
    // hdr_order accepts mutt's trailing colons.
    let mut rules = message::HeaderRules::default();
    let clean = |list: &Vec<String>| {
        list.iter()
            .map(|n| n.trim_end_matches(':').to_lowercase())
            .collect::<Vec<_>>()
    };
    if let Some(list) = &config.pager.ignore {
        rules.ignore = clean(list);
    }
    if let Some(list) = &config.pager.unignore {
        rules.unignore = clean(list);
    }
    if let Some(list) = &config.pager.hdr_order {
        rules.order = clean(list);
    }
    // auto_view types with no command of their own take one from
    // mailcap, where mutt looks too; a type with no copiousoutput
    // entry there simply does not autoview, and shows as an
    // attachment stub.
    let mut filters: HashMap<String, String> = HashMap::new();
    let mut mailcap: Option<Vec<rmut_core::mailcap::Entry>> = None;
    for (mimetype, command) in &config.filters {
        let mimetype = mimetype.to_lowercase();
        if !command.trim().is_empty() {
            filters.insert(mimetype, command.clone());
            continue;
        }
        let entries = mailcap.get_or_insert_with(|| rmut_core::mailcap::load(mailcaps));
        if let Some(command) = rmut_core::mailcap::command_for(entries, &mimetype) {
            filters.insert(mimetype, command);
        }
    }
    message::Display {
        filters,
        rules,
        reflow: config.pager.reflow_text(),
        alternative_order: config
            .pager
            .alternative_order
            .iter()
            .map(|t| t.to_lowercase())
            .collect(),
        html_to_text: config.pager.html_as_text(),
    }
}

/// Compile a hook table, dropping (with a warning) any entry whose
/// pattern does not parse or whose value is empty.
fn compile_hooks<'a>(
    what: &str,
    entries: impl Iterator<Item = (&'a String, &'a String)>,
    warnings: &mut Vec<String>,
) -> Vec<Hook> {
    let mut out = Vec::new();
    for (spec, value) in entries {
        if value.trim().is_empty() {
            warnings.push(format!("{what} {spec:?} has nothing to do"));
            continue;
        }
        match pattern::parse(spec) {
            Ok(patterns) => out.push(Hook {
                patterns,
                value: value.clone(),
            }),
            Err(err) => warnings.push(format!("bad {what} pattern {spec:?}: {err}")),
        }
    }
    out
}

/// First value of a (single-line) header in a draft head block.
pub fn header_value(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case(name)
            .then(|| v.trim().to_string())
    })
}

/// mutt's X-Mutt-PGP header on a postponed draft: E encrypt, S sign,
/// O opportunistic. Nothing for a draft that is neither.
fn with_pgp_line(text: &str, security: Security, opportunistic: bool) -> String {
    let mut flags = String::new();
    if security.encrypts() {
        flags.push('E');
    }
    if matches!(security, Security::Sign | Security::Both) {
        flags.push('S');
    }
    if opportunistic {
        flags.push('O');
    }
    if flags.is_empty() {
        return text.to_string();
    }
    match text.split_once("\n\n") {
        Some((head, body)) => format!("{head}\nX-Mutt-PGP: {flags}\n\n{body}"),
        None => format!("{}\nX-Mutt-PGP: {flags}\n\n", text.trim_end()),
    }
}

/// The draft without its X-Mutt-PGP line, and the security and
/// opportunistic flag the line held (None when there was none).
fn take_pgp_line(text: &str) -> (String, Option<(Security, bool)>) {
    let (head, body) = text.split_once("\n\n").unwrap_or((text, ""));
    let mut found = None;
    let kept: Vec<&str> = head
        .lines()
        .filter(|line| match line.split_once(':') {
            Some((name, value)) if name.trim().eq_ignore_ascii_case("X-Mutt-PGP") => {
                let v = value.trim();
                found = Some((
                    Session::combine(v.contains('S'), v.contains('E')),
                    v.contains('O'),
                ));
                false
            }
            _ => true,
        })
        .collect();
    (format!("{}\n\n{body}", kept.join("\n")), found)
}

/// The draft as a full message: the file as edited, with any withheld
/// header block put back in front.
pub fn draft_full(c: &Compose) -> std::io::Result<String> {
    let text = std::fs::read_to_string(&c.path)?;
    Ok(match &c.hidden_head {
        Some(head) => format!("{}\n\n{}", head.trim_end(), text),
        None => text,
    })
}

/// Where drafts are postponed when `[mail] postponed` names nothing
/// and the open mailbox is a cache mirror: rmut's data dir, which a
/// cache clear leaves alone and every folder of every account shares.
fn postponed_fallback() -> PathBuf {
    remote::data_base().join("postponed")
}

/// A message's name that outlives a flag change, which renames the
/// file: its maildir file name up to the info part.
fn mail_key(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.split(':').next().unwrap_or_default().to_string()
}

/// mutt's $quote_regexp default.
pub fn default_quote_re() -> regex_lite::Regex {
    regex_lite::Regex::new(r"^([ \t]*[|>:}#])+").expect("default quote_regexp compiles")
}

/// The draft in a private temp file for the editor (mode 0600: it is
/// the whole message).
pub fn write_draft(text: &str) -> Result<PathBuf> {
    rmut_core::scratch::write("draft", ".eml", text.as_bytes())
}
