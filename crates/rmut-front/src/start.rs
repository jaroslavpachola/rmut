//! What a front end opens when it is started with no mailbox named:
//! one answer for the terminal and the window.

use std::path::PathBuf;

use rmut_core::config::Config;
use rmut_session::expand_tilde;

/// Where a mailbox may be found when none was given, in the order
/// rmut tries them. Split out from the environment so it can be
/// tested against a directory of its own.
pub struct MailEnv {
    pub home: Option<PathBuf>,
    pub mail: Option<String>,
    pub user: Option<String>,
}

impl MailEnv {
    pub fn current() -> MailEnv {
        MailEnv {
            home: std::env::var("HOME").ok().map(PathBuf::from),
            mail: std::env::var("MAIL").ok().filter(|m| !m.is_empty()),
            user: std::env::var("USER").ok().filter(|u| !u.is_empty()),
        }
    }
}

/// The mailbox to open with nothing named, looked for in this
/// process's environment; `program` is the name the error's example
/// starts with.
pub fn default_mailbox(config: &Config, program: &str) -> Result<String, String> {
    find_default_mailbox(config, &MailEnv::current(), program)
}

/// The mailbox rmut opens with nothing on the command line: the
/// configured ones first, then where mutt looks. A maildir is one
/// with `cur/`; a directory of maildirs answers with its inbox, since
/// that is what "~/Mail" usually is; an mbox is any existing file,
/// which is what $MAIL and /var/mail/$USER classically are.
pub fn find_default_mailbox(
    config: &Config,
    env: &MailEnv,
    program: &str,
) -> Result<String, String> {
    let mut tried: Vec<String> = Vec::new();
    let maildir = |path: PathBuf, tried: &mut Vec<String>| -> Option<String> {
        if path.join("cur").is_dir() {
            return Some(path.display().to_string());
        }
        // A directory of maildirs (mutt's $folder): take its inbox.
        for name in ["inbox", "INBOX", "Inbox"] {
            let inbox = path.join(name);
            if inbox.join("cur").is_dir() {
                return Some(inbox.display().to_string());
            }
        }
        tried.push(path.display().to_string());
        None
    };
    for mailbox in &config.mail.mailboxes {
        if mailbox.starts_with("imap:") {
            return Ok(mailbox.clone());
        }
        if let Some(found) = maildir(expand_tilde(mailbox), &mut tried) {
            return Ok(found);
        }
    }
    if let Some(folder) = &config.mail.folder {
        if folder.starts_with("imap:") {
            return Ok(folder.clone());
        }
        if let Some(found) = maildir(expand_tilde(folder), &mut tried) {
            return Ok(found);
        }
    }
    // $MAIL is classically an mbox file, and rmut reads those too.
    if let Some(mail) = &env.mail {
        let path = expand_tilde(mail);
        if path.is_file() {
            return Ok(mail.clone());
        }
        if let Some(found) = maildir(path, &mut tried) {
            return Ok(found);
        }
    }
    if let Some(home) = &env.home {
        for name in ["Maildir", "Mail", "mail"] {
            if let Some(found) = maildir(home.join(name), &mut tried) {
                return Ok(found);
            }
        }
    }
    if let Some(user) = &env.user {
        for dir in ["/var/mail", "/var/spool/mail"] {
            let spool = PathBuf::from(dir).join(user);
            if spool.is_file() {
                return Ok(spool.display().to_string());
            }
            tried.push(spool.display().to_string());
        }
    }
    Err(format!(
        "no mailbox found. Give one ({program} ~/Mail/inbox), set [mail] mailboxes \
         in ~/.config/rmut/config.toml, or point $MAIL at one.\n\
         Looked in: {}\n\
         A maildir is a directory with cur/, new/ and tmp/ in it:\n\
         \tmkdir -p ~/Mail/inbox/{{cur,new,tmp}} && {program} ~/Mail/inbox",
        tried.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maildir(at: &std::path::Path) {
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(at.join(sub)).unwrap();
        }
    }

    #[test]
    fn default_mailbox_looks_where_mutt_looks() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env = |mail: Option<&str>| MailEnv {
            home: Some(home.clone()),
            mail: mail.map(String::from),
            user: Some("nobody".into()),
        };
        let find = |cfg: &Config, mail: Option<&str>| find_default_mailbox(cfg, &env(mail), "rmut");
        let cfg = Config::default();

        // Nothing at all: an error naming what was tried.
        let err = find(&cfg, None).unwrap_err();
        assert!(err.contains("no mailbox found"), "{err}");
        assert!(err.contains("Maildir"), "{err}");

        // ~/Mail is a directory of maildirs (mutt's $folder): its
        // inbox is the answer.
        maildir(&home.join("Mail/inbox"));
        assert_eq!(
            find(&cfg, None).unwrap(),
            home.join("Mail/inbox").display().to_string()
        );

        // ~/Maildir, being a maildir itself, comes first.
        maildir(&home.join("Maildir"));
        assert_eq!(
            find(&cfg, None).unwrap(),
            home.join("Maildir").display().to_string()
        );

        // $MAIL wins over both, and may be an mbox file.
        let spool = tmp.path().join("spool");
        std::fs::write(&spool, "From x\n").unwrap();
        let spool = spool.display().to_string();
        assert_eq!(find(&cfg, Some(&spool)).unwrap(), spool);

        // A configured mailbox wins over everything, imap: included.
        let mut cfg = Config::default();
        cfg.mail.mailboxes = vec!["imap:work/INBOX".into()];
        assert_eq!(find(&cfg, Some(&spool)).unwrap(), "imap:work/INBOX");
    }
}
