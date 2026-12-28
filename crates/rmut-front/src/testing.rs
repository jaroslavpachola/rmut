//! What the tests here share: a maildir of plain messages, opened.

use rmut_core::config::Config;
use rmut_session::Session;

/// `n` messages from jane@example.com to sam@example.com, read, one a
/// day from 10 March 2024, opened with `config` (its caches kept in
/// the maildir's own temporary directory).
pub(crate) fn session_with(n: usize, config: Config) -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        std::fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    for i in 0..n {
        let text = format!(
            "From: jane@example.com\nTo: sam@example.com\nSubject: m{i}\n\
             Date: Mon, {} Mar 2024 10:00:00 +0000\nMessage-ID: <m{i}@example.com>\n\n\
             body {i}\n",
            10 + i
        );
        std::fs::write(dir.path().join("cur").join(format!("{i:04}.x:2,S")), text).unwrap();
    }
    let mut config = Config {
        cache_dir: Some(dir.path().join(".rmut-cache")),
        data_dir: Some(dir.path().join(".rmut-data")),
        ..config
    };
    // Its own alias file, never the runner's (R143).
    if config.mail.alias_file.is_none() {
        config.mail.alias_file = Some(dir.path().join("aliases").display().to_string());
        config.mail.rules_file = Some(dir.path().join("rules.toml").display().to_string());
    }
    let (session, _) = Session::open(dir.path(), config).unwrap();
    (dir, session)
}

/// [`session_with`] the default config.
pub(crate) fn session(n: usize) -> (tempfile::TempDir, Session) {
    session_with(n, Config::default())
}

#[cfg(test)]
mod tests {
    /// R143: the fixture's aliases are its own, never the alias file
    /// of whoever runs the tests ($RMUT_ALIASES, ~/.mutt/aliases).
    #[test]
    fn the_fixture_keeps_its_aliases_to_itself() {
        let (dir, s) = super::session(0);
        let path = rmut_core::alias::path_for(s.config.mail.alias_file.as_deref());
        assert!(path.is_some_and(|p| p.starts_with(dir.path())));
    }
}
