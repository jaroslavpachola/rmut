//! Header cache for maildirs: opening a mailbox used to read and
//! parse every message; now the parsed envelopes are persisted (under
//! `$XDG_CACHE_HOME/rmut/headers/`) keyed by the file's invariant base
//! name plus its byte length, so only new or changed files are parsed.
//! Flag renames keep the key; a partial IMAP cache file gaining its
//! body changes length and re-parses.
//!
//! The file is rmut's own binary (R153), not TOML: on a folder of
//! 82,000 messages the TOML parse alone took 0.72 s of a 1.3 s open.
//! It is read as hostile input all the same: every length is checked
//! against what is left, and anything that does not read cleanly is
//! no cache at all, rebuilt from the messages.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::maildir::{self, MailFile};
use crate::message::{self, Envelope};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    key: String,
    from: String,
    from_full: String,
    subject: String,
    date: i64,
    msg_id: Option<String>,
    references: Vec<String>,
    to: Vec<String>,
    cc: Vec<String>,
    addressee: Option<String>,
    lines: Option<usize>,
    list: Option<String>,
    label: Option<String>,
    broken: bool,
    attachments: bool,
}

/// Which header decoding wrote the cache. The key only notices a file
/// that changed, so a fix to how an unchanged file decodes would never
/// reach an envelope already cached; a cache from another decoder is
/// dropped whole and rebuilt instead. 1: mutt's RFC 2047 reading
/// (`rfc2047`), which pre-1 caches, written through mailparse, lack.
/// 2: the envelope's `attachments`, read from the Content-Type, which
/// an older entry would report false for every message.
const DECODER: u32 = 2;

/// The first bytes of a cache file: what it is, and in its last byte
/// the layout's version, so a layout that changes reads as no cache.
/// 2: the envelope's `addressee` (R162), after `cc`.
const MAGIC: &[u8; 8] = b"rmuthdr\x02";

#[derive(Debug, Default, PartialEq, Eq)]
struct CacheFile {
    decoder: u32,
    /// The mirrored maildir, so `sweep` can drop caches of vanished
    /// mailboxes.
    dir: String,
    entries: Vec<Entry>,
}

impl Entry {
    fn from_envelope(env: &Envelope, key: String) -> Entry {
        Entry {
            key,
            from: env.from.clone(),
            from_full: env.from_full.clone(),
            subject: env.subject.clone(),
            date: env.date,
            msg_id: env.msg_id.clone(),
            references: env.references.clone(),
            to: env.to.clone(),
            cc: env.cc.clone(),
            addressee: env.addressee.clone(),
            lines: env.lines,
            list: env.list.clone(),
            label: env.label.clone(),
            broken: env.broken,
            attachments: env.attachments,
        }
    }

    /// The envelope, the entry's strings moved into it rather than
    /// copied: a hit costs no allocation of its own.
    fn into_envelope(self, file: MailFile) -> Envelope {
        // The display fields go through one_line on the way out as
        // well as in: a cache written before rmut cleaned tabs out of
        // headers would otherwise keep serving them, and no length
        // changed to make it re-parse.
        Envelope {
            file,
            from: message::one_line(&self.from),
            from_full: message::one_line(&self.from_full),
            subject: message::one_line(&self.subject),
            date: self.date,
            msg_id: self.msg_id,
            references: self.references,
            tagged: false,
            to: self.to,
            cc: self.cc,
            addressee: self.addressee.as_deref().map(message::one_line),
            lines: self.lines,
            list: self.list.as_deref().map(message::one_line),
            label: self.label.as_deref().map(message::one_line),
            broken: self.broken,
            attachments: self.attachments,
        }
    }
}

// ---- the file's layout ----
//
// MAGIC, then the decoder (u32), the maildir (a string), the count of
// entries (u32) and the entries, nothing after them. Numbers are
// little-endian; a string is its length (u32) and its UTF-8 bytes; an
// optional value is a byte, 0 or 1, and the value after a 1; a list is
// its count (u32) and its strings. An entry is its key, from,
// from_full, subject, date (i64), msg_id, references, to, cc,
// addressee (optional), lines (an optional u64), list, label, and a
// byte of flags: 1 broken, 2 attachments.

