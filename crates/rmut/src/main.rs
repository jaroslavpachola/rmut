mod app;
mod batch;
mod theme;
mod ui;

use std::io::IsTerminal as _;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};

use crate::app::App;

const USAGE: &str =
    "usage: rmut [-R] [-e CMD]... [-p|-y] [-z|-Z] [-f MAILBOX | MAILBOX | mailto:URL]
       rmut -s SUBJECT [-c CC] [-b BCC] [-a FILE]... [-i FILE] [-e CMD]... -- ADDR...
       rmut --export PATTERN [--no-body] [-o FILE] [--format jsonl|md] [-e CMD]... [-f MAILBOX]
       rmut --learn-addresses [-e CMD]... [-f MAILBOX]
       rmut --import-muttrc [-w] [MUTTRC]   (-V version, -h help)

Reading:
-R  open the mailbox read-only: nothing is written, not even read marks
-f  the mailbox to open (the same as the positional argument)
-p  open the postponed picker
-y  open the mailbox list
-z  exit 1 instead of starting when the mailbox is empty
-Z  exit 1 instead of starting when there is no new mail
-e  run a config command before the first draw, as `:` would; repeatable

Opens the given maildir, mbox, or IMAP folder (INBOX when FOLDER is
omitted; the account comes from [[accounts]] in the config), or falls
back to the first configured mailbox, $MAIL, or ~/Maildir. A mailto:
URL opens a prefilled draft instead, which is what a desktop mail
handler is passed.
Config: $RMUT_CONFIG or ~/.config/rmut/config.toml.

Sending without the TUI (identity, SMTP or sendmail from the config):
-s  subject; giving it (or -c/-b/-a/-i, or a bare --) means send mode
-c  Cc, -b Bcc, -a attach a file (repeatable), -i read the body from a
    file instead of stdin
The body is stdin, the recipients are the remaining arguments, and -e
applies config settings (bind/macro/exec need the TUI and are ignored).
The exit code says whether the message went out.

Exporting without the TUI (read-only: no flag changes, no sync):
--export  write the messages PATTERN matches (a limit pattern; `all`
          for every one) from the mailbox, in the index's order
-o        write to FILE (readable by its owner only) instead of
          stdout
--format  jsonl (the default: one JSON object per message, with
          message_id, mailbox, file, uid, date, timestamp, from, to,
          cc, subject, status, list, label, attachments, body) or md
--no-body leave out body and attachments: only the headers, so on
          IMAP no message is downloaded (beyond what a ~b/~B pattern
          has to read to match)
The body is the decoded text, HTML as text, without quoting or the
signature; encrypted mail is not decrypted. The count goes to stderr.

--learn-addresses fills the address history (what Tab at To finds
people by) from your sent mail: the To, Cc and Bcc of every message
in MAILBOX, else [mail] sent, else the first account's Sent folder.
Only the headers are read; run again, it counts nothing twice.

--import-muttrc translates a muttrc (default ~/.muttrc or
~/.mutt/muttrc) into rmut TOML on stdout, for review and saving as
the config; directives with no rmut equivalent become comments.
-w saves it straight to ~/.config/rmut/config.toml instead, creating
the directory and refusing to overwrite what is already there.";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("rmut: {err:#}");
            ExitCode::FAILURE
        }
    }
}

/// Everything the command line can say, before any of it is acted on.
#[derive(Default)]
struct Cli {
    spec: Option<String>,
    read_only: bool,
    import: bool,
    /// `-w` with --import-muttrc: save it instead of printing it.
    write: bool,
    /// `-e`, in the order given.
    commands: Vec<String>,
    subject: Option<String>,
    cc: Option<String>,
    bcc: Option<String>,
    attach: Vec<PathBuf>,
    include: Option<PathBuf>,
    recipients: Vec<String>,
    postponed: bool,
    folders: bool,
    exit_if_empty: bool,
    exit_unless_new: bool,
    /// Set when a positional was a mailto: URL.
    mailto: Option<rmut_core::mailto::Mailto>,
    /// -s/-c/-b/-a/-i, or a bare `--`: send instead of opening a mailbox.
    send_mode: bool,
    /// `--export PATTERN`: write the matches out instead of opening.
    export: Option<String>,
    /// `-o FILE` with --export.
    output: Option<PathBuf>,
    /// `--format` with --export.
    format: Option<String>,
    /// `--no-body` with --export.
    no_body: bool,
    /// `--learn-addresses`: fill the address history from the Sent
    /// folder instead of opening.
    learn: bool,
}

