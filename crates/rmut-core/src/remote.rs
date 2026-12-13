//! An IMAP folder mirrored into a local cache maildir, so the whole
//! index/pager stack works on it unchanged. Filenames carry the UID
//! and server size (`<uid>.rmut,S=<size>`); new messages start as
//! header-only files (marked with a leading X-Rmut-Partial header) and
//! get their full body on first view. Local flag changes and deletes
//! are pushed with UID STORE / EXPUNGE on sync.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail, ensure};

use crate::config::{Account, AuthKind};
use crate::imap::{self, Changes, Client, Fetched};
use crate::maildir::{self, Flags, MailFile};
use crate::net;

const PARTIAL_MARKER: &[u8] = b"X-Rmut-Partial: 1\r\n";

/// Sink for transient "what am I doing" lines during blocking IMAP
/// work (connecting, fetching flags/headers); the UI decides how to
/// show them.
pub type Progress = Box<dyn FnMut(&str) + Send>;

/// Where a [`Remote`] points, for [`Remote::switch`] to undo.
struct Pointed {
    spec: String,
    mailbox: String,
    cache: PathBuf,
    uidvalidity: u32,
    last_uid: u32,
    pending_backfill: Vec<u32>,
}

pub struct Remote {
    /// `imap:account/mailbox`, for the status line and folder browser.
    pub spec: String,
    pub account: Account,
    pub mailbox: String,
    pub cache: PathBuf,
    client: Client,
    /// Credential kept for transparent reconnects.
    secret: String,
    uidvalidity: u32,
    /// Highest UID mirrored so far; arrivals are fetched from here.
    last_uid: u32,
    /// Older UIDs a huge folder left unfetched at open; the caller
    /// hands them to `backfill` for a background mirror.
    pub pending_backfill: Vec<u32>,
    progress: Progress,
    /// A way to cut the socket from another thread, kept in step with
    /// every reconnect: mutt's Ctrl+G, from whoever is driving.
    cutoff: net::Cutoff,
    /// Set by a switch that failed part way: the server may have
    /// another folder selected, so the next operation selects this
    /// one first.
    reselect: bool,
    /// `$XDG_CACHE_HOME/rmut`, read once at open: the folder caches
    /// go under it.
    cache_base: PathBuf,
}

/// How many newest headers a first open fetches synchronously; the
/// rest of a huge folder streams in through `backfill`.
const OPEN_WINDOW: usize = 500;

/// `imap:account[/mailbox]` → (account, mailbox); INBOX when omitted.
pub fn parse_spec(spec: &str) -> Option<(&str, &str)> {
    let rest = spec.strip_prefix("imap:")?;
    if rest.is_empty() {
        return None;
    }
    match rest.split_once('/') {
        Some((account, mailbox)) if !account.is_empty() && !mailbox.is_empty() => {
            Some((account, mailbox))
        }
        Some(_) => None,
        None => Some((rest, "INBOX")),
    }
}

/// How an `imap:account/mailbox` spec reads in a list: the mailbox
/// alone, as mutt names folders relative to `$folder`, with the
/// account in front only when several are configured and it tells
/// folders apart. Anything else is returned as given.
pub fn display_spec(spec: &str, several_accounts: bool) -> &str {
    match parse_spec(spec) {
        Some(_) if several_accounts => &spec["imap:".len()..],
        Some((_, mailbox)) if spec.contains('/') => mailbox,
        Some(_) => "INBOX",
        None => spec,
    }
}

/// An `imap:account/folder` spec with the folder spelled as text: a
/// name in the server's modified UTF-7 decoded (clean_mailbox). Any
/// other spec comes back as it is.
pub fn canonical_spec(spec: &str) -> String {
    match parse_spec(spec) {
        Some((account, mailbox)) if mailbox.contains('&') => {
            format!("imap:{account}/{}", clean_mailbox(mailbox))
        }
        _ => spec.to_string(),
    }
}

/// Tidy a mailbox name: collapse `//` runs and trim `/` from the ends
/// (servers reject "adjacent hierarchy separators"); empty → INBOX.
/// A mutt-style `imap[s]://` URL (from an unconverted config) means the
/// mailbox in its path. A name spelled in the server's modified UTF-7
/// (a config written for mutt) comes back as text, as LIST names do.
pub fn clean_mailbox(name: &str) -> String {
    let name = match name
        .strip_prefix("imap://")
        .or_else(|| name.strip_prefix("imaps://"))
    {
        Some(rest) => rest.split_once('/').map_or("", |(_, path)| path),
        None => name,
    };
    let cleaned = name
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    if cleaned.is_empty() {
        "INBOX".into()
    } else if cleaned.contains('&') {
        imap::decode_mailbox(&cleaned).unwrap_or(cleaned)
    } else {
        cleaned
    }
}

/// `$XDG_CACHE_HOME/rmut` (or `~/.cache/rmut`), shared by the IMAP,
/// mbox, and notmuch mirrors.
pub fn cache_base() -> PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".cache"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("rmut")
}

/// `$XDG_DATA_HOME/rmut` (or `~/.local/share/rmut`): what rmut keeps
/// that is not a cache and must survive one being cleared.
pub fn data_base() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local/share"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("rmut")
}

/// Where a folder's cache maildir lives:
/// `$XDG_CACHE_HOME/rmut/imap/<account>/<mailbox>` (percent-encoded,
/// the mailbox as the server spells it, so a cache made before rmut
/// read those names as text is still the one found).
pub fn cache_dir(account: &str, mailbox: &str) -> PathBuf {
    cache_dir_in(&cache_base(), account, mailbox)
}

/// [`cache_dir`] under a given base rather than the environment's.
fn cache_dir_in(base: &Path, account: &str, mailbox: &str) -> PathBuf {
    base.join("imap")
        .join(sanitize(account))
        .join(sanitize(&imap::encode_mailbox(mailbox)))
}

/// Filesystem-safe single path component.
pub(crate) fn sanitize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    if out.chars().all(|c| c == '.') {
        out = format!("%{out}");
    }
    out
}

/// UID encoded in a cache filename (`<uid>.rmut[,S=n][:2,flags]`).
pub fn uid_of(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let base = crate::maildir::base_name(name);
    let base = base.split(",S=").next()?;
    base.strip_suffix(".rmut")?.parse().ok()
}

/// True for cached files that hold only the message headers so far.
pub fn is_partial(path: &Path) -> bool {
    let mut buf = [0u8; PARTIAL_MARKER.len()];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut buf))
        .is_ok_and(|()| buf == PARTIAL_MARKER)
}

/// Log the client in the way the account's `auth` asks for: LOGIN
/// with the password, or SASL AUTHENTICATE with an OAuth token.
fn login(client: &mut Client, account: &Account, secret: &str) -> Result<()> {
    match account.auth_kind() {
        AuthKind::Password => client.login(&account.user, secret),
        kind => {
            let host = account.imap_host.as_deref().unwrap_or_default();
            let initial = kind.initial_response(&account.user, secret, host, account.imap_port);
            client.authenticate(kind.sasl_name(), &crate::smtp::b64(initial.as_bytes()))
        }
    }
}

/// A fresh, logged-in session.
fn connect_client(account: &Account, secret: &str, cutoff: &net::Cutoff) -> Result<Client> {
    let host = account
        .imap_host
        .as_deref()
        .with_context(|| format!("account {} has no imap_host", account.name))?;
    let mut client = Client::connect_with(host, account.imap_port, account.imap_tls, cutoff)?;
    login(&mut client, account, secret)?;
    Ok(client)
}

impl Remote {
    /// Connect, log in, select, and bring the cache maildir up to date.
    pub fn open(
        account: &Account,
        mailbox: &str,
        password: &str,
        progress: Progress,
    ) -> Result<Remote> {
        Remote::open_cut(account, mailbox, password, progress, net::Cutoff::default())
    }