fn put_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}

/// A length as the file keeps it. Nothing in a header comes near four
/// gigabytes; one that did is written as no cache rather than wrapped.
fn put_len(out: &mut Vec<u8>, n: usize) -> Option<()> {
    put_u32(out, u32::try_from(n).ok()?);
    Some(())
}

fn put_str(out: &mut Vec<u8>, text: &str) -> Option<()> {
    put_len(out, text.len())?;
    out.extend_from_slice(text.as_bytes());
    Some(())
}

fn put_opt(out: &mut Vec<u8>, text: Option<&str>) -> Option<()> {
    match text {
        Some(text) => {
            out.push(1);
            put_str(out, text)
        }
        None => {
            out.push(0);
            Some(())
        }
    }
}

fn put_strs(out: &mut Vec<u8>, items: &[String]) -> Option<()> {
    put_len(out, items.len())?;
    for item in items {
        put_str(out, item)?;
    }
    Some(())
}

fn encode_entry(out: &mut Vec<u8>, e: &Entry) -> Option<()> {
    put_str(out, &e.key)?;
    put_str(out, &e.from)?;
    put_str(out, &e.from_full)?;
    put_str(out, &e.subject)?;
    out.extend_from_slice(&e.date.to_le_bytes());
    put_opt(out, e.msg_id.as_deref())?;
    put_strs(out, &e.references)?;
    put_strs(out, &e.to)?;
    put_strs(out, &e.cc)?;
    put_opt(out, e.addressee.as_deref())?;
    match e.lines {
        Some(lines) => {
            out.push(1);
            out.extend_from_slice(&u64::try_from(lines).ok()?.to_le_bytes());
        }
        None => out.push(0),
    }
    put_opt(out, e.list.as_deref())?;
    put_opt(out, e.label.as_deref())?;
    out.push(u8::from(e.broken) | (u8::from(e.attachments) << 1));
    Some(())
}

/// The file's bytes; empty when something would not fit the layout,
/// which the next open reads as no cache.
fn encode(cache: &CacheFile) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    put_u32(&mut out, cache.decoder);
    let whole = put_str(&mut out, &cache.dir)
        .and_then(|()| put_len(&mut out, cache.entries.len()))
        .and_then(|()| {
            cache
                .entries
                .iter()
                .try_for_each(|e| encode_entry(&mut out, e))
        });
    match whole {
        Some(()) => out,
        None => Vec::new(),
    }
}