/// What the command line asks for: a run, or only the usage or the
/// version printed (which `run` does, so the parser has no output).
enum Parsed {
    Run(Box<Cli>),
    Help,
    Version,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Parsed> {
    let mut cli = Cli::default();
    let mut positional: Vec<String> = Vec::new();
    let mut args = args.peekable();
    let mut only_positional = false;
    while let Some(arg) = args.next() {
        if only_positional {
            positional.push(arg);
            continue;
        }
        // A value-taking option, given as -s SUBJ or -sSUBJ.
        let mut value = |flag: &str| -> Result<String> {
            match arg.strip_prefix(flag).filter(|rest| !rest.is_empty()) {
                Some(rest) => Ok(rest.to_string()),
                None => args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("{flag} needs an argument\n{USAGE}")),
            }
        };
        match arg.as_str() {
            "--" => {
                only_positional = true;
                cli.send_mode = true;
            }
            "-R" | "--read-only" => cli.read_only = true,
            "-p" => cli.postponed = true,
            "-y" => cli.folders = true,
            "-z" => cli.exit_if_empty = true,
            "-Z" => cli.exit_unless_new = true,
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "--import-muttrc" => cli.import = true,
            "--export" => cli.export = Some(value("--export")?),
            "--format" => cli.format = Some(value("--format")?),
            "--no-body" => cli.no_body = true,
            "--learn-addresses" => cli.learn = true,
            "-w" | "--write" => cli.write = true,
            _ if arg.starts_with("-e") => cli.commands.push(value("-e")?),
            _ if arg.starts_with("-f") => cli.spec = Some(value("-f")?),
            _ if arg.starts_with("-o") => cli.output = Some(expand_tilde(&value("-o")?)),
            _ if arg.starts_with("-s") => {
                cli.subject = Some(value("-s")?);
                cli.send_mode = true;
            }
            _ if arg.starts_with("-c") => {
                cli.cc = Some(value("-c")?);
                cli.send_mode = true;
            }
            _ if arg.starts_with("-b") => {
                cli.bcc = Some(value("-b")?);
                cli.send_mode = true;
            }
            _ if arg.starts_with("-a") => {
                cli.attach.push(expand_tilde(&value("-a")?));
                cli.send_mode = true;
            }
            _ if arg.starts_with("-i") => {
                cli.include = Some(expand_tilde(&value("-i")?));
                cli.send_mode = true;
            }
            _ if arg.starts_with('-') && arg.len() > 1 => {
                bail!("unknown option {arg}\n{USAGE}")
            }
            _ => positional.push(arg),
        }
    }
    // A mailto: URL is a draft to open, not a mailbox and not a
    // recipient list: it is what a desktop handler hands over.
    if let Some(url) = positional.first()
        && let Some(parsed) = rmut_core::mailto::parse(url)
    {
        cli.mailto = Some(parsed);
        return Ok(Parsed::Run(Box::new(cli)));
    }
    if cli.export.is_some() && cli.send_mode {
        bail!("--export reads mail; it does not take -s/-c/-b/-a/-i or --\n{USAGE}");
    }
    if cli.learn && (cli.send_mode || cli.export.is_some()) {
        bail!("--learn-addresses reads the Sent folder; it takes only -f and -e\n{USAGE}");
    }
    if (cli.output.is_some() || cli.format.is_some() || cli.no_body) && cli.export.is_none() {
        bail!("-o, --format and --no-body go with --export\n{USAGE}");
    }
    if cli.send_mode {
        cli.recipients = positional;
    } else if let Some(first) = positional.into_iter().next() {
        if cli.spec.is_none() {
            cli.spec = Some(first);
        } else {
            bail!("too many arguments\n{USAGE}");
        }
    }
    Ok(Parsed::Run(Box::new(cli)))
}

