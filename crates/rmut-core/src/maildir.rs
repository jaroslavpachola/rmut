use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Maildir flags stored in the filename after `:2,` (see
/// <https://cr.yp.to/proto/maildir.html>).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flags {
    pub seen: bool,
    pub answered: bool,
    pub flagged: bool,
    pub deleted: bool,
    pub draft: bool,
}

impl Flags {
    pub fn from_filename(name: &str) -> Self {
        let mut flags = Flags::default();
        if let Some((_, info)) = name.rsplit_once(":2,") {
            for c in info.chars() {
                match c {
                    'S' => flags.seen = true,
                    'R' => flags.answered = true,
                    'F' => flags.flagged = true,
                    'T' => flags.deleted = true,
                    'D' => flags.draft = true,
                    _ => {}
                }
            }
        }
        flags
    }

    /// The `:2,...` info suffix encoding these flags, letters in the
    /// ASCII order the spec requires.
    pub fn to_info(self) -> String {
        let mut info = String::from(":2,");
        if self.draft {
            info.push('D');
        }
        if self.flagged {
            info.push('F');
        }
        if self.answered {
            info.push('R');
        }
        if self.seen {
            info.push('S');
        }
        if self.deleted {
            info.push('T');
        }
        info
    }

    /// Status column as mutt renders it in the index.
    pub fn status_char(&self, is_new: bool) -> char {
        if self.deleted {
            'D'
        } else if is_new {
            'N'
        } else if self.answered {
            'r'
        } else if !self.seen {
            'O'
        } else {
            ' '
        }
    }
}

#[derive(Debug, Clone)]
pub struct MailFile {
    pub path: PathBuf,
    pub is_new: bool,
    pub flags: Flags,
    pub size: u64,
}

/// The error of a scan or a header load given up on through its
/// `stop`; a load has written what it had read to the cache, for the
/// next to start from. Told apart by type, so the abort is not
/// reported as a failure to open.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("aborted")
    }
}

impl std::error::Error for Stopped {}

/// Scan a maildir's `new/` and `cur/` subdirectories.
pub fn scan(dir: &Path) -> Result<Vec<MailFile>> {
    Ok(scan_sized(dir)?.into_iter().map(|s| s.file).collect())
}

/// A message file as [`scan_sized`] found it, with its length on disk
/// (which `MailFile::size` is not when the name carries a `,S=`).
#[derive(Debug, Clone)]
pub struct Scanned {
    pub file: MailFile,
    pub len: u64,
}

/// [`scan`], each file with its length on disk, and in the order of
/// the files' inode numbers rather than the directory's (a hash
/// order on ext4): on a spinning disk, reading 80,000 messages in
/// directory order seeks for every one of them, and in inode order
/// mostly runs on. mutt does the same before it reads a maildir's
/// headers: `maildir_delayed_parsing` (mh.c) sorts with
/// `maildir_sort (p, (size_t) -1, md_cmp_inode)`.
pub fn scan_sized(dir: &Path) -> Result<Vec<Scanned>> {
    scan_sized_until(dir, &|| false)
}

/// [`scan_sized`], asking `stop` before each file's stat: on a cold
/// spinning disk the stats of a big folder take a while of their own,
/// and a stop fails with [`Stopped`].
pub fn scan_sized_until(dir: &Path, stop: &dyn Fn() -> bool) -> Result<Vec<Scanned>> {
    use std::os::unix::fs::DirEntryExt;
    let cur = dir.join("cur");
    let new = dir.join("new");
    if !cur.is_dir() || !new.is_dir() {
        bail!("{} is not a maildir (missing cur/ or new/)", dir.display());
    }
    let mut out = Vec::new();
    for (sub, is_new) in [(cur, false), (new, true)] {
        let entries = sub
            .read_dir()
            .with_context(|| format!("reading {}", sub.display()))?;
        let mut found: Vec<(u64, PathBuf)> = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            found.push((entry.ino(), entry.path()));
        }
        // The stat below reads each inode, and the parse after it
        // the file: both run on in this order.
        found.sort_unstable_by_key(|(ino, _)| *ino);
        for (_, path) in found {
            if stop() {
                return Err(Stopped.into());
            }
            // Through symlinks (the notmuch view is one per hit);
            // broken links and directories fall out here, and so does
            // a message another client moved since read_dir saw it.
            let meta = match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() => meta,
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    return Err(e).with_context(|| format!("reading {}", path.display()));
                }
            };
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            out.push(Scanned {
                file: MailFile {
                    flags: Flags::from_filename(&name),
                    size: size_from_name(&name).unwrap_or(meta.len()),
                    path,
                    is_new,
                },
                len: meta.len(),
            });
        }
    }
    Ok(out)
}

