//! Logic tests, off the pty.
//!
//! These used to be scenarios: a terminal, a screen scrape, and an
//! assertion on the words that came back. What they were really about
//! is what an operation does to a mailbox, which is a value now, so
//! they ask for it directly. The pty suite keeps what only it can
//! test: the keys, the drawing, and the paths that go all the way out
//! through sendmail, IMAP and gpg.

use std::fs;
use std::path::{Path, PathBuf};

use rmut_core::config::Config;
use rmut_core::notice::{Log, Notice};

use crate::{
    Answer, Ask, FrontOp, Function, Key, KeyAsk, LineAsk, Outcome, PatternOp, Session, SortKey,
    subject_key, wrap_order,
};

/// A mailbox on disk and a session over it, with everything the
/// session says recorded.
struct Fixture {
    /// Kept for its Drop: the mailbox lives as long as the fixture.
    _dir: tempfile::TempDir,
    session: Session,
    log: Log,
}

impl Fixture {
    /// A mailbox holding one message per subject, oldest first, in
    /// `cur` (read once, like mail that has been seen at least by the
    /// delivery), plus whatever the config says.
    fn with_config(subjects: &[&str], config: Config) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        for (i, subject) in subjects.iter().enumerate() {
            write_message(dir.path(), i, subject, None);
        }
        let (mut session, warnings) = open_here(dir.path(), config).unwrap();
        assert_eq!(warnings, Vec::<String>::new(), "clean open");
        let log = Log::default();
        session.install_notices(Box::new(log.clone()));
        Fixture {
            _dir: dir,
            session,
            log,
        }
    }

    fn new(subjects: &[&str]) -> Fixture {
        Fixture::with_config(subjects, Config::default())
    }

    /// The subjects as the index has them, in order.
    fn subjects(&self) -> Vec<String> {
        self.session
            .visible
            .iter()
            .map(|&i| self.session.msgs[i].env.subject.clone())
            .collect()
    }

    /// Put the cursor on the message with this subject.
    fn select(&mut self, subject: &str) {
        let at = self
            .subjects()
            .iter()
            .position(|s| s == subject)
            .unwrap_or_else(|| panic!("no message {subject:?} on screen"));
        self.session.select(at);
    }

    fn tag(&mut self, subject: &str) {
        let path = self.path_of(subject);
        for m in &mut self.session.msgs {
            if m.env.file.path == path {
                m.env.tagged = true;
            }
        }
    }

    fn path_of(&self, subject: &str) -> PathBuf {
        self.session
            .msgs
            .iter()
            .find(|m| m.env.subject == subject)
            .unwrap_or_else(|| panic!("no message {subject:?}"))
            .env
            .file
            .path
            .clone()
    }

    fn is_deleted(&self, subject: &str) -> bool {
        self.session
            .msgs
            .iter()
            .find(|m| m.env.subject == subject)
            .is_some_and(|m| m.env.file.flags.deleted)
    }

    fn is_tagged(&self, subject: &str) -> bool {
        self.session
            .msgs
            .iter()
            .find(|m| m.env.subject == subject)
            .is_some_and(|m| m.env.tagged)
    }

    /// Answer the question the session just asked, and hand back the
    /// next one.
    fn answer_line(&mut self, ask: Option<Ask>, input: &str) -> Option<Ask> {
        let what = line_ask(ask.expect("a question was asked"));
        let next = self.session.answer(Answer::Line(what, input));
        self.sent();
        next
    }

    fn answer_key(&mut self, ask: Option<Ask>, key: char) -> Option<Ask> {
        let what = key_ask(ask.expect("a question was asked"));
        let next = self.session.answer(Answer::Key(what, Key::Char(key)));
        self.sent();
        next
    }

    /// Enter at a y/n question: whichever way the quadoption leans.
    fn answer_enter(&mut self, ask: Option<Ask>) -> Option<Ask> {
        let what = key_ask(ask.expect("a question was asked"));
        let next = self.session.answer(Answer::Key(what, Key::Enter));
        self.sent();
        next
    }

    /// Send the draft in hand, as the session does: on a thread,
    /// waited for here.
    fn send_draft(&mut self) -> Option<Ask> {
        let next = self.session.send_draft();
        self.sent();
        next
    }

    /// Wait for a send out on its thread to come back, as a front
    /// end's ticks would.
    fn sent(&mut self) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while self.session.net.sending.is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "the send never came back"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.session.tick_outbox();
        }
    }
}

/// `Session::open`, with the caches kept inside the maildir's own
/// temporary directory rather than the user's `~/.cache`.
fn open_here(
    dir: &std::path::Path,
    mut config: rmut_core::config::Config,
) -> anyhow::Result<(Session, Vec<String>)> {
    config.cache_dir = Some(dir.join(".rmut-cache"));
    config.data_dir = Some(dir.join(".rmut-data"));
    // No rules but the ones a test writes into the mailbox.
    config.mail.rules_file = Some(dir.join("rules.toml").display().to_string());
    Session::open(dir, config)
}

fn line_ask(ask: Ask) -> LineAsk {
    match ask {
        Ask::Line { what, .. } => what,
        Ask::Key { label, .. } => panic!("a line question, not {label:?}"),
    }
}

fn key_ask(ask: Ask) -> KeyAsk {
    match ask {
        Ask::Key { what, .. } => what,
        Ask::Line { label, .. } => panic!("a key question, not {label:?}"),
    }
}

fn ask_label(ask: &Ask) -> &str {
    match ask {
        Ask::Line { label, .. } | Ask::Key { label, .. } => label,
    }
}

/// One message in `dir/cur`, dated by its index so the order is the
/// order they were written in.
fn write_message(dir: &Path, i: usize, subject: &str, extra: Option<&str>) {
    let day = 10 + i;
    let text = format!(
        "From: Sender {i} <s{i}@example.com>\n\
         To: me@example.com\n\
         Subject: {subject}\n\
         Date: Mon, {day} Mar 2024 10:00:00 +0000\n\
         Message-ID: <m{i}@example.com>\n\
         {}\n\
         body of {subject}\n",
        extra.unwrap_or("")
    );
    fs::write(dir.join("cur").join(format!("{i:04}.rmut:2,")), text).unwrap();
}

/// A message written in the same clock tick as the fixture leaves
/// new/ and cur/ with the mtimes the session already saw, so the poll
/// would skip the rescan. Push them a second on, as time would.
fn touch_dirs(dir: &Path) {
    for sub in ["new", "cur"] {
        let f = fs::File::open(dir.join(sub)).unwrap();
        let t = f.metadata().unwrap().modified().unwrap() + std::time::Duration::from_secs(1);
        f.set_modified(t).unwrap();
    }
}

#[test]
fn a_mailbox_opens_on_its_messages() {
    let f = Fixture::new(&["one", "two", "three"]);
    assert_eq!(f.subjects(), ["one", "two", "three"]);
    assert_eq!(f.session.new_count(), 0, "in cur, not new");
    assert_eq!(f.session.deleted_count(), 0);
}

#[test]
fn undo_walks_back_a_delete() {
    let mut f = Fixture::new(&["one", "two"]);
    f.select("two");
    let i = f.session.visible[f.session.sel];
    f.session.push_undo("delete", &[i]);
    f.session.msgs[i].env.file.flags.deleted = true;
    assert!(f.is_deleted("two"));
    f.session.undo_last();
    assert!(!f.is_deleted("two"));
    assert!(f.log.said("undone: delete"), "{}", f.log.last_text());
}

#[test]
fn undo_says_so_when_there_is_nothing_to_walk_back() {
    let mut f = Fixture::new(&["one"]);
    f.session.undo_last();
    assert_eq!(f.log.last_text(), "nothing to undo");
}

#[test]
fn a_pattern_delete_is_one_undo_step() {
    let mut f = Fixture::new(&["alpha", "beta", "gamma"]);
    let ask = Some(f.session.ask_pattern(PatternOp::Delete).unwrap());
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Delete messages matching: "
    );
    f.answer_line(ask, "~s ma");
    assert!(f.is_deleted("gamma"));
    assert!(!f.is_deleted("alpha") && !f.is_deleted("beta"));
    f.session.undo_last();
    assert!(!f.is_deleted("gamma"));
}

#[test]
fn a_tagged_operation_applies_to_the_tagged_set() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.tag("one");
    f.tag("three");
    f.session
        .each_tagged("delete", |m| m.env.file.flags.deleted = true);
    assert!(f.is_deleted("one") && f.is_deleted("three"));
    assert!(!f.is_deleted("two"));
    assert!(f.log.said("2 tagged message(s)"), "{}", f.log.last_text());
    // And it is one step, so undo takes the whole set back.
    f.session.undo_last();
    assert!(!f.is_deleted("one") && !f.is_deleted("three"));
}

#[test]
fn without_the_tag_prefix_an_operation_is_about_the_cursor() {
    let mut f = Fixture::new(&["one", "two"]);
    f.tag("one");
    f.select("two");
    assert_eq!(f.session.op_targets(true).len(), 1);
    assert_eq!(
        f.session.op_targets(false),
        vec![f.session.visible[f.session.sel]]
    );
}

#[test]
fn a_limit_hides_what_does_not_match_and_all_brings_it_back() {
    let mut f = Fixture::new(&["report", "lunch", "report two"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~s report");
    assert_eq!(f.subjects(), ["report", "report two"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "all");
    assert_eq!(f.subjects(), ["report", "lunch", "report two"]);
}

#[test]
fn a_limit_matching_nothing_says_so() {
    let mut f = Fixture::new(&["one"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~s nothing");
    assert_eq!(f.subjects(), Vec::<String>::new());
    assert_eq!(f.log.last_text(), "no messages match the limit");
}

#[test]
fn sorting_reorders_the_index() {
    let mut f = Fixture::new(&["beta", "alpha", "gamma"]);
    let ask = Some(f.session.ask_sort());
    f.answer_key(ask, 's');
    assert_eq!(f.subjects(), ["alpha", "beta", "gamma"]);
    assert_eq!(f.session.sort, SortKey::Subject);
    let ask = Some(f.session.ask_sort());
    f.answer_key(ask, 'S');
    assert_eq!(f.subjects(), ["gamma", "beta", "alpha"]);
    assert!(f.session.sort_rev);
}

#[test]
fn a_sync_reports_what_it_did_in_numbers() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    let i = f.session.visible[0];
    f.session.msgs[i].env.file.flags.deleted = true;
    let j = f.session.visible[1];
    f.session.msgs[j].env.file.flags.flagged = true;
    f.session.msgs[j].dirty = true;
    f.session.sync(true);
    assert_eq!(
        f.log.notices().last(),
        Some(&Notice::Synced {
            deleted: 1,
            updated: 1
        })
    );
    assert_eq!(f.subjects(), ["two", "three"]);
    // The stack cannot walk back what is on disk.
    f.session.undo_last();
    assert_eq!(f.log.last_text(), "nothing to undo");
}

/// The subject under the cursor.
fn selected_subject(f: &Fixture) -> String {
    let i = f.session.visible[f.session.sel];
    f.session.msgs[i].env.subject.clone()
}

#[test]
fn a_purge_leaves_the_cursor_on_the_message_it_was_on() {
    let mut f = Fixture::new(&["one", "two", "three", "four"]);
    f.select("one");
    f.session.run_function(Function::Delete, false, 10);
    f.select("three");
    f.session.sync(true);
    assert_eq!(f.subjects(), ["two", "three", "four"]);
    assert_eq!(selected_subject(&f), "three");
}

#[test]
fn a_purge_of_the_message_under_the_cursor_moves_to_the_next_one() {
    let mut f = Fixture::new(&["one", "two", "three", "four"]);
    f.select("two");
    f.session.run_function(Function::Delete, false, 10);
    f.select("two");
    f.session.sync(true);
    assert_eq!(f.subjects(), ["one", "three", "four"]);
    assert_eq!(selected_subject(&f), "three");
}

#[test]
fn a_purge_at_the_end_of_the_list_moves_to_the_one_before() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.select("three");
    f.session.run_function(Function::Delete, false, 10);
    f.select("three");
    f.session.sync(true);
    assert_eq!(f.subjects(), ["one", "two"]);
    assert_eq!(selected_subject(&f), "two");
}

#[test]
fn a_sync_that_renames_the_message_under_the_cursor_stays_on_it() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.select("two");
    let before = f.path_of("two");
    let i = f.session.visible[f.session.sel];
    f.session.msgs[i].env.file.flags.flagged = true;
    f.session.msgs[i].dirty = true;
    f.session.sync(false);
    assert_ne!(f.path_of("two"), before, "the flag is in the file name");
    assert_eq!(selected_subject(&f), "two");
}

#[test]
fn a_sync_keeps_a_folded_thread_folded_when_its_root_is_renamed() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "root", None);
    write_message(
        dir.path(),
        1,
        "Re: root",
        Some("In-Reply-To: <m0@example.com>\n"),
    );
    write_message(dir.path(), 2, "other", None);
    let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
    session.sort = SortKey::Threads;
    session.apply_sort();
    let root = session
        .visible
        .iter()
        .position(|&i| session.msgs[i].env.subject == "root")
        .unwrap();
    session.select(root);
    session.toggle_collapse(false);
    assert_eq!(session.visible.len(), 2, "the reply is folded away");
    let i = session.visible[session.sel];
    session.msgs[i].env.file.flags.flagged = true;
    session.msgs[i].dirty = true;
    session.sync(false);
    assert_eq!(session.visible.len(), 2, "still folded");
    let i = session.visible[session.sel];
    assert_eq!(session.msgs[i].env.subject, "root");
}

#[test]
fn the_purge_question_is_asked_once_and_answered_with_a_key() {
    let mut f = Fixture::new(&["one", "two"]);
    let i = f.session.visible[0];
    f.session.msgs[i].env.file.flags.deleted = true;
    let ask = f.session.ask_purge(false).expect("it asks");
    assert_eq!(ask_label(&ask), "Purge 1 deleted message(s)? (y/n): ");
    f.answer_key(Some(ask), 'n');
    // n keeps the mark and the message.
    assert_eq!(f.subjects(), ["one", "two"]);
    assert!(f.is_deleted("one"));
    let ask = f.session.ask_purge(false);
    f.answer_key(ask, 'y');
    assert_eq!(f.subjects(), ["two"]);
}

#[test]
fn delete_yes_purges_without_asking() {
    let mut config = Config::default();
    config.mail.delete = Some("yes".parse().unwrap());
    let mut f = Fixture::with_config(&["one", "two"], config);
    let i = f.session.visible[0];
    f.session.msgs[i].env.file.flags.deleted = true;
    assert!(f.session.ask_purge(false).is_none(), "nothing to ask");
    assert_eq!(f.subjects(), ["two"]);
}

#[test]
fn saving_copies_the_message_and_marks_the_original() {
    let target = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(&["keep me", "other"]);
    f.select("keep me");
    let ask = f.session.ask_copy(crate::CopyOp::Save, false);
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Save to mailbox: ");
    f.answer_line(ask, target.path().to_str().unwrap());
    assert!(f.is_deleted("keep me"));
    let copies: Vec<_> = fs::read_dir(target.path().join("cur")).unwrap().collect();
    assert_eq!(copies.len(), 1);
    assert!(f.log.said("saved to"), "{}", f.log.last_text());
    // Undo removes the copy and the mark together.
    f.session.undo_last();
    assert!(!f.is_deleted("keep me"));
    assert_eq!(fs::read_dir(target.path().join("cur")).unwrap().count(), 0);
}

#[test]
fn a_read_only_mailbox_refuses_the_operations_that_write() {
    let mut f = Fixture::new(&["one"]);
    f.session.read_only = true;
    assert!(
        f.session.ask_copy(crate::CopyOp::Save, false).is_none(),
        "no save prompt"
    );
    assert_eq!(f.log.last_text(), "Mailbox is read-only.");
    // A plain copy writes nothing here, so it still asks.
    assert!(f.session.ask_copy(crate::CopyOp::Copy, false).is_some());
}

// ---- the helpers that came with the logic
#[test]
fn subject_key_strips_reply_prefixes() {
    assert_eq!(subject_key("Re: Re: Lunch"), "lunch");
    assert_eq!(subject_key("FWD: re: x"), "x");
    assert_eq!(subject_key("Redo"), "redo");
}

#[test]
fn wrap_order_visits_everything_once() {
    assert_eq!(
        wrap_order(4, 1, true),
        vec![(2, false), (3, false), (0, true), (1, true)]
    );
    assert_eq!(
        wrap_order(4, 1, false),
        vec![(0, false), (3, true), (2, true), (1, true)]
    );
    assert_eq!(wrap_order(0, 0, true), vec![]);
    assert_eq!(wrap_order(1, 0, true), vec![(0, true)]);
}

// ---- threads

/// A thread: each message after the first answers the one before it.
fn thread_fixture() -> Fixture {
    thread_fixture_with(Config::default())
}

fn thread_fixture_with(config: Config) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "root", None);
    write_message(
        dir.path(),
        1,
        "Re: root",
        Some("In-Reply-To: <m0@example.com>\nReferences: <m0@example.com>"),
    );
    write_message(
        dir.path(),
        2,
        "Re: root again",
        Some("In-Reply-To: <m1@example.com>\nReferences: <m0@example.com> <m1@example.com>"),
    );
    write_message(dir.path(), 3, "unrelated", None);
    let (mut session, _) = open_here(dir.path(), config).unwrap();
    let log = Log::default();
    session.install_notices(Box::new(log.clone()));
    session.sort = SortKey::Threads;
    session.apply_sort();
    Fixture {
        _dir: dir,
        session,
        log,
    }
}

#[test]
fn a_thread_op_takes_the_whole_thread() {
    let mut f = thread_fixture();
    f.select("Re: root");
    f.session
        .thread_mark(crate::ThreadScope::Thread, crate::ThreadOp::Delete);
    assert!(f.is_deleted("root") && f.is_deleted("Re: root") && f.is_deleted("Re: root again"));
    assert!(!f.is_deleted("unrelated"));
    f.session.undo_last();
    assert!(!f.is_deleted("root"));
}

#[test]
fn a_subthread_op_stops_at_the_message_it_starts_from() {
    let mut f = thread_fixture();
    f.select("Re: root");
    f.session
        .thread_mark(crate::ThreadScope::Subthread, crate::ThreadOp::Delete);
    assert!(!f.is_deleted("root"), "the parent stays");
    assert!(f.is_deleted("Re: root") && f.is_deleted("Re: root again"));
}

#[test]
fn folding_a_thread_hides_its_replies() {
    let mut f = thread_fixture();
    f.select("root");
    f.session.toggle_collapse(false);
    assert_eq!(f.subjects(), ["root", "unrelated"]);
    f.session.toggle_collapse(false);
    assert_eq!(f.subjects().len(), 4);
}

#[test]
fn the_fold_state_says_which_way_collapse_goes() {
    let mut f = thread_fixture();
    f.select("root");
    let sel = f.session.sel;
    assert!(!f.session.thread_folded(sel) && !f.session.any_folded());
    f.session.toggle_collapse(false);
    assert!(f.session.thread_folded(f.session.sel) && f.session.any_folded());
    // collapse-all with one fold open unfolds it, so it reads Expand.
    f.session.toggle_collapse(true);
    assert!(!f.session.any_folded());
    f.session.toggle_collapse(true);
    assert!(f.session.any_folded());
    f.select("unrelated");
    assert!(f.session.thread_folded(f.session.sel));
    assert!(!f.session.thread_folded(usize::MAX));
}

// ---- hooks

#[test]
fn a_folder_hook_sets_what_it_names_for_this_mailbox() {
    let mut config = Config::default();
    config.folder_hooks.push(rmut_core::config::FolderHook {
        folder: "*".into(),
        command: "set sort=subject".into(),
    });
    let mut f = Fixture::with_config(&["beta", "alpha"], config);
    f.session.run_folder_hooks();
    assert_eq!(f.subjects(), ["alpha", "beta"], "the hook re-sorted");
}

/// A hook whose command fails says which hook it was, so a bad line
/// in the config can be found: the session reads its own last notice
/// back to add the name.
#[test]
fn a_failing_hook_names_itself() {
    let mut config = Config::default();
    config.folder_hooks.push(rmut_core::config::FolderHook {
        folder: "*".into(),
        command: "set nosuchoption=1".into(),
    });
    let mut f = Fixture::with_config(&["one"], config);
    f.session.run_folder_hooks();
    let said = f.log.last_text();
    assert!(said.starts_with("folder-hook: "), "{said}");
    assert!(said.contains("nosuchoption"), "{said}");
}

#[test]
fn a_message_hook_is_undone_when_it_stops_matching() {
    let mut config = Config::default();
    config.message_hooks.push(rmut_core::config::MessageHook {
        pattern: "~s special".into(),
        command: "set beep=false".into(),
    });
    let mut f = Fixture::with_config(&["ordinary", "special"], config);
    assert!(f.session.config.ui.beep, "beeping is the default");
    f.select("special");
    f.session.sync_message_hooks();
    assert!(!f.session.config.ui.beep, "the hook took effect");
    f.select("ordinary");
    f.session.sync_message_hooks();
    assert!(f.session.config.ui.beep, "and was put back");
}

/// $beep rings the sink's bell on an error, as the setting stands at
/// the time (a `:set` mid-session counts), once, and nothing is
/// written to stdout behind the front end's back.
#[test]
fn an_error_rings_the_sinks_bell_while_beep_is_set() {
    #[derive(Clone, Default)]
    struct Bells(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl rmut_core::notice::NoticeSink for Bells {
        fn notice(&mut self, _: Notice) {}
        fn latest(&self) -> Option<Notice> {
            None
        }
        fn clear(&mut self) {}
        fn bell(&mut self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let rung = |bells: &Bells| bells.0.load(std::sync::atomic::Ordering::SeqCst);
    let mut f = Fixture::new(&["one"]);
    let bells = Bells::default();
    f.session.install_notices(Box::new(bells.clone()));
    f.session.error("no such thing");
    assert_eq!(rung(&bells), 1, "beep is on by default");
    f.session.note("all fine");
    assert_eq!(rung(&bells), 1, "a note does not ring");
    f.session.run_command_line("set beep=no");
    f.session.error("no such thing");
    assert_eq!(rung(&bells), 1, "set beep=no silences it at once");
}

#[test]
fn a_command_the_session_does_not_own_comes_back_as_a_request() {
    let mut f = Fixture::new(&["one"]);
    let run = f.session.run_command_line("bind index x quit");
    assert!(run.reports.is_empty());
    let mut asked = Vec::new();
    while let Some(request) = f.session.take_request() {
        asked.push(request);
    }
    assert!(
        asked
            .iter()
            .any(|r| matches!(r, crate::Request::Command(_))),
        "the bind is the front end's"
    );
    assert!(
        asked
            .iter()
            .any(|r| matches!(r, crate::Request::ConfigChanged)),
        "and the config moved"
    );
}

#[test]
fn an_fcc_hook_names_where_the_copy_goes() {
    let mut config = Config::default();
    config.fcc_hooks.push(rmut_core::config::FccHook {
        pattern: "~t boss@example.com".into(),
        mailbox: "=important".into(),
    });
    let f = Fixture::with_config(&["one"], config);
    let draft = "From: me@example.com\nTo: boss@example.com\nSubject: hi\n\nbody\n";
    assert_eq!(
        f.session.fcc_hook_target(draft, Path::new("/tmp/draft")),
        Some("=important".to_string())
    );
    let other = "From: me@example.com\nTo: someone@example.com\nSubject: hi\n\nbody\n";
    assert_eq!(
        f.session.fcc_hook_target(other, Path::new("/tmp/draft")),
        None
    );
}

// ---- composing

/// Take the draft the compose flow ends by asking for an editor on.
fn draft_from_requests(session: &mut Session) -> crate::Compose {
    while let Some(request) = session.take_request() {
        if let crate::Request::Editor(compose) = request {
            return compose;
        }
    }
    panic!("no draft was handed to an editor");
}

fn reply_config() -> Config {
    let mut config = Config::default();
    config.identity.email = Some("me@example.com".into());
    config
}

#[test]
fn a_reply_asks_its_way_to_a_draft() {
    let mut f = Fixture::with_config(&["Lunch on Friday?"], reply_config());
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Reply);
    assert_eq!(ask_label(ask.as_ref().unwrap()), "To: ");
    let ask = f.answer_line(ask, "sender@example.com");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Subject: ");
    let ask = f.answer_line(ask, "Re: Lunch on Friday?");
    // mutt's $include, on a reply: quote the original?
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Include message in reply? (y/n): "
    );
    assert!(
        f.answer_key(ask, 'y').is_none(),
        "that was the last question"
    );
    let draft = draft_from_requests(&mut f.session);
    // The headers are withheld from the editor by default (mutt's
    // $edit_headers), so the whole draft is what to look at.
    let text = crate::draft_full(&draft).unwrap();
    assert!(text.contains("To: sender@example.com"), "{text}");
    assert!(text.contains("Subject: Re: Lunch on Friday?"), "{text}");
    assert!(
        text.contains("body of Lunch on Friday?"),
        "the original is quoted: {text}"
    );
}

#[test]
fn fast_reply_skips_the_questions_it_can_answer_itself() {
    let mut config = reply_config();
    config.mail.fast_reply = true;
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Reply);
    // Straight to the include question: To and Subject take their
    // prefills.
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Include message in reply? (y/n): "
    );
    f.answer_key(ask, 'n');
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(text.contains("To: Sender 0 <s0@example.com>"), "{text}");
    assert!(!text.contains("body of Lunch"), "n means no quote: {text}");
}

#[test]
fn an_empty_subject_raises_mutts_question_and_aborts_on_it() {
    let mut f = Fixture::with_config(&["one"], reply_config());
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Subject: ");
    let ask = f.answer_line(ask, "");
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "No subject, abort? (y/n): "
    );
    // ask-yes: anything but n aborts.
    assert!(f.answer_key(ask, 'y').is_none());
    assert_eq!(f.log.last_text(), "aborted (no subject)");
    assert!(f.session.take_request().is_none(), "no draft was written");
}

#[test]
fn abort_nosubject_can_ask_the_other_way_or_not_at_all() {
    // ask-no: the question still comes, but Enter keeps the draft.
    let mut config = reply_config();
    config.mail.abort_nosubject = Some("ask-no".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    let ask = f.answer_line(ask, "");
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "No subject, abort? (y/n): "
    );
    assert!(f.answer_enter(ask).is_none());
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(
        text.lines().any(|l| l.trim() == "Subject:"),
        "an empty subject: {text}"
    );

    // no: nothing is asked at all.
    let mut config = reply_config();
    config.mail.abort_nosubject = Some("no".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "").is_none(), "no question");
    draft_from_requests(&mut f.session);

    // yes: aborted without one.
    let mut config = reply_config();
    config.mail.abort_nosubject = Some("yes".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "").is_none());
    assert_eq!(f.log.last_text(), "aborted (no subject)");
    assert!(f.session.take_request().is_none(), "no draft was written");
}

#[test]
fn a_signature_ends_every_draft_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let sig = dir.path().join("signature");
    fs::write(&sig, "Ann\nx.example\n").unwrap();
    let mut config = reply_config();
    config.mail.signature = Some(sig.to_string_lossy().into_owned());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Reply);
    let ask = f.answer_line(ask, "sender@example.com");
    let ask = f.answer_line(ask, "Re: Lunch");
    f.answer_key(ask, 'y');
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    // Under the quoted original, not over it.
    assert!(text.ends_with("\n-- \nAnn\nx.example\n"), "{text}");
    assert!(
        text.find("body of Lunch").unwrap() < text.find("-- \nAnn").unwrap(),
        "{text}"
    );
}

#[test]
fn forward_quote_indents_the_forwarded_message() {
    let mut config = reply_config();
    config.mail.forward_quote = true;
    config.mail.indent_string = Some("| ".into());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Forward);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "[Fwd: Lunch]").is_none());
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(text.contains("\n| body of Lunch on Friday?"), "{text}");
    assert!(
        text.contains("\n----- End forwarded message -----"),
        "the markers stay flush: {text}"
    );
}

#[test]
fn an_untouched_first_edit_drops_the_draft() {
    let mut f = Fixture::with_config(&["one"], reply_config());
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "hi").is_none());
    let draft = draft_from_requests(&mut f.session);
    let path = draft.path.clone();
    // The editor came back with the file exactly as it was.
    f.session.set_draft(draft);
    assert!(f.session.draft().is_none(), "the draft is gone");
    assert_eq!(f.log.last_text(), "aborted unmodified message");
    assert!(!path.exists(), "and so is the file");

    // A body typed into it is a message, and $abort_unmodified only
    // looks at the first edit: the same file, handed back twice.
    let mut f = Fixture::with_config(&["one"], reply_config());
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "hi").is_none());
    let draft = draft_from_requests(&mut f.session);
    let path = draft.path.clone();
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{text}something to say\n")).unwrap();
    f.session.set_draft(draft);
    assert!(f.session.draft().is_some());
    let again = crate::Compose {
        path: path.clone(),
        recall_source: None,
        security: crate::Security::None,
        attach: None,
        hidden_head: None,
        fcc: None,
        opportunistic: false,
    };
    f.session.set_draft(again);
    assert!(f.session.draft().is_some(), "a re-edit is not the first");
}

#[test]
fn abort_unmodified_off_keeps_the_untouched_draft() {
    let mut config = reply_config();
    config.mail.abort_unmodified = Some(false);
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "hi").is_none());
    let draft = draft_from_requests(&mut f.session);
    f.session.set_draft(draft);
    assert!(f.session.draft().is_some());
}