fn run() -> Result<ExitCode> {
    let cli = match parse_args(std::env::args().skip(1))? {
        Parsed::Run(cli) => *cli,
        Parsed::Help => {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        Parsed::Version => {
            println!("rmut {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
    };
    // Until the full screen takes the terminal, a password_command can
    // use it: `pass` and a terminal pinentry ask there, in the open.
    rmut_core::config::let_commands_prompt(true);
    if cli.import {
        return import_muttrc(cli.spec.as_deref(), cli.write);
    }
    let (mut config, config_warning) = rmut_core::config::load_default();
    // +x / =x in any configured mailbox becomes a real name once,
    // here, so nothing downstream has to know about $folder.
    config.expand_folders();
    // mutt's $tmpdir: everything that makes a temporary file asks the
    // standard library, which reads $TMPDIR. Set once, before any
    // thread exists, which is what makes the write sound.
    if let Some(tmpdir) = &config.mail.tmpdir {
        let dir = rmut_session::expand_tilde(tmpdir);
        // SAFETY: single-threaded this early; no other thread reads
        // the environment while it is written.
        unsafe { std::env::set_var("TMPDIR", &dir) };
    }
    if cli.send_mode {
        return send_batch(&mut config, &cli);
    }
    if let Some(pattern) = &cli.export {
        return export(config, &cli, pattern);
    }
    if cli.learn {
        return learn(config, &cli);
    }
    let spec = match cli.spec.clone() {
        Some(s) => s,
        None => default_mailbox(&config)?,
    };
    // Weekly at most: drop header caches of vanished maildirs.
    rmut_core::hdrcache::sweep();

    let opened = App::open_spec(&spec, config);
    eprint!("\r\x1b[K"); // clear the leftover progress line
    let mut app = opened?;
    // mutt's -z / -Z: report through the exit code without starting.
    if cli.exit_if_empty && app.session.msgs.is_empty() {
        return Ok(ExitCode::FAILURE);
    }
    if cli.exit_unless_new && app.session.new_count() == 0 {
        return Ok(ExitCode::FAILURE);
    }
    app.session.set_read_only_session(cli.read_only);
    if let Some(warning) = config_warning {
        app.note(warning);
    }
    // mutt's folder-hook, for the mailbox rmut started on; -e below
    // still has the last word.
    app.session.run_folder_hooks();
    for command in &cli.commands {
        app.run_startup_command(command);
    }
    if let Some(mailto) = &cli.mailto {
        app.start_mailto(mailto);
    } else if cli.postponed {
        app.open_postponed();
    } else if cli.folders {
        app.open_folders();
    }
    // ratatui::init() panics without one; say it plainly instead.
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        bail!("rmut needs a terminal (use -s ... to send from a script)");
    }
    // The screen is the UI's from here: a command asking on it would
    // fight the UI for the keys.
    rmut_core::config::let_commands_prompt(false);
    let terminal = ratatui::init();
    // A paste is text, not keys. A panic turns it off on the way
    // out, before ratatui's own hook gives the screen back.
    app::bracketed_paste(true);
    let restore = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        app::bracketed_paste(false);
        restore(info);
    }));
    let result = app.run(terminal);
    // After SIGHUP the terminal is gone: restoring it only fails (and
    // eprintln panics on it), and nobody is there to read a note or
    // whatever error the loop ended on.
    if rmut_front::signals::hung_up() {
        return Ok(ExitCode::SUCCESS);
    }
    app::bracketed_paste(false);
    ratatui::restore();
    // Trouble with a message held by $undo_send and sent on the way
    // out: the status line is gone by now, so say it here.
    for note in &app.exit_notes {
        eprintln!("rmut: {note}");
    }
    result.map(|()| ExitCode::SUCCESS)
}