/// Filename without the `:2,` info suffix: the last one, since the
/// info is what follows it (and what `Flags::from_filename` reads).
pub fn base_name(name: &str) -> &str {
    name.rsplit_once(":2,").map_or(name, |(base, _)| base)
}

/// The `,S=<bytes>` message size some tools (and our IMAP cache) put in
/// the base name, authoritative when present, since a cached file may
/// hold only the headers.
fn size_from_name(name: &str) -> Option<u64> {
    let rest = base_name(name).rsplit_once(",S=")?.1;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Write the file's current flags to disk by renaming it into `cur/`
/// with the matching info suffix. Returns the new path.
pub fn store_flags(file: &MailFile) -> Result<PathBuf> {
    let name = file
        .path
        .file_name()
        .context("mail file has no filename")?
        .to_string_lossy()
        .into_owned();
    let maildir = file
        .path
        .parent()
        .and_then(Path::parent)
        .context("mail file is not inside a maildir")?;
    let target = maildir
        .join("cur")
        .join(format!("{}{}", base_name(&name), file.flags.to_info()));
    if target != file.path {
        fs::rename(&file.path, &target)
            .with_context(|| format!("renaming to {}", target.display()))?;
    }
    Ok(target)
}

/// Give a message new content under the name it has. The bytes go
/// to the maildir's tmp/ first and are renamed over the message, so a
/// crash leaves the old message or the new one, never a cut-off one
/// (a plain write truncates first). A symlink, as in the notmuch
/// view, is followed to the message it stands for.
pub fn replace_content(path: &Path, bytes: &[u8]) -> Result<()> {
    let real = fs::canonicalize(path).with_context(|| format!("reading {}", path.display()))?;
    let perms = fs::metadata(&real)
        .with_context(|| format!("reading {}", real.display()))?
        .permissions();
    swap_in(&real, bytes, Some(perms)).with_context(|| format!("rewriting {}", real.display()))
}

/// Put `bytes` at `path` whole, whether a file is there or not: as
/// [`replace_content`] does, through tmp/ and a rename, so nothing
/// reading the maildir (a scan, a crash's aftermath) ever sees half
/// of it. For what rmut writes into a maildir of its own, the IMAP
/// cache.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    swap_in(path, bytes, None).with_context(|| format!("writing {}", path.display()))
}

/// The bytes into a fresh file in the maildir's tmp/ (the message's
/// own directory when there is none, under a dot name a scan skips),
/// synced and renamed over `target`.
fn swap_in(target: &Path, bytes: &[u8], perms: Option<fs::Permissions>) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let parent = target.parent().unwrap_or(Path::new("."));
    // tmp/ beside cur/ and new/, on the same filesystem, as maildir
    // has it.
    let dir = parent
        .parent()
        .map(|d| d.join("tmp"))
        .filter(|t| t.is_dir())
        .unwrap_or_else(|| parent.to_path_buf());
    let tmp = dir.join(format!(
        ".rmut-rewrite-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(bytes)?;
        if let Some(perms) = perms {
            file.set_permissions(perms)?;
        }
        file.sync_all()?;
        fs::rename(&tmp, target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

pub fn remove(file: &MailFile) -> Result<()> {
    fs::remove_file(&file.path).with_context(|| format!("removing {}", file.path.display()))
}

pub fn hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "localhost".into())
}

/// Create an empty maildir (cur/new/tmp).
pub fn create(dir: &Path) -> Result<()> {
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.join(sub))
            .with_context(|| format!("creating {}", dir.join(sub).display()))?;
    }
    Ok(())
}

/// Deliver a message into a maildir the spec way: write to tmp/, then
/// rename into cur/ with the given flags. Returns the delivered path.
pub fn deliver(dir: &Path, content: &[u8], flags: Flags) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    if !dir.join("cur").is_dir() || !dir.join("tmp").is_dir() {
        bail!("{} is not a maildir", dir.display());
    }
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let name = format!(
        "{epoch}.{}_{}.{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed),
        hostname(),
    );
    let tmp = dir.join("tmp").join(&name);
    fs::write(&tmp, content).with_context(|| format!("writing {}", tmp.display()))?;
    let target = dir.join("cur").join(format!("{name}{}", flags.to_info()));
    fs::rename(&tmp, &target).with_context(|| format!("renaming to {}", target.display()))?;
    Ok(target)
}