/// A cursor over the file's bytes: every read is checked against what
/// is left, so a damaged file ends in None and never past its end.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.rest.split_at_checked(n)?;
        self.rest = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn str(&mut self) -> Option<String> {
        let len = usize::try_from(self.u32()?).ok()?;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn present(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn opt(&mut self) -> Option<Option<String>> {
        match self.present()? {
            true => self.str().map(Some),
            false => Some(None),
        }
    }

    /// A count of things each at least `least` bytes long: one the
    /// rest of the file cannot hold is damage, found before anything
    /// is allocated for it.
    fn count(&mut self, least: usize) -> Option<usize> {
        let n = usize::try_from(self.u32()?).ok()?;
        (n <= self.rest.len() / least).then_some(n)
    }

    fn strs(&mut self) -> Option<Vec<String>> {
        let n = self.count(4)?;
        (0..n).map(|_| self.str()).collect()
    }

    fn entry(&mut self) -> Option<Entry> {
        Some(Entry {
            key: self.str()?,
            from: self.str()?,
            from_full: self.str()?,
            subject: self.str()?,
            date: self.i64()?,
            msg_id: self.opt()?,
            references: self.strs()?,
            to: self.strs()?,
            cc: self.strs()?,
            addressee: self.opt()?,
            lines: match self.present()? {
                true => Some(usize::try_from(self.u64()?).ok()?),
                false => None,
            },
            list: self.opt()?,
            label: self.opt()?,
            broken: false,
            attachments: false,
        })
        .and_then(|mut e| {
            let flags = self.u8()?;
            (flags & !3 == 0).then_some(())?;
            e.broken = flags & 1 != 0;
            e.attachments = flags & 2 != 0;
            Some(e)
        })
    }
}

/// The cache in `bytes`, or None for anything but a whole, clean file
/// of this layout.
fn decode(bytes: &[u8]) -> Option<CacheFile> {
    let mut r = Reader { rest: bytes };
    (r.take(MAGIC.len())? == MAGIC).then_some(())?;
    let decoder = r.u32()?;
    let dir = r.str()?;
    // The smallest entry: four empty strings, the date, three empty
    // lists, five absent options' bytes and the flags.
    const LEAST: usize = 4 * 4 + 8 + 3 * 4 + 3 + 1 + 1;
    let n = r.count(LEAST)?;
    let entries = (0..n).map(|_| r.entry()).collect::<Option<Vec<_>>>()?;
    r.rest.is_empty().then_some(CacheFile {
        decoder,
        dir,
        entries,
    })
}

fn read_cache(path: &Path) -> Option<CacheFile> {
    decode(&std::fs::read(path).ok()?)
}

/// The longest maildir path a cache is read for, well past any
/// system's PATH_MAX: a length beyond it is damage.
const LONGEST_DIR: u32 = 64 * 1024;

/// The maildir a cache belongs to, read from the head of the file
/// alone: what the weekly sweep needs, without reading and decoding
/// the entries (82,000 of them for a big folder). None for a file
/// that does not start as a cache of this layout.
fn read_cache_dir(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = [0u8; MAGIC.len() + 4 + 4];
    file.read_exact(&mut head).ok()?;
    let mut r = Reader { rest: &head };
    (r.take(MAGIC.len())? == MAGIC).then_some(())?;
    r.u32()?; // the decoder
    let len = r.u32()?;
    (len <= LONGEST_DIR).then_some(())?;
    let mut dir = vec![0u8; usize::try_from(len).ok()?];
    file.read_exact(&mut dir).ok()?;
    String::from_utf8(dir).ok()
}

fn write_cache(path: &Path, cache: &CacheFile) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = crate::scratch::save_private(path, &encode(cache));
}

/// Cache identity of one message file: the base name (immutable in
/// maildir, flags live after ":2,") plus the current byte length.
/// The length on disk, not the `,S=` in the name: a message rewritten
/// in place (a label, the threading headers) keeps its name and the
/// size in it, and must still read as changed.
fn key_of(file: &MailFile) -> Option<String> {
    key_from(file, std::fs::metadata(&file.path).ok()?.len())
}

/// [`key_of`] with the length already read (the scan has it).
fn key_from(file: &MailFile, len: u64) -> Option<String> {
    let name = file.path.file_name()?.to_str()?;
    let base = crate::maildir::base_name(name);
    Some(format!("{base}\u{1}{len}"))
}

/// The cache file's name for the maildir `dir`, without its extension.
fn cache_stem(dir: &Path) -> String {
    let abs = dir
        .canonicalize()
        .unwrap_or_else(|_| dir.to_path_buf())
        .display()
        .to_string();
    crate::remote::sanitize(&abs)
}

/// The cache file of the maildir `dir`, under the cache base `base`.
fn cache_path(dir: &Path, base: &Path) -> PathBuf {
    base.join("headers")
        .join(format!("{}.hdr", cache_stem(dir)))
}

pub use crate::maildir::Stopped;

/// How often a long rebuild writes down what it has read so far, so
/// that one killed or given up on resumes rather than starts over.
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(15);

/// How many parsed messages apart a rebuild reports its progress.
const REPORT_EVERY: usize = 250;

/// Envelopes for every message in the maildir, parsing only the files
/// the cache does not know; the refreshed cache is written back when
/// anything changed. Returns (envelopes, unreadable count).
/// The cache lives under `base` (`Config::cache_base`).
pub fn load_envelopes(dir: &Path, base: &Path) -> Result<(Vec<Envelope>, usize)> {
    load_envelopes_with(dir, base, &mut |_, _| {}, &|| false)
}