/// `-s`/`-a`/`--`: build the message from the command line and submit
/// it, with no terminal work at all.
fn send_batch(config: &mut rmut_core::config::Config, cli: &Cli) -> Result<ExitCode> {
    // -e still applies, for the config half a send can honor
    // (identity, sendmail, copy); the rest needs a running TUI.
    apply_commands(config, &cli.commands)?;
    let out = batch::Outgoing {
        to: cli.recipients.join(", "),
        cc: cli.cc.clone(),
        bcc: cli.bcc.clone(),
        subject: cli.subject.clone().unwrap_or_default(),
        body: batch::read_body(cli.include.as_deref())?,
        attachments: cli.attach.clone(),
    };
    let note = batch::send(config, &out)?;
    eprintln!("rmut: {note}");
    Ok(ExitCode::SUCCESS)
}

/// `-e` without the TUI: the config settings apply, and bind, macro
/// and exec, which need a running screen, are ignored.
fn apply_commands(config: &mut rmut_core::config::Config, commands: &[String]) -> Result<()> {
    for line in commands {
        for cmd in rmut_core::command::parse(line).map_err(|e| anyhow::anyhow!("{e}"))? {
            rmut_core::command::apply(config, &cmd).map_err(|e| anyhow::anyhow!("{e}"))?;
        }
    }
    config.expand_folders();
    Ok(())
}