/// fetch-mail that finds something leaves the arrival's announcement
/// on the message line; "checked for new mail" is only for a fetch
/// that found nothing.
#[test]
fn fetch_mail_keeps_the_new_mail_line() {
    let mut f = Fixture::new(&["read"]);
    fs::write(
        f._dir.path().join("new").join("1234.rmut"),
        "From: sam@example.com\nSubject: fresh\n\nbody\n",
    )
    .unwrap();
    touch_dirs(f._dir.path());
    f.run("fetch-mail");
    assert!(f.log.last_text().contains("new"), "{}", f.log.last_text());
    assert_ne!(f.log.last_text(), "checked for new mail");
    // The next key clears the line, as a front end does.
    f.session.clear_notice();
    f.run("fetch-mail");
    assert_eq!(f.log.last_text(), "checked for new mail");
}

#[test]
fn mark_old_can_be_told_not_to() {
    // A message in new/: leaving the mailbox ages it, as mutt does.
    let mut f = Fixture::new(&["read"]);
    let arrival = f._dir.path().join("new").join("1234.rmut");
    fs::write(&arrival, "From: s@example.com\nSubject: fresh\n\nbody\n").unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    assert_eq!(f.session.new_count(), 1);
    f.session.mark_old_unread();
    assert_eq!(f.session.new_count(), 0, "aged to old on the way out");
    assert!(!arrival.exists(), "and moved out of new/");

    // $mark_old off: it is still new next time.
    let mut config = Config::default();
    config.mail.mark_old = Some(false);
    let mut f = Fixture::with_config(&["read"], config);
    let arrival = f._dir.path().join("new").join("1234.rmut");
    fs::write(&arrival, "From: s@example.com\nSubject: fresh\n\nbody\n").unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    f.session.mark_old_unread();
    assert_eq!(f.session.new_count(), 1, "left as it was found");
    assert!(arrival.exists());
}

#[test]
fn an_arrival_says_so_as_an_arrival() {
    // $beep_new needs the notice to be recognizable without reading
    // the sentence.
    let mut f = Fixture::new(&["read"]);
    fs::write(
        f._dir.path().join("new").join("1234.rmut"),
        "From: s@example.com\nSubject: fresh\n\nbody\n",
    )
    .unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    let said = f.log.notices();
    assert!(
        said.iter().any(rmut_core::notice::Notice::is_new_mail),
        "{said:?}"
    );
    assert!(f.log.said("new mail in"), "and it still reads as prose");
}

/// A desktop notice's "Mark read" acts on the mail it announced: the
/// session keeps the arrivals of its last announcement, and marking
/// them read leaves older unread mail alone, as one undo step.
#[test]
fn the_announced_arrivals_can_be_marked_read() {
    let mut f = Fixture::new(&["read"]);
    // Unread before the arrivals: not theirs to mark.
    let unread = f._dir.path().join("cur").join("0009.rmut:2,");
    fs::write(&unread, "From: s@example.com\nSubject: older\n\nbody\n").unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    f.session.take_arrivals();
    for (i, subject) in ["fresh", "fresher"].iter().enumerate() {
        fs::write(
            f._dir.path().join("new").join(format!("12{i}.rmut")),
            format!("From: sam@example.com\nSubject: {subject}\nMessage-ID: <a{i}@example.com>\n\nbody\n"),
        )
        .unwrap();
    }
    let now = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    for sub in ["new", "cur"] {
        fs::File::open(f._dir.path().join(sub))
            .unwrap()
            .set_modified(now)
            .unwrap();
    }
    f.session.check_new_mail();
    let arrivals = f.session.take_arrivals();
    assert_eq!(arrivals.len(), 2, "{arrivals:?}");
    assert!(f.session.take_arrivals().is_empty(), "taken once");
    f.session.mark_arrivals_read(&arrivals);
    assert!(f.log.said("2 marked read"), "{}", f.log.last_text());
    let unread_subjects = |f: &Fixture| -> Vec<String> {
        f.session
            .msgs
            .iter()
            .filter(|m| !m.env.file.flags.seen || m.env.file.is_new)
            .map(|m| m.env.subject.clone())
            .collect()
    };
    let mut left = unread_subjects(&f);
    left.sort();
    assert_eq!(left, ["older", "read"], "older unread mail stays unread");
    f.run("undo");
    assert_eq!(unread_subjects(&f).len(), 4, "one undo step");
}

#[test]
fn the_print_question_takes_mutts_four_answers() {
    let printed = tempfile::tempdir().unwrap();
    let target = printed.path().join("out");
    let command = format!("cat > {}", target.display());
    let config_with = |quad: Option<&str>| {
        let mut config = Config::default();
        config.mail.print = Some(command.clone());
        config.mail.print_confirm = quad.map(|q| q.parse().unwrap());
        config
    };

    // The default is mutt's ask-no: the question comes, Enter is no.
    let mut f = Fixture::with_config(&["one"], config_with(None));
    let ask = f.session.ask_print(false);
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Print message? (y/n): ");
    f.answer_enter(ask);
    assert!(!target.exists(), "Enter declined");

    // ask-yes: the same question, the other default.
    let mut f = Fixture::with_config(&["one"], config_with(Some("ask-yes")));
    let ask = f.session.ask_print(false);
    assert!(ask.is_some());
    f.answer_enter(ask);
    assert!(target.exists(), "Enter printed");
    fs::remove_file(&target).unwrap();

    // yes: no question at all.
    let mut f = Fixture::with_config(&["one"], config_with(Some("yes")));
    assert!(f.session.ask_print(false).is_none());
    assert!(f.log.said("printed via"), "{}", f.log.last_text());
    assert!(target.exists());
    fs::remove_file(&target).unwrap();

    // no: nothing printed, and it says why.
    let mut f = Fixture::with_config(&["one"], config_with(Some("no")));
    assert!(f.session.ask_print(false).is_none());
    assert!(f.log.said("printing is off"), "{}", f.log.last_text());
    assert!(!target.exists());
}

#[test]
fn reverse_realname_off_keeps_the_configured_name() {
    let with = |realname: Option<bool>| {
        let mut config = Config::default();
        config.identity.name = Some("Jane at home".into());
        config.identity.email = Some("work@example.com".into());
        config.identity.reverse_name = true;
        config.identity.reverse_realname = realname;
        config
    };
    let base = |f: &mut Fixture| {
        f.select("to my work address");
        f.session.compose_base().unwrap()
    };
    // The message came to "Jane Work <work@example.com>": on (mutt's
    // default) that whole form is the reply's From.
    let mut f = Fixture::with_config(&[], with(None));
    write_message(
        f._dir.path(),
        0,
        "to my work address",
        Some("Cc: Jane Work <work@example.com>"),
    );
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    let b = base(&mut f);
    assert_eq!(
        f.session.compose_from(Some(&b), "").as_deref(),
        Some("Jane Work <work@example.com>")
    );

    // Off: the address moves, the configured name stays.
    let mut f = Fixture::with_config(&[], with(Some(false)));
    write_message(
        f._dir.path(),
        0,
        "to my work address",
        Some("Cc: Jane Work <work@example.com>"),
    );
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    let b = base(&mut f);
    assert_eq!(
        f.session.compose_from(Some(&b), "").as_deref(),
        Some("Jane at home <work@example.com>")
    );
}

#[test]
fn the_attachment_reminder_reads_the_body_not_the_quotes() {
    let mut config = reply_config();
    config.mail.abort_noattach = Some("ask".parse().unwrap());
    let f = Fixture::with_config(&["one"], config);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft");
    fs::write(&path, "x").unwrap();
    let draft = crate::Compose {
        path,
        recall_source: None,
        security: crate::Security::None,
        attach: None,
        hidden_head: None,
        fcc: None,
        opportunistic: false,
    };
    let says_it = "To: you@example.com\nSubject: x\n\nthe file is attached\n";
    assert!(f.session.attachment_forgotten(says_it, &draft));
    let quoted = "To: you@example.com\nSubject: x\n\n> the file is attached\nthanks\n";
    assert!(
        !f.session.attachment_forgotten(quoted, &draft),
        "a quote is not a promise"
    );
    let with_one = "To: you@example.com\nSubject: x\nAttach: /etc/hostname\n\nattached\n";
    assert!(!f.session.attachment_forgotten(with_one, &draft));
}

#[test]
fn a_bounce_asks_who_and_then_confirms() {
    let mut f = Fixture::new(&["one"]);
    let ask = f.session.ask_bounce(false);
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Bounce message to: ");
    let ask = f.answer_line(ask, "someone@example.com");
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Bounce message to someone@example.com? (y/n): "
    );
    // Anything but y calls it off, and nothing is said.
    assert!(f.answer_key(ask, 'n').is_none());
    assert_eq!(f.log.last_text(), "");
}

#[test]
fn a_bounce_to_nobody_says_so_instead_of_confirming() {
    let mut f = Fixture::new(&["one"]);
    let ask = f.session.ask_bounce(false);
    assert!(f.answer_line(ask, "   ").is_none());
    assert_eq!(f.log.last_text(), "no recipients, bounce cancelled");
}

// ---- patterns, in the terms only a whole mailbox can answer

/// A mailbox with the awkward cases: an unusual header, a References
/// line, a big body, and two copies of one Message-ID.
fn pattern_fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "lunch", None);
    write_message(dir.path(), 1, "ci", None);
    fs::write(
        dir.path().join("cur/0002.rmut:2,"),
        format!(
            "From: bulk@example.com\nTo: me@example.com\nSubject: newsletter\n\
             Date: Mon, 12 Mar 2024 10:00:00 +0000\nMessage-ID: <m2@example.com>\n\
             References: <m0@example.com>\nX-Spam-Score: 9.5\n\n{}",
            "padding line\n".repeat(400)
        ),
    )
    .unwrap();
    // A duplicate of the first message: same Message-ID, other file.
    fs::write(
        dir.path().join("cur/0003.rmut:2,"),
        "From: Sender 0 <s0@example.com>\nTo: me@example.com\nSubject: lunch (dup)\n\
         Date: Mon, 13 Mar 2024 10:00:00 +0000\nMessage-ID: <m0@example.com>\n\nsecond copy\n",
    )
    .unwrap();
    let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
    let log = Log::default();
    session.install_notices(Box::new(log.clone()));
    Fixture {
        _dir: dir,
        session,
        log,
    }
}

impl Fixture {
    /// Limit to `pattern` and hand back what is left on screen.
    fn limited_to(&mut self, pattern: &str) -> Vec<String> {
        let ask = Some(self.session.ask_limit());
        self.answer_line(ask, pattern);
        self.subjects()
    }
}

#[test]
fn a_limit_can_ask_about_any_header() {
    let mut f = pattern_fixture();
    assert_eq!(f.limited_to("~h x-spam"), ["newsletter"]);
}

#[test]
fn message_ids_and_references_are_their_own_terms() {
    let mut f = pattern_fixture();
    // ~i is the id itself: the original and its duplicate.
    assert_eq!(f.limited_to("~i m0@"), ["lunch", "lunch (dup)"]);
    // ~x is what a message answers.
    assert_eq!(f.limited_to("~x m0@"), ["newsletter"]);
}

#[test]
fn duplicates_are_found_by_the_id_they_share() {
    let mut f = pattern_fixture();
    assert_eq!(f.limited_to("~="), ["lunch", "lunch (dup)"]);
}

#[test]
fn sizes_take_ranges_with_units() {
    let mut f = pattern_fixture();
    assert_eq!(f.limited_to("~z >4K"), ["newsletter"]);
    assert_eq!(f.limited_to("~z <4K").len(), 3);
}

#[test]
fn index_ranges_count_what_is_on_screen() {
    let mut f = pattern_fixture();
    assert_eq!(f.limited_to("~m 1-2"), ["lunch", "ci"]);
    // `.` is the cursor and `$` the last row, so on the last message
    // the range is just it.
    f.limited_to("all");
    f.session.select(usize::MAX);
    assert_eq!(f.limited_to("~m .-$"), ["lunch (dup)"]);
}

#[test]
fn a_pattern_op_takes_the_same_terms_as_a_limit() {
    let mut f = pattern_fixture();
    let ask = f.session.ask_pattern(PatternOp::Tag);
    f.answer_line(ask, "~=");
    assert!(f.is_tagged("lunch") && f.is_tagged("lunch (dup)"));
    assert!(!f.is_tagged("ci"));
    assert!(f.log.said("2 tagged"), "{}", f.log.last_text());
}

// ---- how long the network gets

#[test]
fn the_config_decides_how_long_a_connection_waits() {
    let config = Config::default();
    assert_eq!(config.net.connect_timeout, 10, "seconds, by default");
    assert_eq!(config.net.timeout, 30);
    let mut f = Fixture::with_config(&["one"], config);
    // Settable while running, like mutt's $connect_timeout. What the
    // numbers mean to the socket is net.rs's own test; they are a
    // process-wide setting, so asserting on them here would depend on
    // what the other tests in this file happen to be doing.
    f.session.run_command_line("set net_timeout=45");
    assert_eq!(f.session.config.net.timeout, 45);
    f.session.run_command_line("set connect_timeout=0");
    assert_eq!(f.session.config.net.connect_timeout, 0);
}

// ---- the reply and forward text

#[test]
fn a_quoted_reply_uses_the_configured_attribution_and_indent() {
    let mut config = reply_config();
    config.mail.attribution = Some("%n wrote on %{%Y-%m-%d}:".into());
    config.mail.indent_string = Some("| ".into());
    config.mail.include = Some("yes".parse().unwrap());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Reply);
    let ask = f.answer_line(ask, "sender@example.com");
    // $include = yes: no question, straight to the draft.
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Subject: ");
    assert!(f.answer_line(ask, "Re: Lunch").is_none());
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(text.contains("Sender 0 wrote on 2024-03-"), "{text}");
    assert!(text.contains("| body of Lunch on Friday?"), "{text}");
}

#[test]
fn include_no_leaves_the_original_out_without_asking() {
    let mut config = reply_config();
    config.mail.include = Some("no".parse().unwrap());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Reply);
    let ask = f.answer_line(ask, "sender@example.com");
    assert!(f.answer_line(ask, "Re: Lunch").is_none(), "no question");
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(!text.contains("body of Lunch"), "{text}");
}

#[test]
fn ask_no_makes_enter_mean_no() {
    let mut config = reply_config();
    config.mail.include = Some("ask-no".parse().unwrap());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Reply);
    let ask = f.answer_line(ask, "sender@example.com");
    let ask = f.answer_line(ask, "Re: Lunch");
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Include message in reply? (y/n): "
    );
    let what = key_ask(ask.unwrap());
    f.session.answer(Answer::Key(what, Key::Enter));
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(!text.contains("body of Lunch"), "Enter took the no: {text}");
}

#[test]
fn a_forward_takes_its_subject_from_the_format() {
    let mut config = reply_config();
    config.mail.forward_format = Some("Fwd: %s (%n)".into());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    f.select("Lunch on Friday?");
    let ask = f.session.start_compose(crate::ComposeKind::Forward);
    let ask = f.answer_line(ask, "someone@example.com");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Subject: ");
    match ask.unwrap() {
        Ask::Line { prefill, .. } => {
            assert_eq!(prefill, "Fwd: Lunch on Friday? (Sender 0)");
        }
        _ => panic!("a line was asked for"),
    }
}

#[test]
fn askcc_and_askbcc_ask_between_to_and_subject() {
    let mut config = reply_config();
    config.mail.ask_cc = true;
    config.mail.ask_bcc = true;
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "to@example.com");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Cc: ");
    let ask = f.answer_line(ask, "cc@example.com");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Bcc: ");
    let ask = f.answer_line(ask, "bcc@example.com");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Subject: ");
    assert!(f.answer_line(ask, "hello").is_none());
    let draft = draft_from_requests(&mut f.session);
    let text = crate::draft_full(&draft).unwrap();
    assert!(text.contains("Cc: cc@example.com"), "{text}");
    assert!(text.contains("Bcc: bcc@example.com"), "{text}");
}

// ---- reading habits

#[test]
fn collapse_unread_off_leaves_unread_threads_open() {
    let mut config = Config::default();
    config.index.collapse_unread = Some(false);
    let mut f = thread_fixture_with(config);
    // The thread's second message is unread, so folding everything
    // leaves it open; the lone read message folds like any other.
    let i = f
        .session
        .msgs
        .iter()
        .position(|m| m.env.subject == "Re: root")
        .unwrap();
    f.session.msgs[i].env.file.flags.seen = false;
    for j in [0, 2, 3] {
        f.session.msgs[j].env.file.flags.seen = true;
    }
    f.session.toggle_collapse(true);
    assert_eq!(f.subjects().len(), 4, "the unread thread stayed open");
}

#[test]
fn uncollapse_jump_lands_on_the_unread_one() {
    let mut config = Config::default();
    config.index.uncollapse_jump = true;
    let mut f = thread_fixture_with(config);
    for m in &mut f.session.msgs {
        m.env.file.flags.seen = true;
    }
    let i = f
        .session
        .msgs
        .iter()
        .position(|m| m.env.subject == "Re: root again")
        .unwrap();
    f.session.msgs[i].env.file.flags.seen = false;
    f.select("root");
    f.session.toggle_collapse(false); // fold
    f.session.toggle_collapse(false); // and open again
    assert_eq!(
        f.subjects()[f.session.sel],
        "Re: root again",
        "the cursor followed the unread message"
    );
}

// ---- leaving and filing habits

#[test]
fn quit_no_refuses_and_ask_yes_asks_first() {
    let mut config = Config::default();
    config.mail.quit = Some("no".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    assert!(f.session.leave().is_none());
    assert_eq!(f.log.last_text(), "quitting is off ($quit = no)");
    assert!(f.session.take_request().is_none(), "still here");

    // The window's close button is not refused: it asks instead.
    let ask = f.session.leave_window();
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Quit rmut? ([yes]/no): ");

    // Unset is ask-yes, rmut's default (mutt's is yes).
    let mut f = Fixture::new(&["one"]);
    let ask = f.session.leave();
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Quit rmut? ([yes]/no): ");
    // n stays; a stray key (a second q) leaves the question standing;
    // Esc (Key::Other) stays; Enter takes the yes that ask-yes names.
    f.answer_key(ask, 'n');
    assert!(f.session.take_request().is_none(), "n stayed");
    let ask = f.session.leave().unwrap();
    let again = f.session.answer(Answer::Key(key_ask(ask), Key::Char('q')));
    assert!(matches!(&again, Some(Ask::Key { label, .. }) if label.starts_with("Quit rmut?")));
    assert!(f.session.take_request().is_none(), "q is no answer");
    assert!(
        f.session
            .answer(Answer::Key(key_ask(again.unwrap()), Key::Other))
            .is_none()
    );
    assert!(f.session.take_request().is_none(), "Esc stayed");
    let ask = f.session.leave();
    let what = key_ask(ask.unwrap());
    f.session.answer(Answer::Key(what, Key::Enter));
    assert!(
        matches!(f.session.take_request(), Some(crate::Request::Quit)),
        "Enter took the yes"
    );

    // yes leaves at once, from q and from the close button alike.
    let mut config = Config::default();
    config.mail.quit = Some("yes".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    assert!(f.session.leave().is_none());
    assert!(matches!(
        f.session.take_request(),
        Some(crate::Request::Quit)
    ));
    assert!(f.session.leave_window().is_none());
    assert!(matches!(
        f.session.take_request(),
        Some(crate::Request::Quit)
    ));

    // ask-no shows its default.
    let mut config = Config::default();
    config.mail.quit = Some("ask-no".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.leave();
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Quit rmut? (yes/[no]): ");
}

#[test]
fn uppercase_answers_are_the_lowercase_ones() {
    let mut config = Config::default();
    config.mail.quit = Some("ask-no".parse().unwrap());
    let mut f = Fixture::with_config(&["one"], config);
    // N stays, as n does, rather than calling the question off.
    let ask = f.session.leave();
    f.answer_key(ask, 'N');
    assert!(f.session.take_request().is_none(), "N stayed");
    // Y quits, as y does.
    let ask = f.session.leave();
    f.answer_key(ask, 'Y');
    assert!(
        matches!(f.session.take_request(), Some(crate::Request::Quit)),
        "Y took the yes"
    );
}

#[test]
fn confirmappend_asks_before_adding_to_a_mailbox_that_exists() {
    let target = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(target.path().join(sub)).unwrap();
    }
    let mut config = Config::default();
    config.mail.confirmappend = true;
    let mut f = Fixture::with_config(&["one"], config);
    let path = target.path().to_str().unwrap().to_string();
    let ask = f.session.ask_copy(crate::CopyOp::Copy, false);
    let ask = f.answer_line(ask, &path);
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        format!("Append messages to {path}? (y/n): ")
    );
    // n leaves the mailbox alone.
    f.answer_key(ask, 'n');
    assert_eq!(fs::read_dir(target.path().join("cur")).unwrap().count(), 0);
    let ask = f.session.ask_copy(crate::CopyOp::Copy, false);
    let ask = f.answer_line(ask, &path);
    f.answer_key(ask, 'y');
    assert_eq!(fs::read_dir(target.path().join("cur")).unwrap().count(), 1);
}

#[test]
fn save_name_offers_the_mailbox_named_after_the_sender() {
    let folder = tempfile::tempdir().unwrap();
    // $folder/s0 exists, so $save_name offers it; nothing else does.
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(folder.path().join("s0").join(sub)).unwrap();
    }
    let mut config = Config::default();
    config.mail.folder = Some(folder.path().display().to_string());
    config.mail.save_name = true;
    let mut f = Fixture::with_config(&["one"], config);
    let ask = f.session.ask_copy(crate::CopyOp::Save, false).unwrap();
    match &ask {
        Ask::Line { prefill, .. } => assert_eq!(prefill, "=s0"),
        _ => panic!("a line was asked for"),
    }
    // Without a mailbox of that name, $save_name offers nothing and
    // $force_name offers it anyway.
    f.session.config.mail.save_name = false;
    f.session.config.mail.force_name = true;
    fs::remove_dir_all(folder.path().join("s0")).unwrap();
    match f.session.ask_copy(crate::CopyOp::Save, false).unwrap() {
        Ask::Line { prefill, .. } => assert_eq!(prefill, "=s0"),
        _ => panic!("a line was asked for"),
    }
}

// ---- how the threads themselves are ordered

/// An old thread with a new reply, and a standalone message in
/// between: the two orders disagree about which comes first.
fn aux_fixture(sort_aux: Option<&str>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "old root", None);
    write_message(dir.path(), 1, "lone", None);
    write_message(
        dir.path(),
        2,
        "Re: old root",
        Some("In-Reply-To: <m0@example.com>\nReferences: <m0@example.com>"),
    );
    let mut config = Config::default();
    config.index.sort_aux = sort_aux.map(str::to_string);
    let (mut session, _) = open_here(dir.path(), config).unwrap();
    let log = Log::default();
    session.install_notices(Box::new(log.clone()));
    session.sort = SortKey::Threads;
    session.apply_sort();
    Fixture {
        _dir: dir,
        session,
        log,
    }
}

#[test]
fn sort_aux_decides_which_thread_comes_first() {
    // By the root's date: the old thread, then the lone message.
    assert_eq!(
        aux_fixture(None).subjects(),
        ["old root", "Re: old root", "lone"]
    );
    // By the newest message in each: the lone one is older than the
    // reply, so it goes first.
    assert_eq!(
        aux_fixture(Some("last-date-received")).subjects(),
        ["lone", "old root", "Re: old root"]
    );
    // reverse- turns the threads round and leaves each one's own
    // order alone.
    assert_eq!(
        aux_fixture(Some("reverse-date")).subjects(),
        ["lone", "old root", "Re: old root"]
    );
    assert_eq!(
        aux_fixture(Some("reverse-last-date-sent")).subjects(),
        ["old root", "Re: old root", "lone"]
    );
}

/// A thread of three in `dir/cur`: root, a reply, and a reply to the
/// reply, dated in that order.
fn write_thread(dir: &Path) {
    write_message(dir, 0, "root", None);
    write_message(dir, 1, "reply", Some("In-Reply-To: <m0@example.com>"));
    write_message(
        dir,
        2,
        "again",
        Some("References: <m0@example.com> <m1@example.com>"),
    );
}

fn threaded() -> Fixture {
    let mut f = Fixture::new(&[]);
    write_thread(f._dir.path());
    write_message(f._dir.path(), 3, "loner", None);
    f.session.rescan();
    f.session.sort = SortKey::Threads;
    f.session.apply_sort();
    f
}

fn depths(f: &Fixture) -> Vec<(String, usize)> {
    f.session
        .visible
        .iter()
        .map(|&i| {
            (
                f.session.msgs[i].env.subject.clone(),
                f.session.thread[i].depth,
            )
        })
        .collect()
}

#[test]
fn break_thread_rewrites_the_message_and_undo_puts_it_back() {
    let mut f = threaded();
    assert_eq!(
        depths(&f),
        [("root", 0), ("reply", 1), ("again", 2), ("loner", 0)].map(|(s, d)| (s.to_string(), d))
    );
    let path = f.path_of("reply");
    let before = fs::read(&path).unwrap();

    // The reply and what hangs under it become a thread of their
    // own; the file lost its In-Reply-To.
    f.select("reply");
    f.session.break_thread();
    assert_eq!(f.log.last_text(), "thread broken");
    assert_eq!(
        depths(&f),
        [("root", 0), ("reply", 0), ("again", 1), ("loner", 0)].map(|(s, d)| (s.to_string(), d))
    );
    let after = fs::read_to_string(&path).unwrap();
    assert!(!after.contains("In-Reply-To"), "{after}");
    assert!(after.contains("body of reply"), "the body is untouched");
    assert_eq!(f.subjects()[1], "reply", "the cursor's message stays");

    // A root has nothing to break.
    f.select("root");
    f.session.break_thread();
    assert_eq!(f.log.last_text(), "already a thread of its own");

    // z writes the old bytes back and re-threads.
    f.session.undo_last();
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(depths(&f)[1], ("reply".to_string(), 1));
    assert_eq!(depths(&f)[2], ("again".to_string(), 2));
}

/// Four messages, three of them one subject and not a References
/// header between them: the shape a notification robot sends.
fn subject_only() -> Fixture {
    let mut f = Fixture::new(&[]);
    let dir = f._dir.path().to_path_buf();
    write_message(&dir, 0, "proj | a change (!1661)", None);
    write_message(&dir, 1, "Re: proj | a change (!1661)", None);
    write_message(&dir, 2, "Re: proj | a change (!1661)", None);
    write_message(&dir, 3, "something else", None);
    f.session.rescan();
    f.session.sort = SortKey::Threads;
    f.session.apply_sort();
    f
}

#[test]
fn mail_carrying_no_references_threads_by_subject() {
    let mut f = subject_only();
    let shape = |f: &Fixture| -> Vec<(String, usize, bool)> {
        f.session
            .visible
            .iter()
            .map(|&i| {
                (
                    f.session.msgs[i].env.subject.clone(),
                    f.session.thread[i].depth,
                    f.session.subject_threaded(i),
                )
            })
            .collect()
    };
    // mutt's shape: the oldest is the root, the later ones a flat fan
    // under it, each marked as put there by its subject.
    assert_eq!(
        shape(&f),
        [
            ("proj | a change (!1661)", 0, false),
            ("Re: proj | a change (!1661)", 1, true),
            ("Re: proj | a change (!1661)", 1, true),
            ("something else", 0, false),
        ]
        .map(|(s, d, p)| (s.to_string(), d, p))
    );

    // $strict_threads: four threads again, and the index says so at
    // once, without a re-sort by hand.
    f.session.run_command_line("set strict_threads=yes");
    assert!(shape(&f).iter().all(|(_, depth, _)| *depth == 0));
    f.session.run_command_line("set strict_threads=no");
    assert_eq!(shape(&f)[1].1, 1);

    // $sort_re: set (mutt's default), only a Re: subject joins, so a
    // second message merely repeating the subject stands alone.
    write_message(f._dir.path(), 4, "proj | a change (!1661)", None);
    touch_dirs(f._dir.path());
    f.session.rescan();
    f.session.apply_sort();
    assert_eq!(
        shape(&f)[4],
        ("proj | a change (!1661)".to_string(), 0, false)
    );
    // Unset, any equal subject joins.
    f.session.run_command_line("set sort_re=no");
    assert_eq!(
        shape(&f)[3],
        ("proj | a change (!1661)".to_string(), 1, true)
    );
}

#[test]
fn break_thread_takes_a_message_out_of_a_subject_group_for_good() {
    let mut f = subject_only();
    f.session.select(1);
    let path = f.session.msgs[f.session.visible[1]].env.file.path.clone();
    let before = fs::read(&path).unwrap();

    // mutt cannot do this: with no headers to clear, its subject
    // grouping hangs the message straight back. rmut marks the file.
    f.session.break_thread();
    assert_eq!(f.log.last_text(), "thread broken");
    let depths: Vec<usize> = f
        .session
        .visible
        .iter()
        .map(|&i| f.session.thread[i].depth)
        .collect();
    assert_eq!(depths, [0, 0, 1, 0], "the broken one stands on its own");
    let after = fs::read_to_string(&path).unwrap();
    assert!(after.contains("X-Rmut-Thread: broken"), "{after}");

    // And there is nothing left to break.
    f.session.select(1);
    f.session.break_thread();
    assert_eq!(f.log.last_text(), "already a thread of its own");

    // Undo puts the file, and the grouping, back.
    f.session.undo_last();
    assert_eq!(fs::read(&path).unwrap(), before);
    let depths: Vec<usize> = f
        .session
        .visible
        .iter()
        .map(|&i| f.session.thread[i].depth)
        .collect();
    assert_eq!(depths, [0, 1, 1, 0]);
}

