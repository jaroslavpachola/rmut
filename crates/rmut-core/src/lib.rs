pub mod addresses;
pub mod alias;
pub mod command;
pub mod compose;
pub mod config;
pub mod flowed;
pub mod format;
pub mod hdrcache;
pub mod html;
pub mod imap;
pub mod links;
pub mod mailcap;
pub mod maildir;
pub mod mailto;
pub mod markdown;
pub mod mbox;
pub mod message;
pub mod muttrc;
pub mod named;
pub mod net;
pub mod notice;
pub mod pattern;
pub mod pgp;
pub mod remote;
pub mod rfc2047;
pub mod rules;
pub mod scratch;
pub mod smtp;
pub mod thread;

#[cfg(test)]
mod testserver;

/// `s` as one word for `sh`: in single quotes, a quote inside it
/// closed, escaped and reopened. What every command line built here
/// with a path or a word in it goes through.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_quoted_word_comes_back_from_sh_as_it_was() {
        for word in ["plain", "two words", "it's", "$HOME `x` \\ \"", "''", ""] {
            let out = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("printf %s {}", super::shell_quote(word)))
                .output()
                .unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), word);
        }
    }
}