/// `--export`: open the mailbox, take what the pattern matches, and
/// write it out, with no terminal work and nothing written back.
fn export(mut config: rmut_core::config::Config, cli: &Cli, pattern: &str) -> Result<ExitCode> {
    use rmut_session::export::{Format, render};
    let format = match cli.format.as_deref() {
        None => Format::Jsonl,
        Some(name) => Format::parse(name)
            .ok_or_else(|| anyhow::anyhow!("--format is jsonl or md, not {name}"))?,
    };
    apply_commands(&mut config, &cli.commands)?;
    let spec = match cli.spec.clone() {
        Some(s) => s,
        None => default_mailbox(&config)?,
    };
    // The open's progress, where someone is watching; a pipe or a
    // cron log gets the count alone.
    let tty = std::io::stderr().is_terminal();
    let progress = Box::new(move |line: &str| {
        if tty {
            eprint!("\r\x1b[K{line}");
        }
    });
    let opened = rmut_session::Session::open_spec(&spec, config, progress);
    if tty {
        eprint!("\r\x1b[K");
    }
    let (mut session, _warnings) = opened.with_context(|| format!("cannot open {spec}"))?;
    session.set_read_only_session(true);
    let records = session.export(pattern, !cli.no_body)?;
    let text = render(&records, format);
    // The record went out with an empty body and an error field.
    for r in records.iter().filter(|r| r.error.is_some()) {
        eprintln!(
            "rmut: body left out of {} ({}): {}",
            r.message_id.as_deref().unwrap_or("a message"),
            r.subject,
            r.error.as_deref().unwrap_or_default()
        );
    }
    match &cli.output {
        Some(path) => {
            // Written beside the target and renamed over it, so a
            // failure leaves the last good export, not half of one.
            let tmp = path.with_file_name(format!(
                ".{}.rmut-tmp",
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ));
            let _ = std::fs::remove_file(&tmp);
            write_private(&tmp, &text)?;
            std::fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))?;
            eprintln!(
                "rmut: exported {} message(s) to {}",
                records.len(),
                path.display()
            );
        }
        None => {
            use std::io::Write as _;
            std::io::stdout()
                .write_all(text.as_bytes())
                .context("writing the export")?;
            eprintln!("rmut: exported {} message(s)", records.len());
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The folder --learn-addresses reads: the one named, else
/// `[mail] sent`, else the first IMAP account's Sent folder.
fn learn_spec(config: &rmut_core::config::Config, named: Option<&str>) -> Result<String> {
    if let Some(spec) = named {
        return Ok(spec.to_string());
    }
    if let Some(sent) = config.mail.sent.as_deref().filter(|s| !s.trim().is_empty()) {
        return Ok(sent.to_string());
    }
    if let Some(account) = config.accounts.iter().find(|a| a.imap_host.is_some()) {
        return Ok(format!("imap:{}/{}", account.name, account.sent_folder));
    }
    bail!("which folder holds your sent mail? name it with -f, or set [mail] sent")
}

/// `--learn-addresses`: open the Sent folder read-only and fill the
/// address history from what its messages went to.
fn learn(mut config: rmut_core::config::Config, cli: &Cli) -> Result<ExitCode> {
    apply_commands(&mut config, &cli.commands)?;
    let spec = learn_spec(&config, cli.spec.as_deref())?;
    let tty = std::io::stderr().is_terminal();
    let progress = Box::new(move |line: &str| {
        if tty {
            eprint!("\r\x1b[K{line}");
        }
    });
    let opened = rmut_session::Session::open_spec(&spec, config, progress);
    if tty {
        eprint!("\r\x1b[K");
    }
    let (mut session, _warnings) = opened.with_context(|| format!("cannot open {spec}"))?;
    session.set_read_only_session(true);
    let learned = session.learn_addresses_here()?;
    eprintln!(
        "rmut: learned {} address(es) from {} message(s) in {spec}",
        learned.addresses, learned.messages
    );
    Ok(ExitCode::SUCCESS)
}

/// Translate a muttrc to rmut TOML on stdout (nothing is written).
fn import_muttrc(path: Option<&str>, write: bool) -> Result<ExitCode> {
    let path = match path {
        Some(p) => expand_tilde(p),
        None => {
            let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
            [home.join(".muttrc"), home.join(".mutt/muttrc")]
                .into_iter()
                .find(|p| p.exists())
                .ok_or_else(|| anyhow::anyhow!("no ~/.muttrc or ~/.mutt/muttrc; pass a path"))?
        }
    };
    let import = rmut_core::muttrc::import_file(&path)?;
    // A muttrc that names its own alias_file keeps it: rmut reads
    // that file, so an import neither copies nor rewrites it.
    let keeps_alias_file = import.alias_file.is_some();
    let alias_path = rmut_core::alias::path_for(import.alias_file.as_deref());
    if write {
        let target = rmut_core::config::path()
            .ok_or_else(|| anyhow::anyhow!("no $HOME, so no config path to write to"))?;
        let aliases = alias_path
            .clone()
            .filter(|_| !import.aliases.is_empty() && !keeps_alias_file);
        // Both targets are checked before either is written, so a
        // half-done import cannot happen.
        for t in [Some(&target), aliases.as_ref()].into_iter().flatten() {
            if t.exists() {
                bail!(
                    "{} already exists: move it aside, or redirect the output instead",
                    t.display()
                );
            }
            if let Some(dir) = t.parent() {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("creating {}", dir.display()))?;
            }
        }
        write_private(&target, &import.toml)?;
        eprintln!("rmut: wrote {}", target.display());
        if let Some(aliases) = aliases {
            // mutt's own format, so the lines go across as they are.
            let text = import.aliases.join("\n") + "\n";
            write_private(&aliases, &text)?;
            eprintln!(
                "rmut: wrote {} ({} alias(es))",
                aliases.display(),
                import.aliases.len()
            );
        }
    } else {
        print!("{}", import.toml);
        // Printed, not written: the aliases come along as a
        // comment block naming the file they belong in.
        if let Some(target) = &alias_path {
            print!(
                "{}",
                rmut_core::muttrc::alias_block(&import.aliases, target)
            );
        }
        // Printed at a terminal, so nothing was captured: say where it
        // was meant to go rather than leaving it scrolled off.
        if std::io::stdout().is_terminal() {
            let target = rmut_core::config::path().unwrap_or_default();
            eprintln!(
                "rmut: nothing written. `rmut --import-muttrc -w` saves it to {}, \
                 or redirect the output yourself.",
                target.display()
            );
        }
    }
    if write && keeps_alias_file && !import.aliases.is_empty() {
        eprintln!(
            "rmut: {} alias line(s) were in the muttrc itself; add them to {}",
            import.aliases.len(),
            alias_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        );
    }
    if !write && !import.aliases.is_empty() {
        eprintln!(
            "rmut: {} alias line(s) found; see the comment block in the output",
            import.aliases.len()
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// Write a file only its owner can read: an imported config carries
/// whatever `set imap_pass` held, and an alias file is nobody else's
/// business either.
fn write_private(path: &std::path::Path, text: &str) -> Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .with_context(|| format!("writing {}", path.display()))?;
    file.write_all(text.as_bytes())
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn expand_tilde(input: &str) -> PathBuf {
    if let Some(rest) = input.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(input)
}

/// Where a mailbox may be found when none was given, in the order
/// rmut tries them. Split out from the environment so it can be
/// tested against a directory of its own.
struct MailEnv {
    home: Option<PathBuf>,
    mail: Option<String>,
    user: Option<String>,
}

impl MailEnv {
    fn current() -> MailEnv {
        MailEnv {
            home: std::env::var("HOME").ok().map(PathBuf::from),
            mail: std::env::var("MAIL").ok().filter(|m| !m.is_empty()),
            user: std::env::var("USER").ok().filter(|u| !u.is_empty()),
        }
    }
}

fn default_mailbox(config: &rmut_core::config::Config) -> Result<String> {
    find_default_mailbox(config, &MailEnv::current())
}

/// The mailbox rmut opens with nothing on the command line: the
/// configured ones first, then where mutt looks. A maildir is one
/// with `cur/`; a directory of maildirs answers with its inbox, since
/// that is what "~/Mail" usually is; an mbox is any existing file,
/// which is what $MAIL and /var/mail/$USER classically are.
fn find_default_mailbox(config: &rmut_core::config::Config, env: &MailEnv) -> Result<String> {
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
    bail!(
        "no mailbox found. Give one (rmut ~/Mail/inbox), set [mail] mailboxes \
         in ~/.config/rmut/config.toml, or point $MAIL at one.\n\
         Looked in: {}\n\
         A maildir is a directory with cur/, new/ and tmp/ in it:\n\
         \tmkdir -p ~/Mail/inbox/{{cur,new,tmp}} && rmut ~/Mail/inbox\n{USAGE}",
        tried.join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Parsed> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    fn run_of(args: &[&str]) -> Cli {
        match parse(args) {
            Ok(Parsed::Run(cli)) => *cli,
            Ok(_) => panic!("{args:?}: not a run"),
            Err(err) => panic!("{args:?}: {err}"),
        }
    }

    fn refusal(args: &[&str]) -> String {
        match parse(args) {
            Err(err) => err.to_string(),
            Ok(_) => panic!("{args:?} was taken"),
        }
    }

    /// The command line, mutt's way: values joined or apart, send
    /// mode from its options or `--`, a mailto: URL as a draft, and
    /// the combinations that make no sense refused with the usage.
    #[test]
    fn the_command_line_parses_as_mutt_reads_it() {
        assert!(matches!(parse(&["-h", "--bogus"]), Ok(Parsed::Help)));
        assert!(matches!(parse(&["--version"]), Ok(Parsed::Version)));

        let joined = run_of(&["-sLunch", "sam@example.com"]);
        let apart = run_of(&["-s", "Lunch", "sam@example.com"]);
        for cli in [joined, apart] {
            assert_eq!(cli.subject.as_deref(), Some("Lunch"));
            assert!(cli.send_mode);
            assert_eq!(cli.recipients, ["sam@example.com"]);
        }

        let cli = run_of(&["-e", "set sort=date", "-eset beep=no", "-R", "~/Mail/work"]);
        assert_eq!(cli.commands, ["set sort=date", "set beep=no"]);
        assert!(cli.read_only && !cli.send_mode);
        assert_eq!(cli.spec.as_deref(), Some("~/Mail/work"));

        let cli = run_of(&["--", "-ann@example.com"]);
        assert!(cli.send_mode);
        assert_eq!(cli.recipients, ["-ann@example.com"], "-- ends the options");

        let cli = run_of(&["mailto:jane@example.com?subject=hi"]);
        assert!(cli.mailto.is_some() && cli.spec.is_none());

        assert!(refusal(&["-s"]).contains("-s needs an argument"));
        assert!(refusal(&["--bogus"]).contains("unknown option --bogus"));
        assert!(refusal(&["--export", "~d<1w", "-s", "x"]).contains("--export reads mail"));
        assert!(refusal(&["-o", "out.json"]).contains("go with --export"));
        assert!(refusal(&["-f", "one", "two"]).contains("too many arguments"));

        let cli = run_of(&["--learn-addresses", "-f", "~/Mail/Sent"]);
        assert!(cli.learn && !cli.send_mode);
        assert_eq!(cli.spec.as_deref(), Some("~/Mail/Sent"));
        assert!(refusal(&["--learn-addresses", "-s", "x"]).contains("--learn-addresses reads"));
        assert!(
            refusal(&["--learn-addresses", "--export", "all"]).contains("--learn-addresses reads")
        );
    }

    /// R130: --learn-addresses reads the folder named, else
    /// `[mail] sent`, else the first IMAP account's Sent folder.
    #[test]
    fn learning_reads_the_sent_folder() {
        assert!(learn_spec(&rmut_core::config::Config::default(), None).is_err());
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(
            &path,
            "[[accounts]]\nname = \"work\"\nuser = \"jane\"\nimap_host = \"imap.example.com\"\nsent_folder = \"Sent Items\"\n",
        )
        .unwrap();
        let (mut config, warning) = rmut_core::config::load_from(&path);
        assert!(warning.is_none(), "{warning:?}");
        assert_eq!(learn_spec(&config, None).unwrap(), "imap:work/Sent Items");
        config.mail.sent = Some("/home/jane/Mail/Sent".into());
        assert_eq!(learn_spec(&config, None).unwrap(), "/home/jane/Mail/Sent");
        assert_eq!(learn_spec(&config, Some("=Old")).unwrap(), "=Old");
    }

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
        let cfg = rmut_core::config::Config::default();

        // Nothing at all: an error naming what was tried.
        let err = find_default_mailbox(&cfg, &env(None))
            .unwrap_err()
            .to_string();
        assert!(err.contains("no mailbox found"), "{err}");
        assert!(err.contains("Maildir"), "{err}");

        // ~/Mail is a directory of maildirs (mutt's $folder): its
        // inbox is the answer.
        maildir(&home.join("Mail/inbox"));
        assert_eq!(
            find_default_mailbox(&cfg, &env(None)).unwrap(),
            home.join("Mail/inbox").display().to_string()
        );

        // ~/Maildir, being a maildir itself, comes first.
        maildir(&home.join("Maildir"));
        assert_eq!(
            find_default_mailbox(&cfg, &env(None)).unwrap(),
            home.join("Maildir").display().to_string()
        );

        // $MAIL wins over both, and may be an mbox file.
        let spool = tmp.path().join("spool");
        std::fs::write(&spool, "From x\n").unwrap();
        let spool = spool.display().to_string();
        assert_eq!(
            find_default_mailbox(&cfg, &env(Some(&spool))).unwrap(),
            spool
        );

        // A configured mailbox wins over everything, imap: included.
        let mut cfg = rmut_core::config::Config::default();
        cfg.mail.mailboxes = vec!["imap:work/INBOX".into()];
        assert_eq!(
            find_default_mailbox(&cfg, &env(Some(&spool))).unwrap(),
            "imap:work/INBOX"
        );
    }
}