#[test]
fn link_threads_hangs_the_tagged_messages_under_the_cursor() {
    let mut f = threaded();
    // Needs something tagged, and a Message-ID to point at.
    f.select("root");
    f.session.link_threads();
    assert_eq!(f.log.last_text(), "first tag the message(s) to link");

    f.tag("loner");
    f.session.link_threads();
    assert_eq!(f.log.last_text(), "1 linked");
    assert!(!f.is_tagged("loner"), "mutt untags what it linked");
    let text = fs::read_to_string(f.path_of("loner")).unwrap();
    assert!(text.contains("In-Reply-To: <m0@example.com>"), "{text}");
    assert_eq!(
        depths(&f),
        [("root", 0), ("reply", 1), ("again", 2), ("loner", 1)].map(|(s, d)| (s.to_string(), d))
    );
    assert_eq!(
        f.subjects()[f.session.sel],
        "root",
        "the cursor stays on the parent"
    );

    // One step back: the tag and the file.
    f.session.undo_last();
    assert!(f.is_tagged("loner"));
    assert_eq!(depths(&f)[3], ("loner".to_string(), 0));

    // Without thread sort, as in mutt, they refuse.
    f.session.sort = SortKey::Date;
    f.session.apply_sort();
    f.session.link_threads();
    assert_eq!(
        f.log.last_text(),
        "thread operations need thread sort (o t)"
    );
}