    /// [`Remote::open`] with the connection held by `cutoff`, so
    /// another thread can cut the open itself short (Ctrl+G on a
    /// folder opening in the background). A cut before the socket
    /// is connected misses it: the open goes on, and the caller that
    /// gave up finds nobody to hand it to.
    pub fn open_cut(
        account: &Account,
        mailbox: &str,
        password: &str,
        progress: Progress,
        cutoff: net::Cutoff,
    ) -> Result<Remote> {
        Remote::open_in(account, mailbox, password, progress, cache_base(), cutoff)
    }

    /// [`Remote::open`] with the caches under `cache_base` rather than
    /// where the environment says: tests give each open a directory of
    /// its own instead of setting `XDG_CACHE_HOME` under the others.
    fn open_in(
        account: &Account,
        mailbox: &str,
        password: &str,
        mut progress: Progress,
        cache_base: PathBuf,
        cutoff: net::Cutoff,
    ) -> Result<Remote> {
        if let Some(host) = account.imap_host.as_deref() {
            progress(&format!("connecting to {host}..."));
        }
        let client = connect_client(account, password, &cutoff)?;
        let mut remote = Remote {
            spec: String::new(),
            account: account.clone(),
            mailbox: String::new(),
            cache: PathBuf::new(),
            client,
            secret: password.to_string(),
            uidvalidity: 0,
            last_uid: 0,
            pending_backfill: Vec::new(),
            progress,
            cutoff,
            reselect: false,
            cache_base,
        };
        remote.point_at(mailbox)?;
        Ok(remote)
    }

    /// A handle on this connection's socket, for cutting whatever it
    /// is doing short from another thread.
    pub fn cutoff(&self) -> net::Cutoff {
        self.cutoff.clone()
    }

    /// Point the progress lines somewhere else (the worker thread
    /// writes them where the session can pick them up).
    pub fn set_progress(&mut self, progress: Progress) {
        self.progress = progress;
    }

    /// Reuse this session for another folder of the same account: a
    /// SELECT on the live connection instead of a fresh connect+login
    /// round. On failure the caller falls back to a full open.
    ///
    /// A switch that fails part way (a refused SELECT, a Ctrl+G in
    /// the reconcile) leaves the connection where it was: the old
    /// folder's facts come back, and the next operation selects it
    /// again before it runs, so nothing lands in the wrong folder.
    pub fn switch(&mut self, mailbox: &str) -> Result<()> {
        let before = self.pointed();
        let switched = self.point_at(mailbox);
        if switched.is_err() {
            self.point_back(before);
        }
        switched
    }

    /// [`switch`](Self::switch), then `work` on the new folder over
    /// [`locally`](Self::locally): the session opened over its cache,
    /// on this thread. Work that gives up through its stop, failing
    /// with [`hdrcache::Stopped`](crate::hdrcache::Stopped), undoes
    /// the switch with no word to the server, whose socket the cut has
    /// closed: the remote points back at the folder it came from, to
    /// be SELECTed again on a fresh connection before the next
    /// operation. The outer error is the switch's or the stop; the
    /// inner one the work's own, after a switch that stands.
    pub fn switch_then<T>(
        &mut self,
        mailbox: &str,
        work: impl FnOnce(&Path, &mut dyn FnMut(&str), &dyn Fn() -> bool) -> Result<T>,
    ) -> Result<Result<T>> {
        let before = self.pointed();
        self.switch(mailbox)?;
        match self.locally(work) {
            Err(err) if err.is::<crate::hdrcache::Stopped>() => {
                // The cut was this stop's: the next job reconnects
                // rather than reading as aborted.
                let _ = self.cutoff.was_cut();
                self.point_back(before);
                Err(err)
            }
            other => Ok(other),
        }
    }

    /// Long work on this connection's thread that touches no socket,
    /// such as reading a big folder's headers off the disk: `work`
    /// hears the folder's cache, the progress line to report on, and
    /// a stop that turns true once the connection is cut (Ctrl+G, or
    /// the connection's owner going away), which a socket alone would
    /// never tell it.
    pub fn locally<T>(
        &mut self,
        work: impl FnOnce(&Path, &mut dyn FnMut(&str), &dyn Fn() -> bool) -> T,
    ) -> T {
        let cutoff = &self.cutoff;
        work(&self.cache, &mut *self.progress, &|| cutoff.is_cut())
    }

    /// Where the remote points, kept so a switch can be undone.
    fn pointed(&self) -> Pointed {
        Pointed {
            spec: self.spec.clone(),
            mailbox: self.mailbox.clone(),
            cache: self.cache.clone(),
            uidvalidity: self.uidvalidity,
            last_uid: self.last_uid,
            pending_backfill: self.pending_backfill.clone(),
        }
    }

    /// Back to where [`pointed`](Self::pointed) found the remote. The
    /// server may have the other folder selected, so the next
    /// operation SELECTs this one first.
    fn point_back(&mut self, before: Pointed) {
        Pointed {
            spec: self.spec,
            mailbox: self.mailbox,
            cache: self.cache,
            uidvalidity: self.uidvalidity,
            last_uid: self.last_uid,
            pending_backfill: self.pending_backfill,
        } = before;
        self.reselect = true;
    }

    /// Point the session at `mailbox`: SELECT, cache setup with the
    /// UIDVALIDITY check, and the initial reconcile.
    fn point_at(&mut self, mailbox: &str) -> Result<()> {
        let mailbox = clean_mailbox(mailbox);
        (self.progress)(&format!("opening {mailbox}..."));
        let select = self.client.select(&mailbox)?;
        (self.progress)(&format!("{mailbox}: {} messages", select.exists));
        let cache = cache_dir_in(&self.cache_base, &self.account.name, &mailbox);
        maildir::create(&cache)?;
        let uv_file = cache.join(".uidvalidity");
        let cached_uv: u32 = fs::read_to_string(&uv_file)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        if cached_uv != select.uidvalidity {
            // UIDs are meaningless across a validity change: start over.
            for file in maildir::scan(&cache)? {
                let _ = fs::remove_file(&file.path);
            }
            maildir::write_whole(&uv_file, format!("{}\n", select.uidvalidity).as_bytes())?;
        }
        self.spec = format!("imap:{}/{mailbox}", self.account.name);
        self.mailbox = mailbox;
        self.cache = cache;
        self.uidvalidity = select.uidvalidity;
        self.last_uid = 0;
        self.refresh()?;
        Ok(())
    }

    /// One transparent reconnect after a dropped connection: fresh
    /// session, same mailbox. A changed UIDVALIDITY means the cache is
    /// stale, and that needs a real reopen, not a silent retry.
    fn reconnect(&mut self) -> Result<()> {
        let mut client = connect_client(&self.account, &self.secret, &self.cutoff)?;
        let select = client.select(&self.mailbox)?;
        ensure!(
            select.uidvalidity == self.uidvalidity,
            "UIDVALIDITY changed; reopen the mailbox"
        );
        self.client = client;
        Ok(())
    }

    /// Run an IMAP operation, reconnecting and retrying once when the
    /// connection died under us (laptop sleep, server timeout). Only
    /// for operations that can run twice to the same effect: a read, a
    /// flag store, an expunge. One that cannot goes through
    /// [`Remote::once`].
    fn retry<T>(
        &mut self,
        mut op: impl FnMut(&mut Client, &Path, &mut Progress) -> Result<T>,
    ) -> Result<T> {
        // A failed switch may have left another folder selected.
        if mem::take(&mut self.reselect)
            && self.client.select(&self.mailbox).is_err()
            && let Err(err) = self.reconnect()
        {
            self.reselect = true;
            return Err(err.context("back to the folder after a failed switch"));
        }
        match op(&mut self.client, &self.cache, &mut self.progress) {
            // A cut connection is somebody asking for this to stop,
            // so it is not retried; the next job reconnects.
            Err(err) if self.cutoff.was_cut() => Err(err.context("aborted")),
            Err(err) if net::is_connection_error(&err) => {
                self.reconnect()
                    .with_context(|| format!("reconnect after: {err:#}"))?;
                op(&mut self.client, &self.cache, &mut self.progress)
            }
            other => other,
        }
    }