/// [`load_envelopes`] for a caller that shows a long rebuild and can
/// give up on it: `progress` hears (parsed, to parse) now and then
/// while files are parsed, and `stop` is asked between files. A stop
/// writes what was read to the cache and fails with [`Stopped`].
pub fn load_envelopes_with(
    dir: &Path,
    base: &Path,
    progress: &mut dyn FnMut(usize, usize),
    stop: &dyn Fn() -> bool,
) -> Result<(Vec<Envelope>, usize)> {
    let path = cache_path(dir, base);
    let loaded = load_envelopes_at(dir, &path, progress, stop, SAVE_EVERY)?;
    // The TOML an older rmut kept under the same name only sits there
    // once this one is written.
    if path.exists() {
        let _ = std::fs::remove_file(path.with_extension("toml"));
    }
    Ok(loaded)
}

fn load_envelopes_at(
    dir: &Path,
    cache_file: &Path,
    progress: &mut dyn FnMut(usize, usize),
    stop: &dyn Fn() -> bool,
    save_every: std::time::Duration,
) -> Result<(Vec<Envelope>, usize)> {
    let mut cached: HashMap<String, Entry> = read_cache(cache_file)
        .filter(|c| c.decoder == DECODER)
        .map(|c| c.entries.into_iter().map(|e| (e.key.clone(), e)).collect())
        .unwrap_or_default();
    let stale_at_start = cached.len();
    let mut envelopes = Vec::new();
    // Each envelope's key, kept beside it, so a rewrite can build the
    // entries back from the envelopes the hits were moved into.
    let mut keys: Vec<Option<String>> = Vec::new();
    // The hits first, which read no file; the rest are parsed after,
    // still in the scan's inode order.
    let mut misses: Vec<(MailFile, Option<String>)> = Vec::new();
    for scanned in maildir::scan_sized_until(dir, stop)? {
        let key = key_from(&scanned.file, scanned.len);
        match key.as_ref().and_then(|k| cached.remove(k)) {
            Some(entry) => {
                envelopes.push(entry.into_envelope(scanned.file));
                keys.push(key);
            }
            None => misses.push((scanned.file, key)),
        }
    }
    let hits = envelopes.len();
    let total = misses.len();
    let save = |envelopes: &[Envelope], keys: &[Option<String>]| {
        let entries = envelopes
            .iter()
            .zip(keys)
            .filter_map(|(env, key)| Some(Entry::from_envelope(env, key.clone()?)))
            .collect();
        write_cache(
            cache_file,
            &CacheFile {
                decoder: DECODER,
                dir: dir.display().to_string(),
                entries,
            },
        );
    };
    let mut skipped = 0usize;
    let mut saved = std::time::Instant::now();
    let mut unsaved = false;
    for (n, (file, key)) in misses.into_iter().enumerate() {
        if stop() {
            if unsaved {
                save(&envelopes, &keys);
            }
            return Err(Stopped.into());
        }
        if n % REPORT_EVERY == 0 {
            progress(n, total);
        }
        match message::envelope(file) {
            Ok(env) => {
                envelopes.push(env);
                keys.push(key);
                unsaved = true;
            }
            Err(_) => skipped += 1,
        }
        if unsaved && saved.elapsed() >= save_every {
            save(&envelopes, &keys);
            saved = std::time::Instant::now();
            unsaved = false;
        }
    }
    // Rewrite when something was parsed anew since the last write, or
    // entries went stale; an unchanged mailbox costs no write.
    if unsaved || hits != stale_at_start {
        save(&envelopes, &keys);
    }
    Ok((envelopes, skipped))
}

/// mutt's $crypt_protected_headers_save, kept in the cache rather
/// than written into the message: the subject decryption revealed,
/// put on `file`'s entry, so the index shows it after a restart. A
/// file that changes is parsed afresh and loses it, as any cached
/// field would.
pub fn remember_subject(dir: &Path, base: &Path, file: &MailFile, subject: &str) {
    remember_subject_at(&cache_path(dir, base), file, subject);
}