#[test]
fn read_thread_and_parent_message() {
    let mut f = threaded();
    for m in &mut f.session.msgs {
        m.env.file.flags.seen = false;
    }
    // Ctrl+R on the reply: its whole thread, three messages.
    f.select("reply");
    f.session
        .thread_mark(crate::ThreadScope::Thread, crate::ThreadOp::Read);
    assert_eq!(f.log.last_text(), "3 marked read");
    let unread = |f: &Fixture| {
        f.session
            .msgs
            .iter()
            .filter(|m| !m.env.file.flags.seen)
            .map(|m| m.env.subject.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(unread(&f), ["loner"]);
    f.session.undo_last();
    assert_eq!(unread(&f).len(), 4);
    // Esc r: the message and its replies only.
    f.select("reply");
    f.session
        .thread_mark(crate::ThreadScope::Subthread, crate::ThreadOp::Read);
    assert_eq!(unread(&f), ["root", "loner"]);

    // P walks up, root-message goes straight to the top.
    f.select("again");
    f.session.jump_parent(false);
    assert_eq!(f.subjects()[f.session.sel], "reply");
    f.session.jump_parent(false);
    assert_eq!(f.subjects()[f.session.sel], "root");
    f.session.jump_parent(false);
    assert_eq!(f.log.last_text(), "no parent message");
    f.select("again");
    f.session.jump_parent(true);
    assert_eq!(f.subjects()[f.session.sel], "root");
}

#[test]
fn thread_patterns_see_the_whole_thread() {
    let mut f = threaded();
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~(~s again)");
    assert_eq!(f.subjects(), ["root", "reply", "again"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~<(~s root)");
    assert_eq!(f.subjects(), ["reply"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~>(~s again)");
    assert_eq!(f.subjects(), ["reply"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~$");
    assert_eq!(f.subjects(), ["loner"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "");
    // ~v: a folded thread's head, a thread of one included.
    f.session.toggle_collapse(true);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~v");
    assert_eq!(f.subjects(), ["root", "loner"]);
}

#[test]
fn reply_regexp_strips_the_prefix_it_names() {
    let mut config = reply_config();
    config.mail.reply_regexp = Some(r"^(re|aw):[ \t]*".into());
    let mut f = Fixture::with_config(&[], config);
    write_message(f._dir.path(), 0, "AW: Lunch", None);
    write_message(f._dir.path(), 1, "Re[2]: Dinner", None);
    f.session.rescan();
    assert_eq!(f.session.reply_subject("AW: Lunch"), "Re: Lunch");
    // Not in this regex, so it stacks, as mutt's would.
    assert_eq!(
        f.session.reply_subject("Re[2]: Dinner"),
        "Re: Re[2]: Dinner"
    );
    f.session.config.mail.reply_regexp = None;
    f.session.recompile();
    assert_eq!(f.session.reply_subject("Re[2]: Dinner"), "Re: Dinner");
}

#[test]
fn edit_label_writes_x_label_and_sorts_by_it() {
    let mut f = Fixture::new(&["apple", "cherry", "banana"]);
    // Label two of them; the third stays unlabelled.
    f.select("cherry");
    f.session.edit_label("zeta", false);
    assert_eq!(f.log.last_text(), "labelled 1 message(s)");
    f.select("apple");
    f.session.edit_label("alpha", false);

    // The header reached the file, and re-parsing sees it.
    let text = fs::read_to_string(f.path_of("apple")).unwrap();
    assert!(text.contains("X-Label: alpha"), "{text}");
    assert_eq!(
        f.session
            .msgs
            .iter()
            .find(|m| m.env.subject == "apple")
            .unwrap()
            .env
            .label
            .as_deref(),
        Some("alpha")
    );

    // sort=label: alpha, zeta, then the unlabelled one last.
    f.session.sort = SortKey::Label;
    f.session.apply_sort();
    assert_eq!(f.subjects(), ["apple", "cherry", "banana"]);

    // ~y finds a label, %y is available through the format.
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~y alpha");
    assert_eq!(f.subjects(), ["apple"]);
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "");

    // Clearing it: empty value drops the header.
    f.select("apple");
    f.session.edit_label("", false);
    assert_eq!(f.log.last_text(), "label cleared on 1 message(s)");
    let text = fs::read_to_string(f.path_of("apple")).unwrap();
    assert!(!text.contains("X-Label"), "{text}");

    // z puts the header back.
    f.session.undo_last();
    assert!(
        fs::read_to_string(f.path_of("apple"))
            .unwrap()
            .contains("X-Label: alpha")
    );
}

#[test]
fn the_read_only_pattern_table() {
    // A mailbox where read/replied/old and label/subscribed all
    // differ, so each term picks out its own.
    let mut f = Fixture::new(&[]);
    let d = f._dir.path();
    // read (cur, S): apple; unread old (cur, no S): pear;
    // new (new/): plum; replied (cur, RS): quince.
    fs::write(
        d.join("cur").join("0000.rmut:2,S"),
        "From: a@x\nTo: me@example.com\nSubject: apple\nDate: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <a@x>\n\nbody\n",
    )
    .unwrap();
    fs::write(
        d.join("cur").join("0001.rmut:2,"),
        "From: a@x\nTo: me@example.com\nSubject: pear\nDate: Mon, 11 Mar 2024 10:00:00 +0000\nMessage-ID: <p@x>\n\nbody\n",
    )
    .unwrap();
    fs::write(
        d.join("new").join("plum.rmut"),
        "From: a@x\nSubject: plum\nDate: Mon, 12 Mar 2024 10:00:00 +0000\nMessage-ID: <pl@x>\n\nbody\n",
    )
    .unwrap();
    fs::write(
        d.join("cur").join("0003.rmut:2,RS"),
        "From: a@x\nCc: list@team.example.com\nSubject: quince\nDate: Mon, 13 Mar 2024 10:00:00 +0000\nMessage-ID: <q@x>\n\nbody\n",
    )
    .unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();

    let limit = |f: &mut Fixture, pat: &str| {
        let ask = Some(f.session.ask_limit());
        f.answer_line(ask, pat);
        let mut s = f.subjects();
        s.sort();
        let ask = Some(f.session.ask_limit());
        f.answer_line(ask, "");
        s
    };
    assert_eq!(limit(&mut f, "~R"), ["apple", "quince"]);
    assert_eq!(limit(&mut f, "~O"), ["pear"]);
    assert_eq!(limit(&mut f, "~Q"), ["quince"]);
    // ~B reads the whole message; the body of apple holds "body".
    assert_eq!(limit(&mut f, "~B quince"), ["quince"]);
    // ~L is from-or-to; a@x is the sender of all four.
    assert_eq!(limit(&mut f, "~L a@x").len(), 4);

    // ~u needs a subscribed list.
    f.session.config.mail.subscribed = vec!["team\\.example\\.com".into()];
    f.session.recompile();
    assert_eq!(limit(&mut f, "~u"), ["quince"]);

    // The refusals name themselves rather than reading as unknown.
    let ask = Some(f.session.ask_limit());
    f.answer_line(ask, "~g");
    assert_eq!(f.log.last_text(), "bad pattern: ~g is not supported");
}

#[test]
fn decode_save_writes_the_decoded_message() {
    let mut f = Fixture::new(&[]);
    let d = f._dir.path().to_path_buf();
    // A base64 text/plain message: the raw body is not readable text.
    fs::write(
        d.join("cur").join("0000.rmut:2,S"),
        "From: Jane <jane@example.com>\nTo: me@example.com\nSubject: encoded\n         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <e@x>\n         MIME-Version: 1.0\nContent-Type: text/plain\nContent-Transfer-Encoding: base64\n\n         aGVsbG8gd29ybGQK\n",
    )
    .unwrap();
    touch_dirs(&d);
    f.session.check_new_mail();

    let out = d.join("decoded");
    // decode-save: the delivered copy holds the decoded body.
    let ask = f
        .session
        .ask_copy_decode(crate::CopyOp::Save, false, crate::CopyForm::Decoded);
    f.answer_line(ask, out.to_str().unwrap());
    assert!(
        f.log.last_text().starts_with("saved to"),
        "{}",
        f.log.last_text()
    );
    let copy_path = fs::read_dir(out.join("cur"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let body = fs::read_to_string(&copy_path).unwrap();
    assert!(body.contains("hello world"), "decoded: {body}");
    assert!(!body.contains("aGVsbG8"), "still base64: {body}");
    assert!(
        body.contains("Subject: encoded"),
        "weeded headers kept: {body}"
    );
    // The original was marked deleted, and z brings it back.
    assert!(f.session.msgs[0].env.file.flags.deleted);
    f.session.undo_last();
    assert!(!f.session.msgs[0].env.file.flags.deleted);
    assert!(!copy_path.exists(), "undo removed the copy");

    // A plain copy keeps the raw base64.
    let out2 = d.join("raw");
    let ask = f.session.ask_copy(crate::CopyOp::Copy, false);
    f.answer_line(ask, out2.to_str().unwrap());
    let raw = fs::read_to_string(
        fs::read_dir(out2.join("cur"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    assert!(raw.contains("aGVsbG8"), "copy stays raw: {raw}");
}

#[test]
fn pipe_split_runs_the_command_per_message() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    for m in &mut f.session.msgs {
        m.env.tagged = true;
    }
    let count = f._dir.path().join("count");
    let cmd = format!("printf x >> {}", count.display());
    // pipe_split off (default): one run over all three.
    f.session.pipe_message(&cmd, true);
    assert_eq!(fs::read_to_string(&count).unwrap(), "x");
    fs::remove_file(&count).unwrap();
    // pipe_split on: one run each.
    f.session.config.mail.pipe_split = Some(true);
    f.session.pipe_message(&cmd, true);
    assert_eq!(fs::read_to_string(&count).unwrap(), "xxx");
}

#[test]
fn sort_by_to_and_unsorted() {
    let mut f = Fixture::new(&[]);
    let d = f._dir.path().to_path_buf();
    // Three messages addressed to different people, written in a
    // fixed file order so "unsorted" is predictable.
    let write = |name: &str, to: &str, subj: &str| {
        fs::write(
            d.join("cur").join(format!("{name}:2,S")),
            format!("From: s@x\nTo: {to}\nSubject: {subj}\nDate: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <{name}@x>\n\nbody\n"),
        )
        .unwrap();
    };
    write("0001", "zoe@example.com", "first");
    write("0002", "amy@example.com", "second");
    write("0003", "mike@example.com", "third");
    touch_dirs(&d);
    f.session.check_new_mail();

    f.session.sort = SortKey::To;
    f.session.apply_sort();
    assert_eq!(f.subjects(), ["second", "third", "first"]); // amy, mike, zoe

    // Unsorted: the on-disk (file name) order.
    f.session.sort = SortKey::Unsorted;
    f.session.apply_sort();
    assert_eq!(f.subjects(), ["first", "second", "third"]);

    // The sort menu keys reach them (o = to, u = unsorted).
    let ask = Some(f.session.ask_sort());
    f.answer_key(ask, 'o');
    assert_eq!(f.session.sort, SortKey::To);
    let ask = Some(f.session.ask_sort());
    f.answer_key(ask, 'u');
    assert_eq!(f.session.sort, SortKey::Unsorted);
}

/// The undo stack drops its oldest steps past 32 steps or past
/// 100,000 marks in all, and the running count of marks follows every
/// push, undo and drop.
#[test]
fn the_undo_stack_keeps_its_bounds() {
    let mut f = Fixture::new(&["one"]);
    let step = |what: &str, n: usize| crate::UndoStep {
        what: what.to_string(),
        marks: (0..n)
            .map(|i| crate::MsgMark {
                path: PathBuf::from(format!("/nowhere/{i}")),
                flags: Default::default(),
                is_new: false,
                tagged: false,
                dirty: false,
                purge: false,
                refile: None,
            })
            .collect(),
        sel: None,
        created: Vec::new(),
        note: None,
        rewritten: Vec::new(),
    };
    for i in 0..40 {
        f.session.push_undo_step(step(&format!("step {i}"), 1));
    }
    assert_eq!(f.session.undo.len(), 32);
    assert_eq!(f.session.undo_marks, 32);
    assert_eq!(f.session.undo.front().unwrap().what, "step 8");

    for n in [40_000, 40_000, 40_000] {
        f.session.push_undo_step(step("big", n));
    }
    // The 32 small steps and the first big one went to make room.
    assert_eq!(f.session.undo.len(), 2);
    assert_eq!(f.session.undo_marks, 80_000);
    f.session.undo_last();
    assert_eq!(f.session.undo_marks, 40_000);
    // One step alone is kept, however big.
    f.session.push_undo_step(step("huge", 200_000));
    assert_eq!(f.session.undo.len(), 1);
    assert_eq!(f.session.undo_marks, 200_000);
    f.session.undo_last();
    assert_eq!(f.session.undo_marks, 0);
}

/// A reversed sort on a computed key (lowercased, prefixes stripped)
/// keeps messages with equal keys in the order they were in, as the
/// reversed comparison it replaced did.
#[test]
fn a_reversed_sort_keeps_ties_in_place() {
    let mut f = Fixture::new(&[]);
    let d = f._dir.path().to_path_buf();
    let write = |name: &str, to: &str, subj: &str| {
        fs::write(
            d.join("cur").join(format!("{name}:2,S")),
            format!("From: s@x\nTo: {to}\nSubject: {subj}\nDate: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <{name}@x>\n\nbody\n"),
        )
        .unwrap();
    };
    write("0001", "Zoe@example.com", "Re: lunch");
    write("0002", "amy@example.com", "dinner");
    write("0003", "zoe@example.com", "lunch");
    touch_dirs(&d);
    f.session.check_new_mail();
    f.session.sort = SortKey::Unsorted;
    f.session.apply_sort();

    f.session.sort = SortKey::To;
    f.session.sort_rev = true;
    f.session.apply_sort();
    assert_eq!(f.subjects(), ["Re: lunch", "lunch", "dinner"]);

    f.session.sort = SortKey::Subject;
    f.session.apply_sort();
    assert_eq!(f.subjects(), ["Re: lunch", "lunch", "dinner"]);
    f.session.sort_rev = false;
    f.session.apply_sort();
    assert_eq!(f.subjects(), ["dinner", "Re: lunch", "lunch"]);
}

#[test]
fn postpone_quadoption_decides_without_asking() {
    // Stage a draft the way the compose flow does, then leave it.
    let stage = |postpone: &str| -> Fixture {
        let mut config = reply_config();
        config.mail.postpone = Some(postpone.parse().unwrap());
        let mut f = Fixture::with_config(&["one"], config);
        let ask = f.session.start_compose(crate::ComposeKind::New);
        let ask = f.answer_line(ask, "someone@example.com");
        let _ = f.answer_line(ask, "a subject");
        let draft = draft_from_requests(&mut f.session);
        // Make the file look edited, or abort_unmodified drops it.
        let text = fs::read_to_string(&draft.path).unwrap();
        fs::write(&draft.path, format!("{text}a line of my own\n")).unwrap();
        f.session.set_draft(draft);
        assert!(f.session.draft().is_some());
        f
    };

    // no: discard without a question.
    let mut f = stage("no");
    assert!(f.session.ask_postpone().is_none(), "no question");
    assert_eq!(f.log.last_text(), "message discarded");
    assert!(!f.session.has_postponed(), "nothing was filed");

    // yes: postpone without a question.
    let mut f = stage("yes");
    assert!(f.session.ask_postpone().is_none());
    assert!(f.session.has_postponed(), "the draft was filed");

    // ask-no: a question whose Enter discards.
    let mut f = stage("ask-no");
    let ask = f.session.ask_postpone();
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Postpone this message? (yes/[no]): "
    );
    assert!(f.answer_enter(ask).is_none());
    assert!(!f.session.has_postponed(), "Enter discarded it");

    // ask-yes (the default): Enter postpones.
    let mut f = stage("ask-yes");
    let ask = f.session.ask_postpone();
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Postpone this message? ([yes]/no): "
    );
    assert!(f.answer_enter(ask).is_none());
    assert!(f.session.has_postponed(), "Enter filed it");

    // A stray key (a second q) leaves the question standing, as
    // mutt_yesorno does; Esc or Ctrl+G (Key::Other) goes back to the
    // menu with the draft kept.
    let mut f = stage("ask-yes");
    let ask = f.session.ask_postpone().unwrap();
    let again = f.session.answer(Answer::Key(key_ask(ask), Key::Char('q')));
    assert!(matches!(&again, Some(Ask::Key { label, .. }) if label.starts_with("Postpone")));
    assert!(f.session.draft().is_some(), "still composing");
    assert!(
        f.session
            .answer(Answer::Key(key_ask(again.unwrap()), Key::Other))
            .is_none()
    );
    assert!(f.session.draft().is_some(), "Esc keeps the draft");
    assert!(!f.session.has_postponed());
}

#[test]
fn reply_crypto_defaults_from_the_original() {
    use crate::{ComposeBase, ComposeKind, Security};
    let mut config = reply_config();
    config.pgp.reply_sign = true;
    config.pgp.reply_encrypt = true;
    let mut f = Fixture::new(&[]);
    f.session.config = config;
    let _ = f.session.recompile();

    let write = |dir: &std::path::Path, name: &str, ctype: &str, body: &str| -> ComposeBase {
        let path = dir.join("cur").join(format!("{name}:2,S"));
        fs::write(
            &path,
            format!("From: s@x\nSubject: q\nContent-Type: {ctype}\n\n{body}\n"),
        )
        .unwrap();
        ComposeBase {
            path,
            reply_to: String::new(),
            from_hdr: String::new(),
            has_reply_to: false,
            orig_to: String::new(),
            orig_cc: String::new(),
            list_post: None,
            followup_to: String::new(),
            from_addr: String::new(),
            from_display: String::new(),
            subject: "q".into(),
            date: 0,
            msg_id: None,
            references: vec![],
        }
    };
    let dir = f._dir.path().to_path_buf();

    // A signed original: reply defaults to signed.
    let signed = write(
        &dir,
        "0001",
        "multipart/signed; protocol=\"application/pgp-signature\"; boundary=b",
        "--b\nContent-Type: text/plain\n\nhi\n--b--",
    );
    assert_eq!(
        f.session.security_for(&ComposeKind::Reply, Some(&signed)),
        Security::Sign
    );

    // An encrypted original: reply defaults to encrypted.
    let enc = write(
        &dir,
        "0002",
        "multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=b",
        "--b\nContent-Type: application/pgp-encrypted\n\nVersion: 1\n--b--",
    );
    assert_eq!(
        f.session.security_for(&ComposeKind::Reply, Some(&enc)),
        Security::Encrypt
    );

    // A plain original: nothing.
    let plain = write(&dir, "0003", "text/plain", "just words");
    assert_eq!(
        f.session.security_for(&ComposeKind::Reply, Some(&plain)),
        Security::None
    );
    // Forwarding a signed message does not inherit the default: only
    // replies do, as in mutt.
    assert_eq!(
        f.session.security_for(&ComposeKind::Forward, Some(&signed)),
        Security::None
    );
    // The setting off: back to none even for a signed original.
    f.session.config.pgp.reply_sign = false;
    assert_eq!(
        f.session.security_for(&ComposeKind::Reply, Some(&signed)),
        Security::None
    );
}

/// The window's filter bar sets the limit as it is typed: quietly
/// (the bar shows its own "no matches"), with a bad pattern handed
/// back and the limit left as it was, and None lifting it.
#[test]
fn a_quick_limit_narrows_quietly() {
    let mut f = Fixture::new(&["lunch", "budget", "lunch again"]);
    f.session.set_quick_limit(Some("~s lunch")).unwrap();
    assert_eq!(f.subjects(), ["lunch", "lunch again"]);
    f.session.set_quick_limit(Some("~s nothing-here")).unwrap();
    assert!(f.subjects().is_empty());
    assert!(f.log.notices().is_empty(), "{:?}", f.log.notices());
    f.session.set_quick_limit(Some("~s lunch")).unwrap();
    assert!(f.session.set_quick_limit(Some("~s (")).is_err());
    assert_eq!(f.subjects(), ["lunch", "lunch again"], "kept");
    assert!(f.log.notices().is_empty(), "{:?}", f.log.notices());
    f.session.set_quick_limit(None).unwrap();
    assert_eq!(f.subjects().len(), 3);
    assert!(f.session.limit.is_none());
}

#[test]
fn simple_search_expands_a_bare_word() {
    // Three messages: the word "budget" appears in one subject, one
    // body, and nowhere in the third.
    let mut f = Fixture::new(&[]);
    let d = f._dir.path().to_path_buf();
    let write = |name: &str, subject: &str, body: &str| {
        fs::write(
            d.join("cur").join(format!("{name}:2,S")),
            format!("From: s@x\nSubject: {subject}\nDate: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <{name}@x>\n\n{body}\n"),
        )
        .unwrap();
    };
    write("0001", "the budget", "hello");
    write("0002", "lunch", "the budget is tight");
    write("0003", "lunch", "nothing here");
    touch_dirs(&d);
    f.session.check_new_mail();

    // Default template (~f %s | ~s %s): the word hits the subject
    // only, so message two (body only) is not found.
    let limit = |f: &mut Fixture, pat: &str| {
        let ask = Some(f.session.ask_limit());
        f.answer_line(ask, pat);
        let mut subs = f.subjects();
        subs.sort();
        let ask = Some(f.session.ask_limit());
        f.answer_line(ask, "");
        subs
    };
    assert_eq!(limit(&mut f, "budget"), ["the budget"]);

    // A template that adds the body finds message two as well.
    f.session.config.mail.simple_search = Some("~f %s | ~s %s | ~b %s".into());
    let mut hits = limit(&mut f, "budget");
    hits.sort();
    assert_eq!(hits, ["lunch", "the budget"]);

    // A word with a ~ is a pattern already: ~s lunch, not expanded.
    assert_eq!(limit(&mut f, "~s lunch"), ["lunch", "lunch"]);
}

#[test]
fn wrap_search_can_be_turned_off() {
    // jane, petr, jane again: searching "jane" from the second jane
    // finds nothing forward unless the search wraps.
    let mut f = Fixture::new(&["from jane", "from petr", "also jane"]);
    for (i, m) in f.session.msgs.iter_mut().enumerate() {
        m.env.from = if i == 1 { "petr".into() } else { "jane".into() };
    }
    // Search sets last_search; put the cursor on the last message.
    let ask = Some(f.session.ask_search(false));
    f.answer_line(ask, "~f jane");
    f.session.select(2);

    // With wrap on (default), n from the last match wraps to the first.
    f.session.search_next();
    assert_eq!(f.session.sel, 0);
    assert_eq!(f.log.last_text(), "search wrapped");

    // With wrap off, n from the last match stops.
    f.session.config.mail.wrap_search = Some(false);
    f.session.select(2);
    f.session.search_next();
    assert_eq!(f.session.sel, 2, "stayed put");
    assert_eq!(f.log.last_text(), "not found");
}

#[test]
fn hide_thread_subject_blanks_a_repeated_subject() {
    // A thread: root "Plan", reply "Re: Plan" (same subject), reply
    // "New idea" (different). hide_thread_subject blanks the first
    // reply's subject but not the second's.
    let mut f = Fixture::new(&[]);
    let d = f._dir.path().to_path_buf();
    write_message(&d, 0, "Plan", None);
    write_message(&d, 1, "Re: Plan", Some("In-Reply-To: <m0@example.com>"));
    write_message(
        &d,
        2,
        "New idea",
        Some("References: <m0@example.com> <m1@example.com>"),
    );
    touch_dirs(&d);
    f.session.check_new_mail();
    f.session.sort = SortKey::Threads;
    f.session.apply_sort();

    // Off (default): nothing hidden.
    let hidden: Vec<bool> = (0..f.session.msgs.len())
        .map(|mi| f.session.subject_hidden(mi))
        .collect();
    assert_eq!(hidden, [false, false, false]);

    // On: the reply repeating "Plan" is hidden, the new-subject one is
    // not, and the root never is.
    f.session.config.index.hide_thread_subject = Some(true);
    let hidden_of = |f: &Fixture, subject: &str| {
        let mi = f
            .session
            .msgs
            .iter()
            .position(|m| m.env.subject == subject)
            .unwrap();
        f.session.subject_hidden(mi)
    };
    assert!(!hidden_of(&f, "Plan"), "the root shows");
    assert!(hidden_of(&f, "Re: Plan"), "the repeated subject hides");
    assert!(!hidden_of(&f, "New idea"), "a fresh subject shows");
}

// ---- functions by name ----

/// A page of index, for the functions that move by one.
const PAGE: usize = 10;

impl Fixture {
    /// Run an index function by the name a muttrc would bind, which
    /// is the only way a front end reaches one.
    fn run(&mut self, name: &str) -> Outcome {
        self.run_on(name, false)
    }

    /// The same, with mutt's tag-prefix in front of it.
    fn run_tagged(&mut self, name: &str) -> Outcome {
        self.run_on(name, true)
    }

    fn run_on(&mut self, name: &str, tagged: bool) -> Outcome {
        let function =
            Function::from_name(name).unwrap_or_else(|| panic!("no such function {name:?}"));
        self.session.run_function(function, tagged, PAGE)
    }
}

/// The question a function stopped at, for handing to `answer_line`.
fn asked(outcome: Outcome) -> Option<Ask> {
    match outcome {
        Outcome::Ask(ask) => Some(ask),
        _ => None,
    }
}

fn front(outcome: Outcome) -> FrontOp {
    match outcome {
        Outcome::Front(op) => op,
        _ => panic!("expected something only a front end can do"),
    }
}

#[test]
fn every_function_answers_to_the_name_it_prints() {
    for &function in Function::all() {
        assert_eq!(
            Function::from_name(function.name()),
            Some(function),
            "{} does not round-trip",
            function.name()
        );
        assert!(
            !function.describe().is_empty(),
            "{} has nothing to say for itself",
            function.name()
        );
    }
    assert_eq!(Function::from_name("fly-to-the-moon"), None);
}

#[test]
fn delete_marks_and_moves_on() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.select("one");
    f.run("delete");
    assert!(f.is_deleted("one"));
    // mutt's $resolve: the cursor is on the next message.
    assert_eq!(f.subjects()[f.session.sel], "two");
    f.run("undo");
    assert!(!f.is_deleted("one"));
}

#[test]
fn the_tagged_set_is_what_the_tag_prefix_hands_over() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.tag("one");
    f.tag("three");
    f.run_tagged("delete");
    assert!(f.is_deleted("one") && f.is_deleted("three"));
    assert!(!f.is_deleted("two"), "the untagged one is left alone");
}

#[test]
fn the_tag_prefix_refuses_with_nothing_tagged() {
    let mut f = Fixture::new(&["one", "two"]);
    assert!(matches!(f.run("tag-prefix"), Outcome::Done));
    assert_eq!(f.log.last_text(), "no tagged messages");
    f.tag("two");
    assert!(matches!(front(f.run("tag-prefix")), FrontOp::TagPrefix));
    assert_eq!(f.log.last_text(), "Tag- (1 message)");
}

#[test]
fn what_the_tag_prefix_asks_says_how_many() {
    // A tag-prefixed prompt counts what it is about to act on, so a
    // forgotten tag further down the list shows before it is too late.
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.tag("one");
    f.tag("three");
    assert!(matches!(front(f.run("tag-prefix")), FrontOp::TagPrefix));
    assert_eq!(f.log.last_text(), "Tag- (2 messages)");
    let label =
        |f: &mut Fixture, name: &str| ask_label(&asked(f.run_tagged(name)).unwrap()).to_string();
    assert_eq!(label(&mut f, "save"), "Save 2 tagged messages to mailbox: ");
    assert_eq!(label(&mut f, "copy"), "Copy 2 tagged messages to mailbox: ");
    assert_eq!(
        label(&mut f, "decode-copy"),
        "Decode-copy 2 tagged messages to mailbox: "
    );
    assert_eq!(label(&mut f, "pipe"), "Pipe 2 tagged messages to command: ");
    assert_eq!(label(&mut f, "bounce"), "Bounce 2 tagged messages to: ");
    assert_eq!(label(&mut f, "edit-label"), "Label 2 tagged messages: ");
    let ask = f.session.ask_bounce(true);
    let ask = f.answer_line(ask, "someone@example.com");
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Bounce 2 tagged messages to someone@example.com? (y/n): "
    );
    assert_eq!(label(&mut f, "print"), "Print 2 tagged messages? (y/n): ");
    // Without the prefix the prompts stay as they were.
    assert_eq!(
        ask_label(&asked(f.run("save")).unwrap()),
        "Save to mailbox: "
    );
    assert_eq!(ask_label(&asked(f.run("edit-label")).unwrap()), "Label: ");
}

#[test]
fn the_tag_prefix_on_tag_untags_them_all() {
    // mutt's `;t` (curs_main.c OP_TAG under the tag flag): every
    // visible message untagged, the cursor staying put - never a
    // toggle of the current row.
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.tag("one");
    f.tag("three");
    f.session.sel = 1;
    f.run_tagged("tag");
    assert!(!f.is_tagged("one") && !f.is_tagged("three"));
    assert_eq!(f.session.sel, 1, "the cursor stays put");
    // One undo step brings the sweep back.
    f.session.undo_last();
    assert!(f.is_tagged("one") && f.is_tagged("three"));
    assert!(!f.is_tagged("two"));
}

#[test]
fn a_function_that_needs_an_answer_hands_the_question_back() {
    let mut f = Fixture::new(&["alpha", "beta"]);
    let ask = asked(f.run("limit")).expect("limit asks for a pattern");
    assert!(ask_label(&ask).starts_with("Limit"));
    f.answer_line(Some(ask), "~s beta");
    assert_eq!(f.subjects(), ["beta"]);
}

#[test]
fn what_only_a_front_end_can_do_comes_back_named() {
    let mut f = Fixture::new(&["one"]);
    assert!(matches!(
        front(f.run("reply")),
        FrontOp::Compose(crate::ComposeKind::Reply)
    ));
    assert!(matches!(front(f.run("help")), FrontOp::Help));
    assert!(matches!(
        front(f.run("change-mailbox-readonly")),
        FrontOp::ChangeMailbox { read_only: true }
    ));
}

/// R136: with or without query_command, Q asks for the address book's
/// query (it searches the aliases and the history too); until R136 it
/// refused without one.
#[test]
fn a_query_asks_with_or_without_query_command() {
    let mut f = Fixture::new(&["one"]);
    assert!(matches!(front(f.run("query")), FrontOp::Query));
    f.session.config.mail.query_command = Some("lbdbq".into());
    assert!(matches!(front(f.run("query")), FrontOp::Query));
}

#[test]
fn page_motion_moves_by_the_page_it_is_given() {
    let mut f = Fixture::new(&["one", "two", "three", "four", "five"]);
    f.select("one");
    f.session.run_function(Function::PageDown, false, 3);
    assert_eq!(f.subjects()[f.session.sel], "four");
    f.session.run_function(Function::PageUp, false, 2);
    assert_eq!(f.subjects()[f.session.sel], "two");
}

#[test]
fn a_read_only_mailbox_refuses_the_functions_that_would_write() {
    let mut f = Fixture::new(&["one"]);
    f.session.read_only = true;
    f.run("delete");
    assert!(!f.is_deleted("one"));
    assert!(
        f.log.last_text().contains("read-only"),
        "{}",
        f.log.last_text()
    );
}

// ---- R85: the marks and the poll knobs

#[test]
fn delete_untag_takes_the_tag_off_a_deleted_message() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    f.tag("one");
    f.tag("two");
    f.session.run_function(Function::Delete, true, 10);
    assert!(f.is_deleted("one") && f.is_deleted("two"));
    assert!(
        !f.is_tagged("one") && !f.is_tagged("two"),
        "mutt's $delete_untag"
    );

    // Off: the tag stays on the deleted message.
    let mut config = Config::default();
    config.mail.delete_untag = Some(false);
    let mut f = Fixture::with_config(&["one", "two"], config);
    f.tag("one");
    f.session.run_function(Function::Delete, true, 10);
    assert!(f.is_deleted("one") && f.is_tagged("one"));
}

#[test]
fn flag_safe_keeps_a_flagged_message_from_every_delete() {
    let mut config = Config::default();
    config.mail.flag_safe = true;
    let mut f = Fixture::with_config(&["keep", "drop"], config);
    let keep = f.path_of("keep");
    for m in &mut f.session.msgs {
        if m.env.file.path == keep {
            m.env.file.flags.flagged = true;
        }
    }
    // d on the cursor.
    f.select("keep");
    f.session.run_function(Function::Delete, false, 10);
    assert!(!f.is_deleted("keep"));
    // D with a pattern that matches everything.
    let ask = match f.session.run_function(Function::DeletePattern, false, 10) {
        Outcome::Ask(ask) => Some(ask),
        _ => panic!("delete-pattern asks"),
    };
    f.answer_line(ask, "~A");
    assert!(
        !f.is_deleted("keep"),
        "flag_safe holds under delete-pattern"
    );
    assert!(f.is_deleted("drop"));
    // Tagged: the flagged one is skipped, the other goes.
    f.session.run_function(Function::Undelete, false, 10);
    f.tag("keep");
    f.tag("drop");
    f.session.run_function(Function::Delete, true, 10);
    assert!(!f.is_deleted("keep") && f.is_deleted("drop"));
}

#[test]
fn maildir_trash_purges_by_flagging_t() {
    let mut config = Config::default();
    config.mail.maildir_trash = true;
    let mut f = Fixture::with_config(&["gone", "stays"], config);
    f.select("gone");
    f.session.run_function(Function::Delete, false, 10);
    f.session.sync(true);
    // Nothing unlinked: the message is still in the index, marked,
    // and its file carries T.
    assert_eq!(
        f.log.notices().last(),
        Some(&Notice::Synced {
            deleted: 0,
            updated: 1
        })
    );
    assert_eq!(f.subjects(), ["gone", "stays"]);
    assert!(f.is_deleted("gone"));
    let path = f.path_of("gone");
    assert!(path.to_string_lossy().ends_with("T"), "{}", path.display());
    assert!(path.exists());
}

#[test]
fn uncollapse_new_unfolds_a_thread_that_grows() {
    let mut f = thread_fixture();
    f.session.sort = SortKey::Threads;
    f.session.apply_sort();
    f.select("root");
    f.session.toggle_collapse(false);
    assert_eq!(f.subjects(), ["root", "unrelated"]);
    // A reply to the folded thread lands in new/.
    let dir = f._dir.path().to_path_buf();
    write_new_message(&dir, 9, "Re: root once more", "<m0@example.com>");
    touch_dirs(&dir);
    f.session.check_new_mail();
    assert!(
        f.subjects().contains(&"Re: root once more".to_string()),
        "the thread unfolded: {:?}",
        f.subjects()
    );

    // Off: the thread stays folded, its count one higher.
    let mut config = Config::default();
    config.index.uncollapse_new = Some(false);
    let mut f = thread_fixture_with(config);
    f.session.sort = SortKey::Threads;
    f.session.apply_sort();
    f.select("root");
    f.session.toggle_collapse(false);
    let dir = f._dir.path().to_path_buf();
    write_new_message(&dir, 9, "Re: root once more", "<m0@example.com>");
    touch_dirs(&dir);
    f.session.check_new_mail();
    assert_eq!(f.subjects(), ["root", "unrelated"]);
    assert_eq!(f.session.msgs.len(), 5, "counted, not shown");
}

#[test]
fn check_new_off_leaves_the_open_maildir_alone() {
    let mut config = Config::default();
    config.mail.check_new = Some(false);
    let mut f = Fixture::with_config(&["one"], config);
    let dir = f._dir.path().to_path_buf();
    write_new_message(&dir, 5, "arrived", "");
    touch_dirs(&dir);
    f.session.check_new_mail();
    assert_eq!(f.subjects(), ["one"], "no rescan while open");
    // Back on (the default): the next look finds it.
    f.session.config.mail.check_new = None;
    f.session.check_new_mail();
    assert_eq!(f.subjects(), ["one", "arrived"]);
}

#[test]
fn mail_check_recent_off_announces_a_mailbox_that_holds_new_mail() {
    let other = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(other.path().join(sub)).unwrap();
    }
    write_new_message(other.path(), 1, "waiting", "");
    let spec = other.path().to_string_lossy().to_string();

    // Default: the first look only sets the baseline; nothing grew.
    let mut config = Config::default();
    config.mail.mailboxes = vec![spec.clone()];
    let mut f = Fixture::with_config(&["one"], config);
    f.session.check_new_mail();
    assert!(!f.log.said("new mail in"), "{}", f.log.last_text());

    // Off: what holds new mail is announced, once.
    let mut config = Config::default();
    config.mail.mailboxes = vec![spec];
    config.mail.mail_check_recent = Some(false);
    let mut f = Fixture::with_config(&["one"], config);
    f.session.check_new_mail();
    assert!(f.log.said("new mail in"), "{}", f.log.last_text());
    let said = f.log.notices().len();
    f.session.check_new_mail();
    let repeated = f
        .log
        .notices()
        .iter()
        .skip(said)
        .any(|n| matches!(n, Notice::NewMail(_)));
    assert!(!repeated, "said once");
}

/// A message straight into new/, unseen, replying to `parent` when
/// one is given.
fn write_new_message(dir: &Path, i: usize, subject: &str, parent: &str) {
    let refs = if parent.is_empty() {
        String::new()
    } else {
        format!("In-Reply-To: {parent}\nReferences: {parent}\n")
    };
    let text = format!(
        "From: Sender {i} <s{i}@example.com>\n\
         To: me@example.com\n\
         Subject: {subject}\n\
         Date: Mon, 2{i} Mar 2024 10:00:00 +0000\n\
         Message-ID: <n{i}@example.com>\n\
         {refs}\n\
         body {i}\n"
    );
    fs::write(dir.join("new").join(format!("17000000{i}.n{i}.host")), text).unwrap();
}

// ---- R86: the last keys

#[test]
fn purge_message_deletes_past_the_trash() {
    let trash = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(trash.path().join(sub)).unwrap();
    }
    let mut config = Config::default();
    config.mail.trash = Some(trash.path().to_string_lossy().to_string());
    let mut f = Fixture::with_config(&["trashed", "purged", "kept"], config);
    f.select("trashed");
    f.session.run_function(Function::Delete, false, 10);
    f.select("purged");
    f.session.run_function(Function::PurgeMessage, false, 10);
    assert!(f.is_deleted("purged"));
    f.session.sync(true);
    assert_eq!(f.subjects(), ["kept"]);
    // One copy in the trash: the plain delete. The purge went nowhere.
    let in_trash: Vec<String> = ["cur", "new"]
        .iter()
        .flat_map(|sub| fs::read_dir(trash.path().join(sub)).unwrap())
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(in_trash.len(), 1, "{in_trash:?}");
    assert!(in_trash[0].contains("Subject: trashed"));

    // Undelete takes the purge mark off with the deletion.
    let mut f = Fixture::new(&["one"]);
    f.session.run_function(Function::PurgeMessage, false, 10);
    f.select("one");
    f.session.run_function(Function::Undelete, false, 10);
    assert!(!f.is_deleted("one"));
    assert!(!f.session.msgs[0].purge);
}

/// Every way back from purge-message takes the purge mark off with the
/// deletion, so a later plain delete goes through $trash again:
/// undelete-pattern, undelete-thread and undo as much as undelete.
#[test]
fn every_undelete_takes_the_purge_mark_off() {
    let purged = |f: &mut Fixture| {
        f.select("one");
        f.session.run_function(Function::PurgeMessage, false, 10);
        assert!(f.session.msgs[0].purge);
    };
    let mut f = Fixture::new(&["one"]);
    purged(&mut f);
    let ask = f.session.run_function(Function::UndeletePattern, false, 10);
    let Outcome::Ask(ask) = ask else {
        panic!("undelete-pattern asks for its pattern")
    };
    f.answer_line(Some(ask), "~A");
    assert!(!f.is_deleted("one"));
    assert!(!f.session.msgs[0].purge, "undelete-pattern");

    let mut f = Fixture::new(&["one"]);
    f.session.sort = SortKey::Threads;
    f.session.apply_sort();
    purged(&mut f);
    f.select("one");
    f.session.run_function(Function::UndeleteThread, false, 10);
    assert!(!f.is_deleted("one"));
    assert!(!f.session.msgs[0].purge, "undelete-thread");

    let mut f = Fixture::new(&["one"]);
    purged(&mut f);
    f.session.run_function(Function::Undo, false, 10);
    assert!(!f.is_deleted("one"));
    assert!(!f.session.msgs[0].purge, "undo");
    // And undo puts a purge mark back with the deletion it restores.
    f.select("one");
    f.session.run_function(Function::PurgeMessage, false, 10);
    f.session.run_function(Function::Undelete, false, 10);
    f.session.run_function(Function::Undo, false, 10);
    assert!(f.is_deleted("one"));
    assert!(f.session.msgs[0].purge, "undo of undelete");
}

#[test]
fn mark_message_binds_a_hotkey_that_searches_the_id() {
    let mut f = Fixture::new(&["one", "two"]);
    f.select("two");
    let ask = match f.session.run_function(Function::MarkMessage, false, 10) {
        Outcome::Ask(ask) => Some(ask),
        _ => panic!("mark-message asks for the stroke"),
    };
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Enter macro stroke: ");
    f.answer_line(ask, "2");
    assert!(f.log.said("Message bound to 2."), "{}", f.log.last_text());
    // The macro the front end is handed: the stroke, a search for
    // the id (brackets off, dots quoted) and Enter.
    let Some(crate::Request::Command(rmut_core::command::Command::Macro { key, seq, .. })) =
        f.session.take_request()
    else {
        panic!("a macro command comes back");
    };
    assert_eq!(key, "2");
    assert_eq!(seq, "/~i m1@example\\.com<enter>");
}

/// Leaving is refused while deleted messages wait for a sync, however
/// the switch was asked for (next-unread-mailbox went straight to it),
/// and before anything about the mailbox changes.
#[test]
fn leaving_waits_for_pending_deletions() {
    let other = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(other.path().join(sub)).unwrap();
    }
    let mut f = Fixture::new(&["one"]);
    let here = f.session.dir.clone();
    f.select("one");
    f.session.run_function(Function::Delete, false, 10);
    f.session.leave_for(other.path().to_str().unwrap(), false);
    assert_eq!(f.session.dir, here, "still here");
    assert!(
        f.log.said("deleted messages pending"),
        "{}",
        f.log.last_text()
    );
    assert!(f.is_deleted("one"));
}

/// A raw edit whose copy cannot be read back leaves the message as
/// it was and says why; the fronts read it with unwrap_or_default and
/// wrote the message over with nothing.
#[test]
fn a_raw_edit_that_cannot_be_read_back_changes_nothing() {
    let mut f = Fixture::new(&["one"]);
    f.select("one");
    let path = f.session.selected_path().unwrap();
    let original = fs::read(&path).unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let temp = scratch.path().join("gone.eml");
    f.session.finish_raw_edit(&path, &temp, &original, true);
    assert!(
        f.log.said("cannot read the edited copy"),
        "{}",
        f.log.last_text()
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    // A copy that reads back changed goes over the message.
    fs::write(&temp, b"Subject: one\n\nedited\n").unwrap();
    f.session.finish_raw_edit(&path, &temp, &original, true);
    assert!(!temp.exists(), "the copy is removed");
}

/// The header cache goes under the config's cache base, which a test
/// points at its own directory: the suite used to leave thousands of
/// cache files in the user's ~/.cache.
#[test]
fn the_header_cache_goes_where_the_config_says() {
    let f = Fixture::new(&["one"]);
    let headers = f.session.dir.join(".rmut-cache/headers");
    let files: Vec<_> = fs::read_dir(&headers).unwrap().collect();
    assert_eq!(files.len(), 1, "{}", headers.display());
}

/// Every sort order the session reads from the config, `:set sort`
/// takes too: the two lists are kept by hand, in two crates.
#[test]
fn set_sort_takes_every_order_the_session_reads() {
    let mut f = Fixture::new(&["one"]);
    for name in [
        "date",
        "date-sent",
        "date-received",
        "from",
        "subject",
        "size",
        "threads",
        "label",
        "to",
        "unsorted",
        "mailbox-order",
    ] {
        assert!(crate::parse_sort(name).is_some(), "{name}");
        let run = f.session.run_command_line(&format!("set sort={name}"));
        assert!(run.reports.is_empty(), "{name}: {:?}", run.reports);
        assert!(!f.log.said("sort order"), "{name}: {}", f.log.last_text());
    }
}

#[test]
fn next_unread_mailbox_finds_the_next_with_new_mail() {
    let quiet = tempfile::tempdir().unwrap();
    let busy = tempfile::tempdir().unwrap();
    for dir in [quiet.path(), busy.path()] {
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
    }
    write_new_message(busy.path(), 1, "waiting", "");
    let mut config = Config::default();
    config.mail.mailboxes = vec![
        quiet.path().to_string_lossy().to_string(),
        busy.path().to_string_lossy().to_string(),
    ];
    let mut f = Fixture::with_config(&["one"], config);
    // The open mailbox is not among them: the scan starts at the top
    // and skips the quiet one.
    assert_eq!(
        f.session.next_unread_mailbox().as_deref(),
        Some(busy.path().to_string_lossy().as_ref())
    );
    match f
        .session
        .run_function(Function::NextUnreadMailbox, false, 10)
    {
        Outcome::Front(FrontOp::OpenMailbox(spec)) => {
            assert!(spec.ends_with(busy.path().file_name().unwrap().to_str().unwrap()))
        }
        _ => panic!("the front end is told which to open"),
    }
    // Nothing new anywhere: an error, as in mutt.
    fs::remove_dir_all(busy.path().join("new")).unwrap();
    fs::create_dir_all(busy.path().join("new")).unwrap();
    f.session
        .run_function(Function::NextUnreadMailbox, false, 10);
    assert_eq!(f.log.last_text(), "No mailboxes have new mail");
}

#[test]
fn error_history_keeps_the_last_complaints() {
    let mut f = Fixture::new(&["one"]);
    assert!(f.session.error_history().is_empty());
    f.session.run_function(Function::SearchNext, false, 10);
    f.session.run_function(Function::SearchNext, false, 10);
    assert_eq!(f.session.error_history().len(), 2);
    match f.session.run_function(Function::ErrorHistory, false, 10) {
        Outcome::Front(FrontOp::ErrorHistory(lines)) => {
            assert_eq!(lines.len(), 2);
            assert!(lines[0].contains("no search pattern"), "{lines:?}");
        }
        _ => panic!("the history goes to the front end"),
    }
    // $error_history caps it; 0 turns it off.
    f.session.config.ui.error_history = 1;
    f.session.run_function(Function::SearchNext, false, 10);
    assert_eq!(f.session.error_history().len(), 1);
    f.session.config.ui.error_history = 0;
    f.session.run_function(Function::ErrorHistory, false, 10);
    assert_eq!(f.log.last_text(), "Error History is disabled.");
}

#[test]
fn list_action_composes_to_the_mailto_and_refuses_the_rest() {
    let mut f = Fixture::new(&[]);
    let d = f._dir.path().to_path_buf();
    write_message(
        &d,
        0,
        "on the list",
        Some(
            "List-Unsubscribe: <https://lists.example.com/leave>, <mailto:dev-leave@example.com?subject=leave>\n\
             List-Help: <https://lists.example.com/help>",
        ),
    );
    write_message(&d, 1, "not on one", None);
    touch_dirs(&d);
    f.session.check_new_mail();
    f.select("on the list");
    let ask = match f.session.run_function(Function::ListAction, false, 10) {
        Outcome::Ask(ask) => ask,
        _ => panic!("list-action asks which"),
    };
    let label = ask_label(&ask).to_string();
    assert!(
        label.contains("(u)nsubscribe") && label.contains("(h)elp"),
        "{label}"
    );
    assert!(
        label.contains("-post-") && label.contains("-owner-"),
        "{label}"
    );
    // A mailto: action becomes a compose request.
    f.answer_key(Some(ask), 'u');
    // Behind whatever the rescan queued (a counts change).
    let mut mailto = None;
    while let Some(request) = f.session.take_request() {
        if let crate::Request::Mailto(m) = request {
            mailto = Some(m);
        }
    }
    let mailto = mailto.expect("a mailto compose comes back");
    assert_eq!(mailto.to, "dev-leave@example.com");
    assert_eq!(mailto.subject, "leave");
    // An http action is refused the way mutt refuses it; an absent one
    // too, by name.
    let again = |f: &mut Fixture| match f.session.run_function(Function::ListAction, false, 10) {
        Outcome::Ask(ask) => Some(ask),
        _ => panic!("list-action asks which"),
    };
    let ask = again(&mut f);
    f.answer_key(ask, 'h');
    assert!(f.log.said("only support mailto"), "{}", f.log.last_text());
    let ask = again(&mut f);
    f.answer_key(ask, 'o');
    assert_eq!(f.log.last_text(), "No list action available for Owner.");
    // A message with no List-* headers has nothing to ask.
    f.select("not on one");
    f.session.run_function(Function::ListAction, false, 10);
    assert_eq!(
        f.log.last_text(),
        "No list actions available for this message."
    );
}

// ---- R87: the browser sort and the un* commands

#[test]
fn sort_browser_orders_the_candidates() {
    let mut dirs = vec![
        ("b".to_string(), 2usize),
        ("a".to_string(), 0usize),
        ("c".to_string(), 1usize),
    ];
    crate::sort_browser(&mut dirs, None);
    assert_eq!(
        dirs.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    crate::sort_browser(&mut dirs, Some("reverse-count"));
    assert_eq!(
        dirs.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(),
        ["b", "c", "a"]
    );
    let mut given = vec![("z".to_string(), 0usize), ("y".to_string(), 0usize)];
    crate::sort_browser(&mut given, Some("unsorted"));
    assert_eq!(given[0].0, "z", "as configured");
}

#[test]
fn unalias_and_unmailboxes_at_the_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let aliases = dir.path().join("aliases");
    fs::write(
        &aliases,
        "alias jane Jane <jane@example.com>\nalias bob bob@example.com\n",
    )
    .unwrap();
    let mut config = Config::default();
    config.mail.alias_file = Some(aliases.to_string_lossy().to_string());
    config.mail.mailboxes = vec!["~/Mail/a".into(), "~/Mail/b".into()];
    let mut f = Fixture::with_config(&["one"], config);
    let run = f.session.run_command_line("unalias bob");
    assert_eq!(run.reports, ["removed 1 alias(es)"]);
    assert!(!fs::read_to_string(&aliases).unwrap().contains("bob"));
    f.session.run_command_line("unmailboxes ~/Mail/a");
    assert_eq!(f.session.config.mail.mailboxes, ["~/Mail/b"]);
    // The sidebar is told.
    let mut told = false;
    while let Some(request) = f.session.take_request() {
        told |= matches!(request, crate::Request::MailboxesChanged);
    }
    assert!(told);
    // reset goes back to the default, where unset goes to nothing.
    f.session.run_command_line("set pager_context=5");
    f.session.run_command_line("reset pager_context");
    assert_eq!(
        f.session.config.pager.context,
        Config::default().pager.context
    );
}

// ---- R75: the heavier compose-menu functions

/// A new message with a body, back from "the editor", in the compose
/// menu's hands.
fn draft_in_hand(f: &mut Fixture) {
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, "someone@example.com");
    assert!(f.answer_line(ask, "functions").is_none());
    let draft = draft_from_requests(&mut f.session);
    let mut text = fs::read_to_string(&draft.path).unwrap();
    text.push_str("the body\n");
    fs::write(&draft.path, text).unwrap();
    f.session.set_draft(draft);
    assert!(f.session.draft().is_some(), "{}", f.log.last_text());
}

#[test]
fn attach_message_takes_the_tagged_or_current_as_rfc822() {
    let mut f = Fixture::with_config(&["one", "two", "three"], reply_config());
    f.tag("one");
    f.tag("three");
    draft_in_hand(&mut f);
    f.session.attach_messages();
    assert!(f.log.said("attached 2 message(s)"), "{}", f.log.last_text());
    let atts = f.session.attachments();
    assert_eq!(atts.len(), 2);
    assert!(
        atts.iter()
            .all(|a| a.mime.as_deref() == Some("message/rfc822") && a.inline)
    );
    assert_eq!(atts[0].path, f.path_of("one"));
    // Nothing tagged: the message under the cursor.
    let mut f = Fixture::with_config(&["one", "two"], reply_config());
    f.select("two");
    draft_in_hand(&mut f);
    f.session.attach_messages();
    assert_eq!(f.session.attachments()[0].path, f.path_of("two"));
}

#[test]
fn rename_unlink_disposition_and_move_edit_the_attach_lines() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.txt");
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let mut f = Fixture::with_config(&["one"], reply_config());
    draft_in_hand(&mut f);
    f.session.attach_file(a.to_str().unwrap());
    f.session.attach_file(b.to_str().unwrap());
    // Rows: 0 the body, 1 a.txt, 2 b.txt.
    let ask = f.session.ask_rename_attachment(1);
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Send attachment with name: "
    );
    f.answer_line(ask, "report.txt");
    f.session.toggle_unlink(1);
    f.session.toggle_disposition(2);
    let atts = f.session.attachments();
    assert_eq!(atts[0].name.as_deref(), Some("report.txt"));
    assert_eq!(atts[0].send_name(), "report.txt");
    assert!(atts[0].unlink && !atts[0].inline);
    assert!(atts[1].inline && !atts[1].unlink);
    // The body row cannot be renamed; b moves above a; a cannot go
    // above the top.
    assert!(f.session.ask_rename_attachment(0).is_none());
    assert!(f.session.move_attachment(2, true));
    let atts = f.session.attachments();
    assert_eq!(atts[0].path, b);
    assert!(!f.session.move_attachment(1, true), "already first");
    // The file's own name is no override, and empty clears one.
    let ask = f.session.ask_rename_attachment(2);
    f.answer_line(ask, "");
    assert_eq!(f.session.attachments()[1].name, None);
}

#[test]
fn new_mime_makes_attaches_and_edits_and_write_fcc_files_the_message() {
    let dir = tempfile::tempdir().unwrap();
    let fresh = dir.path().join("notes.md");
    let mut f = Fixture::with_config(&["one"], reply_config());
    draft_in_hand(&mut f);
    let ask = f.session.ask_new_mime();
    assert_eq!(ask_label(ask.as_ref().unwrap()), "New file: ");
    let ask = f.answer_line(ask, fresh.to_str().unwrap());
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Content-Type: ");
    assert!(f.answer_line(ask, "text/markdown").is_none());
    assert!(fresh.exists(), "made empty");
    let atts = f.session.attachments();
    assert_eq!(atts[0].mime.as_deref(), Some("text/markdown"));
    let mut edit = None;
    while let Some(request) = f.session.take_request() {
        if let crate::Request::EditFile(path) = request {
            edit = Some(path);
        }
    }
    assert_eq!(edit.as_deref(), Some(fresh.as_path()));
    // A type without a slash is refused, as mutt refuses it.
    let ask = f.session.ask_new_mime();
    let ask = f.answer_line(ask, dir.path().join("x").to_str().unwrap());
    f.answer_line(ask, "plain");
    assert_eq!(f.log.last_text(), "Content-Type is of the form base/sub");

    // write-fcc: the message as it stands lands in a maildir; the
    // draft is still in hand.
    let archive = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(archive.path().join(sub)).unwrap();
    }
    let ask = f.session.ask_write_fcc();
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Write message to mailbox: "
    );
    f.answer_line(ask, archive.path().to_str().unwrap());
    assert!(f.log.said("Message written to"), "{}", f.log.last_text());
    let written: Vec<String> = ["cur", "new"]
        .iter()
        .flat_map(|sub| fs::read_dir(archive.path().join(sub)).unwrap())
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(written.len(), 1);
    assert!(written[0].contains("Subject: functions") && written[0].contains("text/markdown"));
    assert!(f.session.draft().is_some());
    f.session.write_draft_to(dir.path().to_str().unwrap());
    assert!(f.log.said("is not a maildir"), "{}", f.log.last_text());
}

#[test]
fn save_advances_like_delete() {
    // mutt's $resolve on the save path (curs_main.c OP_SAVE): a
    // successful untagged save steps to the next undeleted message.
    let mut f = Fixture::new(&["one", "two", "three"]);
    let dest = tempfile::tempdir().unwrap();
    let spec = dest.path().join("archive").display().to_string();
    // The open positions on first-new; the test starts from the top.
    f.session.sel = 0;
    f.session
        .copy_message(&spec, crate::CopyOp::Save, false, crate::CopyForm::Raw);
    assert_eq!(f.session.sel, 1, "save moved to the next message");
    assert!(f.session.msgs[0].env.file.flags.deleted);
    // A copy stays put, like mutt's copy-message.
    f.session
        .copy_message(&spec, crate::CopyOp::Copy, false, crate::CopyForm::Raw);
    assert_eq!(f.session.sel, 1, "copy stays");
    // A tagged save stays put too (mutt advances only untagged).
    f.session.msgs[2].env.tagged = true;
    f.session
        .copy_message(&spec, crate::CopyOp::Save, true, crate::CopyForm::Raw);
    assert_eq!(f.session.sel, 1, "tagged save stays");
    // On the last undeleted message there is nowhere to go.
    f.session.sel = 1;
    f.session
        .copy_message(&spec, crate::CopyOp::Save, false, crate::CopyForm::Raw);
    assert_eq!(f.session.sel, 1, "the last one stays put");
}