    /// Run an operation that must not run twice (APPEND, COPY, CREATE,
    /// DELETE, RENAME): the connection is proved alive by a NOOP first,
    /// which the retry may reconnect for (a socket gone stale while the
    /// laptop slept), and then the operation runs once. If the
    /// connection dies under it, the server may have done it already,
    /// so that is the error rather than a second try.
    fn once<T>(&mut self, op: impl FnOnce(&mut Client) -> Result<T>) -> Result<T> {
        self.retry(|client, _, _| client.noop_changes().map(|_| ()))?;
        match op(&mut self.client) {
            Err(err) if self.cutoff.was_cut() => Err(err.context("aborted")),
            other => other,
        }
    }

    /// Reconcile the cache with the server: pull flag changes, drop
    /// expunged messages, download headers of new ones. Returns how
    /// many new messages arrived.
    pub fn refresh(&mut self) -> Result<usize> {
        let (arrived, max_uid, leftover) = self.retry(|client, cache, progress| {
            Self::reconcile(client, cache, progress, OPEN_WINDOW)
        })?;
        self.last_uid = max_uid;
        self.pending_backfill = leftover;
        Ok(arrived)
    }

    /// The headers `refresh` left to the background backfill (a huge
    /// folder's tail), fetched now: for a caller that needs the whole
    /// folder before it carries on, and has to hear when it cannot.
    pub fn fetch_headers(&mut self, uids: &[u32]) -> Result<()> {
        let total = uids.len();
        for (n, chunk) in uids.chunks(100).enumerate() {
            let set = uid_set(chunk);
            self.retry(|client, cache, progress| {
                progress(&format!("fetching message headers... {}/{total}", n * 100));
                for fetched in client.uid_fetch_headers(&set)? {
                    write_partial(cache, &fetched)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Server-side `~b`: UIDs of messages whose body contains `term`.
    pub fn search_body(&mut self, term: &str) -> Result<Vec<u32>> {
        self.retry(|client, _, progress| {
            progress("searching on the server...");
            client.uid_search_body(term)
        })
    }

    fn reconcile(
        client: &mut Client,
        cache: &Path,
        progress: &mut Progress,
        window: usize,
    ) -> Result<(usize, u32, Vec<u32>)> {
        let mut by_uid: HashMap<u32, MailFile> = HashMap::new();
        for file in maildir::scan(cache)? {
            if let Some(uid) = uid_of(&file.path) {
                by_uid.insert(uid, file);
            }
        }
        progress("fetching message flags...");
        let metas = client.uid_fetch_flags("1:*")?;
        let mut new_uids: Vec<u32> = Vec::new();
        let mut on_server: HashSet<u32> = HashSet::new();
        for meta in &metas {
            on_server.insert(meta.uid);
            match by_uid.get(&meta.uid) {
                Some(file) if file.flags != meta.flags => {
                    // Server-side change wins in the cache; unsynced
                    // local edits to this message are dropped on rescan.
                    let mut updated = file.clone();
                    updated.flags = meta.flags;
                    let _ = maildir::store_flags(&updated);
                }
                Some(_) => {}
                None => new_uids.push(meta.uid),
            }
        }
        for (uid, file) in &by_uid {
            if !on_server.contains(uid) {
                let _ = fs::remove_file(&file.path);
            }
        }
        // Huge folders: fetch the newest `window` now, leave the tail
        // for the background backfill.
        let leftover = if new_uids.len() > window {
            new_uids.sort_unstable_by(|a, b| b.cmp(a));
            new_uids.split_off(window)
        } else {
            Vec::new()
        };
        let total = new_uids.len();
        let mut done = 0usize;
        for chunk in new_uids.chunks(100) {
            progress(&format!("fetching message headers... {done}/{total}"));
            let set = uid_set(chunk);
            for fetched in client.uid_fetch_headers(&set)? {
                write_partial(cache, &fetched)?;
            }
            done += chunk.len();
        }
        if total > 0 {
            progress(&format!("fetched {total} message header(s)"));
        }
        let max_uid = metas.iter().map(|m| m.uid).max().unwrap_or(0);
        Ok((new_uids.len(), max_uid, leftover))
    }

    /// Mirror only arrivals: everything above the last mirrored UID.
    fn fetch_new(&mut self) -> Result<usize> {
        let last = self.last_uid;
        let Some(above) = uids_above(last) else {
            return Ok(0);
        };
        let (arrived, max_uid) = self.retry(|client, cache, _| {
            let mut arrived = 0usize;
            let mut max_uid = last;
            for fetched in client.uid_fetch_headers(&above)? {
                // "N:*" always returns at least the last message,
                // even when nothing is newer.
                if fetched.uid > last {
                    write_partial(cache, &fetched)?;
                    arrived += 1;
                    max_uid = max_uid.max(fetched.uid);
                }
            }
            Ok((arrived, max_uid))
        })?;
        self.last_uid = max_uid;
        Ok(arrived)
    }

    /// Replace a header-only cache file with the full message.
    pub fn fetch_body(&mut self, path: &Path) -> Result<()> {
        let uid = uid_of(path).context("not a cached IMAP message")?;
        let body = self.retry(|client, _, progress| {
            progress("fetching message...");
            client.uid_fetch_full(uid)
        })?;
        maildir::write_whole(path, &body)
    }

    /// [`fetch_body`](Self::fetch_body) for many messages, a chunk
    /// per round trip: one at a time, a few thousand cost minutes in
    /// latency alone.
    pub fn fetch_bodies(&mut self, paths: &[PathBuf]) -> Result<()> {
        let total = paths.len();
        for (n, chunk) in paths.chunks(50).enumerate() {
            let mut by_uid: HashMap<u32, &PathBuf> = HashMap::new();
            for path in chunk {
                let uid = uid_of(path).context("not a cached IMAP message")?;
                by_uid.insert(uid, path);
            }
            let mut uids: Vec<u32> = by_uid.keys().copied().collect();
            uids.sort_unstable();
            let set = uid_set(&uids);
            let fetched = self.retry(|client, _, progress| {
                if total > 1 {
                    progress(&format!("fetching messages... {}/{total}", n * 50));
                } else {
                    progress("fetching message...");
                }
                client.uid_fetch_fulls(&set)
            })?;
            for f in fetched {
                if let (Some(path), Some(body)) = (by_uid.remove(&f.uid), f.body) {
                    maildir::write_whole(path, &body)?;
                }
            }
            if let Some(uid) = by_uid.keys().min() {
                bail!("server returned no body for UID {uid}");
            }
        }
        Ok(())
    }

    /// Push a local flag change (from `$` sync) to the server.
    pub fn push_flags(&mut self, path: &Path, flags: Flags) -> Result<()> {
        let uid = uid_of(path).context("not a cached IMAP message")?;
        self.retry(|client, _, _| client.uid_store_flags(uid, flags))
    }

    /// File the cached messages into another folder of this account
    /// (the $trash step before a purge): UID MOVE where the server
    /// has MOVE, which takes them out of this folder at once, and UID
    /// COPY where it has not, as mutt does (imap_copy_messages).
    /// True when it moved them: the purge that follows leaves them
    /// be, and deletes only after a copy. Nothing to file sends
    /// nothing (an empty UID set is no command at all).
    pub fn move_to_folder(&mut self, paths: &[PathBuf], mailbox: &str) -> Result<bool> {
        if paths.is_empty() {
            return Ok(false);
        }
        let uids = uids_of(paths)?;
        let folder = clean_mailbox(mailbox);
        let set = uid_set(&uids);
        self.once(|client| match client.capabilities()?.moves {
            true => client.uid_move(&set, &folder).map(|()| true),
            false => client.uid_copy(&set, &folder).map(|()| false),
        })
    }

    /// Mark the given cached messages \Deleted and expunge them: only
    /// them where the server has UIDPLUS, and otherwise with the plain
    /// EXPUNGE that also takes whatever else is marked \Deleted (mutt
    /// sends nothing else, imap_sync_mailbox).
    pub fn delete(&mut self, paths: &[PathBuf]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let uids = uids_of(paths)?;
        let set = uid_set(&uids);
        self.retry(|client, _, _| {
            let uidplus = client.capabilities()?.uidplus;
            client.uid_delete(&set)?;
            match uidplus {
                true => client.uid_expunge(&set),
                false => client.expunge(),
            }
        })
    }

    /// mutt's folder management, each a single command; the folder
    /// name is taken as given (an `imap:account/folder` spec has had
    /// its account stripped by the caller). RENAME's and DELETE's
    /// effects are the server's business.
    pub fn create_folder(&mut self, name: &str) -> Result<()> {
        let name = clean_mailbox(name);
        self.once(move |client| client.create_mailbox(&name))
    }

    pub fn delete_folder(&mut self, name: &str) -> Result<()> {
        let name = clean_mailbox(name);
        self.once(move |client| client.delete_mailbox(&name))
    }

    pub fn rename_folder(&mut self, from: &str, to: &str) -> Result<()> {
        let from = clean_mailbox(from);
        let to = clean_mailbox(to);
        self.once(move |client| client.rename_mailbox(&from, &to))
    }

    pub fn subscribe_folder(&mut self, name: &str, on: bool) -> Result<()> {
        let name = clean_mailbox(name);
        self.retry(move |client, _, _| client.subscribe_mailbox(&name, on))
    }

    /// The names of the subscribed folders (LSUB), for the browser's
    /// subscribed-only view.
    pub fn subscribed(&mut self) -> Result<Vec<String>> {
        self.retry(|client, _, _| Ok(client.lsub()?.into_iter().map(|f| f.name).collect()))
    }

    /// Selectable folders with their UNSEEN counts, for the folder
    /// browser. The open folder's count comes from the local cache
    /// (STATUS must not target the selected mailbox); a failing STATUS
    /// just shows as 0.
    pub fn folders(&mut self) -> Result<Vec<(String, usize)>> {
        let open = self.mailbox.clone();
        self.retry(move |client, cache, _| {
            let names: Vec<String> = client
                .list()?
                .into_iter()
                .filter(|f| !f.no_select)
                .map(|f| f.name)
                .collect();
            let mut out = Vec::with_capacity(names.len());
            for name in names {
                let unseen = if name == open {
                    maildir::new_count(cache)
                } else {
                    client.status_unseen(&name).unwrap_or(0) as usize
                };
                out.push((name, unseen));
            }
            Ok(out)
        })
    }

    /// Unseen count of one folder of this account, for the sidebar:
    /// the open folder from its cache, others via STATUS (0 on error).
    pub fn unseen(&mut self, mailbox: &str) -> usize {
        let folder = clean_mailbox(mailbox);
        if folder == self.mailbox {
            maildir::new_count(&self.cache)
        } else {
            self.retry(|client, _, _| client.status_unseen(&folder))
                .unwrap_or(0) as usize
        }
    }

    /// APPEND a message into another folder of this account (`s` save).
    pub fn append_to(&mut self, mailbox: &str, flags: Flags, body: &[u8]) -> Result<String> {
        let folder = clean_mailbox(mailbox);
        self.once(|client| client.append(&folder, flags, body))?;
        Ok(folder)
    }

    /// Fcc: file the sent message into the account's Sent folder.
    /// Returns the folder name for the status line.
    pub fn append_sent(&mut self, body: &[u8]) -> Result<String> {
        let folder = clean_mailbox(&self.account.sent_folder);
        let flags = Flags {
            seen: true,
            ..Default::default()
        };
        self.once(|client| client.append(&folder, flags, body))?;
        Ok(folder)
    }

    /// Poll the server. Arrivals alone are fetched incrementally from
    /// the last known UID; anything else triggers a full reconcile.
    pub fn check_new(&mut self) -> Result<usize> {
        match self.retry(|client, _, _| client.noop_changes())? {
            // A silent NOOP is no proof of nothing: the EXISTS for an
            // arrival may have ridden along an earlier command's
            // response (an Fcc APPEND, a STORE) and been discarded.
            // Probe the UID horizon with a cheap flags fetch instead.
            Changes::None => {
                let last = self.last_uid;
                let Some(above) = uids_above(last) else {
                    return Ok(0);
                };
                let max = self.retry(|client, _, _| {
                    Ok(client
                        .uid_fetch_flags(&above)?
                        .iter()
                        .map(|m| m.uid)
                        .max()
                        .unwrap_or(0))
                })?;
                if max > last { self.fetch_new() } else { Ok(0) }
            }
            Changes::NewOnly => self.fetch_new(),
            Changes::Full => self.refresh(),
        }
    }
}

/// A UID set as IMAP writes one, the UIDs comma-separated.
fn uid_set(uids: &[u32]) -> String {
    uids.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The UIDs of cached messages, from their file names; every one of
/// them, or an error.
fn uids_of(paths: &[PathBuf]) -> Result<Vec<u32>> {
    paths
        .iter()
        .map(|p| uid_of(p).context("unrecognized cache filename"))
        .collect()
}

/// The UID set of everything newer than `last`; none past the last
/// UID there can be (RFC 3501 allows 4294967295 itself).
fn uids_above(last: u32) -> Option<String> {
    last.checked_add(1).map(|next| format!("{next}:*"))
}

/// Header-only cache file for a message we haven't viewed yet.
fn write_partial(cache: &Path, fetched: &Fetched) -> Result<()> {
    let header = fetched.body.as_deref().unwrap_or_default();
    let mut content = Vec::with_capacity(PARTIAL_MARKER.len() + header.len());
    content.extend_from_slice(PARTIAL_MARKER);
    content.extend_from_slice(header);
    let sub = if fetched.flags.seen { "cur" } else { "new" };
    let name = format!(
        "{}.rmut,S={}{}",
        fetched.uid,
        fetched.size,
        fetched.flags.to_info()
    );
    // Whole or not at all: a cut partial would be read as the message.
    maildir::write_whole(&cache.join(sub).join(name), &content)
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.client.logout();
    }
}

/// Handle to a background IDLE watcher. Dropping it sets the stop
/// flag; the thread notices within the socket's read timeout
/// ([`net::io_timeout`], 30 s unless configured) and logs out.
pub struct IdleWatch {
    changed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl IdleWatch {
    /// True once since the server last announced changes.
    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

impl Drop for IdleWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Background header mirror for the tail of a huge folder: a
/// dedicated session fetches `uids` into the cache chunk by chunk;
/// the caller's poll rescan picks the files up as they land. Dropped
/// (mailbox switch, quit) it stops at the next chunk boundary;
/// best-effort; anything missed comes in with the next reconcile.
pub struct Backfill {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

impl Backfill {
    pub fn done(&self) -> bool {
        self.done.load(Ordering::Relaxed)
    }
}

impl Drop for Backfill {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn backfill(
    account: &Account,
    mailbox: &str,
    password: &str,
    cache: PathBuf,
    uids: Vec<u32>,
) -> Backfill {
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let (account, mailbox, password) = (account.clone(), mailbox.to_string(), password.to_string());
    let (thread_stop, thread_done) = (Arc::clone(&stop), Arc::clone(&done));
    std::thread::spawn(move || {
        let run = || -> Result<()> {
            let mut client = connect_client(&account, &password, &net::Cutoff::default())?;
            client.select(&mailbox)?;
            for chunk in uids.chunks(100) {
                if thread_stop.load(Ordering::Relaxed) {
                    break;
                }
                let set = uid_set(chunk);
                for fetched in client.uid_fetch_headers(&set)? {
                    write_partial(&cache, &fetched)?;
                }
            }
            client.logout();
            Ok(())
        };
        let _ = run();
        thread_done.store(true, Ordering::Relaxed);
    });
    Backfill { stop, done }
}

/// Watch `mailbox` with IDLE on a dedicated connection, setting the
/// handle's flag whenever the server announces changes. Best-effort:
/// when the server lacks IDLE (or anything fails) the thread just
/// ends and the caller's NOOP polling carries on as before.
pub fn idle_watch(account: &Account, mailbox: &str, password: &str) -> IdleWatch {
    let changed = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let (account, mailbox, password) = (account.clone(), mailbox.to_string(), password.to_string());
    let (thread_changed, thread_stop) = (Arc::clone(&changed), Arc::clone(&stop));
    std::thread::spawn(move || {
        // Respawn dropped sessions (laptop sleep, server timeout) with
        // a pause between attempts; only "no IDLE support" gives up.
        while !thread_stop.load(Ordering::Relaxed) {
            if !idle_session(&account, &mailbox, &password, &thread_stop, &thread_changed) {
                return;
            }
            for _ in 0..60 {
                if thread_stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    });
    IdleWatch { changed, stop }
}

/// One IDLE session, ending when the connection dies or `stop` is
/// set. True = worth reconnecting later; false = give up for good.
fn idle_session(
    account: &Account,
    mailbox: &str,
    secret: &str,
    stop: &AtomicBool,
    changed: &AtomicBool,
) -> bool {
    let Ok(mut client) = connect_client(account, secret, &net::Cutoff::default()) else {
        return true; // maybe offline right now
    };
    match client.capabilities() {
        Ok(caps) if caps.idle => {}
        Ok(_) => return false,
        Err(_) => return true,
    }
    if client.select(mailbox).is_err() {
        return true;
    }
    while !stop.load(Ordering::Relaxed) {
        match client.idle(stop) {
            Ok(true) => changed.store(true, Ordering::Relaxed),
            Ok(false) => {}
            Err(_) => return true,
        }
    }
    client.logout();
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_newer_than_the_last_uid_there_can_be() {
        assert_eq!(uids_above(41).as_deref(), Some("42:*"));
        assert_eq!(uids_above(u32::MAX), None);
    }
    use crate::testserver::{self, Expect};

    #[test]
    fn clean_mailbox_fixes_separator_trouble() {
        assert_eq!(clean_mailbox("INBOX"), "INBOX");
        assert_eq!(clean_mailbox("Work/Reports"), "Work/Reports");
        assert_eq!(clean_mailbox("Work//Reports"), "Work/Reports");
        assert_eq!(clean_mailbox("/INBOX/"), "INBOX");
        assert_eq!(clean_mailbox("INBOX/"), "INBOX");
        assert_eq!(clean_mailbox("//"), "INBOX");
        assert_eq!(clean_mailbox(""), "INBOX");
        // Stale mutt-style URLs name the mailbox in their path.
        assert_eq!(
            clean_mailbox("imap://jane@mail.example.com:/INBOX"),
            "INBOX"
        );
        assert_eq!(clean_mailbox("imaps://host/Work/Reports/"), "Work/Reports");
        assert_eq!(clean_mailbox("imaps://host"), "INBOX");
        // A name in the server's spelling reads as text; text that
        // only looks like it stays.
        assert_eq!(clean_mailbox("Odeslan&AOE- po&AWE-ta"), "Odeslaná pošta");
        assert_eq!(clean_mailbox("Q&A-list"), "Q&A-list");
        assert_eq!(clean_mailbox("R&D"), "R&D");
        assert_eq!(canonical_spec("imap:work/Ko&AWE-"), "imap:work/Koš");
        assert_eq!(canonical_spec("imap:work/R&D"), "imap:work/R&D");
        assert_eq!(canonical_spec("imap:work"), "imap:work");
        assert_eq!(canonical_spec("~/Mail/R&D"), "~/Mail/R&D");
    }

    fn account(port: u16) -> Account {
        Account {
            name: "test".into(),
            user: "jane".into(),
            password_command: None,
            password: None,
            imap_host: Some("127.0.0.1".into()),
            imap_port: port,
            imap_tls: false,
            smtp_host: None,
            smtp_port: 587,
            smtp_tls: true,
            auth: None,
            token_command: None,
            sent_folder: "Sent".into(),
            identity: None,
        }
    }

    fn fetch_reply(uid: u32, flags: &str, header: &str) -> String {
        format!(
            "* {uid} FETCH (UID {uid} FLAGS ({flags}) RFC822.SIZE {} BODY[HEADER] {{{}}}\r\n{})\r\n",
            header.len() + 100,
            header.len(),
            header
        )
    }

    fn open_script() -> Vec<Expect> {
        vec![
            Expect::new("LOGIN", String::new()),
            Expect::new(
                "SELECT \"INBOX\"",
                "* 2 EXISTS\r\n* OK [UIDVALIDITY 42] ok\r\n".into(),
            ),
            Expect::new(
                "UID FETCH 1:* (UID FLAGS)",
                "* 1 FETCH (UID 10 FLAGS (\\Seen))\r\n* 2 FETCH (UID 11 FLAGS ())\r\n".into(),
            ),
            Expect::new(
                "UID FETCH 10,11 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
                fetch_reply(10, "\\Seen", "Subject: first\r\n\r\n")
                    + &fetch_reply(11, "", "Subject: second\r\n\r\n"),
            ),
        ]
    }

    /// A fresh cache base per test, handed to the opens inside `f`
    /// rather than set in the environment (which the other tests read,
    /// on other threads).
    fn in_cache<T>(f: impl FnOnce(&Path) -> T) -> (T, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let out = f(tmp.path());
        (out, tmp)
    }

    /// [`Remote::open`] with its caches under `base`.
    fn open(
        base: &Path,
        account: &Account,
        mailbox: &str,
        password: &str,
        progress: Progress,
    ) -> Result<Remote> {
        Remote::open_in(
            account,
            mailbox,
            password,
            progress,
            base.to_path_buf(),
            net::Cutoff::default(),
        )
    }

    #[test]
    fn spec_parsing() {
        assert_eq!(parse_spec("imap:work"), Some(("work", "INBOX")));
        assert_eq!(
            parse_spec("imap:work/Archive/2026"),
            Some(("work", "Archive/2026"))
        );
        assert_eq!(parse_spec("imap:"), None);
        assert_eq!(parse_spec("imap:work/"), None);
        assert_eq!(parse_spec("~/Maildir"), None);
    }

    #[test]
    fn spec_display() {
        assert_eq!(display_spec("imap:mutt/INBOX", false), "INBOX");
        assert_eq!(
            display_spec("imap:mutt/Archive/2026", false),
            "Archive/2026"
        );
        assert_eq!(display_spec("imap:mutt", false), "INBOX");
        assert_eq!(display_spec("imap:work/INBOX", true), "work/INBOX");
        assert_eq!(display_spec("imap:work", true), "work");
        assert_eq!(display_spec("~/Mail/a", false), "~/Mail/a");
        assert_eq!(display_spec("..", true), "..");
    }

    #[test]
    fn sanitize_is_fs_safe() {
        assert_eq!(sanitize("INBOX"), "INBOX");
        assert_eq!(sanitize("Archive/2026"), "Archive%2F2026");
        assert_eq!(sanitize(".."), "%..");
        assert_eq!(sanitize("a b"), "a%20b");
    }

    #[test]
    fn uid_from_cache_names() {
        assert_eq!(uid_of(Path::new("/c/cur/15.rmut,S=200:2,S")), Some(15));
        assert_eq!(uid_of(Path::new("/c/new/7.rmut,S=1")), Some(7));
        assert_eq!(uid_of(Path::new("/c/cur/1234.host:2,S")), None);
    }

    #[test]
    fn open_mirrors_headers_into_cache() {
        let (port, handle) = testserver::imap(open_script());
        let ((), _tmp) = in_cache(|base| {
            let remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let files = maildir::scan(&remote.cache).unwrap();
            assert_eq!(files.len(), 2);
            let seen = files.iter().find(|f| uid_of(&f.path) == Some(10)).unwrap();
            assert!(seen.flags.seen && !seen.is_new);
            assert_eq!(seen.size, "Subject: first\r\n\r\n".len() as u64 + 100);
            let unseen = files.iter().find(|f| uid_of(&f.path) == Some(11)).unwrap();
            assert!(unseen.is_new && !unseen.flags.seen);
            assert!(is_partial(&seen.path) && is_partial(&unseen.path));
            // The partial file still parses as a message.
            let env = crate::message::envelope(seen.clone()).unwrap();
            assert_eq!(env.subject, "first");
        });
        handle.join().unwrap();
    }

    #[test]
    fn switch_selects_on_the_same_connection() {
        // One scripted connection: a second connect+login would hang
        // the test server, so passing proves the session is reused.
        let mut script = open_script();
        script.push(Expect::new(
            "SELECT \"Archive\"",
            "* 1 EXISTS\r\n* OK [UIDVALIDITY 7] ok\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 1:* (UID FLAGS)",
            "* 1 FETCH (UID 3 FLAGS (\\Seen))\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 3 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(3, "\\Seen", "Subject: archived\r\n\r\n"),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            remote.switch("Archive").unwrap();
            assert_eq!(remote.spec, "imap:test/Archive");
            assert_eq!(remote.uidvalidity, 7);
            let files = maildir::scan(&remote.cache).unwrap();
            assert_eq!(files.len(), 1);
            assert_eq!(uid_of(&files[0].path), Some(3));
        });
        handle.join().unwrap();
    }

    /// Ctrl+G while the session opens over the new folder's cache: no
    /// socket is being read, so the work hears it through its stop,
    /// and the switch is undone with no word to the server. The next
    /// operation is the old folder's, on a fresh connection, and not
    /// mistaken for the abort.
    #[test]
    fn a_switch_whose_open_is_given_up_on_goes_back() {
        let mut script = open_script();
        script.push(Expect::new(
            "SELECT \"Archive\"",
            "* 1 EXISTS\r\n* OK [UIDVALIDITY 7] ok\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 1:* (UID FLAGS)",
            "* 1 FETCH (UID 3 FLAGS (\\Seen))\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 3 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(3, "\\Seen", "Subject: archived\r\n\r\n"),
        ));
        // The cut closed the socket: a fresh connection, back on INBOX.
        script.push(Expect::new("LOGIN", String::new()));
        script.push(Expect::new(
            "SELECT \"INBOX\"",
            "* 2 EXISTS\r\n* OK [UIDVALIDITY 42] ok\r\n".into(),
        ));
        script.push(Expect::new(
            "UID SEARCH BODY \"invoice\"",
            "* SEARCH 10\r\n".into(),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let inbox = remote.cache.clone();
            let cutoff = remote.cutoff.clone();
            let stopped = remote.switch_then("Archive", |cache, _, stop| {
                assert_ne!(cache, inbox, "the work reads the new folder");
                assert!(!stop());
                cutoff.cut();
                assert!(stop(), "the stop hears the cut");
                Err::<(), _>(crate::hdrcache::Stopped.into())
            });
            let err = stopped.expect_err("the stop is the switch's error");
            assert!(err.is::<crate::hdrcache::Stopped>(), "{err:#}");
            assert_eq!(remote.spec, "imap:test/INBOX");
            assert_eq!(remote.cache, inbox);
            assert_eq!(remote.uidvalidity, 42);
            assert_eq!(remote.search_body("invoice").unwrap(), vec![10]);
        });
        handle.join().unwrap();
    }

    #[test]
    fn refresh_applies_server_changes() {
        let mut script = open_script();
        script.push(Expect::new(
            "UID FETCH 1:* (UID FLAGS)",
            // 10 gone, 11 now seen+flagged, 12 is new.
            "* 1 FETCH (UID 11 FLAGS (\\Seen \\Flagged))\r\n* 2 FETCH (UID 12 FLAGS ())\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 12 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(12, "", "Subject: third\r\n\r\n"),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let arrived = remote.refresh().unwrap();
            assert_eq!(arrived, 1);
            let files = maildir::scan(&remote.cache).unwrap();
            let uids: Vec<_> = files.iter().filter_map(|f| uid_of(&f.path)).collect();
            assert!(!uids.contains(&10), "expunged message still cached");
            assert!(uids.contains(&12), "new message not cached");
            let updated = files.iter().find(|f| uid_of(&f.path) == Some(11)).unwrap();
            assert!(updated.flags.seen && updated.flags.flagged);
            assert!(!updated.is_new, "flag update should move it to cur/");
        });
        handle.join().unwrap();
    }

    #[test]
    fn fetch_body_completes_a_partial_file() {
        let full = "Subject: first\r\n\r\nthe actual body\r\n";
        let mut script = open_script();
        script.push(Expect::new(
            "UID FETCH 10 (UID BODY.PEEK[])",
            format!(
                "* 1 FETCH (UID 10 BODY[] {{{}}}\r\n{})\r\n",
                full.len(),
                full
            ),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let files = maildir::scan(&remote.cache).unwrap();
            let file = files.iter().find(|f| uid_of(&f.path) == Some(10)).unwrap();
            remote.fetch_body(&file.path).unwrap();
            assert!(!is_partial(&file.path));
            assert_eq!(fs::read_to_string(&file.path).unwrap(), full);
        });
        handle.join().unwrap();
    }

    #[test]
    fn fetch_bodies_completes_many_in_one_round_trip() {
        let (one, two) = (
            "Subject: first\r\n\r\nbody one\r\n",
            "Subject: second\r\n\r\nbody two\r\n",
        );
        let mut script = open_script();
        script.push(Expect::new(
            "UID FETCH 10,11 (UID BODY.PEEK[])",
            format!(
                "* 2 FETCH (UID 11 BODY[] {{{}}}\r\n{})\r\n* 1 FETCH (UID 10 BODY[] {{{}}}\r\n{})\r\n",
                two.len(),
                two,
                one.len(),
                one
            ),
        ));
        // A server that leaves one out is an error, not a quiet gap.
        script.push(Expect::new(
            "UID FETCH 10,11 (UID BODY.PEEK[])",
            format!("* 1 FETCH (UID 10 BODY[] {{{}}}\r\n{})\r\n", one.len(), one),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let mut paths: Vec<PathBuf> = maildir::scan(&remote.cache)
                .unwrap()
                .into_iter()
                .map(|f| f.path)
                .collect();
            paths.sort_by_key(|p| uid_of(p));
            remote.fetch_bodies(&paths).unwrap();
            assert_eq!(fs::read_to_string(&paths[0]).unwrap(), one);
            assert_eq!(fs::read_to_string(&paths[1]).unwrap(), two);
            let err = remote.fetch_bodies(&paths).unwrap_err().to_string();
            assert!(err.contains("no body for UID 11"), "{err}");
        });
        handle.join().unwrap();
    }

    #[test]
    fn push_and_delete_send_uid_commands() {
        let mut script = open_script();
        script.push(Expect::new(
            "UID STORE 11 FLAGS.SILENT (\\Seen \\Flagged)",
            String::new(),
        ));
        // No UIDPLUS: the purge is mutt's plain EXPUNGE (imap.c,
        // imap_sync_mailbox), the only one RFC 3501 has.
        script.push(Expect::new(
            "CAPABILITY",
            "* CAPABILITY IMAP4rev1\r\n".into(),
        ));
        script.push(Expect::new(
            "UID STORE 10 +FLAGS.SILENT (\\Deleted)",
            String::new(),
        ));
        script.push(Expect::exact("EXPUNGE", String::new()));
        // An APPEND is not retried, so the connection is proved first.
        script.push(Expect::new("NOOP", String::new()));
        script.push(Expect::new("APPEND \"Sent\" (\\Seen)", String::new()));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let flags = Flags {
                seen: true,
                flagged: true,
                ..Default::default()
            };
            remote
                .push_flags(Path::new("/c/cur/11.rmut,S=1:2,"), flags)
                .unwrap();
            remote
                .delete(&[PathBuf::from("/c/cur/10.rmut,S=1:2,ST")])
                .unwrap();
            assert_eq!(
                remote.append_sent(b"From: a@b\r\n\r\nx\r\n").unwrap(),
                "Sent"
            );
        });
        handle.join().unwrap();
    }

    /// Under UIDPLUS a purge expunges the messages it deleted and no
    /// others: a plain EXPUNGE would take every \\Deleted message in
    /// the folder, those another client marked too. Asked once a
    /// connection, so the second purge goes straight to work.
    #[test]
    fn a_purge_under_uidplus_expunges_only_its_own() {
        let mut script = open_script();
        script.push(Expect::new(
            "CAPABILITY",
            "* CAPABILITY IMAP4rev1 UIDPLUS\r\n".into(),
        ));
        script.push(Expect::new(
            "UID STORE 10 +FLAGS.SILENT (\\Deleted)",
            String::new(),
        ));
        script.push(Expect::exact("UID EXPUNGE 10", "* 1 EXPUNGE\r\n".into()));
        script.push(Expect::new(
            "UID STORE 11 +FLAGS.SILENT (\\Deleted)",
            String::new(),
        ));
        script.push(Expect::exact("UID EXPUNGE 11", "* 1 EXPUNGE\r\n".into()));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            remote
                .delete(&[PathBuf::from("/c/cur/10.rmut,S=1:2,ST")])
                .unwrap();
            remote
                .delete(&[PathBuf::from("/c/cur/11.rmut,S=1:2,T")])
                .unwrap();
        });
        handle.join().unwrap();
    }

    /// $trash before a purge: one UID MOVE where the server has MOVE
    /// (RFC 6851), UID COPY where it has not (mutt's only way,
    /// imap_copy_messages); the purge that follows deletes the source
    /// either way. Neither is retried, so a NOOP proves the
    /// connection first.
    #[test]
    fn the_trash_is_a_move_where_the_server_has_one() {
        for (caps, filing, moves) in [
            (
                "* CAPABILITY IMAP4rev1 UIDPLUS MOVE\r\n",
                "UID MOVE 10,11 \"Trash\"",
                true,
            ),
            (
                "* CAPABILITY IMAP4rev1 UIDPLUS\r\n",
                "UID COPY 10,11 \"Trash\"",
                false,
            ),
        ] {
            let mut script = open_script();
            script.push(Expect::new("NOOP", String::new()));
            script.push(Expect::new("CAPABILITY", caps.into()));
            script.push(Expect::exact(filing, String::new()));
            let (port, handle) = testserver::imap(script);
            let ((), _tmp) = in_cache(|base| {
                let mut remote =
                    open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
                let moved = remote
                    .move_to_folder(
                        &[
                            PathBuf::from("/c/cur/10.rmut,S=1:2,ST"),
                            PathBuf::from("/c/cur/11.rmut,S=1:2,T"),
                        ],
                        "Trash",
                    )
                    .unwrap();
                assert_eq!(moved, moves, "{filing}");
            });
            handle.join().unwrap();
        }
    }

    /// Nothing to file or delete sends nothing: an empty UID set is
    /// no command, and the server would refuse `UID MOVE  "Trash"`.
    /// The script ends after the open, so any command fails the test.
    #[test]
    fn an_empty_set_is_not_sent() {
        let (port, handle) = testserver::imap(open_script());
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert!(!remote.move_to_folder(&[], "Trash").unwrap());
            remote.delete(&[]).unwrap();
        });
        handle.join().unwrap();
    }

    #[test]
    fn reconnects_and_retries_after_a_dropped_connection() {
        let mut script = open_script();
        script.push(Expect::drop_conn("NOOP"));
        // The fresh connection: greeting, LOGIN, SELECT, retried NOOP.
        script.push(Expect::new("LOGIN", String::new()));
        script.push(Expect::new(
            "SELECT \"INBOX\"",
            "* 2 EXISTS\r\n* OK [UIDVALIDITY 42] ok\r\n".into(),
        ));
        script.push(Expect::new("NOOP", String::new()));
        // A silent NOOP still probes the UID horizon.
        script.push(Expect::new(
            "UID FETCH 12:* (UID FLAGS)",
            "* 2 FETCH (UID 11 FLAGS ())\r\n".into(),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert_eq!(remote.check_new().unwrap(), 0);
        });
        handle.join().unwrap();
    }

    /// An APPEND the server took and never answered is not sent
    /// again on a fresh connection: that would file the Fcc twice. The
    /// connection is proved alive first instead, so the usual case, a
    /// socket gone stale while the laptop slept, still reconnects.
    #[test]
    fn a_dropped_append_is_not_sent_twice() {
        let mut script = open_script();
        script.push(Expect::new("NOOP", String::new()));
        script.push(Expect::drop_conn("APPEND \"Sent\" (\\Seen)"));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert!(remote.append_sent(b"From: a@b\r\n\r\nx\r\n").is_err());
        });
        handle.join().unwrap();
    }

    #[test]
    fn a_stale_connection_still_appends_once() {
        let mut script = open_script();
        script.push(Expect::drop_conn("NOOP"));
        script.push(Expect::new("LOGIN", String::new()));
        script.push(Expect::new(
            "SELECT \"INBOX\"",
            "* 2 EXISTS\r\n* OK [UIDVALIDITY 42] ok\r\n".into(),
        ));
        script.push(Expect::new("NOOP", String::new()));
        script.push(Expect::new("APPEND \"Sent\" (\\Seen)", String::new()));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert_eq!(
                remote.append_sent(b"From: a@b\r\n\r\nx\r\n").unwrap(),
                "Sent"
            );
        });
        handle.join().unwrap();
    }

    #[test]
    fn silent_noop_still_catches_arrivals() {
        // The EXISTS may have ridden along an earlier command's
        // response (e.g. the Fcc APPEND after sending to yourself)
        // and been discarded: NOOP then reports nothing, but the
        // UID-horizon probe finds the arrival anyway.
        let mut script = open_script(); // mirrors UIDs 10 and 11
        script.push(Expect::new("NOOP", String::new()));
        script.push(Expect::new(
            "UID FETCH 12:* (UID FLAGS)",
            "* 3 FETCH (UID 12 FLAGS ())\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 12:* (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(12, "", "Subject: surprise\r\n\r\n"),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert_eq!(remote.check_new().unwrap(), 1);
            let files = maildir::scan(&remote.cache).unwrap();
            assert_eq!(files.len(), 3);
            assert!(files.iter().any(|f| uid_of(&f.path) == Some(12)));
        });
        handle.join().unwrap();
    }

    #[test]
    fn reconnect_refuses_a_changed_uidvalidity() {
        let mut script = open_script();
        script.push(Expect::drop_conn("NOOP"));
        script.push(Expect::new("LOGIN", String::new()));
        script.push(Expect::new(
            "SELECT \"INBOX\"",
            "* 2 EXISTS\r\n* OK [UIDVALIDITY 43] changed\r\n".into(),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let err = remote.check_new().unwrap_err();
            assert!(
                format!("{err:#}").contains("UIDVALIDITY changed"),
                "{err:#}"
            );
        });
        handle.join().unwrap();
    }

    #[test]
    fn search_body_asks_the_server() {
        let mut script = open_script();
        script.push(Expect::new(
            "UID SEARCH BODY \"invoice\"",
            "* SEARCH 10 11\r\n".into(),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert_eq!(remote.search_body("invoice").unwrap(), vec![10, 11]);
        });
        handle.join().unwrap();
    }

    #[test]
    fn reconcile_windows_huge_folders() {
        // Three new messages, window 2: the newest two are fetched
        // now, the oldest is left for the backfill.
        let script = vec![
            Expect::new(
                "UID FETCH 1:* (UID FLAGS)",
                "* 1 FETCH (UID 10 FLAGS ())\r\n* 2 FETCH (UID 11 FLAGS ())\r\n\
                 * 3 FETCH (UID 12 FLAGS ())\r\n"
                    .into(),
            ),
            Expect::new(
                "UID FETCH 12,11 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
                fetch_reply(12, "", "Subject: c\r\n\r\n")
                    + &fetch_reply(11, "", "Subject: b\r\n\r\n"),
            ),
        ];
        let (port, handle) = testserver::imap(script);
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        maildir::create(&cache).unwrap();
        let mut client = Client::connect("127.0.0.1", port, false).unwrap();
        let mut progress: Progress = Box::new(|_| {});
        let (arrived, max_uid, leftover) =
            Remote::reconcile(&mut client, &cache, &mut progress, 2).unwrap();
        assert_eq!(arrived, 2);
        assert_eq!(max_uid, 12);
        assert_eq!(leftover, vec![10]);
        assert_eq!(maildir::scan(&cache).unwrap().len(), 2);
        drop(client);
        handle.join().unwrap();
    }

    #[test]
    fn backfill_fills_the_cache() {
        let script = vec![
            Expect::new("LOGIN", String::new()),
            Expect::new(
                "SELECT \"INBOX\"",
                "* 3 EXISTS\r\n* OK [UIDVALIDITY 42] ok\r\n".into(),
            ),
            Expect::new(
                "UID FETCH 9,10 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
                fetch_reply(9, "\\Seen", "Subject: old-a\r\n\r\n")
                    + &fetch_reply(10, "\\Seen", "Subject: old-b\r\n\r\n"),
            ),
        ];
        let (port, handle) = testserver::imap(script);
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        maildir::create(&cache).unwrap();
        let fill = backfill(&account(port), "INBOX", "pw", cache.clone(), vec![9, 10]);
        for _ in 0..100 {
            if fill.done() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(fill.done(), "backfill thread should finish");
        assert_eq!(maildir::scan(&cache).unwrap().len(), 2);
        handle.join().unwrap();
    }

    #[test]
    fn arrivals_fetch_incrementally() {
        let mut script = open_script(); // mirrors UIDs 10 and 11
        script.push(Expect::new("NOOP", "* 3 EXISTS\r\n".into()));
        script.push(Expect::new(
            "UID FETCH 12:* (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(12, "", "Subject: third\r\n\r\n"),
        ));
        // Nothing newer: the N:* quirk returns the last message,
        // which must not be mirrored twice.
        script.push(Expect::new("NOOP", "* 3 EXISTS\r\n".into()));
        script.push(Expect::new(
            "UID FETCH 13:* (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(12, "", "Subject: third\r\n\r\n"),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            assert_eq!(remote.check_new().unwrap(), 1);
            assert_eq!(remote.check_new().unwrap(), 0);
            let files = maildir::scan(&remote.cache).unwrap();
            assert_eq!(files.len(), 3);
        });
        handle.join().unwrap();
    }

    #[test]
    fn open_authenticates_with_oauth() {
        let mut script = vec![
            Expect::untagged("AUTHENTICATE XOAUTH2", "+ \r\n".into()),
            // XOAUTH2 for user=jane token=tok, precomputed base64.
            Expect::new("dXNlcj1qYW5lAWF1dGg9QmVhcmVyIHRvawEB", String::new()),
        ];
        script.extend(open_script().into_iter().skip(1)); // no LOGIN
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let acct = Account {
                auth: Some(crate::config::AuthKind::XOAuth2),
                ..account(port)
            };
            let remote = open(base, &acct, "INBOX", "tok", Box::new(|_| {})).unwrap();
            assert_eq!(maildir::scan(&remote.cache).unwrap().len(), 2);
        });
        handle.join().unwrap();
    }