/// Messages waiting in `new/`: the cheap new-mail count for the
/// folder browser and the cross-mailbox poll. 0 for non-maildirs.
pub fn new_count(dir: &Path) -> usize {
    dir.join("new")
        .read_dir()
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .count()
        })
        .unwrap_or(0)
}

/// Find a nearby maildir whose name (ignoring a leading dot) matches one
/// of `names` case-insensitively, e.g. Sent/.Sent or Drafts.
pub fn find_special(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    discover(dir).into_iter().find(|p| {
        p.file_name().is_some_and(|n| {
            let n = n.to_string_lossy();
            let n = n.trim_start_matches('.');
            names.iter().any(|w| n.eq_ignore_ascii_case(w))
        })
    })
}

/// Maildirs to offer in the folder browser: subdirectories of `dir`
/// (Maildir++ style children) and of its parent (sibling mailboxes).
pub fn discover(dir: &Path) -> Vec<PathBuf> {
    fn push_children(parent: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = parent.read_dir() else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("cur").is_dir() && p.join("new").is_dir() {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    push_children(dir, &mut out);
    if let Some(parent) = dir.parent() {
        push_children(parent, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_maildir(root: &Path) {
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
    }

    #[test]
    fn a_scan_runs_in_inode_order() {
        use std::os::unix::fs::MetadataExt;
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        // Names whose order is neither the inodes' nor their reverse.
        for name in ["m", "c", "x", "a", "q", "f", "z", "b"] {
            fs::write(tmp.path().join("cur").join(format!("{name}:2,S")), "x").unwrap();
        }
        let inodes: Vec<u64> = scan(tmp.path())
            .unwrap()
            .iter()
            .map(|f| fs::metadata(&f.path).unwrap().ino())
            .collect();
        assert_eq!(inodes.len(), 8);
        assert!(inodes.is_sorted(), "{inodes:?}");
    }

    /// A stop asked for during the scan ends it before the next stat.
    #[test]
    fn a_scan_gives_up_when_told_to() {
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        for name in ["a", "b", "c", "d"] {
            fs::write(tmp.path().join("cur").join(format!("{name}:2,S")), "x").unwrap();
        }
        let asked = std::cell::Cell::new(0);
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() > 2
        };
        let err = scan_sized_until(tmp.path(), &stop).unwrap_err();
        assert!(err.is::<Stopped>(), "{err:#}");
        assert_eq!(asked.get(), 3, "asked once a file, up to the stop");
        assert_eq!(scan_sized_until(tmp.path(), &|| false).unwrap().len(), 4);
    }

    #[test]
    fn flags_from_filename() {
        let f = Flags::from_filename("1234.abc.host:2,FS");
        assert!(f.seen && f.flagged);
        assert!(!f.deleted && !f.answered && !f.draft);
        assert_eq!(Flags::from_filename("1234.abc.host"), Flags::default());
    }

    #[test]
    fn flags_roundtrip_info() {
        let f = Flags {
            seen: true,
            flagged: true,
            deleted: true,
            ..Default::default()
        };
        assert_eq!(f.to_info(), ":2,FST");
        assert_eq!(Flags::from_filename(&format!("x{}", f.to_info())), f);
    }

    #[test]
    fn size_comes_from_name_when_present() {
        assert_eq!(size_from_name("12.rmut,S=345:2,S"), Some(345));
        assert_eq!(size_from_name("12.rmut,S=345"), Some(345));
        assert_eq!(size_from_name("1234.abc.host:2,S"), None);
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        fs::write(tmp.path().join("cur/9.rmut,S=777:2,S"), "tiny").unwrap();
        let files = scan(tmp.path()).unwrap();
        assert_eq!(files[0].size, 777);
    }

    #[test]
    fn replace_content_swaps_whole_files_and_follows_links() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        let msg = tmp.path().join("cur/1.host:2,S");
        fs::write(&msg, "Subject: old\n\nx\n").unwrap();
        fs::set_permissions(&msg, fs::Permissions::from_mode(0o640)).unwrap();
        replace_content(&msg, b"Subject: new\n\nx\n").unwrap();
        assert_eq!(fs::read_to_string(&msg).unwrap(), "Subject: new\n\nx\n");
        let mode = fs::metadata(&msg).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640, "the message keeps its mode");
        assert_eq!(fs::read_dir(tmp.path().join("tmp")).unwrap().count(), 0);
        // Through a link (the notmuch view): the message changes, the
        // link stays a link.
        let view = tempfile::tempdir().unwrap();
        make_maildir(view.path());
        let link = view.path().join("cur/0001.1.host:2,S");
        std::os::unix::fs::symlink(&msg, &link).unwrap();
        replace_content(&link, b"Subject: newer\n\nx\n").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&msg).unwrap(), "Subject: newer\n\nx\n");
    }

    /// What rmut writes into its IMAP cache arrives whole: made in
    /// tmp/ and renamed in, private to us, over a partial if one is
    /// there. (A cut write, from a full disk, is what this guards
    /// against; a test cannot fill the disk, so it holds the way.)
    #[test]
    fn write_whole_goes_through_tmp() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        let msg = tmp.path().join("new/7.rmut,S=10");
        write_whole(&msg, b"X-Rmut-Partial: 1\nSubject: a\n\n").unwrap();
        write_whole(&msg, b"Subject: a\n\nthe whole body\n").unwrap();
        assert_eq!(
            fs::read_to_string(&msg).unwrap(),
            "Subject: a\n\nthe whole body\n"
        );
        let mode = fs::metadata(&msg).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_dir(tmp.path().join("tmp")).unwrap().count(), 0);
        assert!(write_whole(&tmp.path().join("gone/cur/1"), b"x").is_err());
    }

    #[test]
    fn scan_skips_what_is_gone_instead_of_failing() {
        // A dangling link reads like a message another client moved
        // away between read_dir and the stat: skipped, not an error.
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        fs::write(tmp.path().join("cur/1.host:2,S"), "Subject: kept\n\nx\n").unwrap();
        std::os::unix::fs::symlink(tmp.path().join("gone"), tmp.path().join("cur/2.host:2,S"))
            .unwrap();
        let files = scan(tmp.path()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, 17);
    }

    #[test]
    fn scan_rejects_non_maildir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(scan(tmp.path()).is_err());
    }

    #[test]
    fn scan_finds_new_and_cur() {
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        fs::write(tmp.path().join("cur/1.host:2,S"), "Subject: a\n\nx\n").unwrap();
        fs::write(tmp.path().join("new/2.host"), "Subject: b\n\ny\n").unwrap();
        let mut files = scan(tmp.path()).unwrap();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(files.len(), 2);
        assert!(!files[0].is_new && files[0].flags.seen);
        assert!(files[1].is_new);
        assert!(files[0].size > 0);
    }

    #[test]
    fn store_flags_moves_new_to_cur_with_info() {
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        let src = tmp.path().join("new/99.host");
        fs::write(&src, "Subject: a\n\nx\n").unwrap();
        let file = MailFile {
            path: src.clone(),
            is_new: true,
            flags: Flags {
                seen: true,
                ..Default::default()
            },
            size: 14,
        };
        let new_path = store_flags(&file).unwrap();
        assert_eq!(new_path, tmp.path().join("cur/99.host:2,S"));
        assert!(!src.exists());
        assert!(new_path.exists());
    }

    #[test]
    fn store_flags_rewrites_existing_info() {
        let tmp = tempfile::tempdir().unwrap();
        make_maildir(tmp.path());
        let src = tmp.path().join("cur/7.host:2,S");
        fs::write(&src, "x").unwrap();
        let mut file = MailFile {
            path: src.clone(),
            is_new: false,
            flags: Flags::from_filename("7.host:2,S"),
            size: 1,
        };
        file.flags.flagged = true;
        let new_path = store_flags(&file).unwrap();
        assert_eq!(new_path, tmp.path().join("cur/7.host:2,FS"));
        assert!(!src.exists());
    }

    #[test]
    fn discover_finds_children_and_siblings() {
        let tmp = tempfile::tempdir().unwrap();
        let inbox = tmp.path().join("inbox");
        let sent = tmp.path().join("sent");
        let sub = inbox.join(".archive");
        for d in [&inbox, &sent, &sub] {
            make_maildir(d);
        }
        fs::create_dir(tmp.path().join("not-a-maildir")).unwrap();
        let found = discover(&inbox);
        assert!(found.contains(&inbox));
        assert!(found.contains(&sent));
        assert!(found.contains(&sub));
        assert!(!found.iter().any(|p| p.ends_with("not-a-maildir")));
    }
}