#[test]
fn mark_all_read_is_one_undo_step() {
    let mut f = Fixture::new(&["one", "two", "three"]);
    for msg in &mut f.session.msgs {
        msg.env.file.flags.seen = false;
    }
    f.session.msgs[1].env.file.is_new = true;
    f.session.run_function(Function::MarkAllRead, false, 10);
    assert!(f.session.msgs.iter().all(|m| m.env.file.flags.seen));
    assert!(f.session.msgs.iter().all(|m| !m.env.file.is_new));
    f.session.undo_last();
    assert!(
        f.session.msgs.iter().all(|m| !m.env.file.flags.seen),
        "undo restores every mark at once"
    );
    assert!(f.session.msgs[1].env.file.is_new, "new comes back too");
    // Nothing unread says so instead of pushing an empty undo.
    for m in &mut f.session.msgs {
        m.env.file.flags.seen = true;
        m.env.file.is_new = false;
    }
    f.session.run_function(Function::MarkAllRead, false, 10);
    assert!(f.log.said("no unread"), "{}", f.log.last_text());
}

#[test]
fn a_reply_to_my_own_mail_goes_where_it_went() {
    let mut f = Fixture::with_config(&["x"], reply_config());
    let mine = "From: Me <me@example.com>\nTo: Bob <bob@example.com>\nCc: carol@example.com\n\
                Subject: my plan\nDate: Mon, 20 Mar 2024 10:00:00 +0000\nMessage-ID: <mine@x>\n\n\
                the plan\n";
    fs::write(f._dir.path().join("cur/0009.rmut:2,S"), mine).unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    f.select("my plan");
    let to_prefill = |f: &mut Fixture, kind| match f.session.start_compose(kind) {
        Some(Ask::Line { prefill, .. }) => prefill,
        _ => panic!("the To prompt"),
    };
    // mutt's $reply_self off: back to Bob, not to me.
    assert_eq!(
        to_prefill(&mut f, crate::ComposeKind::Reply),
        "Bob <bob@example.com>"
    );
    f.session.cancel_setup();
    f.session.config.mail.reply_self = true;
    assert_eq!(
        to_prefill(&mut f, crate::ComposeKind::Reply),
        "Me <me@example.com>"
    );
}

#[test]
fn forward_edit_can_skip_the_editor_or_ask_first() {
    let forward = |f: &mut Fixture| {
        f.select("Lunch on Friday?");
        let ask = f.session.start_compose(crate::ComposeKind::Forward);
        let ask = f.answer_line(ask, "someone@example.com");
        f.answer_line(ask, "Fwd: Lunch")
    };
    let mut config = reply_config();
    config.mail.forward_edit = Some("no".parse().unwrap());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    assert!(forward(&mut f).is_none());
    let requests: Vec<_> = std::iter::from_fn(|| f.session.take_request()).collect();
    assert!(
        requests
            .iter()
            .all(|r| !matches!(r, crate::Request::Editor(_))),
        "no editor"
    );
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, crate::Request::ShowDraft)),
        "the compose menu instead"
    );
    let text = crate::draft_full(f.session.draft().expect("the draft in hand")).unwrap();
    assert!(text.contains("body of Lunch on Friday?"), "{text}");

    // ask-no: Enter skips the editor, y takes it.
    let mut config = reply_config();
    config.mail.forward_edit = Some("ask-no".parse().unwrap());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    let ask = forward(&mut f);
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Edit forwarded message? (y/n): "
    );
    assert!(f.answer_enter(ask).is_none());
    assert!(f.session.draft().is_some(), "straight to the menu");
    let ask = forward(&mut f);
    assert!(f.answer_key(ask, 'y').is_none());
    draft_from_requests(&mut f.session);
}

/// A sendmail that keeps its arguments and the message it was given,
/// for looking at afterwards.
fn recording_sendmail(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("sendmail");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\necho \"$@\" > {0}/args\ncat > {0}/sent\n",
            dir.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    script.display().to_string()
}

/// A Sent maildir, the recording sendmail, and a draft in hand with
/// one file attached.
fn sending_fixture(config: Config) -> (Fixture, tempfile::TempDir) {
    let out = tempfile::tempdir().unwrap();
    let mut config = config;
    config.mail.sendmail = Some(recording_sendmail(out.path()));
    let sent = out.path().join("Sent");
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(sent.join(sub)).unwrap();
    }
    config.mail.sent = Some(sent.display().to_string());
    let mut f = Fixture::with_config(&["one"], config);
    let file = out.path().join("notes.txt");
    fs::write(&file, "the attached notes\n").unwrap();
    let path = out.path().join("draft");
    fs::write(
        &path,
        format!(
            "From: me@example.com\nTo: you@example.com\nSubject: notes\nAttach: {}\n\nsee the file\n",
            file.display()
        ),
    )
    .unwrap();
    f.session.set_draft(crate::Compose {
        path,
        recall_source: None,
        security: crate::Security::None,
        attach: None,
        hidden_head: None,
        fcc: None,
        opportunistic: false,
    });
    (f, out)
}

fn the_sent_copy(out: &Path) -> String {
    let cur = out.join("Sent/cur");
    let mut copies = fs::read_dir(&cur).unwrap().map(|e| e.unwrap().path());
    let copy = copies.next().expect("a sent copy");
    assert!(copies.next().is_none(), "one copy");
    fs::read_to_string(copy).unwrap()
}

/// With the connection's thread gone, an operation that needs a body
/// not fetched yet is refused, rather than run on the headers-only
/// copy as though the body were there: a pipe gets nothing, and the
/// message line says why.
#[test]
fn a_gone_connection_does_not_pass_off_a_partial_body() {
    let mut f = Fixture::new(&["one"]);
    let path = f.session.msgs[0].env.file.path.clone();
    let partial = format!(
        "X-Rmut-Partial: 1\r\n{}",
        fs::read_to_string(&path).unwrap()
    );
    fs::write(&path, partial).unwrap();
    f.session.backend = crate::Backend::Imap {
        imap: Box::new(crate::Imap::gone(crate::Facts {
            spec: "imap:work/INBOX".into(),
            account: rmut_core::config::Account::new("work", "jane"),
            mailbox: "INBOX".into(),
            cache: f.session.dir.clone(),
            pending_backfill: Vec::new(),
        })),
        idle: None,
        backfill: None,
    };
    let out = f._dir.path().join("piped");
    f.session
        .pipe_message(&format!("cat > {}", out.display()), false);
    assert!(!out.exists(), "the partial copy was piped");
    assert!(
        f.log.last_text().contains("connection is gone"),
        "{}",
        f.log.last_text()
    );
    // Taken back to a local mailbox for the fixture's own cleanup.
    f.session.backend = crate::Backend::Maildir;
}

/// Ctrl+G is for what is still going on: a send that has finished,
/// its answer not yet collected, is collected rather than "aborted",
/// so the key is not spent on it.
#[test]
fn ctrl_g_does_not_abort_a_send_already_done() {
    let (mut f, out) = sending_fixture(Config::default());
    assert!(f.session.send_draft().is_none());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !out.path().join("sent").exists() {
        assert!(std::time::Instant::now() < deadline, "never sent");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // sendmail has exited; give its thread the moment to answer.
    std::thread::sleep(std::time::Duration::from_millis(200));
    f.session.abort();
    assert!(f.session.net.sending.is_none(), "the send was collected");
    assert!(
        f.log.last_text().starts_with("message sent"),
        "{}",
        f.log.last_text()
    );
}

/// A message forwarded as an attachment goes out as it came, byte
/// for byte: an 8bit Latin-1 original is not repaired into UTF-8 on
/// the wire or in the sent copy.
#[test]
fn a_forwarded_attachment_keeps_every_byte() {
    let (mut f, out) = sending_fixture(Config::default());
    let orig = out.path().join("original");
    fs::write(
        &orig,
        b"From: jane@example.com\nSubject: hi\nContent-Type: text/plain; charset=iso-8859-1\n\
          Content-Transfer-Encoding: 8bit\n\nna shledanou, J\xe1ra\n",
    )
    .unwrap();
    f.session.draft_mut().unwrap().attach = Some(orig);
    assert!(f.send_draft().is_none());
    let wire = fs::read(out.path().join("sent")).unwrap();
    let kept = {
        let cur = out.path().join("Sent/cur");
        let copy = fs::read_dir(&cur).unwrap().next().expect("a copy").unwrap();
        fs::read(copy.path()).unwrap()
    };
    for (what, bytes) in [("sent", &wire), ("kept", &kept)] {
        assert!(
            bytes.windows(4).any(|w| w == b"J\xe1ra"),
            "{what}: {}",
            String::from_utf8_lossy(bytes)
        );
    }
}

/// Each question before a send is asked once: answering the last of
/// them sends, rather than starting the round again from a question
/// already answered. Here the copy nobody here could read, then
/// $fcc_attach.
#[test]
fn each_send_question_is_asked_once() {
    use std::os::unix::fs::PermissionsExt;
    let keys = tempfile::tempdir().unwrap();
    let gpg = keys.path().join("gpg");
    fs::write(
        &gpg,
        r#"#!/bin/sh
prev=
for a; do case "$prev" in --status-file) exec 3>"$a";; esac; prev=$a; done
case "$*" in
*--list-only*) cat >/dev/null; echo "[GNUPG:] ENC_TO 0LDKEY0000000001 1 0" >&3 ;;
*--list-secret-keys*) ;;
*--encrypt*) cat >/dev/null; printf -- '-----BEGIN PGP MESSAGE-----\nX\n-----END PGP MESSAGE-----\n' ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&gpg, fs::Permissions::from_mode(0o755)).unwrap();
    let mut config = Config::default();
    config.mail.fcc_attach = Some(rmut_core::config::Quad::AskYes);
    config.pgp.command = gpg.display().to_string();
    let (mut f, _out) = sending_fixture(config);
    f.session.draft_mut().unwrap().security = crate::Security::Encrypt;
    let ask = f.send_draft();
    assert!(
        matches!(
            &ask,
            Some(Ask::Key {
                what: KeyAsk::Unreadable,
                ..
            })
        ),
        "the unreadable copy first"
    );
    let ask = f.answer_key(ask, 'y');
    assert!(
        matches!(
            &ask,
            Some(Ask::Key {
                what: KeyAsk::FccAttach { .. },
                ..
            })
        ),
        "then the attachments in the Fcc"
    );
    let ask = f.answer_key(ask, 'y');
    assert!(ask.is_none(), "and then it goes");
    assert!(f.log.said("message sent"), "{}", f.log.last_text());
}

/// A draft whose file cannot be read is handed back, not dropped.
#[test]
fn a_draft_that_cannot_be_read_comes_back() {
    let (mut f, _out) = sending_fixture(Config::default());
    let path = f.session.draft().unwrap().path.clone();
    fs::remove_file(&path).unwrap();
    assert!(f.send_draft().is_none());
    assert!(f.session.draft().is_some(), "the draft is still in hand");
    assert!(f.log.said("cannot read draft"), "{}", f.log.last_text());
}

#[test]
fn a_sent_reply_marks_the_original_replied() {
    let mut config = reply_config();
    config.mail.fast_reply = true;
    let (mut f, out) = sending_fixture(config);
    let replied = |f: &Fixture| {
        f.session
            .msgs
            .iter()
            .find(|m| m.env.subject == "one")
            .is_some_and(|m| m.env.file.flags.answered)
    };
    let reply = |f: &mut Fixture| {
        f.select("one");
        let ask = f.session.start_compose(crate::ComposeKind::Reply);
        f.answer_key(ask, 'n');
        let draft = draft_from_requests(&mut f.session);
        // What the editor would have done: a line of reply.
        let mut text = fs::read_to_string(&draft.path).unwrap();
        text.push_str("thanks\n");
        fs::write(&draft.path, text).unwrap();
        f.session.set_draft(draft);
    };
    // A send that fails leaves the original as it was.
    let sendmail = out.path().join("sendmail");
    let working = fs::read_to_string(&sendmail).unwrap();
    fs::write(&sendmail, "#!/bin/sh\nexit 1\n").unwrap();
    reply(&mut f);
    assert!(f.send_draft().is_none());
    assert!(f.log.said("send failed"), "{}", f.log.last_text());
    assert!(!replied(&f), "nothing went out");
    // The draft comes back; sent this time, the original is replied,
    // and the sync writes the mark to the file.
    fs::write(&sendmail, working).unwrap();
    assert!(f.send_draft().is_none());
    assert!(f.log.said("message sent"), "{}", f.log.last_text());
    assert!(replied(&f), "the original is marked replied");
    f.session.sync(true);
    let path = f.path_of("one");
    assert!(
        path.to_string_lossy().ends_with(":2,R"),
        "the R flag is on disk: {}",
        path.display()
    );
}

#[test]
fn the_envelope_reaches_sendmail() {
    let mut config = reply_config();
    config.mail.use_envelope_from = true;
    config.mail.envelope_from_address = Some("bounces@example.com".into());
    config.mail.dsn_notify = Some("failure,delay".into());
    config.mail.dsn_return = Some("hdrs".into());
    let (mut f, out) = sending_fixture(config);
    assert!(f.send_draft().is_none());
    assert!(f.log.said("message sent"), "{}", f.log.last_text());
    let args = fs::read_to_string(out.path().join("args")).unwrap();
    assert_eq!(
        args.trim(),
        "-f bounces@example.com -N failure,delay -R hdrs -t -oi"
    );
}

#[test]
fn a_message_not_in_ascii_goes_out_declared_and_encoded() {
    use mailparse::MailHeaderMap;
    let (mut f, out) = sending_fixture(reply_config());
    let path = out.path().join("draft");
    fs::write(
        &path,
        "From: Jana Nováková <jana@example.com>\nTo: you@example.com\n\
         Subject: Отчёт за неделю 🎉\n\nΚαλημέρα κόσμε, 来週の会議.\n",
    )
    .unwrap();
    assert!(f.send_draft().is_none());
    assert!(f.log.said("message sent"), "{}", f.log.last_text());
    for message in [
        fs::read_to_string(out.path().join("sent")).unwrap(),
        the_sent_copy(out.path()),
    ] {
        let (head, _) = message.split_once("\n\n").unwrap();
        assert!(head.is_ascii(), "{head}");
        let mail = mailparse::parse_mail(message.as_bytes()).unwrap();
        assert_eq!(mail.ctype.charset, "utf-8", "{head}");
        assert_eq!(
            mail.get_body().unwrap().trim(),
            "Καλημέρα κόσμε, 来週の会議."
        );
        assert_eq!(
            mail.headers.get_first_value("Subject").unwrap(),
            "Отчёт за неделю 🎉"
        );
        let from = mailparse::addrparse_header(mail.headers.get_first_header("From").unwrap());
        let from = from.unwrap().extract_single_info().unwrap();
        assert_eq!(from.display_name.as_deref(), Some("Jana Nováková"));
    }
}

#[test]
fn fcc_attach_no_keeps_the_text_alone() {
    let mut config = reply_config();
    config.mail.fcc_attach = Some("no".parse().unwrap());
    let (mut f, out) = sending_fixture(config);
    assert!(f.send_draft().is_none());
    let sent = fs::read_to_string(out.path().join("sent")).unwrap();
    assert!(sent.contains("notes.txt"), "the file went out: {sent}");
    let copy = the_sent_copy(out.path());
    assert!(copy.contains("see the file"), "{copy}");
    assert!(
        !copy.contains("notes.txt"),
        "and stayed out of the copy: {copy}"
    );
}

#[test]
fn fcc_attach_ask_asks_and_the_answer_decides() {
    let mut config = reply_config();
    config.mail.fcc_attach = Some("ask-yes".parse().unwrap());
    let (mut f, out) = sending_fixture(config);
    let ask = f.send_draft();
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Save attachments in Fcc? (y/n): "
    );
    assert!(f.answer_key(ask, 'n').is_none());
    assert!(!the_sent_copy(out.path()).contains("notes.txt"));

    // Enter takes the yes that ask-yes leans to.
    let mut config = reply_config();
    config.mail.fcc_attach = Some("ask-yes".parse().unwrap());
    let (mut f, out) = sending_fixture(config);
    let ask = f.send_draft();
    assert!(f.answer_enter(ask).is_none());
    assert!(the_sent_copy(out.path()).contains("notes.txt"));
}

#[test]
fn a_part_that_is_not_text_forwards_as_an_attachment() {
    let mut f = Fixture::with_config(&["x"], reply_config());
    let mixed = "From: Ann <ann@example.com>\nTo: me@example.com\nSubject: the photo\n\
                 Date: Mon, 20 Mar 2024 10:00:00 +0000\nMessage-ID: <photo@x>\n\
                 MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=b\n\n\
                 --b\nContent-Type: text/plain\n\nhere it is\n\
                 --b\nContent-Type: image/png; name=cat.png\n\
                 Content-Disposition: attachment; filename=cat.png\n\
                 Content-Transfer-Encoding: base64\n\niVBORw0K\n--b--\n";
    fs::write(f._dir.path().join("cur/0009.rmut:2,S"), mixed).unwrap();
    touch_dirs(f._dir.path());
    f.session.check_new_mail();
    f.select("the photo");
    let forward = |f: &mut Fixture, part| {
        let ask = f.session.start_forward_part(part);
        let ask = f.answer_line(ask, "someone@example.com");
        assert!(f.answer_line(ask, "Fwd: the photo").is_none());
        crate::draft_full(&draft_from_requests(&mut f.session)).unwrap()
    };
    // The text part is quoted, and nothing is attached.
    let text = forward(&mut f, 0);
    assert!(text.contains("here it is"), "{text}");
    assert!(!text.contains("Attach:"), "{text}");
    // The picture goes along as a file, unlinked once sent.
    let text = forward(&mut f, 1);
    let line = text
        .lines()
        .find(|l| l.starts_with("Attach: "))
        .expect(&text);
    assert!(
        line.contains("cat.png") && line.contains("image/png"),
        "{line}"
    );
    assert!(line.contains("@unlink"), "{line}");
    let file = compose_attachment(&text);
    assert_eq!(fs::read(&file).unwrap(), b"\x89PNG\r\n");
    fs::remove_file(file).unwrap();
    // $mime_forward_rest off: refused, rather than an empty forward.
    f.session.config.mail.mime_forward_rest = Some(false);
    assert!(f.session.start_forward_part(1).is_none());
    assert!(
        f.log.last_text().contains("mime_forward_rest"),
        "{}",
        f.log.last_text()
    );
}

fn compose_attachment(draft: &str) -> PathBuf {
    let (_, files) = rmut_core::compose::extract_attachments(draft);
    files.into_iter().next().expect("one attachment").path
}

/// The recording sendmail and a draft in hand whose body is markdown,
/// with `head` added to its header block.
fn markdown_fixture(config: Config, head: &str) -> (Fixture, tempfile::TempDir) {
    let out = tempfile::tempdir().unwrap();
    let mut config = config;
    config.mail.sendmail = Some(recording_sendmail(out.path()));
    config.mail.copy = Some(false);
    let mut f = Fixture::with_config(&["one"], config);
    let path = out.path().join("draft");
    fs::write(
        &path,
        format!("From: me@example.com\nTo: you@example.com\nSubject: md\n{head}\nthe **plan**\n"),
    )
    .unwrap();
    f.session.set_draft(crate::Compose {
        path,
        recall_source: None,
        security: crate::Security::None,
        attach: None,
        hidden_head: None,
        fcc: None,
        opportunistic: false,
    });
    (f, out)
}

#[test]
fn markdown_goes_out_as_text_and_html() {
    let mut config = reply_config();
    config.mail.markdown = true;
    let (mut f, out) = markdown_fixture(config, "");
    assert!(f.session.draft_markdown());
    assert!(f.send_draft().is_none());
    let sent = fs::read_to_string(out.path().join("sent")).unwrap();
    assert!(sent.contains("MIME-Version: 1.0"), "{sent}");
    assert!(
        sent.contains("Content-Type: multipart/alternative"),
        "{sent}"
    );
    assert!(sent.contains("the **plan**"), "the text as typed: {sent}");
    assert!(sent.contains("<strong>plan</strong>"), "{sent}");
}

#[test]
fn the_draft_says_whether_it_is_markdown() {
    // The config says yes, the draft no: plain, and the header stays
    // out of what is sent.
    let mut config = reply_config();
    config.mail.markdown = true;
    let (mut f, out) = markdown_fixture(config, "X-Rmut-Markdown: no\n");
    assert!(!f.session.draft_markdown());
    assert!(f.send_draft().is_none());
    let sent = fs::read_to_string(out.path().join("sent")).unwrap();
    assert!(!sent.contains("multipart/alternative"), "{sent}");
    assert!(!sent.contains("X-Rmut-Markdown"), "{sent}");

    // M turns it on for the one draft, with an attachment beside it:
    // multipart/mixed around the alternative.
    let (mut f, out) = markdown_fixture(reply_config(), "");
    let file = out.path().join("notes.txt");
    fs::write(&file, "notes\n").unwrap();
    f.session
        .set_draft_header("Attach", &file.display().to_string());
    f.session.toggle_draft_markdown();
    assert!(f.session.draft_markdown());
    assert!(f.send_draft().is_none());
    let sent = fs::read_to_string(out.path().join("sent")).unwrap();
    let mixed = sent.find("multipart/mixed").expect(&sent);
    let alt = sent.find("multipart/alternative").expect(&sent);
    assert!(mixed < alt, "{sent}");
    assert!(
        sent.contains("notes.txt") && !sent.contains("X-Rmut-Markdown"),
        "{sent}"
    );
}

// ---- the PGP odds (R99)

/// A gpg that holds a key for jane@example.com only, "encrypts" with
/// rot13 between armor lines and "decrypts" by turning that back.
fn rot13_gpg(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("gpg");
    fs::write(
        &script,
        r#"#!/bin/sh
prev=
for a; do case "$prev" in --status-file) exec 3>"$a";; esac; prev=$a; done
case "$*" in
*--list-keys*"<jane@example.com>"*)
  echo "pub:u:255:22:AAAA1111BBBB2222:1:::u:::scESC::::::23::0:"
  echo "fpr:::::::::0000AAAA1111BBBB2222:"
  echo "uid:u::::1::H::Jane <jane@example.com>::::::::::0:" ;;
*--list-keys*) exit 2 ;;
*--decrypt*)
  echo "[GNUPG:] DECRYPTION_OKAY" >&3
  grep -v -e '^-----BEGIN PGP MESSAGE-----' -e '^-----END PGP MESSAGE-----' \
    | tr 'A-Za-z' 'N-ZA-Mn-za-m' ;;
*--encrypt*)
  echo "-----BEGIN PGP MESSAGE-----"
  tr 'A-Za-z' 'N-ZA-Mn-za-m'
  echo
  echo "-----END PGP MESSAGE-----" ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    script.display().to_string()
}

/// A new draft to `to`, edited so abort_unmodified keeps it, in hand.
fn staged_draft(f: &mut Fixture, to: &str) {
    let ask = f.session.start_compose(crate::ComposeKind::New);
    let ask = f.answer_line(ask, to);
    let _ = f.answer_line(ask, "sealed plans");
    let draft = draft_from_requests(&mut f.session);
    let text = fs::read_to_string(&draft.path).unwrap();
    fs::write(&draft.path, format!("{text}meet at the quarry\n")).unwrap();
    f.session.set_draft(draft);
}

#[test]
fn opportunistic_encryption_follows_the_recipients() {
    let gpg = tempfile::tempdir().unwrap();
    let mut config = reply_config();
    config.pgp.command = rot13_gpg(gpg.path());
    config.pgp.opportunistic_encrypt = true;
    let mut f = Fixture::with_config(&["one"], config);
    staged_draft(&mut f, "jane@example.com");
    let security = |f: &Fixture| f.session.draft().unwrap().security;
    assert_eq!(security(&f), crate::Security::Encrypt, "jane has a key");
    assert_eq!(
        f.session.draft().unwrap().security_label(),
        "encrypt (auto)"
    );
    f.session.set_draft_header("Cc", "nokey@example.com");
    assert_eq!(
        security(&f),
        crate::Security::None,
        "a recipient without one"
    );
    f.session.set_draft_header("Cc", "");
    assert_eq!(security(&f), crate::Security::Encrypt);
    // A choice in the security menu takes over; o hands it back.
    let ask = f.session.ask_security();
    let _ = f.answer_key(ask, 's');
    assert_eq!(security(&f), crate::Security::Sign);
    f.session.set_draft_header("Cc", "");
    assert_eq!(security(&f), crate::Security::Sign, "no longer automatic");
    let ask = f.session.ask_security();
    let _ = f.answer_key(ask, 'o');
    assert_eq!(
        security(&f),
        crate::Security::Both,
        "signing kept, encryption back"
    );
}

#[test]
fn an_encrypted_draft_is_postponed_encrypted_and_recalled_as_it_was() {
    let gpg = tempfile::tempdir().unwrap();
    let postponed = tempfile::tempdir().unwrap();
    rmut_core::maildir::create(postponed.path()).unwrap();
    let mut config = reply_config();
    config.pgp.command = rot13_gpg(gpg.path());
    config.pgp.postpone_encrypt = true;
    config.mail.postponed = Some(postponed.path().display().to_string());
    let mut f = Fixture::with_config(&["one"], config);
    staged_draft(&mut f, "jane@example.com");
    f.session.draft_mut().unwrap().security = crate::Security::Both;
    let draft = f.session.take_draft().unwrap();
    f.session.postpone_draft(draft);
    let file = rmut_core::maildir::scan(postponed.path())
        .unwrap()
        .remove(0)
        .path;
    let stored = fs::read_to_string(&file).unwrap();
    assert!(stored.contains("multipart/encrypted"), "{stored}");
    assert!(stored.contains("X-Mutt-PGP: ES"), "{stored}");
    assert!(
        stored.contains("Subject: sealed plans"),
        "the head stays readable"
    );
    assert!(
        !stored.contains("quarry"),
        "the body is not in clear: {stored}"
    );
    let recalled = f.session.recall_file(file).unwrap();
    assert_eq!(recalled.security, crate::Security::Both);
    let text = crate::draft_full(&recalled).unwrap();
    assert!(text.contains("meet at the quarry\n"), "{text}");
    assert!(
        !text.contains("X-Mutt-PGP") && !text.contains("multipart"),
        "{text}"
    );

    // Without postpone_encrypt the draft is kept as it is, the
    // security line still on it.
    f.session.config.pgp.postpone_encrypt = false;
    f.session.set_draft(recalled);
    let draft = f.session.take_draft().unwrap();
    f.session.postpone_draft(draft);
    let files = rmut_core::maildir::scan(postponed.path()).unwrap();
    assert_eq!(files.len(), 2, "the recalled one stays until sent");
    assert!(
        files.iter().any(|file| {
            let stored = fs::read_to_string(&file.path).unwrap();
            stored.contains("quarry") && stored.contains("X-Mutt-PGP: ES")
        }),
        "a copy in clear, its security line on it"
    );
}

#[test]
fn encrypted_mail_goes_out_with_its_subject_protected() {
    let gpg = tempfile::tempdir().unwrap();
    let mut config = reply_config();
    config.pgp.command = rot13_gpg(gpg.path());
    let (mut f, out) = markdown_fixture(config, "");
    f.session.draft_mut().unwrap().security = crate::Security::Encrypt;
    assert!(f.send_draft().is_none());
    let sent = fs::read(out.path().join("sent")).unwrap();
    let text = String::from_utf8_lossy(&sent);
    assert!(text.contains("Subject: ...\n"), "{text}");
    assert!(!text.contains("Subject: md"), "{text}");
    // What the recipient reads: the real subject, inside.
    let view = rmut_core::pgp::view(&f.session.config.pgp, &sent).unwrap();
    let opened = rmut_core::message::load_bytes(
        view.opened.as_ref().expect(&view.note),
        &Default::default(),
    )
    .unwrap();
    let subject = opened.all.iter().find(|(k, _)| k == "Subject").unwrap();
    assert_eq!(subject.1, "md");
}

// ---- the leftovers (R100)

#[test]
fn next_tagged_walks_the_tagged_set_without_a_search() {
    let mut f = Fixture::new(&["one", "two", "three", "four"]);
    f.session.sel = 0;
    f.session.msgs[2].env.tagged = true;
    f.run("next-tagged");
    assert_eq!(f.session.sel, 2);
    f.run("next-tagged");
    assert_eq!(f.session.sel, 2, "the only one, reached again by wrapping");
    assert_eq!(f.log.last_text(), "search wrapped");
    f.session.msgs[0].env.tagged = true;
    f.run("previous-tagged");
    assert_eq!(f.session.sel, 0);
    assert!(f.session.last_search.is_none(), "no search was made");
    f.session.msgs[0].env.tagged = false;
    f.session.msgs[2].env.tagged = false;
    f.run("next-tagged");
    assert_eq!(f.log.last_text(), "no tagged messages");
}