    #[test]
    fn folders_carry_unseen_counts() {
        let mut script = open_script();
        script.push(Expect::new(
            "LIST \"\" \"*\"",
            "* LIST () \"/\" \"INBOX\"\r\n* LIST () \"/\" \"Archive\"\r\n".into(),
        ));
        script.push(Expect::new(
            "STATUS \"Archive\" (UNSEEN)",
            "* STATUS \"Archive\" (UNSEEN 5)\r\n".into(),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let mut remote = open(base, &account(port), "INBOX", "pw", Box::new(|_| {})).unwrap();
            let folders = remote.folders().unwrap();
            // INBOX (selected) counts its cache maildir: UID 11 is new.
            assert_eq!(folders, vec![("INBOX".into(), 1), ("Archive".into(), 5)]);
        });
        handle.join().unwrap();
    }

    #[test]
    fn idle_watch_flags_server_changes() {
        let script = vec![
            Expect::new("LOGIN", String::new()),
            Expect::new("CAPABILITY", "* CAPABILITY IMAP4rev1 IDLE\r\n".into()),
            Expect::new("SELECT \"INBOX\"", "* 1 EXISTS\r\n".into()),
            Expect::untagged("IDLE", "+ idling\r\n* 2 EXISTS\r\n".into()),
            Expect::new("DONE", String::new()),
            // The watcher re-idles; the script then runs out and the
            // dropped connection ends the thread.
            Expect::untagged("IDLE", "+ idling\r\n".into()),
        ];
        let (port, handle) = testserver::imap(script);
        let watch = idle_watch(&account(port), "INBOX", "pw");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !watch.take_changed() {
            assert!(
                std::time::Instant::now() < deadline,
                "idle watcher never flagged the change"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        handle.join().unwrap();
    }

    #[test]
    fn uidvalidity_change_clears_cache() {
        let mut script = open_script();
        // Second connection: different UIDVALIDITY, one message.
        script.push(Expect::new("LOGIN", String::new()));
        script.push(Expect::new(
            "SELECT \"INBOX\"",
            "* 1 EXISTS\r\n* OK [UIDVALIDITY 43] changed\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 1:* (UID FLAGS)",
            "* 1 FETCH (UID 1 FLAGS ())\r\n".into(),
        ));
        script.push(Expect::new(
            "UID FETCH 1 (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
            fetch_reply(1, "", "Subject: fresh\r\n\r\n"),
        ));
        let (port, handle) = testserver::imap(script);
        let ((), _tmp) = in_cache(|base| {
            let acct = account(port);
            let cache = {
                let first = open(base, &acct, "INBOX", "pw", Box::new(|_| {})).unwrap();
                first.cache.clone()
            };
            let _second = open(base, &acct, "INBOX", "pw", Box::new(|_| {})).unwrap();
            let uids: Vec<_> = maildir::scan(&cache)
                .unwrap()
                .iter()
                .filter_map(|f| uid_of(&f.path))
                .collect();
            assert_eq!(uids, vec![1]);
        });
        handle.join().unwrap();
    }
}