fn remember_subject_at(cache_file: &Path, file: &MailFile, subject: &str) {
    let Some(mut cache) = read_cache(cache_file) else {
        return;
    };
    let Some(key) = key_of(file) else {
        return;
    };
    let Some(entry) = cache.entries.iter_mut().find(|e| e.key == key) else {
        return;
    };
    if entry.subject == subject {
        return;
    }
    entry.subject = subject.to_string();
    write_cache(cache_file, &cache);
}

/// Drop header caches of maildirs that no longer exist, and the TOML
/// caches of rmut before R153, which nothing reads. Rate-limited by a
/// marker file, so callers can just invoke it at startup.
pub fn sweep() {
    sweep_at(&crate::remote::cache_base().join("headers"))
}

fn sweep_at(headers: &Path) {
    let marker = headers.join(".last-sweep");
    let week = std::time::Duration::from_secs(7 * 24 * 3600);
    if std::fs::metadata(&marker)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < week)
    {
        return;
    }
    let Ok(entries) = std::fs::read_dir(headers) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match path.extension().and_then(|e| e.to_str()) {
            Some("toml") => {
                let _ = std::fs::remove_file(&path);
            }
            Some("hdr") => {
                let dir = read_cache_dir(&path).unwrap_or_default();
                if !dir.is_empty() && !Path::new(&dir).join("cur").is_dir() {
                    let _ = std::fs::remove_file(&path);
                }
            }
            _ => {}
        }
    }
    let _ = std::fs::write(&marker, "swept\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_at(dir: &Path, cache: &Path) -> Result<(Vec<Envelope>, usize)> {
        load_envelopes_at(dir, cache, &mut |_, _| {}, &|| false, SAVE_EVERY)
    }

    /// A maildir of `n` messages under `tmp`, and where its cache goes.
    fn maildir_of(tmp: &Path, n: usize) -> (PathBuf, PathBuf) {
        let md = tmp.join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        for i in 0..n {
            write_msg(
                &md.join("cur"),
                &format!("{i}.host:2,S"),
                &format!("number {i}"),
            );
        }
        (md, tmp.join("c.hdr"))
    }

    #[test]
    fn a_rebuild_given_up_on_keeps_what_it_read() {
        let tmp = tempfile::tempdir().unwrap();
        let (md, cache) = maildir_of(tmp.path(), 5);
        // Asked once a file by the scan, then once a file parsed.
        let asked = std::cell::Cell::new(0usize);
        let stopped = load_envelopes_at(
            &md,
            &cache,
            &mut |_, _| {},
            &|| {
                asked.set(asked.get() + 1);
                asked.get() > 5 + 2
            },
            SAVE_EVERY,
        );
        let err = stopped.expect_err("a stop gives up");
        assert!(err.downcast_ref::<Stopped>().is_some(), "{err:#}");
        // The next load parses only what the stopped one never got to.
        let mut to_parse = Vec::new();
        let (envs, _) = load_envelopes_at(
            &md,
            &cache,
            &mut |n, total| to_parse.push((n, total)),
            &|| false,
            SAVE_EVERY,
        )
        .unwrap();
        assert_eq!(envs.len(), 5);
        assert_eq!(to_parse, [(0, 3)]);
    }

    #[test]
    fn a_long_rebuild_writes_down_what_it_has_read_as_it_goes() {
        let tmp = tempfile::tempdir().unwrap();
        let (md, cache) = maildir_of(tmp.path(), 3);
        // Killed after the first file: what a SIGKILL leaves. The scan
        // asks once a file before anything is parsed.
        let on_disk = std::cell::RefCell::new(Vec::new());
        let _ = load_envelopes_at(
            &md,
            &cache,
            &mut |_, _| {},
            &|| {
                on_disk
                    .borrow_mut()
                    .push(read_cache(&cache).map_or(0, |c| c.entries.len()));
                false
            },
            std::time::Duration::ZERO,
        );
        assert_eq!(*on_disk.borrow(), [0, 0, 0, 0, 1, 2]);
    }

    #[test]
    fn a_rebuild_says_how_far_it_has_got() {
        let tmp = tempfile::tempdir().unwrap();
        let (md, cache) = maildir_of(tmp.path(), REPORT_EVERY + 1);
        let mut heard = Vec::new();
        load_envelopes_at(
            &md,
            &cache,
            &mut |n, total| heard.push((n, total)),
            &|| false,
            SAVE_EVERY,
        )
        .unwrap();
        assert_eq!(
            heard,
            [(0, REPORT_EVERY + 1), (REPORT_EVERY, REPORT_EVERY + 1)]
        );
        // A warm open has nothing to say.
        heard.clear();
        load_envelopes_at(
            &md,
            &cache,
            &mut |n, total| heard.push((n, total)),
            &|| false,
            SAVE_EVERY,
        )
        .unwrap();
        assert!(heard.is_empty(), "{heard:?}");
    }

    #[test]
    fn sweep_drops_caches_of_vanished_maildirs() {
        let tmp = tempfile::tempdir().unwrap();
        let headers = tmp.path().join("headers");
        std::fs::create_dir_all(&headers).unwrap();
        let md = tmp.path().join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        write_msg(&md.join("cur"), "1.host:2,S", "live");
        load_at(&md, &headers.join("live.hdr")).unwrap();
        let gone = encode(&CacheFile {
            decoder: DECODER,
            dir: tmp.path().join("gone").display().to_string(),
            entries: Vec::new(),
        });
        std::fs::write(headers.join("gone.hdr"), &gone).unwrap();
        // A cache in the TOML of rmut before 2.50, superseded whole.
        std::fs::write(headers.join("old.toml"), "entries = []\n").unwrap();
        sweep_at(&headers);
        assert!(headers.join("live.hdr").exists());
        assert!(!headers.join("gone.hdr").exists());
        assert!(!headers.join("old.toml").exists());
        // The marker rate-limits: a fresh sweep leaves things alone.
        std::fs::write(headers.join("gone.hdr"), &gone).unwrap();
        sweep_at(&headers);
        assert!(headers.join("gone.hdr").exists());
    }

    /// The sweep's look at a cache reads the maildir from its head
    /// alone: whatever follows is not read, and a head that is not a
    /// cache's, cut short or claiming more than a path, is none.
    #[test]
    fn the_sweep_reads_a_caches_folder_from_its_head() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("c.hdr");
        let good = encode(&CacheFile {
            decoder: DECODER,
            dir: "/mail/Inbox".into(),
            entries: Vec::new(),
        });
        let head = MAGIC.len() + 4 + 4 + "/mail/Inbox".len();
        // Damage past the folder is the sweep's no concern.
        let mut tail_damaged = good[..head].to_vec();
        tail_damaged.extend_from_slice(b"\xff\xff");
        let mut huge = good[..MAGIC.len() + 4].to_vec();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        for (bytes, want) in [
            (good.clone(), Some("/mail/Inbox")),
            (tail_damaged, Some("/mail/Inbox")),
            (good[..head - 1].to_vec(), None),
            (huge, None),
            (b"decoder = 2\nentries = []\n".to_vec(), None),
            (Vec::new(), None),
        ] {
            std::fs::write(&path, &bytes).unwrap();
            assert_eq!(read_cache_dir(&path).as_deref(), want, "{bytes:?}");
        }
    }

    #[test]
    fn a_rewrite_in_place_is_seen_despite_the_size_in_the_name() {
        let tmp = tempfile::tempdir().unwrap();
        let md = tmp.path().join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        let cache = tmp.path().join("c.toml");
        write_msg(&md.join("cur"), "1.host,S=90:2,S", "before");
        let (first, _) = load_at(&md, &cache).unwrap();
        assert_eq!(first[0].subject, "before");
        write_msg(&md.join("cur"), "1.host,S=90:2,S", "after, and longer");
        let (second, _) = load_at(&md, &cache).unwrap();
        assert_eq!(second[0].subject, "after, and longer");
    }

    #[test]
    fn a_remembered_subject_outlives_a_reload() {
        let tmp = tempfile::tempdir().unwrap();
        let md = tmp.path().join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        let cache = tmp.path().join("c.toml");
        write_msg(&md.join("cur"), "1.host:2,S", "...");
        let (envs, _) = load_at(&md, &cache).unwrap();
        remember_subject_at(&cache, &envs[0].file, "the real plan");
        let (envs, _) = load_at(&md, &cache).unwrap();
        assert_eq!(envs[0].subject, "the real plan");
    }

    fn write_msg(dir: &Path, name: &str, subject: &str) {
        let content = format!(
            "From: jane@example.com\nSubject: {subject}\nDate: Thu, 9 Jul 2026 10:00:00 +0200\n\nbody\n"
        );
        std::fs::write(dir.join(name), content).unwrap();
    }

    #[test]
    fn hits_skip_parsing_and_survive_flag_renames() {
        let tmp = tempfile::tempdir().unwrap();
        let md = tmp.path().join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        write_msg(&md.join("cur"), "1.host:2,S", "original");
        let cache = tmp.path().join("headers.toml");
        let (envs, _) = load_at(&md, &cache).unwrap();
        assert_eq!(envs[0].subject, "original");
        assert!(cache.exists());
        // Same length, different content: the cache answers, proving
        // the file was not re-parsed.
        write_msg(&md.join("cur"), "1.host:2,S", "gerbiled"); // same len
        let (envs, _) = load_at(&md, &cache).unwrap();
        assert_eq!(envs[0].subject, "original");
        // A flag rename keeps the key.
        std::fs::rename(md.join("cur/1.host:2,S"), md.join("cur/1.host:2,FS")).unwrap();
        let (envs, _) = load_at(&md, &cache).unwrap();
        assert_eq!(envs[0].subject, "original");
        assert!(envs[0].file.flags.flagged);
        // A length change re-parses.
        write_msg(&md.join("cur"), "1.host:2,FS", "changed for real");
        let (envs, _) = load_at(&md, &cache).unwrap();
        assert_eq!(envs[0].subject, "changed for real");
    }

    #[test]
    fn a_cache_from_another_decoder_is_rebuilt() {
        let tmp = tempfile::tempdir().unwrap();
        let md = tmp.path().join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        write_msg(&md.join("cur"), "1.host:2,S", "=?utf-8?Q?Nov=C3=BD_?=text");
        let cache = tmp.path().join("headers.hdr");
        load_at(&md, &cache).unwrap();
        // What an older decoder left: the same key, the word undecoded.
        let mut old = read_cache(&cache).unwrap();
        old.decoder = DECODER - 1;
        old.entries[0].subject = "=?utf-8?Q?Nov=C3=BD_?=text".into();
        std::fs::write(&cache, encode(&old)).unwrap();
        let (envs, _) = load_at(&md, &cache).unwrap();
        assert_eq!(envs[0].subject, "Nový text");
        assert_eq!(read_cache(&cache).unwrap().decoder, DECODER);
    }

    #[test]
    fn stale_entries_are_pruned_and_new_files_added() {
        let tmp = tempfile::tempdir().unwrap();
        let md = tmp.path().join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        write_msg(&md.join("cur"), "1.host:2,S", "one");
        write_msg(&md.join("cur"), "2.host:2,S", "two");
        let cache = tmp.path().join("headers.hdr");
        load_at(&md, &cache).unwrap();
        std::fs::remove_file(md.join("cur/2.host:2,S")).unwrap();
        write_msg(&md.join("new"), "3.host", "three");
        let (envs, _) = load_at(&md, &cache).unwrap();
        let subjects: Vec<_> = envs.iter().map(|e| e.subject.as_str()).collect();
        assert_eq!(envs.len(), 2);
        assert!(subjects.contains(&"one") && subjects.contains(&"three"));
        // The pruned entry is gone from the cache file too.
        let left: Vec<String> = read_cache(&cache)
            .unwrap()
            .entries
            .into_iter()
            .map(|e| e.subject)
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(!left.contains(&"two".to_string()), "{left:?}");
    }

    fn maildir_in(tmp: &Path) -> PathBuf {
        let md = tmp.join("md");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(md.join(sub)).unwrap();
        }
        md
    }

    /// R153: the cache is rmut's own binary, not TOML, whose parse
    /// alone took 0.72 s of a 1.3 s open on an 82,000-message folder.
    #[test]
    fn a_cache_written_now_is_rmuts_own_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let md = maildir_in(tmp.path());
        write_msg(&md.join("cur"), "1.host:2,S", "one");
        let cache = tmp.path().join("c.hdr");
        load_at(&md, &cache).unwrap();
        let bytes = std::fs::read(&cache).unwrap();
        assert!(
            bytes.starts_with(MAGIC),
            "{:?}",
            &bytes[..bytes.len().min(16)]
        );
    }

    /// Every field an envelope keeps comes back as it went in, the
    /// empty and the absent ones too.
    #[test]
    fn every_field_comes_back_from_the_cache() {
        let full = Entry {
            key: "1.host\u{1}120".into(),
            from: "Jane Doe".into(),
            from_full: "Jane Doe <jane@example.com>".into(),
            subject: "Schůzka zítra 🙂".into(),
            date: -86_400,
            msg_id: Some("<a@example.com>".into()),
            references: vec!["<r1@example.com>".into(), "<r2@example.com>".into()],
            to: vec!["sam@example.com".into()],
            cc: vec!["alex@example.com".into(), String::new()],
            addressee: Some("To Sam Roe".into()),
            lines: Some(42),
            list: Some("dev.example.com".into()),
            label: Some("work".into()),
            broken: true,
            attachments: true,
        };
        let bare = Entry {
            key: "2.host\u{1}7".into(),
            from: String::new(),
            from_full: String::new(),
            subject: String::new(),
            date: 0,
            msg_id: None,
            references: Vec::new(),
            to: Vec::new(),
            cc: Vec::new(),
            addressee: None,
            lines: None,
            list: None,
            label: None,
            broken: false,
            attachments: false,
        };
        let cache = CacheFile {
            decoder: DECODER,
            dir: "/home/jane/Mail/inbox".into(),
            entries: vec![full, bare],
        };
        assert_eq!(decode(&encode(&cache)), Some(cache));
    }

    /// The cache is a file on disk like any other input: cut short,
    /// flipped, claiming four gigabytes of string, or left by an older
    /// rmut, it reads as no cache, and the open parses the messages
    /// and writes a good one, with nothing allocated past the file.
    #[test]
    fn a_damaged_cache_is_rebuilt_not_trusted() {
        let tmp = tempfile::tempdir().unwrap();
        let md = maildir_in(tmp.path());
        write_msg(&md.join("cur"), "1.host:2,S", "the right one");
        let cache = tmp.path().join("c.hdr");
        load_at(&md, &cache).unwrap();
        let good = std::fs::read(&cache).unwrap();
        let mut huge = good[..MAGIC.len() + 4].to_vec();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        let mut trailing = good.clone();
        trailing.push(0);
        let mut flipped = good.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 0xff;
        let damaged: Vec<Vec<u8>> = vec![
            good[..good.len() / 2].to_vec(),
            huge,
            trailing,
            flipped,
            b"decoder = 2\nentries = []\n".to_vec(),
            Vec::new(),
        ];
        for bytes in damaged {
            assert_eq!(decode(&bytes), None, "{bytes:?}");
            std::fs::write(&cache, &bytes).unwrap();
            let (envs, skipped) = load_at(&md, &cache).unwrap();
            assert_eq!((envs.len(), skipped), (1, 0));
            assert_eq!(envs[0].subject, "the right one");
            assert_eq!(std::fs::read(&cache).unwrap(), good, "rewritten whole");
        }
    }

    /// The TOML cache an older rmut kept beside the maildir's name
    /// goes once the new one is written: it would only sit there.
    #[test]
    fn the_old_toml_cache_goes_when_the_new_one_is_written() {
        let tmp = tempfile::tempdir().unwrap();
        let md = maildir_in(tmp.path());
        write_msg(&md.join("cur"), "1.host:2,S", "one");
        let base = tmp.path().join("cache");
        let new = cache_path(&md, &base);
        let old = new.with_extension("toml");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&old, "entries = []\n").unwrap();
        let (envs, _) = load_envelopes(&md, &base).unwrap();
        assert_eq!(envs.len(), 1);
        assert!(new.exists());
        assert!(!old.exists());
    }
}