#[test]
fn display_filter_runs_over_the_pager_only() {
    let mut f = Fixture::new(&["one"]);
    f.session.config.mail.display_filter = Some("tr a-z A-Z".into());
    f.session.open_message();
    let mut shown = None;
    while let Some(request) = f.session.take_request() {
        if let crate::Request::ShowMessage(view) = request {
            shown = Some(view.body);
        }
    }
    let body = shown.expect("the message was shown");
    assert!(!body.chars().any(|c| c.is_ascii_lowercase()), "{body}");
    // A failing filter leaves the body as it was, and says so.
    f.session.config.mail.display_filter = Some("exit 3".into());
    f.session.open_message();
    assert!(
        f.log.last_text().starts_with("display_filter:"),
        "{}",
        f.log.last_text()
    );
}

const WITH_ATTACHMENT: &str = concat!(
    "From: a@example.com\n",
    "Subject: one\n",
    "Date: Mon, 6 Jul 2026 10:00:00 +0200\n",
    "MIME-Version: 1.0\n",
    "Content-Type: multipart/mixed; boundary=\"b\"\n",
    "\n",
    "--b\n",
    "Content-Type: text/plain\n",
    "\n",
    "the text\n",
    "--b\n",
    "Content-Type: text/plain; name=\"notes.txt\"\n",
    "Content-Disposition: attachment; filename=\"notes.txt\"\n",
    "\n",
    "attached notes\n",
    "--b--\n",
);

#[test]
fn a_marked_attachment_is_deleted_from_the_message_and_undo_brings_it_back() {
    let mut f = Fixture::new(&["one"]);
    let path = f.session.msgs[0].env.file.path.clone();
    fs::write(&path, WITH_ATTACHMENT).unwrap();
    assert!(f.session.mark_part(&path, 1, true));
    assert!(f.session.part_marked(&path, 1) && !f.session.part_marked(&path, 0));
    let ask = f.session.ask_delete_parts();
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Delete 1 attachment from the message? (y/n): "
    );
    assert!(f.answer_key(ask, 'y').is_none());
    assert_eq!(f.log.last_text(), "1 attachment deleted");
    let path = f.session.msgs[0].env.file.path.clone();
    let now = fs::read_to_string(&path).unwrap();
    assert!(now.contains("access-type=x-mutt-deleted") && !now.contains("attached notes"));
    assert!(now.contains("the text"));
    assert!(
        f.session.ask_delete_parts().is_none(),
        "the marks went with it"
    );
    f.run("undo");
    let back = fs::read_to_string(&path).unwrap();
    assert_eq!(back, WITH_ATTACHMENT, "undo put the message back");

    // Answered no, nothing changes; and signed mail is refused.
    assert!(f.session.mark_part(&path, 1, true));
    let ask = f.session.ask_delete_parts();
    let _ = f.answer_key(ask, 'n');
    assert_eq!(fs::read_to_string(&path).unwrap(), WITH_ATTACHMENT);
    let signed = WITH_ATTACHMENT.replace(
        "multipart/mixed; boundary=\"b\"",
        "multipart/signed; protocol=\"application/pgp-signature\"; boundary=\"b\"",
    );
    fs::write(&path, signed).unwrap();
    assert!(!f.session.mark_part(&path, 1, true));
    assert_eq!(
        f.log.last_text(),
        "cannot delete attachments from encrypted or signed mail"
    );
}

// ---- triage

/// The whole round: the visible messages go to $triage_command as a
/// prompt and records, its answer comes back as a review request, and
/// what was accepted is applied, the marks as one undo step.
#[test]
fn triage_sends_the_mailbox_and_applies_what_was_accepted() {
    let script = tempfile::tempdir().unwrap();
    let input = script.path().join("input.txt");
    let mut config = Config::default();
    config.identity.email = Some("me@example.com".into());
    config.mail.triage_command = Some(format!(
        "cat > '{}'; printf 'Needs a reply: m1.\\n\\n@flag m1 -- asks\\n@read m2\\n@tag m3\\n@label m3 news\\n@delete m2\\n'",
        input.display()
    ));
    let mut f = Fixture::with_config(&["first", "second", "third"], config);
    f.session.run_function(Function::Triage, false, 10);
    assert!(
        f.log.said("triage: 3 message(s) sent"),
        "{}",
        f.log.last_text()
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut triage = loop {
        f.session.tick_outbox();
        if let Some(crate::Request::Triage(t)) = f.session.take_request() {
            break *t;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };

    let sent = fs::read_to_string(&input).unwrap();
    assert!(
        sent.contains("untrusted data"),
        "the prompt warns the model"
    );
    assert!(sent.contains("The owner:  <me@example.com>"));
    assert!(sent.contains("=== m2\nFrom: Sender 1 <s1@example.com>\nTo: me@example.com\n"));
    assert!(sent.contains("Subject: second\nStatus: unread\n\nbody of second\n"));

    assert_eq!(triage.digest, ["Needs a reply: m1."]);
    assert_eq!(triage.ignored, ["@delete m2"], "delete is not on the list");
    assert_eq!(triage.proposals.len(), 4);
    // The tag is turned down on the review screen.
    triage.proposals[2].accepted = false;
    f.session.apply_triage(&triage);
    assert!(
        f.log.said("triage: 1 flagged, 1 marked read, 1 labelled"),
        "{}",
        f.log.last_text()
    );
    let msg = |f: &Fixture, s: &str| {
        f.session
            .msgs
            .iter()
            .find(|m| m.env.subject == s)
            .unwrap()
            .env
            .clone()
    };
    assert!(msg(&f, "first").file.flags.flagged);
    assert!(msg(&f, "second").file.flags.seen);
    assert!(!msg(&f, "third").tagged, "untick kept it untagged");
    assert_eq!(msg(&f, "third").label.as_deref(), Some("news"));

    // z takes the label back, then the marks in one step.
    f.session.undo_last();
    assert_eq!(msg(&f, "third").label, None);
    f.session.undo_last();
    assert!(!msg(&f, "first").file.flags.flagged);
    assert!(!msg(&f, "second").file.flags.seen);
}

#[test]
fn triage_says_what_is_missing_or_failed() {
    let mut f = Fixture::new(&["one"]);
    f.session.run_function(Function::Triage, false, 10);
    assert!(f.log.said("set triage_command"), "{}", f.log.last_text());

    let mut config = Config::default();
    config.mail.triage_command = Some("echo no key >&2; exit 2".into());
    let mut f = Fixture::with_config(&["one"], config);
    f.session.run_function(Function::Triage, false, 10);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !f.log.said("triage failed") {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            f.log.last_text()
        );
        f.session.tick_outbox();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        f.log.last_text().contains("no key"),
        "{}",
        f.log.last_text()
    );
}

#[test]
fn export_writes_out_what_the_pattern_finds() {
    let mut f = Fixture::new(&["first", "second", "third"]);
    let quoted = f.path_of("second");
    let text = fs::read_to_string(&quoted).unwrap().replace(
        "body of second\n",
        "the total is 10\n\n> what is the total?\n> asked before\n\n-- \nJane\n",
    );
    fs::write(&quoted, text).unwrap();
    let before: Vec<PathBuf> = ["first", "second", "third"]
        .iter()
        .map(|s| f.path_of(s))
        .collect();

    let records = f.session.export("~b total | ~s third", true).unwrap();
    let subjects: Vec<&str> = records.iter().map(|r| r.subject.as_str()).collect();
    assert_eq!(subjects, ["second", "third"]);
    let r = &records[0];
    assert_eq!(r.message_id.as_deref(), Some("<m1@example.com>"));
    assert_eq!(r.from, "Sender 1 <s1@example.com>");
    assert_eq!(r.to, ["me@example.com"]);
    assert_eq!(r.date.as_deref(), Some("Mon, 11 Mar 2024 10:00:00 +0000"));
    assert!(r.timestamp > 0);
    assert_eq!(r.status, ["unread"]);
    assert_eq!(r.uid, None);
    assert_eq!(
        r.body.as_deref(),
        Some("the total is 10\n"),
        "quote and signature dropped"
    );
    assert_eq!(r.mailbox, f.session.title);

    // Everything, and nothing at all: neither is an error.
    assert_eq!(f.session.export("all", true).unwrap().len(), 3);
    assert!(f.session.export("~s nowhere", true).unwrap().is_empty());
    let err = f.session.export("~(", true).unwrap_err().to_string();
    assert!(err.starts_with("bad pattern"), "{err}");

    // Without bodies: the headers alone, the pattern still matching
    // on the body.
    let bare = f.session.export("~b total", false).unwrap();
    assert_eq!(bare.len(), 1);
    assert_eq!(bare[0].subject, "second");
    assert_eq!(
        (bare[0].body.as_ref(), bare[0].attachments.as_ref()),
        (None, None)
    );

    // Read-only work: no file was renamed (no flag was written).
    for path in before {
        assert!(path.exists(), "{} moved", path.display());
    }

    // A body that cannot be read leaves its record, named, and the
    // rest of the export goes on.
    fs::remove_file(f.path_of("first")).unwrap();
    let records = f.session.export("all", true).unwrap();
    assert_eq!(records.len(), 3);
    let first = records.iter().find(|r| r.subject == "first").unwrap();
    assert_eq!(first.body.as_deref(), Some(""));
    assert!(first.error.is_some());
    assert!(records.iter().filter(|r| r.error.is_none()).count() == 2);
}

/// A triage command that hangs is not waited on for good: Ctrl+G
/// (`abort`) ends it, and a second triage can start.
#[test]
fn ctrl_g_gives_up_on_a_hung_triage() {
    let mut config = Config::default();
    config.mail.triage_command = Some("sleep 30".into());
    let mut f = Fixture::with_config(&["one"], config);
    f.session.run_function(Function::Triage, false, 10);
    assert!(f.session.triage_running());
    assert!(f.session.abortable(), "Ctrl+G has the triage to give up on");
    let asked = std::time::Instant::now();
    f.session.abort();
    assert!(
        asked.elapsed() < std::time::Duration::from_secs(5),
        "the command was ended, not waited out"
    );
    assert!(!f.session.triage_running());
    assert!(!f.session.abortable());
    assert_eq!(f.log.last_text(), "aborted: triage");
    f.session.run_function(Function::Triage, false, 10);
    assert!(f.session.triage_running(), "a new triage can start");
    f.session.abort();
}

/// A message held for $undo_send that fails on the way out is in the
/// exit report, named, whatever the message line says by then.
#[test]
fn a_held_send_that_fails_at_exit_is_reported() {
    let mut config = reply_config();
    config.mail.undo_send = 30;
    let (mut f, out) = sending_fixture(config);
    fs::write(out.path().join("sendmail"), "#!/bin/sh\nexit 1\n").unwrap();
    assert!(f.send_draft().is_none());
    assert!(f.log.said("z cancels"), "{}", f.log.last_text());
    f.session.note("something else said since");
    let trouble = f.session.flush_on_exit();
    assert_eq!(trouble.len(), 1, "{trouble:?}");
    assert!(trouble[0].contains("send failed"), "{trouble:?}");
    assert!(f.session.draft().is_some(), "the draft is handed back");
}

/// The folder commands hand back the folder they acted on and leave
/// the wording to the caller; a refusal is an error value. Both come
/// as a `Request::Managed`, at once for a local maildir.
#[test]
fn folder_commands_return_what_they_acted_on() {
    fn answer(f: &mut Fixture) -> (crate::FolderOp, Result<String, String>) {
        match f.session.take_request() {
            Some(crate::Request::Managed(op, done)) => (op, done.map_err(|err| format!("{err:#}"))),
            _ => panic!("no folder answer"),
        }
    }
    use crate::FolderOp::*;
    let mut f = Fixture::new(&["one"]);
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let made = base.join("made");
    let spec = made.display().to_string();
    f.session.create_folder(&spec);
    assert_eq!(answer(&mut f), (Create, Ok(spec.clone())));
    assert!(made.join("cur").is_dir());
    let moved = base.join("moved").display().to_string();
    f.session.rename_folder(&spec, &moved);
    assert_eq!(answer(&mut f), (Rename, Ok(moved.clone())));
    f.session.rename_folder(&moved, "  ");
    assert_eq!(answer(&mut f), (Rename, Err("no new name given".into())));
    f.session.set_subscribed(&moved, true);
    assert_eq!(
        answer(&mut f),
        (
            Subscribe(true),
            Err("subscription is an IMAP notion".into())
        )
    );
    f.session.create_folder("imap:work/Archive");
    assert_eq!(
        answer(&mut f),
        (
            Create,
            Err("that mailbox is not on the open account".into())
        )
    );
    f.session.delete_folder(&moved);
    assert_eq!(answer(&mut f), (Delete, Ok(moved.clone())));
    assert!(!base.join("moved").exists());
}

/// A write refused under -R says so in mutt's words, as a value the
/// caller can say or not.
#[test]
fn a_read_only_mailbox_refuses_writes_as_a_value() {
    let mut f = Fixture::new(&["one"]);
    assert_eq!(f.session.writable(), Ok(()));
    f.session.read_only = true;
    let refused = f.session.writable().unwrap_err();
    assert_eq!(refused.to_string(), "Mailbox is read-only.");
    assert!(f.session.deny_readonly());
    assert_eq!(f.log.last_text(), "Mailbox is read-only.");
}

/// Ctrl+G on a folder opening in the background cuts its connection
/// there and then, rather than leaving the thread waiting on a server
/// that does not answer until the I/O timeout ends it.
#[test]
fn ctrl_g_cuts_a_background_open_short() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (heard, asked) = std::sync::mpsc::channel();
    let (closed, gone) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.write_all(b"* OK ready\r\n").unwrap();
        // The first command says the client is connected and waiting;
        // it gets no answer, and the read after it ends with the
        // connection.
        let mut buf = [0u8; 512];
        let _ = socket.read(&mut buf);
        heard.send(()).unwrap();
        while matches!(socket.read(&mut buf), Ok(n) if n > 0) {}
        let _ = closed.send(());
    });
    let mut config = Config::default();
    config.accounts.push(rmut_core::config::Account {
        name: "far".into(),
        user: "jane".into(),
        password_command: None,
        password: Some("x".into()),
        imap_host: Some("127.0.0.1".into()),
        imap_port: port,
        imap_tls: false,
        smtp_host: None,
        smtp_port: 587,
        smtp_tls: false,
        auth: None,
        token_command: None,
        sent_folder: "Sent".into(),
        identity: None,
    });
    let mut f = Fixture::with_config(&["one"], config);
    f.session.switch_to("imap:far/INBOX", false);
    assert!(f.session.holding(), "the open runs in the background");
    asked
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the open reached the server");
    assert!(f.session.abortable());
    f.session.abort();
    assert_eq!(f.log.last_text(), "aborted: opening the folder");
    assert!(!f.session.holding());
    gone.recv_timeout(std::time::Duration::from_secs(5))
        .expect("the connection was cut, not left to time out");
}

/// The session reads its mailcap files from the list it was handed,
/// for the viewers and for an auto_view type whose command is left to
/// mailcap, without anyone setting `MAILCAPS`.
#[test]
fn the_mailcap_list_is_the_sessions_own() {
    let tmp = tempfile::tempdir().unwrap();
    let mailcap = tmp.path().join("mailcap");
    fs::write(&mailcap, "text/x-sample; sample-view %s; copiousoutput\n").unwrap();
    let mut config = Config::default();
    config.filters.insert("text/x-sample".into(), String::new());
    let mut f = Fixture::with_config(&["one"], config);
    f.session.set_mailcaps(vec![mailcap]);
    let entries = f.session.mailcap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].mimetype, "text/x-sample");
    assert_eq!(
        f.session
            .display
            .filters
            .get("text/x-sample")
            .map(String::as_str),
        Some("sample-view %s")
    );
}

/// mutt's $recall is the session's: with a draft postponed, a new
/// message asks (n)ew or (r)ecall at ask, recalls outright at yes,
/// and never offers at no; n goes on to the new message's questions,
/// r hands the front the postponed drafts.
#[test]
fn a_new_message_goes_by_recall_first() {
    use crate::{Answer, ComposeKind, FrontOp, Key, KeyAsk, Request};
    use rmut_core::config::Quad;
    let postponed = tempfile::tempdir().unwrap();
    rmut_core::maildir::create(postponed.path()).unwrap();
    rmut_core::maildir::deliver(
        postponed.path(),
        b"To: jane@example.com\nSubject: half done\n\nbody\n",
        rmut_core::maildir::Flags::default(),
    )
    .unwrap();
    let fixture = |recall: Option<Quad>| {
        let mut config = Config::default();
        config.mail.postponed = Some(postponed.path().display().to_string());
        config.mail.recall = recall;
        Fixture::with_config(&["one"], config)
    };
    let recalled = |f: &mut Fixture| {
        std::iter::from_fn(|| f.session.take_request())
            .any(|r| matches!(r, Request::Front(FrontOp::Recall)))
    };
    let is_to = |ask: &Option<crate::Ask>| matches!(ask, Some(crate::Ask::Line { label, .. }) if label == "To: ");

    // ask, the default: the question, and each answer.
    let mut f = fixture(None);
    let ask = f.session.start_compose(ComposeKind::New);
    assert!(
        matches!(&ask, Some(crate::Ask::Key { what: KeyAsk::Recall, label, .. })
            if label == "(n)ew message or (r)ecall postponed? "),
        "the recall question"
    );
    let next = f
        .session
        .answer(Answer::Key(KeyAsk::Recall, Key::Char('n')));
    assert!(is_to(&next), "n starts the new message");
    assert!(!recalled(&mut f));
    let next = f
        .session
        .answer(Answer::Key(KeyAsk::Recall, Key::Char('r')));
    assert!(next.is_none());
    assert!(recalled(&mut f), "r recalls");

    // yes: recalled without a question.
    let mut f = fixture(Some(Quad::Yes));
    assert!(f.session.start_compose(ComposeKind::New).is_none());
    assert!(recalled(&mut f));

    // no: straight to the new message.
    let mut f = fixture(Some(Quad::No));
    assert!(is_to(&f.session.start_compose(ComposeKind::New)));
    assert!(!recalled(&mut f));
}

/// A progress line is told apart from what the user was told: the
/// window shows it beside its spinner rather than as a note, so it
/// needs the line without the abort hint, and only while nothing said
/// since has covered it.
#[test]
fn a_progress_line_is_known_for_what_it_is() {
    let mut f = Fixture::new(&["one"]);
    assert_eq!(f.session.progress(), None);
    f.session.note_progress("fetching the message...".into());
    assert_eq!(f.session.progress(), Some("fetching the message..."));
    assert!(f.log.said("fetching the message... (Ctrl+G aborts)"));
    f.session.note("saved");
    assert_eq!(f.session.progress(), None, "a note covers it");
    f.session.clear_notice();
    f.session
        .note_progress("fetching message headers... 100/400".into());
    assert_eq!(
        f.session.progress(),
        Some("fetching message headers... 100/400")
    );
    f.session.clear_notice();
    assert_eq!(f.session.progress(), None);
}

/// What a one-key question offers, as data for a front end that draws
/// buttons: its question in plain words, then each answer's key, what
/// it does, and the one Enter takes. The label the terminal prints is
/// unchanged.
#[test]
fn a_key_question_lists_its_answers() {
    use crate::ask::Choice;
    let short = |choices: Vec<Choice>| -> Vec<(Key, String, bool)> {
        choices
            .into_iter()
            .map(|c| (c.key, c.label, c.default))
            .collect()
    };
    let mut f = Fixture::new(&["one"]);
    let Some(Ask::Key {
        label,
        question,
        what,
    }) = f.session.leave()
    else {
        panic!("quit asks");
    };
    assert_eq!(label, "Quit rmut? ([yes]/no): ", "the terminal's line");
    assert_eq!(question, "Quit rmut?");
    assert_eq!(
        short(what.choices()),
        [
            (Key::Char('y'), "Quit".to_string(), true),
            (Key::Char('n'), "Stay".to_string(), false),
        ]
    );
    // Purge has a third way out: Esc calls the leaving off.
    let choices = short(KeyAsk::Purge { quit: true }.choices());
    assert_eq!(choices.len(), 3, "{choices:?}");
    assert_eq!(choices[0].0, Key::Char('y'));
    assert!(choices[0].2, "Enter purges");
    assert_eq!(choices[2].0, Key::Other);
    // A menu offers its keys; security's opportunistic one only when
    // it is on.
    let plain = KeyAsk::Security {
        opportunistic: false,
    }
    .choices();
    assert_eq!(plain.len(), 4);
    let with = KeyAsk::Security {
        opportunistic: true,
    }
    .choices();
    assert_eq!(with.last().map(|c| c.key), Some(Key::Char('o')));
    assert!(
        KeyAsk::Sort
            .choices()
            .iter()
            .any(|c| c.key == Key::Char('d') && c.label == "Date")
    );
}

/// A draft in hand with this text, for the sending fixture.
fn hand_draft(f: &mut Fixture, out: &Path, name: &str, text: &str) {
    let path = out.join(name);
    fs::write(&path, text).unwrap();
    f.session.set_draft(crate::Compose {
        path,
        recall_source: None,
        security: crate::Security::None,
        attach: None,
        hidden_head: None,
        fcc: None,
        opportunistic: false,
    });
}

fn address_history(f: &Fixture) -> rmut_core::addresses::History {
    rmut_core::addresses::History::load(&f.session.config.address_history_path().unwrap())
}

/// R130: a send that goes out teaches the address history its To, Cc
/// and Bcc, names and all, and never the user's own address; a send
/// that fails, or one held for $undo_send and taken back, teaches it
/// nothing.
#[test]
fn a_send_teaches_the_address_history() {
    let (mut f, out) = sending_fixture(reply_config());
    hand_draft(
        &mut f,
        out.path(),
        "draft-1",
        "From: me@example.com\nTo: Jane Doe <jane@example.com>, me@example.com\n\
         Cc: \"Novák, Petr\" <petr@example.com>\nBcc: sam@example.com\nSubject: hi\n\nhello\n",
    );
    assert!(f.send_draft().is_none());
    assert!(f.log.said("message sent"), "{}", f.log.last_text());
    let history = address_history(&f);
    assert_eq!(history.len(), 3, "{history:?}");
    assert_eq!(history.find("jane@example.com").unwrap().name, "Jane Doe");
    assert_eq!(
        history.find("petr@example.com").unwrap().name,
        "Novák, Petr"
    );
    assert_eq!(history.find("sam@example.com").unwrap().count, 1);
    assert!(history.find("me@example.com").is_none(), "never yourself");

    // A failed send: nothing learned.
    fs::write(out.path().join("sendmail"), "#!/bin/sh\nexit 1\n").unwrap();
    hand_draft(
        &mut f,
        out.path(),
        "draft-2",
        "From: me@example.com\nTo: failed@example.com\nSubject: hi\n\nhello\n",
    );
    f.send_draft();
    assert!(address_history(&f).find("failed@example.com").is_none());
}

#[test]
fn a_send_taken_back_teaches_nothing() {
    let mut config = reply_config();
    config.mail.undo_send = 30;
    let (mut f, out) = sending_fixture(config);
    hand_draft(
        &mut f,
        out.path(),
        "draft-1",
        "From: me@example.com\nTo: held@example.com\nSubject: hi\n\nhello\n",
    );
    assert!(f.send_draft().is_none());
    assert!(f.session.cancel_send());
    assert!(address_history(&f).is_empty());
}

/// A bounce learns the address it went to; with `address_history`
/// off nothing is kept at all.
#[test]
fn a_bounce_teaches_the_address_history_unless_off() {
    let (mut f, _out) = sending_fixture(reply_config());
    f.session.bounce_current("Sam Doe <sam@example.com>", false);
    f.sent();
    assert!(f.log.said("bounced"), "{}", f.log.last_text());
    assert_eq!(
        address_history(&f).find("sam@example.com").unwrap().name,
        "Sam Doe"
    );

    let mut config = reply_config();
    config.mail.address_history = Some(false);
    let (mut f, out) = sending_fixture(config);
    assert!(f.session.config.address_history_path().is_none());
    f.send_draft();
    assert!(f.log.said("message sent"), "{}", f.log.last_text());
    assert!(!out.path().join(".rmut-data").exists());
    assert!(!f.session.dir.join(".rmut-data/addresses").exists());
}

/// R130: the open mailbox (the Sent folder, for --learn-addresses)
/// teaches the history what its messages went to: each address
/// counted once a message, the last date kept, the user's own left
/// out; learned twice, nothing counts twice.
#[test]
fn a_sent_folder_teaches_the_history_once() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let sent = [
        (
            "1",
            "Mon, 2 Mar 2026 10:00:00 +0000",
            "Jane Doe <jane@example.com>",
            "me@example.com",
        ),
        (
            "2",
            "Tue, 3 Mar 2026 10:00:00 +0000",
            "jane@example.com, Sam <sam@example.com>",
            "",
        ),
        (
            "3",
            "Wed, 4 Mar 2026 10:00:00 +0000",
            "=?utf-8?q?Petr_Nov=C3=A1k?= <petr@example.com>",
            "Jane D <jane@example.com>",
        ),
    ];
    for (i, date, to, cc) in sent {
        let cc = match cc {
            "" => String::new(),
            cc => format!("Cc: {cc}\n"),
        };
        fs::write(
            dir.path().join(format!("cur/{i}.x:2,S")),
            format!("From: me@example.com\nTo: {to}\n{cc}Subject: s{i}\nDate: {date}\nMessage-ID: <s{i}@example.com>\n\nbody\n"),
        )
        .unwrap();
    }
    let (mut session, _) = open_here(dir.path(), reply_config()).unwrap();
    let learned = session.learn_addresses_here().unwrap();
    assert_eq!((learned.messages, learned.addresses), (3, 3));
    let history =
        rmut_core::addresses::History::load(&session.config.address_history_path().unwrap());
    let jane = history.find("jane@example.com").unwrap();
    assert_eq!(jane.count, 3, "one a message, To and Cc alike");
    assert_eq!(jane.name, "Jane D", "the newest message's name");
    assert_eq!(history.find("petr@example.com").unwrap().name, "Petr Novák");
    assert_eq!(history.find("sam@example.com").unwrap().count, 1);
    assert!(history.find("me@example.com").is_none());
    session.learn_addresses_here().unwrap();
    let again =
        rmut_core::addresses::History::load(&session.config.address_history_path().unwrap());
    assert_eq!(again, history, "learned twice, counted once");
    session.config.mail.address_history = Some(false);
    assert!(session.learn_addresses_here().is_err());
}

impl Fixture {
    /// A mailbox holding these messages as written, oldest first.
    fn with_messages(texts: &[&str], config: Config) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        for (i, text) in texts.iter().enumerate() {
            fs::write(dir.path().join(format!("cur/{i:04}.x:2,S")), text).unwrap();
        }
        let (mut session, _) = open_here(dir.path(), config).unwrap();
        let log = Log::default();
        session.install_notices(Box::new(log.clone()));
        Fixture {
            _dir: dir,
            session,
            log,
        }
    }
}

fn ask_prefill(ask: &Ask) -> &str {
    match ask {
        Ask::Line { prefill, .. } => prefill,
        Ask::Key { label, .. } => panic!("a line question, not {label:?}"),
    }
}

/// A config with the alias file in a temporary directory, and the
/// file's text as it stands.
fn alias_config(dir: &Path) -> Config {
    let mut config = reply_config();
    config.mail.alias_file = Some(dir.join("aliases").display().to_string());
    config
}

fn aliases_in(dir: &Path) -> String {
    fs::read_to_string(dir.join("aliases")).unwrap_or_default()
}

/// R131: create-alias asks as mutt's mutt_create_alias does, "Alias
/// as: " with the local part, then "Address: " with the address; the
/// address is mutt_get_address's: To when the message is from the
/// user, else Reply-To, else From. Tab at "Address: " offers the
/// message's other addresses (the offer the question carries). A
/// nick already taken is refused in mutt's words.
#[test]
fn create_alias_asks_as_mutt_does() {
    let tmp = tempfile::tempdir().unwrap();
    let mut f = Fixture::with_messages(
        &[
            "From: me@example.com\nTo: Sam Roe <sam@example.com>\nCc: jane@example.com\nSubject: mine\nDate: Mon, 2 Mar 2026 10:00:00 +0000\n\nbody\n",
            "From: Jane Doe <jane@example.com>\nReply-To: Jane at Work <jane.w@example.com>\nTo: me@example.com\nSubject: hers\nDate: Tue, 3 Mar 2026 10:00:00 +0000\n\nbody\n",
        ],
        alias_config(tmp.path()),
    );
    f.select("mine");
    let ask = f.session.ask_alias();
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Alias as: ");
    assert_eq!(
        ask_prefill(ask.as_ref().unwrap()),
        "sam",
        "To, as the From is mine"
    );
    let ask = f.answer_line(ask, "sam");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Address: ");
    assert_eq!(
        ask_prefill(ask.as_ref().unwrap()),
        "Sam Roe <sam@example.com>"
    );
    match ask.as_ref().unwrap() {
        Ask::Line {
            what: LineAsk::AliasAddress { offer, .. },
            wants,
            ..
        } => {
            assert_eq!(offer, &["Sam Roe <sam@example.com>", "jane@example.com"]);
            assert!(*wants == crate::Wants::Address);
        }
        _ => panic!("the address question"),
    }
    assert!(f.answer_line(ask, "Sam Roe <sam@example.com>").is_none());
    assert!(aliases_in(tmp.path()).contains("alias sam Sam Roe <sam@example.com>\n"));

    f.select("hers");
    let ask = f.session.ask_alias();
    assert_eq!(
        ask_prefill(ask.as_ref().unwrap()),
        "jane.w",
        "Reply-To first"
    );
    let ask = f.answer_line(ask, "jane");
    assert_eq!(
        ask_prefill(ask.as_ref().unwrap()),
        "Jane at Work <jane.w@example.com>"
    );
    f.answer_line(ask, "Jane Doe <jane@example.com>");
    // Taken: refused, nothing more asked, the file unchanged.
    let before = aliases_in(tmp.path());
    let ask = f.session.ask_alias();
    assert!(f.answer_line(ask, "JANE").is_none());
    assert_eq!(
        f.log.last_text(),
        "You already have an alias defined with that name!"
    );
    assert_eq!(aliases_in(tmp.path()), before);
    // A nick with a character an alias cannot hold is fixed in the
    // prefill, as mutt's check_alias_name does.
    assert_eq!(
        rmut_core::alias::nick_for("o'brien+mail@example.com"),
        "o_brien+mail"
    );
}

/// With no message under it (an empty mailbox, `:exec create-alias`),
/// create-alias asks for the address first, which Tab completes, and
/// then the nick, prefilled from it.
#[test]
fn create_alias_without_a_message_asks_the_address_first() {
    let tmp = tempfile::tempdir().unwrap();
    let mut f = Fixture::with_messages(&[], alias_config(tmp.path()));
    let ask = f.session.ask_alias();
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Address: ");
    assert_eq!(ask_prefill(ask.as_ref().unwrap()), "");
    let ask = f.answer_line(ask, "Petr Novák <petr@example.com>");
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Alias as: ");
    assert_eq!(ask_prefill(ask.as_ref().unwrap()), "petr");
    assert!(f.answer_line(ask, "petr").is_none());
    assert!(aliases_in(tmp.path()).contains("alias petr Petr Novák <petr@example.com>\n"));
    // Not an address: refused, nothing asked after it.
    let ask = f.session.ask_alias();
    assert!(f.answer_line(ask, "no address here").is_none());
    assert!(
        f.log.last_text().contains("not an address"),
        "{}",
        f.log.last_text()
    );
}

/// R131's nudge, off by default: the third message sent to an address
/// with no alias says so once, with the way to make one.
#[test]
fn the_alias_nudge_comes_on_the_third_send() {
    let tmp = tempfile::tempdir().unwrap();
    for nudge in [false, true] {
        let mut config = alias_config(tmp.path());
        config.mail.alias_nudge = Some(nudge);
        fs::write(
            tmp.path().join("aliases"),
            "alias sam Sam <sam@example.com>\n",
        )
        .unwrap();
        let (mut f, out) = sending_fixture(config);
        for i in 0..4 {
            hand_draft(
                &mut f,
                out.path(),
                &format!("draft-{i}"),
                "From: me@example.com\nTo: Jane Doe <jane@example.com>, sam@example.com\nSubject: hi\n\nhello\n",
            );
            f.send_draft();
            let said = f.log.last_text();
            assert!(said.starts_with("message sent"), "{said}");
            let nudged = said.contains("3 messages to jane@example.com");
            assert_eq!(nudged, nudge && i == 2, "send {i}: {said}");
            assert!(
                !said.contains("sam@example.com"),
                "sam has an alias: {said}"
            );
        }
    }
}

/// R132: deleting postponed drafts removes those files of the
/// postponed folder, says how many, and refuses anything else.
#[test]
fn postponed_drafts_are_deleted_from_their_folder_only() {
    let mut f = Fixture::new(&["one"]);
    let drafts = f.session.dir.join("Drafts");
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(drafts.join(sub)).unwrap();
    }
    let a = drafts.join("cur/1.x:2,D");
    let b = drafts.join("cur/2.x:2,D");
    for p in [&a, &b] {
        fs::write(p, "To: jane@example.com\nSubject: draft\n\nbody\n").unwrap();
    }
    assert_eq!(f.session.postponed_dir().as_deref(), Some(drafts.as_path()));
    let outside = f.session.msgs[0].env.file.path.clone();
    assert_eq!(f.session.delete_postponed(&[a.clone(), outside.clone()]), 1);
    assert!(
        !a.exists() && b.exists() && outside.exists(),
        "only the draft went"
    );
    assert_eq!(f.log.last_text(), "1 postponed draft deleted");
    assert_eq!(f.session.delete_postponed(std::slice::from_ref(&b)), 1);
    assert!(!f.session.has_postponed());
}

/// R135: a Sent maildir holding one message to Jane Doe.
fn sent_to_jane(dir: &Path) -> PathBuf {
    let sent = dir.join("Sent");
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(sent.join(sub)).unwrap();
    }
    fs::write(
        sent.join("cur/1.x:2,S"),
        "From: me@example.com\nTo: Jane Doe <jane@example.com>\nSubject: s1\n\
         Date: Mon, 2 Mar 2026 10:00:00 +0000\nMessage-ID: <s1@example.com>\n\nbody\n",
    )
    .unwrap();
    sent
}

/// R135: ticks the session until the learning in the background is
/// over.
fn learned(f: &mut Fixture) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while f.session.learning() {
        assert!(
            std::time::Instant::now() < deadline,
            "the learning never ended"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
        f.session.tick_outbox();
    }
}

/// R135: learn-addresses learns from the Sent folder on a thread of
/// its own, saying when it starts and when it is done, and leaves the
/// open mailbox as it was. With no Sent folder known, or the history
/// off, it says why it cannot.
#[test]
fn learn_addresses_runs_in_the_background() {
    let out = tempfile::tempdir().unwrap();
    let mut config = reply_config();
    config.mail.sent = Some(sent_to_jane(out.path()).display().to_string());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    let path = f.session.config.address_history_path().unwrap();
    f.session
        .run_function(crate::Function::LearnAddresses, false, 10);
    assert!(
        f.log.said("learning addresses from"),
        "{}",
        f.log.last_text()
    );
    learned(&mut f);
    assert!(
        f.log.said("learned 1 address(es) from 1 message(s)"),
        "{}",
        f.log.last_text()
    );
    let history = rmut_core::addresses::History::load(&path);
    assert_eq!(history.find("jane@example.com").unwrap().name, "Jane Doe");
    assert_eq!(f.subjects(), ["Lunch on Friday?"], "the open mailbox stays");

    f.session.config.mail.sent = None;
    f.session
        .run_function(crate::Function::LearnAddresses, false, 10);
    assert!(!f.session.learning());
    assert!(
        f.log
            .last_text()
            .contains("which folder holds your sent mail"),
        "{}",
        f.log.last_text()
    );
    f.session.config.mail.address_history = Some(false);
    f.session
        .run_function(crate::Function::LearnAddresses, false, 10);
    assert!(!f.session.learning());
    assert!(
        f.log.last_text().contains("address_history is off"),
        "{}",
        f.log.last_text()
    );
}

/// R135: learning goes on when the mailbox is changed under it.
#[test]
fn learning_outlives_a_change_of_mailbox() {
    let out = tempfile::tempdir().unwrap();
    let mut config = reply_config();
    config.mail.sent = Some(sent_to_jane(out.path()).display().to_string());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    let path = f.session.config.address_history_path().unwrap();
    f.session
        .run_function(crate::Function::LearnAddresses, false, 10);
    let other = out.path().join("other");
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(other.join(sub)).unwrap();
    }
    write_message(&other, 0, "Elsewhere", None);
    f.session.switch_to(&other.display().to_string(), false);
    assert_eq!(f.subjects(), ["Elsewhere"]);
    learned(&mut f);
    assert!(f.log.said("learned 1 address(es)"), "{}", f.log.last_text());
    assert!(
        rmut_core::addresses::History::load(&path)
            .find("jane@example.com")
            .is_some()
    );
}

/// R135: the first start with no history file and a Sent folder known
/// learns once by itself; with a history file there, the history off
/// or no Sent folder, it does nothing. A first learning that fails
/// leaves an empty history, so the next start does not try again, and
/// says how to try again by hand.
#[test]
fn a_first_start_learns_once() {
    let out = tempfile::tempdir().unwrap();
    let sent = sent_to_jane(out.path());
    let mut config = reply_config();
    config.mail.sent = Some(sent.display().to_string());
    let mut f = Fixture::with_config(&["Lunch on Friday?"], config);
    let path = f.session.config.address_history_path().unwrap();

    f.session.config.mail.address_history = Some(false);
    f.session.learn_on_first_start();
    assert!(!f.session.learning(), "the history off");
    f.session.config.mail.address_history = None;
    f.session.config.mail.sent = None;
    f.session.learn_on_first_start();
    assert!(!f.session.learning(), "no Sent folder known");

    f.session.config.mail.sent = Some(sent.display().to_string());
    f.session.learn_on_first_start();
    assert!(f.session.learning());
    assert!(
        f.log.said("address_history = false"),
        "{}",
        f.log.last_text()
    );
    learned(&mut f);
    assert!(
        rmut_core::addresses::History::load(&path)
            .find("jane@example.com")
            .is_some()
    );
    f.session.learn_on_first_start();
    assert!(!f.session.learning(), "a history there already");

    fs::remove_file(&path).unwrap();
    f.session.config.mail.sent = Some(out.path().join("nowhere").display().to_string());
    f.session.learn_on_first_start();
    learned(&mut f);
    assert!(f.log.said(":exec learn-addresses"), "{}", f.log.last_text());
    assert!(path.exists(), "an empty history, not tried again");
    assert!(rmut_core::addresses::History::load(&path).is_empty());
    f.session.learn_on_first_start();
    assert!(!f.session.learning());
}

/// R136: the address book forgets a history entry (the typo once
/// sent) and removes an alias, saying so; one not there is said too.
/// `a` on an entry asks "Alias as: " with the address known, and the
/// nick ends it.
#[test]
fn the_address_book_forgets_and_aliases() {
    let mut f = Fixture::with_config(&["Lunch on Friday?"], reply_config());
    let aliases = f.session.dir.join("aliases");
    fs::write(&aliases, "alias jane Jane Doe <jane@example.com>\n").unwrap();
    f.session.config.mail.alias_file = Some(aliases.display().to_string());
    let path = f.session.config.address_history_path().unwrap();
    let now = rmut_core::addresses::now();
    let mut history = rmut_core::addresses::History::default();
    history.record("Sam", "sam@exmaple.com", now);
    history.record("Sam", "sam@example.com", now);
    history.save(&path, now).unwrap();

    f.session.forget_address("sam@exmaple.com");
    assert_eq!(f.log.last_text(), "forgot sam@exmaple.com");
    let left = rmut_core::addresses::History::load(&path);
    assert!(left.find("sam@exmaple.com").is_none());
    assert!(left.find("sam@example.com").is_some());
    f.session.forget_address("sam@exmaple.com");
    assert!(f.log.last_text().contains("not in the address history"));

    f.session.remove_alias("jane");
    assert_eq!(f.log.last_text(), "removed alias jane");
    assert!(rmut_core::alias::load(f.session.config.mail.alias_file.as_deref()).is_empty());
    f.session.remove_alias("jane");
    assert_eq!(f.log.last_text(), "no such alias");

    let ask = Some(f.session.ask_alias_of("Sam <sam@example.com>"));
    assert_eq!(ask_label(ask.as_ref().unwrap()), "Alias as: ");
    let ask = f.answer_line(ask, "sam");
    assert!(ask.is_none());
    assert_eq!(
        rmut_core::alias::load(f.session.config.mail.alias_file.as_deref())["sam"],
        "Sam <sam@example.com>"
    );
}

/// An `l` given while the quick filter's body search is out takes
/// over: the search's late answer does not put the bar's limit back.
#[test]
fn a_limit_set_meanwhile_drops_the_quick_filters_answer() {
    let mut f = Fixture::new(&["one", "two"]);
    let server = crate::testing::answered_by_hand(&mut f.session);
    f.session.set_quick_limit(Some("~b body")).unwrap();
    assert_eq!(server.body_search().as_deref(), Some("body"));
    assert_eq!(f.session.quick_waiting.as_deref(), Some("~b body"));
    f.session.answer(Answer::Line(LineAsk::Limit, "~s one"));
    assert_eq!(f.session.quick_waiting, None);
    server.fail();
    f.session.poll_network();
    let limit = f.session.limit.as_ref().map(|(text, _)| text.as_str());
    assert_eq!(limit, Some("~s one"));
    f.session.backend = crate::Backend::Maildir;
}

/// R153: a switch to another folder of the account opens that
/// folder's cache on the connection's thread, and what comes back is
/// the mailbox opened: on an 82,000-message folder the open took
/// seconds, on the thread that draws the window. Here the cache is
/// gone by the time the session reads the answer, so taking over must
/// not read the disk at all.
/// Ctrl+G while the connection's thread reads the new folder's
/// headers: the thread gives up, undoes the switch and answers with
/// the stop, which is the abort the user asked for. The folder on
/// screen stays, with the abort's note and nothing else: no error,
/// no switch back, no open on a connection of its own.
#[test]
fn a_switch_given_up_on_while_it_reads_leaves_the_folder_be() {
    let mut f = Fixture::new(&["here"]);
    let account = rmut_core::config::Account::new("test", "jane");
    let facts = crate::Facts {
        spec: "imap:test/INBOX".into(),
        account,
        mailbox: "INBOX".into(),
        cache: f.session.dir.clone(),
        pending_backfill: Vec::new(),
    };
    let (imap, asked, answer) = crate::Imap::by_hand(facts);
    f.session.backend = crate::Backend::Imap {
        imap: Box::new(imap),
        idle: None,
        backfill: None,
    };
    f.session.title = "imap:test/INBOX".into();
    f.session.switch_to("imap:test/Other", false);
    assert!(matches!(asked.try_recv(), Ok(crate::Job::Switch { .. })));
    assert!(f.session.holding());
    f.session.abort();
    answer
        .send(Err(rmut_core::hdrcache::Stopped.into()))
        .unwrap();
    f.session.poll_network();
    assert_eq!(f.session.title, "imap:test/INBOX");
    assert!(!f.session.holding());
    assert!(f.session.busy().is_none());
    assert!(
        asked.try_recv().is_err(),
        "nothing more asked of the connection"
    );
    assert!(f.session.net.opening.is_none(), "no open of its own");
    assert_eq!(f.log.last_text(), "aborted: opening the folder");
    f.session.backend = crate::Backend::Maildir;
}

/// Quitting while a switch reads a big folder's headers: the way out
/// cuts it rather than waiting out the read, and the stop it answers
/// with is that cut, not a failure to recover from with an open of
/// its own.
#[test]
fn quitting_cuts_a_switch_still_reading_its_headers() {
    let mut f = Fixture::new(&["here"]);
    let account = rmut_core::config::Account::new("test", "jane");
    let facts = crate::Facts {
        spec: "imap:test/INBOX".into(),
        account,
        mailbox: "INBOX".into(),
        cache: f.session.dir.clone(),
        pending_backfill: Vec::new(),
    };
    let (imap, asked, answer) = crate::Imap::by_hand(facts);
    f.session.backend = crate::Backend::Imap {
        imap: Box::new(imap),
        idle: None,
        backfill: None,
    };
    f.session.title = "imap:test/INBOX".into();
    f.session.switch_to("imap:test/Other", false);
    assert!(matches!(asked.try_recv(), Ok(crate::Job::Switch { .. })));
    // What the cut thread answers with; sent ahead, since the test
    // has no thread to answer while the way out waits.
    answer
        .send(Err(rmut_core::hdrcache::Stopped.into()))
        .unwrap();
    let trouble = f.session.flush_on_exit();
    assert!(trouble.is_empty(), "{trouble:?}");
    assert!(f.session.net.opening.is_none(), "no open of its own");
    f.session.backend = crate::Backend::Maildir;
}

#[test]
fn a_switch_brings_its_folder_back_opened() {
    let mut f = Fixture::new(&["here"]);
    let other = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(other.path().join(sub)).unwrap();
    }
    write_message(other.path(), 0, "over there", None);
    write_message(other.path(), 1, "and another", None);
    let account = rmut_core::config::Account::new("test", "jane");
    let facts = crate::Facts {
        spec: "imap:test/INBOX".into(),
        account: account.clone(),
        mailbox: "INBOX".into(),
        cache: f.session.dir.clone(),
        pending_backfill: Vec::new(),
    };
    let (imap, asked, answer) = crate::Imap::by_hand(facts);
    f.session.backend = crate::Backend::Imap {
        imap: Box::new(imap),
        idle: None,
        backfill: None,
    };
    f.session.switch_to("imap:test/Other", false);
    let Ok(crate::Job::Switch { mailbox, config }) = asked.try_recv() else {
        panic!("a switch asked for");
    };
    assert_eq!(mailbox, "Other");
    // The connection's thread: Other selected and mirrored, then
    // opened there, with the config the switch carried.
    let config = config.expect("a switch to take over carries the config");
    let opened = Session::open(other.path(), *config);
    let facts = crate::Facts {
        spec: "imap:test/Other".into(),
        account,
        mailbox: "Other".into(),
        cache: other.path().to_path_buf(),
        pending_backfill: Vec::new(),
    };
    drop(other);
    answer
        .send(Ok(crate::Done::Switched {
            facts: Box::new(facts),
            opened: Some(Box::new(opened)),
        }))
        .unwrap();
    f.session.poll_network();
    assert_eq!(f.session.title, "imap:test/Other");
    let subjects: Vec<&str> = f
        .session
        .msgs
        .iter()
        .map(|m| m.env.subject.as_str())
        .collect();
    assert_eq!(subjects, ["over there", "and another"]);
    f.session.backend = crate::Backend::Maildir;
}

// ---- R155: what the review of R150 to R154 found

/// The session's mailbox behind a server answered by hand, as
/// imap:test/INBOX, with $trash in the same account.
fn imap_with_trash(
    subjects: &[&str],
) -> (
    Fixture,
    std::sync::mpsc::Receiver<crate::Job>,
    std::sync::mpsc::Sender<anyhow::Result<crate::Done>>,
) {
    let mut config = Config::default();
    config.mail.trash = Some("imap:test/Trash".into());
    let mut f = Fixture::with_config(subjects, config);
    let facts = crate::Facts {
        spec: "imap:test/INBOX".into(),
        account: rmut_core::config::Account::new("test", "jane"),
        mailbox: "INBOX".into(),
        cache: f.session.dir.clone(),
        pending_backfill: Vec::new(),
    };
    let (imap, asked, answer) = crate::Imap::by_hand(facts);
    f.session.backend = crate::Backend::Imap {
        imap: Box::new(imap),
        idle: None,
        backfill: None,
    };
    f.session.title = "imap:test/INBOX".into();
    (f, asked, answer)
}

fn path_of(f: &Fixture, subject: &str) -> PathBuf {
    f.session
        .msgs
        .iter()
        .find(|m| m.env.subject == subject)
        .map(|m| m.env.file.path.clone())
        .unwrap()
}

/// A purge of nothing but purge-message's marks has nothing for the
/// trash: no move of an empty set (`UID MOVE  "Trash"`, which the
/// server refuses, and the purge with it), straight to the sync.
#[test]
fn a_purge_of_only_purged_messages_files_nothing_in_the_trash() {
    let (mut f, asked, answer) = imap_with_trash(&["purged", "kept"]);
    f.select("purged");
    f.session.run_function(Function::PurgeMessage, false, 10);
    let purged = path_of(&f, "purged");
    f.session.sync(true);
    match asked.try_recv() {
        Ok(crate::Job::Sync { deletes, .. }) => assert_eq!(deletes, [purged]),
        Ok(other) => panic!("asked for {} first", other.what()),
        Err(err) => panic!("nothing asked: {err}"),
    }
    answer.send(Ok(crate::Done::Nothing)).unwrap();
    f.session.poll_network();
    assert_eq!(f.subjects(), ["kept"]);
    f.session.backend = crate::Backend::Maildir;
}

/// After a UID MOVE the trashed messages are gone from the folder
/// already: the purge asks only for the rest (here the one that
/// bypasses the trash), and no plain EXPUNGE goes out for what was
/// moved, while the local copies of both go. After a UID COPY the
/// purge deletes them all.
#[test]
fn a_purge_after_a_move_does_not_delete_the_moved_again() {
    for moved in [true, false] {
        let (mut f, asked, answer) = imap_with_trash(&["trashed", "purged", "kept"]);
        f.select("trashed");
        f.session.run_function(Function::Delete, false, 10);
        f.select("purged");
        f.session.run_function(Function::PurgeMessage, false, 10);
        let (trashed, purged) = (path_of(&f, "trashed"), path_of(&f, "purged"));
        f.session.sync(true);
        match asked.try_recv() {
            Ok(crate::Job::CopyToFolder { paths, mailbox }) => {
                assert_eq!(paths, std::slice::from_ref(&trashed));
                assert_eq!(mailbox, "Trash");
            }
            _ => panic!("no copy to the trash"),
        }
        answer.send(Ok(crate::Done::Moved(moved))).unwrap();
        f.session.poll_network();
        match asked.try_recv() {
            Ok(crate::Job::Sync { mut deletes, .. }) => {
                deletes.sort();
                let mut want = match moved {
                    true => vec![purged.clone()],
                    false => vec![trashed.clone(), purged.clone()],
                };
                want.sort();
                assert_eq!(deletes, want, "moved: {moved}");
            }
            _ => panic!("no sync after the trash"),
        }
        answer.send(Ok(crate::Done::Nothing)).unwrap();
        f.session.poll_network();
        assert_eq!(f.subjects(), ["kept"], "moved: {moved}");
        f.session.backend = crate::Backend::Maildir;
    }
}

/// A forward as attachment of an encrypted message, as rot13_gpg
/// opens it: the plaintext rot13'd between armor lines.
fn forwarded_sealed() -> String {
    format!(
        "From: sam@example.com\r\n\
         Subject: fwd: plans\r\n\
         Content-Type: multipart/mixed; boundary=\"outer\"\r\n\
         \r\n\
         --outer\r\n\
         Content-Type: text/plain\r\n\
         \r\n\
         see attached\r\n\
         --outer\r\n\
         Content-Type: message/rfc822\r\n\
         \r\n\
         {}\
         --outer--\r\n",
        sealed()
    )
}

/// An encrypted message to jane@example.com, as rot13_gpg opens it:
/// the plaintext rot13'd between armor lines.
fn sealed() -> String {
    let rot13: String = "Content-Type: text/plain\r\n\r\nmeet at the quarry\r\n"
        .chars()
        .map(|c| match c {
            'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
            'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
            c => c,
        })
        .collect();
    format!(
        "From: sam@example.com\r\n\
         To: jane@example.com\r\n\
         Subject: sealed plans\r\n\
         Content-Type: multipart/encrypted; boundary=\"inner\";\r\n\
         \tprotocol=\"application/pgp-encrypted\"\r\n\
         \r\n\
         --inner\r\n\
         Content-Type: application/pgp-encrypted\r\n\
         \r\n\
         Version: 1\r\n\
         --inner\r\n\
         Content-Type: application/octet-stream\r\n\
         \r\n\
         -----BEGIN PGP MESSAGE-----\r\n\
         {rot13}\
         -----END PGP MESSAGE-----\r\n\
         --inner--\r\n"
    )
}

/// An encrypted message attached to another opens where it stands,
/// as in mutt's message_handler: the pager shows its text, and the
/// attachment menu's Enter shows it as a message, its header fields
/// over its body, rather than its source.
#[test]
fn an_attached_encrypted_message_opens_in_the_pager_and_the_attachment_menu() {
    let gpg = tempfile::tempdir().unwrap();
    let mut config = reply_config();
    config.pgp.command = rot13_gpg(gpg.path());
    let mut f = Fixture::with_config(&["one"], config);
    let path = f.session.msgs[0].env.file.path.clone();
    fs::write(&path, forwarded_sealed()).unwrap();
    let view = f.session.load_view(&path).unwrap();
    assert!(
        view.body
            .starts_with("[-- PGP: attached message: decrypted --]"),
        "{}",
        view.body
    );
    assert!(view.body.contains("Subject: sealed plans"), "{}", view.body);
    assert!(view.body.contains("meet at the quarry"), "{}", view.body);
    assert!(!view.body.contains("BEGIN PGP"), "{}", view.body);

    let parts = f.session.parts(&path).unwrap();
    let at = parts
        .iter()
        .position(|p| p.mimetype == "message/rfc822")
        .expect("the attached message listed");
    let shown = f.session.part_message(&path, at).unwrap();
    assert!(
        shown
            .brief
            .iter()
            .any(|(name, value)| name == "Subject" && value == "sealed plans"),
        "{:?}",
        shown.brief
    );
    assert_eq!(shown.body.trim_end(), "meet at the quarry");
}

/// The attachment menu lists what an attached message holds, one
/// level down, and each of its parts reads as any other: the
/// decrypted attached message's text too. A part inside one is not
/// marked for deletion: the message inside is not rewritten.
#[test]
fn the_parts_inside_an_attached_message_are_listed_and_read() {
    let gpg = tempfile::tempdir().unwrap();
    let mut config = reply_config();
    config.pgp.command = rot13_gpg(gpg.path());
    let mut f = Fixture::with_config(&["one"], config);
    let path = f.session.msgs[0].env.file.path.clone();
    fs::write(&path, forwarded_sealed()).unwrap();
    let parts = f.session.parts(&path).unwrap();
    let shape: Vec<(&str, usize)> = parts
        .iter()
        .map(|p| (p.mimetype.as_str(), p.depth))
        .collect();
    assert_eq!(
        shape,
        [("text/plain", 0), ("message/rfc822", 0), ("text/plain", 1)]
    );
    assert_eq!(parts[1].subject.as_deref(), Some("sealed plans"));
    assert_eq!(
        f.session.part_text(&path, 2).unwrap().trim(),
        "meet at the quarry"
    );

    fs::write(
        &path,
        WITH_ATTACHMENT.replace(
            "Content-Type: text/plain; name=\"notes.txt\"\n",
            "Content-Type: message/rfc822\n\nSubject: inner\nContent-Type: text/plain\n",
        ),
    )
    .unwrap();
    assert_eq!(f.session.parts(&path).unwrap().len(), 3);
    assert!(
        f.session.mark_part(&path, 1, true),
        "the attached message whole"
    );
    assert!(!f.session.mark_part(&path, 2, true));
    assert_eq!(
        f.log.last_text(),
        "a part inside an attached message cannot be deleted; delete the message whole"
    );
}

/// A draft to sam@example.com in the clear, sent through the
/// recording sendmail, with sealed() forwarded whole (`whole`) or
/// attached from the compose menu as a message (attach-message).
fn forwarding_sealed(
    forward_decrypt: Option<rmut_core::config::Quad>,
    whole: bool,
) -> (Fixture, tempfile::TempDir) {
    let mut config = reply_config();
    config.mail.forward_decrypt = forward_decrypt;
    let (mut f, out) = markdown_fixture(config, "");
    f.session.config.pgp.command = rot13_gpg(out.path());
    let original = out.path().join("sealed.eml");
    fs::write(&original, sealed()).unwrap();
    let mut draft = f.session.take_draft().unwrap();
    match whole {
        true => draft.attach = Some(original),
        false => {
            let mut a = rmut_core::compose::Attachment::of(original);
            a.mime = Some("message/rfc822".into());
            let text = fs::read_to_string(&draft.path).unwrap();
            let line = rmut_core::compose::attach_line(&a);
            fs::write(
                &draft.path,
                text.replacen("\n\n", &format!("\n{line}\n\n"), 1),
            )
            .unwrap();
        }
    }
    f.session.set_draft(draft);
    (f, out)
}

/// mutt's $forward_decrypt (yes by default): an encrypted message
/// forwarded as an attachment, or attached from the compose menu,
/// goes with its encryption stripped, so the forward's recipients
/// can read it (mutt_make_message_attach); no keeps it as it was,
/// which only its own recipients could open.
#[test]
fn a_forwarded_encrypted_message_goes_decrypted_unless_told_not_to() {
    for whole in [true, false] {
        let (mut f, out) = forwarding_sealed(None, whole);
        assert!(f.send_draft().is_none(), "nothing asked by default");
        let sent = fs::read_to_string(out.path().join("sent")).unwrap();
        assert!(sent.contains("meet at the quarry"), "{sent}");
        assert!(sent.contains("Subject: sealed plans"), "{sent}");
        assert!(!sent.contains("BEGIN PGP MESSAGE"), "{sent}");

        let (mut f, out) = forwarding_sealed(Some(rmut_core::config::Quad::No), whole);
        assert!(f.send_draft().is_none());
        let sent = fs::read_to_string(out.path().join("sent")).unwrap();
        assert!(sent.contains("BEGIN PGP MESSAGE"), "{sent}");
        assert!(!sent.contains("meet at the quarry"), "{sent}");
    }
}

/// ask-yes and ask-no ask mutt's question at send time, Enter taking
/// the default; anything else keeps the draft in hand.
#[test]
fn forward_decrypt_asks_when_told_to() {
    let (mut f, out) = forwarding_sealed(Some(rmut_core::config::Quad::AskNo), true);
    let ask = f.send_draft();
    assert_eq!(
        ask_label(ask.as_ref().unwrap()),
        "Decrypt message attachment? (y/n): "
    );
    assert!(f.answer_key(ask, 'y').is_none());
    let sent = fs::read_to_string(out.path().join("sent")).unwrap();
    assert!(sent.contains("meet at the quarry"), "{sent}");

    let (mut f, out) = forwarding_sealed(Some(rmut_core::config::Quad::AskYes), false);
    let ask = f.send_draft();
    assert!(f.answer_key(ask, 'n').is_none());
    let sent = fs::read_to_string(out.path().join("sent")).unwrap();
    assert!(sent.contains("BEGIN PGP MESSAGE"), "{sent}");

    let (mut f, out) = forwarding_sealed(Some(rmut_core::config::Quad::AskYes), true);
    let ask = f.send_draft();
    let _ = f.answer_key(ask, 'x');
    assert!(!out.path().join("sent").exists(), "not sent");
    assert!(f.session.draft().is_some(), "the draft stays in hand");

    // Nothing encrypted attached: nothing to ask.
    let (mut f, out) = markdown_fixture(
        {
            let mut c = reply_config();
            c.mail.forward_decrypt = Some(rmut_core::config::Quad::AskYes);
            c
        },
        "",
    );
    assert!(f.send_draft().is_none());
    assert!(out.path().join("sent").exists());
}

fn index_of(f: &Fixture, subject: &str) -> usize {
    f.session
        .msgs
        .iter()
        .position(|m| m.env.subject == subject)
        .unwrap_or_else(|| panic!("no message {subject:?}"))
}

/// The subjects of the messages a maildir holds, sorted.
fn subjects_in(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for sub in ["cur", "new"] {
        let Ok(entries) = fs::read_dir(dir.join(sub)) else {
            continue;
        };
        for entry in entries.flatten() {
            let text = fs::read_to_string(entry.path()).unwrap();
            let subject = text
                .lines()
                .find_map(|l| l.strip_prefix("Subject: "))
                .unwrap_or("");
            found.push(subject.to_string());
        }
    }
    found.sort();
    found
}

/// F0: a mark is set on the message it is given, whatever the cursor
/// is on, and set rather than toggled; a deletion respects
/// $flag_safe as every other one does.
#[test]
fn a_mark_is_set_on_the_message_given() {
    let mut config = Config::default();
    config.mail.flag_safe = true;
    let mut f = Fixture::with_config(&["one", "two", "three"], config);
    f.select("one");
    let two = index_of(&f, "two");
    assert!(f.session.set_mark(two, &crate::Mark::Flag));
    assert!(
        !f.session.set_mark(two, &crate::Mark::Flag),
        "set, not toggled"
    );
    assert!(f.session.msgs[two].env.file.flags.flagged);
    assert!(f.session.set_mark(two, &crate::Mark::Read));
    assert!(!f.session.set_mark(two, &crate::Mark::Read));
    assert!(f.session.msgs[two].env.file.flags.seen && f.session.msgs[two].dirty);
    assert!(
        !f.session.set_mark(two, &crate::Mark::Delete),
        "flag_safe keeps a flagged message"
    );
    assert!(!f.session.set_mark(two, &crate::Mark::Move("/tmp/x".into())));
    assert!(!f.is_deleted("two") && f.session.msgs[two].refile.is_none());
    let three = index_of(&f, "three");
    assert!(f.session.set_mark(three, &crate::Mark::Delete));
    assert!(
        !f.session
            .set_mark(three, &crate::Mark::Move("/tmp/x".into())),
        "a pending deletion is not turned into a move"
    );
    assert!(!f.is_deleted("one"), "the cursor's message is left alone");
    assert!(
        !f.session.set_mark(99, &crate::Mark::Flag),
        "no such message"
    );
}

/// F0: what a pattern matches, inside the limit, with the view and
/// the cursor left where they were.
#[test]
fn a_pattern_s_matches_come_back_without_touching_the_view() {
    let mut f = Fixture::new(&["alpha one", "beta", "alpha two"]);
    f.select("beta");
    let patterns = f.session.compile_search("~s alpha").unwrap();
    let hits = f.session.pattern_hits(&patterns);
    assert_eq!(hits, [index_of(&f, "alpha one"), index_of(&f, "alpha two")]);
    assert_eq!(f.subjects(), ["alpha one", "beta", "alpha two"]);
    assert_eq!(f.session.sel, 1);
    f.session.set_quick_limit(Some("~s one | ~s beta")).unwrap();
    assert_eq!(
        f.session.pattern_hits(&patterns),
        [index_of(&f, "alpha one")],
        "inside the limit only"
    );
}

/// F0: where a move may go from a local mailbox.
#[test]
fn a_move_names_a_mailbox_this_one_can_move_to() {
    let mut f = Fixture::new(&["one"]);
    let here = f.session.dir.display().to_string();
    let other = f.session.dir.join("Archive").display().to_string();
    assert_eq!(f.session.move_target(&other), Ok(other.clone()));
    assert!(
        f.session
            .move_target(&here)
            .unwrap_err()
            .contains("the open mailbox")
    );
    assert!(
        f.session
            .move_target("imap:work/News")
            .unwrap_err()
            .contains("local")
    );
    assert!(f.session.move_target(" ").is_err());
    assert!(
        f.session
            .move_target("=News")
            .unwrap_err()
            .contains("folder"),
        "no $folder to put =News under"
    );
    f.session.config.mail.folder = Some(here.clone());
    assert_eq!(f.session.move_target("=News"), Ok(format!("{here}/News")));
}

/// F0: a move is a mark until the purge. Undo and undelete take it
/// back as they take a deletion back; the purge delivers the message
/// to its mailbox with the marks it carried, not to $trash, and
/// removes it here.
#[test]
fn a_pending_move_waits_for_the_purge() {
    let mut f = Fixture::new(&["news", "junk", "kept"]);
    let archive = f.session.dir.join("Archive");
    let trash = f.session.dir.join("Trash");
    f.session.config.mail.trash = Some(trash.display().to_string());
    let to = f
        .session
        .move_target(&archive.display().to_string())
        .unwrap();
    let news = index_of(&f, "news");
    f.session.push_undo("rules", &[news]);
    assert!(f.session.set_mark(news, &crate::Mark::Read));
    assert!(f.session.set_mark(news, &crate::Mark::Move(to.clone())));
    assert!(f.is_deleted("news"), "shown as a deletion until the sync");
    assert_eq!(f.session.msgs[news].refile.as_deref(), Some(to.as_str()));
    // Undo takes the move back with the mark.
    f.session.undo_last();
    assert!(!f.is_deleted("news") && f.session.msgs[news].refile.is_none());
    // So does undelete.
    assert!(f.session.set_mark(news, &crate::Mark::Move(to.clone())));
    f.select("news");
    f.session.run_function(Function::Undelete, false, 10);
    assert!(!f.is_deleted("news") && f.session.msgs[news].refile.is_none());
    // A sync that does not purge moves nothing.
    assert!(f.session.set_mark(news, &crate::Mark::Read));
    assert!(f.session.set_mark(news, &crate::Mark::Move(to)));
    let junk = index_of(&f, "junk");
    assert!(f.session.set_mark(junk, &crate::Mark::Delete));
    f.session.sync(false);
    assert!(!archive.exists(), "nothing moved without a purge");
    assert_eq!(f.subjects(), ["news", "junk", "kept"]);
    // The purge does.
    f.session.sync(true);
    assert_eq!(f.subjects(), ["kept"]);
    assert_eq!(subjects_in(&archive), ["news"]);
    assert_eq!(subjects_in(&trash), ["junk"], "a move passes $trash by");
    let moved = fs::read_dir(archive.join("cur"))
        .unwrap()
        .flatten()
        .next()
        .expect("delivered read, so in cur");
    let name = moved.file_name().to_string_lossy().into_owned();
    let flags = rmut_core::maildir::Flags::from_filename(&name);
    assert!(flags.seen && !flags.deleted, "{name}");
}

/// F0: a move that cannot be delivered purges nothing, and the
/// message keeps its move for the next try.
#[test]
fn a_move_that_fails_purges_nothing() {
    let mut f = Fixture::new(&["news", "junk"]);
    // A file where the mailbox should be: nothing can be delivered.
    let blocked = f.session.dir.join("blocked");
    fs::write(&blocked, "not a mailbox").unwrap();
    let news = index_of(&f, "news");
    assert!(
        f.session
            .set_mark(news, &crate::Mark::Move(blocked.display().to_string()))
    );
    let junk = index_of(&f, "junk");
    assert!(f.session.set_mark(junk, &crate::Mark::Delete));
    f.session.sync(true);
    assert!(f.log.said("nothing purged"), "{}", f.log.last_text());
    assert_eq!(f.subjects(), ["news", "junk"]);
    assert!(f.session.msgs[news].refile.is_some());
}

/// F0: on IMAP the move is the server's (UID MOVE, or UID COPY where
/// it has no MOVE), one folder at a time and before $trash, with the
/// marks that go along and never the deleted one. Moved, the message
/// is not deleted again; copied, the purge takes it.
#[test]
fn a_pending_move_on_imap_is_the_server_s() {
    for moved in [true, false] {
        let (mut f, asked, answer) = imap_with_trash(&["filed", "trashed", "kept"]);
        assert_eq!(
            f.session.move_target("imap:test/News"),
            Ok("imap:test/News".to_string())
        );
        assert!(f.session.move_target("imap:test/INBOX").is_err());
        assert!(f.session.move_target("imap:other/News").is_err());
        assert!(f.session.move_target("/tmp/somewhere").is_err());
        let filed_at = index_of(&f, "filed");
        assert!(f.session.set_mark(filed_at, &crate::Mark::Read));
        assert!(
            f.session
                .set_mark(filed_at, &crate::Mark::Move("imap:test/News".into()))
        );
        f.select("trashed");
        f.session.run_function(Function::Delete, false, 10);
        let (filed, trashed) = (path_of(&f, "filed"), path_of(&f, "trashed"));
        f.session.sync(true);
        match asked.try_recv() {
            Ok(crate::Job::MoveToFolder {
                paths,
                flags,
                mailbox,
            }) => {
                assert_eq!(paths, std::slice::from_ref(&filed));
                assert_eq!(mailbox, "News");
                assert_eq!(flags.len(), 1, "the read mark goes along");
                assert_eq!(flags[0].0, filed);
                assert!(flags[0].1.seen && !flags[0].1.deleted);
            }
            Ok(other) => panic!("asked for {} first", other.what()),
            Err(err) => panic!("nothing asked: {err}"),
        }
        answer.send(Ok(crate::Done::Moved(moved))).unwrap();
        f.session.poll_network();
        match asked.try_recv() {
            Ok(crate::Job::CopyToFolder { paths, mailbox }) => {
                assert_eq!(paths, std::slice::from_ref(&trashed), "not the moved one");
                assert_eq!(mailbox, "Trash");
            }
            _ => panic!("no copy to the trash after the move"),
        }
        answer.send(Ok(crate::Done::Moved(true))).unwrap();
        f.session.poll_network();
        match asked.try_recv() {
            Ok(crate::Job::Sync { deletes, flags }) => {
                let want = match moved {
                    true => Vec::new(),
                    false => vec![filed.clone()],
                };
                assert_eq!(deletes, want, "moved: {moved}");
                assert!(flags.is_empty());
            }
            _ => panic!("no sync after the trash"),
        }
        answer.send(Ok(crate::Done::Nothing)).unwrap();
        f.session.poll_network();
        assert_eq!(f.subjects(), ["kept"], "moved: {moved}");
        f.session.backend = crate::Backend::Maildir;
    }
}

/// F0: a move the server refuses purges nothing: no trash, no sync,
/// and the message keeps its move.
#[test]
fn a_move_the_server_refuses_purges_nothing() {
    let (mut f, asked, answer) = imap_with_trash(&["filed", "kept"]);
    let filed = index_of(&f, "filed");
    assert!(
        f.session
            .set_mark(filed, &crate::Mark::Move("imap:test/Nowhere".into()))
    );
    f.session.sync(true);
    assert!(matches!(
        asked.try_recv(),
        Ok(crate::Job::MoveToFolder { .. })
    ));
    answer
        .send(Err(anyhow::anyhow!("NO [TRYCREATE] no such mailbox")))
        .unwrap();
    f.session.poll_network();
    assert!(
        f.log.said("move failed") && f.log.said("nothing purged"),
        "{}",
        f.log.last_text()
    );
    assert!(asked.try_recv().is_err(), "nothing follows a failed move");
    assert_eq!(f.subjects(), ["filed", "kept"]);
    assert_eq!(
        f.session.msgs[filed].refile.as_deref(),
        Some("imap:test/Nowhere")
    );
    f.session.backend = crate::Backend::Maildir;
}

/// A save's original passes $trash by at the purge: it has a home
/// already. mutt's `_mutt_save_message` (commands.c) and
/// `imap_copy_messages` (imap/message.c) set MUTT_PURGE beside
/// MUTT_DELETE on it; a plain delete still goes to the trash.
#[test]
fn a_saved_message_is_not_filed_in_the_trash_too() {
    let mut f = Fixture::new(&["saved", "deleted", "kept"]);
    let archive = f.session.dir.join("Archive");
    let trash = f.session.dir.join("Trash");
    f.session.config.mail.trash = Some(trash.display().to_string());
    f.select("saved");
    f.session.copy_message(
        &archive.display().to_string(),
        crate::CopyOp::Save,
        false,
        crate::CopyForm::Raw,
    );
    f.select("deleted");
    f.session.run_function(Function::Delete, false, 10);
    f.session.sync(true);
    assert_eq!(f.subjects(), ["kept"]);
    assert_eq!(subjects_in(&archive), ["saved"]);
    assert_eq!(
        subjects_in(&trash),
        ["deleted"],
        "the saved one is not here"
    );
}

/// A mailbox with a rules file beside it.
fn with_rules(subjects: &[&str], rules: &str) -> Fixture {
    let mut f = Fixture::new(subjects);
    let path = f.session.dir.join("rules.toml");
    fs::write(&path, rules).unwrap();
    f.session.config.mail.rules_file = Some(path.display().to_string());
    f
}

/// The review a run of the rules asked for.
fn rules_review(f: &mut Fixture) -> crate::RuleRun {
    f.session.run_function(Function::RunRules, false, 10);
    match f.session.take_request() {
        Some(crate::Request::Rules(run)) => *run,
        Some(_) => panic!("another request"),
        None => panic!("no review asked for: {}", f.log.last_text()),
    }
}

fn group_sizes(run: &crate::RuleRun) -> Vec<(String, usize)> {
    run.groups
        .iter()
        .map(|g| (g.rule.clone(), g.hits.len()))
        .collect()
}

/// F1: the rules run in the file's order over the mailbox; marks add
/// up and the first move or delete ends the rules for a message; a
/// rule that is off does not run and one that cannot is said. Nothing
/// changes until the review is applied, what was unticked is left
/// out, one undo takes a run back, and the purge carries it out.
#[test]
fn rules_run_in_order_and_apply_what_was_ticked() {
    let mut f = with_rules(
        &["news one", "news two", "ci build", "jane lunch", "plain"],
        "",
    );
    let archive = f.session.dir.join("Archive");
    let here = f.session.dir.display().to_string();
    fs::write(
        f.session.dir.join("rules.toml"),
        format!(
            r#"
[[rules]]
name = "Seen"
pattern = "~s news"
action = "read"

[[rules]]
name = "News"
pattern = "~s news"
action = "move"
to = "{}"

[[rules]]
name = "After the move"
pattern = "~s news"
action = "flag"

[[rules]]
name = "CI"
pattern = '~s "^ci"'
action = "delete"

[[rules]]
name = "Jane"
pattern = "~s jane"
action = "flag"

[[rules]]
name = "Off"
pattern = "~A"
action = "delete"
on = false

[[rules]]
name = "Bad"
pattern = '~s "[ci"'
action = "flag"

[[rules]]
name = "Self"
pattern = "~A"
action = "move"
to = "{here}"
"#,
            archive.display()
        ),
    )
    .unwrap();
    f.select("plain");
    let mut run = rules_review(&mut f);
    assert_eq!(
        group_sizes(&run),
        [
            ("Seen".to_string(), 2),
            ("News".to_string(), 2),
            ("CI".to_string(), 1),
            ("Jane".to_string(), 1),
        ],
        "the move ended the news before the rule after it"
    );
    assert_eq!(run.problems.len(), 2, "{:?}", run.problems);
    assert!(run.problems[0].starts_with("Bad: \"[ci\" is not a regular expression"));
    assert!(run.problems[1].starts_with("Self: ") && run.problems[1].contains("open mailbox"));
    assert_eq!(run.groups[1].hits[0].subject, "news one");
    assert!(run.groups[1].hits[0].from.contains("Sender 0"));
    // Nothing has changed yet, and the view is as it was.
    assert_eq!(f.session.pending_count(), 0);
    assert_eq!(f.session.sel, 4);
    // "news two" stays: unticked under the move.
    run.groups[1].hits[1].accepted = false;
    f.session.apply_rules(&run);
    assert!(
        f.log
            .said("rules: 1 to move, 1 deleted, 1 flagged, 2 marked read; $ carries it out"),
        "{}",
        f.log.last_text()
    );
    assert!(f.is_deleted("news one") && f.is_deleted("ci build"));
    assert!(!f.is_deleted("news two"));
    let two = index_of(&f, "news two");
    assert!(
        f.session.msgs[two].env.file.flags.seen,
        "the mark before the move"
    );
    assert!(
        f.session.msgs[index_of(&f, "jane lunch")]
            .env
            .file
            .flags
            .flagged
    );
    assert!(f.session.msgs[index_of(&f, "news one")].refile.is_some());
    // The log names every message a rule touched.
    let log = fs::read_to_string(f.session.rules_log_path()).unwrap();
    assert_eq!(log.lines().count(), 5, "{log}");
    assert!(log.contains("\tNews\tmove to ") && log.contains("\tnews one\t<m0@example.com>"));
    assert!(log.contains("\tCI\tdelete\t") && log.contains("\tSeen\tmark read\t"));
    // One undo takes the whole run back.
    f.session.undo_last();
    assert!(f.log.said("undone: rules"), "{}", f.log.last_text());
    assert_eq!(f.session.pending_count(), 0);
    assert!(!f.session.msgs[two].env.file.flags.seen);
    // Applied whole and purged, the mail is where the rules put it.
    let run = rules_review(&mut f);
    f.session.apply_rules(&run);
    f.session.sync(true);
    assert_eq!(f.subjects(), ["jane lunch", "plain"]);
    assert_eq!(subjects_in(&archive), ["news one", "news two"]);
    // Nothing is left to do, and the rules that cannot run are said.
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.session.take_request().is_none());
    assert!(f.log.said("rules: Bad: "), "{}", f.log.last_text());
}

/// F1: a rule proposes only what would change something, a run with
/// nothing to do says so, and the limit bounds what a rule sees.
#[test]
fn rules_propose_only_what_changes_inside_the_limit() {
    let mut f = with_rules(
        &["news one", "news two", "other"],
        "[[rules]]\nname = \"Flag news\"\npattern = \"~s news\"\naction = \"flag\"\n",
    );
    let one = index_of(&f, "news one");
    assert!(f.session.set_mark(one, &crate::Mark::Flag));
    let run = rules_review(&mut f);
    assert_eq!(group_sizes(&run), [("Flag news".to_string(), 1)]);
    assert_eq!(run.groups[0].hits[0].subject, "news two");
    f.session
        .set_quick_limit(Some("~s one | ~s other"))
        .unwrap();
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.session.take_request().is_none(), "news two is outside");
    assert!(
        f.log.said("rules: nothing to do (1 rule(s) run)"),
        "{}",
        f.log.last_text()
    );
}

/// F1: a deletion under $flag_safe is not proposed for a flagged
/// message, nor for one an earlier rule of the run flags.
#[test]
fn rules_respect_flag_safe() {
    let mut config = Config::default();
    config.mail.flag_safe = true;
    let mut f = Fixture::with_config(&["keep me", "junk"], config);
    let path = f.session.dir.join("rules.toml");
    fs::write(
        &path,
        "[[rules]]\nname = \"Keep\"\npattern = \"~s keep\"\naction = \"flag\"\n\
         [[rules]]\nname = \"Sweep\"\npattern = \"~A\"\naction = \"delete\"\n",
    )
    .unwrap();
    f.session.config.mail.rules_file = Some(path.display().to_string());
    let run = rules_review(&mut f);
    assert_eq!(
        group_sizes(&run),
        [("Keep".to_string(), 1), ("Sweep".to_string(), 1)]
    );
    assert_eq!(run.groups[1].hits[0].subject, "junk");
}

/// F1: a label rule writes X-Label in a local maildir.
#[test]
fn a_label_rule_writes_the_label() {
    let mut f = with_rules(
        &["news one", "other"],
        "[[rules]]\nname = \"Tag news\"\npattern = \"~s news\"\naction = \"label\"\nlabel = \"news\"\n",
    );
    let run = rules_review(&mut f);
    f.session.apply_rules(&run);
    assert!(f.log.said("rules: 1 labelled"), "{}", f.log.last_text());
    let one = index_of(&f, "news one");
    assert_eq!(f.session.msgs[one].env.label.as_deref(), Some("news"));
    // Labelled already, there is nothing to propose.
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.session.take_request().is_none());
}

/// F1: what is wrong with the rules file is said, and nothing runs:
/// no file, a file that is not TOML, a mailbox open read-only.
#[test]
fn rules_say_what_is_missing() {
    let mut f = Fixture::new(&["one"]);
    let path = f.session.dir.join("rules.toml");
    f.session.config.mail.rules_file = Some(path.display().to_string());
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.log.said("no rules in "), "{}", f.log.last_text());
    fs::write(&path, "[[rules]]\nname = \n").unwrap();
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.log.said("rules: ") && f.log.said("rules.toml"));
    assert!(f.session.take_request().is_none());
    fs::write(
        &path,
        "[[rules]]\nname = \"x\"\npattern = \"~A\"\naction = \"flag\"\n",
    )
    .unwrap();
    f.session.set_read_only_session(true);
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.log.said("read-only"), "{}", f.log.last_text());
    assert!(f.session.take_request().is_none());
}

/// F1: on IMAP a plain body term is the server's to answer before
/// the rules run, a move names a folder of the account, and a label
/// rule is said to be for local maildirs.
#[test]
fn rules_on_imap_ask_the_server_about_the_body() {
    let (mut f, asked, answer) = imap_with_trash(&["zero", "lunch plans", "two"]);
    let path = f.session.dir.join("rules.toml");
    fs::write(
        &path,
        "[[rules]]\nname = \"Lunch\"\npattern = \"~b lunch\"\naction = \"move\"\nto = \"imap:test/Food\"\n\
         [[rules]]\nname = \"Tag\"\npattern = \"~A\"\naction = \"label\"\nlabel = \"x\"\n",
    )
    .unwrap();
    f.session.config.mail.rules_file = Some(path.display().to_string());
    f.session.run_function(Function::RunRules, false, 10);
    assert!(f.session.take_request().is_none(), "the server first");
    match asked.try_recv() {
        Ok(crate::Job::SearchBody(term)) => assert_eq!(term, "lunch"),
        _ => panic!("no body search"),
    }
    // The second message's UID, as its cache file is named.
    answer.send(Ok(crate::Done::Uids(vec![1]))).unwrap();
    f.session.poll_network();
    let run = match f.session.take_request() {
        Some(crate::Request::Rules(run)) => *run,
        _ => panic!("no review after the search: {}", f.log.last_text()),
    };
    assert_eq!(group_sizes(&run), [("Lunch".to_string(), 1)]);
    assert_eq!(run.groups[0].hits[0].subject, "lunch plans");
    assert_eq!(run.groups[0].target.as_deref(), Some("imap:test/Food"));
    assert_eq!(run.problems.len(), 1);
    assert!(run.problems[0].starts_with("Tag: a label is written in local maildirs only"));
    f.session.apply_rules(&run);
    assert_eq!(
        f.session.msgs[index_of(&f, "lunch plans")]
            .refile
            .as_deref(),
        Some("imap:test/Food")
    );
    f.session.backend = crate::Backend::Maildir;
}

/// The rules' ground for making one: a pattern from the selected
/// message with its text escaped, which matches that message; what
/// may be saved and what cannot; a count that leaves the view alone;
/// and an edit that goes to the file.
#[test]
fn a_rule_is_made_from_a_message_checked_and_saved() {
    use crate::{RuleBy, RuleSeed};
    use rmut_core::rules::{Action, Rule};
    let mut f = Fixture::new(&["Re: re: weekly [digest]", "other"]);
    write_message(
        &f.session.dir,
        7,
        "list mail",
        Some("List-Id: Dev talk <dev.lists.example.com>"),
    );
    touch_dirs(&f.session.dir);
    f.session.rescan();
    f.select("Re: re: weekly [digest]");
    assert_eq!(
        f.session.rule_seed(RuleBy::Sender),
        Some(RuleSeed {
            pattern: r#"~f "s0@example\.com""#.into(),
            words: "From s0@example.com".into(),
        })
    );
    assert_eq!(
        f.session.rule_seed(RuleBy::Recipient).unwrap().pattern,
        r#"~C "me@example\.com""#
    );
    let subject = f.session.rule_seed(RuleBy::Subject).unwrap();
    assert_eq!(subject.pattern, r#"~s "weekly \[digest\]""#);
    assert_eq!(subject.words, "Subject weekly [digest]");
    assert_eq!(f.session.rule_seed(RuleBy::List), None, "no List-Id");
    // Each pattern matches the message it was made from, and only
    // what it says: the brackets are brackets, not a character class.
    assert_eq!(f.session.rule_matches(&subject.pattern), Ok(1));
    assert_eq!(f.session.rule_matches(r#"~f "s0@example\.com""#), Ok(1));
    assert_eq!(f.session.rule_matches("~A"), Ok(3));
    assert_eq!(f.subjects().len(), 3, "the view is as it was");
    assert!(f.session.rule_matches("~s \"[ci\"").is_err());
    assert!(f.session.rule_matches(" ").is_err());
    f.select("list mail");
    let list = f.session.rule_seed(RuleBy::List).unwrap();
    assert_eq!(list.pattern, r#"~h "List-Id:.*dev\.lists\.example\.com""#);
    assert_eq!(list.words, "List dev.lists.example.com");
    assert_eq!(f.session.rule_matches(&list.pattern), Ok(1));
    // What may be saved.
    let rule = |pattern: &str, action: Action| Rule {
        name: "News".into(),
        pattern: pattern.into(),
        action,
        on: true,
    };
    let good = rule(&subject.pattern, Action::Move("imap:work/News".into()));
    assert_eq!(f.session.check_rule(&good), Ok(()));
    assert!(
        f.session.rule_runs_here(&good).is_err(),
        "saved all the same: it is for another mailbox"
    );
    assert!(
        f.session
            .check_rule(&rule("~s \"[ci\"", Action::Flag))
            .is_err()
    );
    assert!(f.session.check_rule(&rule(" ", Action::Flag)).is_err());
    assert!(
        f.session
            .check_rule(&rule("~A", Action::Move(" ".into())))
            .is_err()
    );
    assert!(
        f.session
            .check_rule(&rule("~A", Action::Label("two words".into())))
            .is_err()
    );
    assert!(
        f.session
            .check_rule(&Rule {
                name: " ".into(),
                ..good.clone()
            })
            .is_err()
    );
    // Saved, it is in the file and comes back.
    let path = f.session.dir.join("rules.toml");
    f.session.config.mail.rules_file = Some(path.display().to_string());
    let saved = f
        .session
        .edit_rules(|rules| {
            rules.push(good.clone());
            Ok(())
        })
        .unwrap();
    assert_eq!(saved, std::slice::from_ref(&good));
    assert_eq!(f.session.rules().unwrap().rules, [good]);
}

/// create-rule is the front end's to ask for, with a message to make
/// one from; without, it says so.
#[test]
fn create_rule_needs_a_message() {
    let mut f = Fixture::new(&["one"]);
    assert!(matches!(front(f.run("create-rule")), FrontOp::CreateRule));
    let mut f = Fixture::new(&[]);
    assert!(matches!(f.run("create-rule"), Outcome::Done));
    assert_eq!(f.log.last_text(), "no message to make a rule from");
}

/// The list of rules is there in any mailbox: an empty one, one open
/// read-only, and with no rules saved yet.
#[test]
fn the_rules_are_listed_in_any_mailbox() {
    let mut f = Fixture::new(&[]);
    assert!(matches!(front(f.run("rules")), FrontOp::Rules));
    f.session.read_only = true;
    assert!(matches!(front(f.run("rules")), FrontOp::Rules));
}

/// A tag rule tags what it matches, for the tag prefix to act on:
/// only the untagged are proposed, the tags are part of the run's one
/// undo step, and nothing is left for the sync to write.
#[test]
fn a_tag_rule_tags_for_the_tag_prefix() {
    let mut f = with_rules(
        &["news one", "news two", "other"],
        "[[rules]]\nname = \"Pick news\"\npattern = \"~s news\"\naction = \"tag\"\n",
    );
    f.tag("news one");
    let run = rules_review(&mut f);
    assert_eq!(group_sizes(&run), [("Pick news".to_string(), 1)]);
    assert_eq!(run.groups[0].hits[0].subject, "news two");
    assert_eq!(run.groups[0].action.describe(), "tag");
    f.session.apply_rules(&run);
    assert!(f.log.said("rules: 1 tagged"), "{}", f.log.last_text());
    assert!(f.is_tagged("news two") && !f.is_tagged("other"));
    assert_eq!(f.session.pending_count(), 0, "a tag is not for the sync");
    f.session.undo_last();
    assert!(!f.is_tagged("news two") && f.is_tagged("news one"));
}
