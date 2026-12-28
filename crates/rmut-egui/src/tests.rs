//! The window's logic off the display: a maildir fixture, keys
//! through the same path the frame uses, and a kittest layout pass
//! for the painting.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use rmut_core::config::Config;
use rmut_front::{KeyCode, KeyEvent, KeyModifiers};
use rmut_session::Session;

use crate::app::{Gui, Mode};

/// `Session::open`, with the caches kept inside the maildir's own
/// temporary directory rather than the user's `~/.cache`.
fn open_here(
    dir: &std::path::Path,
    mut config: rmut_core::config::Config,
) -> anyhow::Result<(Session, Vec<String>)> {
    config.cache_dir = Some(dir.join(".rmut-cache"));
    config.data_dir = Some(dir.join(".rmut-data"));
    // Its own alias file, never the runner's (R143).
    if config.mail.alias_file.is_none() {
        config.mail.alias_file = Some(dir.join("aliases").display().to_string());
    }
    // And no rules but the ones a test writes there.
    config.mail.rules_file = Some(dir.join("rules.toml").display().to_string());
    Session::open(dir, config)
}

fn write_message(dir: &Path, i: usize, subject: &str) {
    let day = 10 + i;
    let text = format!(
        "From: Sender {i} <s{i}@example.com>\n\
         To: jane@example.com\n\
         Subject: {subject}\n\
         Date: Mon, {day} Mar 2024 10:00:00 +0000\n\
         Message-ID: <m{i}@example.com>\n\
         \n\
         body of {subject}\n"
    );
    fs::write(dir.join("cur").join(format!("{i:04}.rmut:2,")), text).unwrap();
}

fn fixture(subjects: &[&str]) -> (tempfile::TempDir, Gui) {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    for (i, subject) in subjects.iter().enumerate() {
        write_message(dir.path(), i, subject);
    }
    let (session, warnings) = open_here(dir.path(), Config::default()).unwrap();
    assert_eq!(warnings, Vec::<String>::new(), "clean open");
    (dir, Gui::new(session, Vec::new(), false))
}

/// R143: the window's fixture reads no alias file but its own.
#[test]
fn the_fixture_keeps_its_aliases_to_itself() {
    let (dir, gui) = fixture(&[]);
    let path = rmut_core::alias::path_for(gui.session.config.mail.alias_file.as_deref());
    assert!(path.is_some_and(|p| p.starts_with(dir.path())));
}

fn press(gui: &mut Gui, keys: &str) {
    let events = keys
        .chars()
        .map(|c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
        .collect();
    gui.handle_keys(events);
}

fn key(gui: &mut Gui, code: KeyCode) {
    gui.handle_keys(vec![KeyEvent::new(code, KeyModifiers::NONE)]);
}

#[test]
fn index_keys_move_and_open_the_pager() {
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    assert_eq!(gui.session.visible.len(), 3);
    press(&mut gui, "jj");
    assert_eq!(gui.session.sel, 2);
    press(&mut gui, "k");
    assert_eq!(gui.session.sel, 1);
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter opens the pager");
    };
    assert!(
        pager.view.body.contains("body of two"),
        "{}",
        pager.view.body
    );
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Index), "q returns to the index");
}

/// The pager's quoted-text keys work in the window as in the
/// terminal: S scrolls past the next quoted block, and T hides the
/// quotes without losing the place.
#[test]
fn the_pager_skips_and_folds_quoted_text() {
    let (dir, mut gui) = fixture(&["one"]);
    let mut body: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    body += "> quoted a\n> quoted b\nmy answer\n";
    body += &(31..=80).map(|n| format!("line {n}\n")).collect::<String>();
    let path = dir.path().join("cur").join("0000.rmut:2,");
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("body of one\n", &body);
    fs::write(&path, text).unwrap();
    gui.view_size = rmut_front::ViewSize { rows: 10, cols: 80 };
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "S");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("the pager");
    };
    let rows = gui.pager_row_texts();
    assert_eq!(rows[pager.scroll], "my answer", "{:?}", gui.notice());
    let at = pager.scroll;
    press(&mut gui, "T");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("the pager");
    };
    assert!(pager.hide_quoted);
    assert_eq!(pager.scroll, at, "the place kept");
}

/// mutt's number entry in the window's index: digits then Enter go
/// to that message, Esc gives up on them, and a number past the end
/// says so.
#[test]
fn digits_then_enter_jump_to_a_message() {
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    gui.session.sel = 0;
    press(&mut gui, "3");
    assert_eq!(gui.notice().unwrap().text(), "Jump to message: 3");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(gui.session.sel, 2);
    assert!(matches!(gui.mode, Mode::Index), "Enter did not open it");
    press(&mut gui, "1");
    key(&mut gui, KeyCode::Esc);
    assert_eq!(gui.session.sel, 2, "Esc gave the number up");
    press(&mut gui, "9");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(gui.notice().unwrap().text(), "no message 9");
}

/// what-key says a key as mutt does, its codes included, and asks
/// for keys in mutt's words.
#[test]
fn what_key_gives_the_codes() {
    let (_dir, mut gui) = fixture(&["one"]);
    gui.run_index_action(rmut_session::Function::WhatKey, false);
    assert_eq!(gui.notice().unwrap().text(), "Enter keys (^G to abort): ");
    press(&mut gui, "a");
    assert_eq!(
        gui.notice().unwrap().text(),
        "Char = a, Octal = 141, Decimal = 97"
    );
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('g'),
        KeyModifiers::CONTROL,
    )]);
    assert!(gui.notice().is_none(), "Ctrl+G ends it quietly");
}

/// The help screen takes the terminal's keys: End to the bottom,
/// Home back to the top, and i leaves as q does.
#[test]
fn help_takes_home_end_and_i() {
    let (_dir, mut gui) = fixture(&["one"]);
    gui.view_size = rmut_front::ViewSize { rows: 10, cols: 80 };
    gui.mode = Mode::Help {
        lines: (0..40).map(|n| format!("line {n}")).collect(),
        scroll: 0,
    };
    key(&mut gui, KeyCode::End);
    assert!(matches!(gui.mode, Mode::Help { scroll: 30, .. }));
    key(&mut gui, KeyCode::Home);
    assert!(matches!(gui.mode, Mode::Help { scroll: 0, .. }));
    press(&mut gui, "i");
    assert!(matches!(gui.mode, Mode::Index));
}

/// The window's folder browser takes the terminal's commands: C
/// makes a maildir, c lists a directory, and its entries descend.
#[test]
fn the_folder_browser_creates_and_browses() {
    let (dir, mut gui) = fixture(&["one"]);
    gui.open_folder_browser();
    press(&mut gui, "C");
    let target = dir.path().join("lists");
    press(&mut gui, &target.display().to_string());
    key(&mut gui, KeyCode::Enter);
    assert!(target.join("cur").is_dir(), "{:?}", gui.notice());
    press(&mut gui, "c");
    // The prompt holds the parent of this mailbox; this mailbox's own
    // directory is what to list.
    let Some(crate::app::Prompt::Line { edit, .. }) = &mut gui.prompt else {
        panic!("a browse prompt");
    };
    edit.set(&dir.path().display().to_string());
    key(&mut gui, KeyCode::Enter);
    let Mode::Folders(browser) = &gui.mode else {
        panic!("the browser");
    };
    assert!(
        browser
            .dirs
            .iter()
            .any(|d| d.0 == target.display().to_string()),
        "{:?}",
        browser.dirs
    );
}

/// mutt's suspend (Ctrl+Z) in the window: the window minimizes,
/// rather than saying it is not in the GUI.
#[test]
fn ctrl_z_minimizes_the_window() {
    let (_dir, gui) = fixture(&["one"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    // One event, so one frame: its output is the one looked at.
    harness.event(eframe::egui::Event::Key {
        key: eframe::egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: eframe::egui::Modifiers::CTRL,
    });
    harness.step();
    let minimized = harness.output().viewport_output.values().any(|v| {
        v.commands
            .contains(&eframe::egui::ViewportCommand::Minimized(true))
    });
    assert!(minimized, "{:?}", harness.state().notice());
}

/// A click on a directory row in the folder browser lists it, as
/// Enter does, rather than opening it as a mailbox; and `=x` at the
/// create prompt is a mailbox under $folder.
#[test]
fn folder_browser_clicks_descend_and_create_expands() {
    let (dir, mut gui) = fixture(&["one"]);
    fs::create_dir_all(dir.path().join("mail/archive")).unwrap();
    gui.session.config.mail.folder = Some(dir.path().join("mail").display().to_string());
    gui.browse_dir(&dir.path().join("mail").display().to_string());
    let Mode::Folders(browser) = &gui.mode else {
        panic!("the browser");
    };
    let row = browser
        .dirs
        .iter()
        .position(|d| d.0.ends_with("archive/"))
        .unwrap();
    gui.folder_clicked(row);
    let Mode::Folders(browser) = &gui.mode else {
        panic!("still the browser: {:?}", gui.notice());
    };
    assert_eq!(
        browser.root.as_deref(),
        Some(dir.path().join("mail/archive").as_path())
    );
    press(&mut gui, "C");
    press(&mut gui, "=lists");
    key(&mut gui, KeyCode::Enter);
    assert!(
        dir.path().join("mail/lists/cur").is_dir(),
        "{:?}",
        gui.notice()
    );
}

/// The modern look draws the default index as rows of columns, each
/// one named "sender: subject, date" for assistive tech; the classic
/// look keeps the format's text.
#[test]
fn the_modern_index_rows_name_sender_subject_and_date() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, gui) = fixture(&["one", "two"]);
    let date = |gui: &Gui| {
        let env = &gui.session.msgs[gui.session.visible[0]].env;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        (
            format!(
                "{}: {}, {}",
                env.from,
                env.subject,
                rmut_core::message::relative_date(env.date, now)
            ),
            env.subject.clone(),
        )
    };
    let (name, _) = date(&gui);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(800.0, 400.0));
    harness.run();
    harness.get_by_label(&name);
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.session.config.gui.look = Some("classic".into());
    let (name, _) = date(&gui);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(800.0, 400.0));
    harness.run();
    assert!(
        harness.query_by_label(&name).is_none(),
        "classic keeps text rows"
    );
}

/// A list longer than the window keeps its cursor in view: the URL
/// menu, and the folder browser, used to show their first screenful
/// only, so moving past it moved the cursor off the screen. In both
/// looks.
#[test]
fn a_long_list_scrolls_to_its_cursor() {
    use egui_kittest::kittest::Queryable as _;
    for look in ["modern", "classic"] {
        let (_dir, mut gui) = fixture(&["one"]);
        gui.session.config.gui.look = Some(look.into());
        let urls: Vec<String> = (0..120)
            .map(|i| format!("https://example.com/page/{i}"))
            .collect();
        gui.mode = Mode::Urls {
            urls,
            sel: 100,
            back: None,
        };
        let mut harness =
            egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
        harness.set_size(eframe::egui::Vec2::new(800.0, 400.0));
        harness.run();
        assert!(
            harness
                .query_by_label_contains("https://example.com/page/100")
                .is_some(),
            "{look}: the URL under the cursor is on screen"
        );
        let dirs: Vec<(String, usize)> = (0..120).map(|i| (format!("/mail/box{i}"), 0)).collect();
        harness.state_mut().mode = Mode::Folders(rmut_front::folders::Browser {
            dirs,
            sel: 110,
            root: None,
            read_only: false,
        });
        harness.run();
        assert!(
            harness.query_by_label_contains("box110").is_some(),
            "{look}: the folder under the cursor is on screen"
        );
    }
}

/// The wheel over a dialog (Preferences, About, the palette) is the
/// dialog's: the message and the list under it stay where they are.
#[test]
fn the_wheel_over_a_dialog_leaves_the_window_under_it() {
    let (dir, _) = fixture(&[]);
    let mut text = String::from(
        "From: jane@example.com\nTo: sam@example.com\nSubject: long\n\
         Date: Mon, 20 Mar 2024 10:00:00 +0000\nMessage-ID: <w1@example.com>\n\n",
    );
    for i in 0..300 {
        let _ = writeln!(text, "line {i}");
    }
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    key(&mut gui, KeyCode::Enter);
    let wheel = |harness: &mut egui_kittest::Harness<'_, Gui>| {
        harness.event(eframe::egui::Event::PointerMoved(eframe::egui::pos2(
            500.0, 350.0,
        )));
        harness.event(eframe::egui::Event::MouseWheel {
            unit: eframe::egui::MouseWheelUnit::Point,
            delta: eframe::egui::Vec2::new(0.0, -120.0),
            phase: eframe::egui::TouchPhase::Move,
            modifiers: eframe::egui::Modifiers::NONE,
            source: eframe::egui::MouseWheelSource::Wheel,
        });
        harness.run_steps(10);
    };
    let scroll = |harness: &egui_kittest::Harness<'_, Gui>| match &harness.state().mode {
        Mode::Pager(pager) => pager.scroll,
        _ => panic!("still reading"),
    };
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1000.0, 700.0));
    harness.run();
    for open in ["preferences", "about"] {
        match open {
            "preferences" => {
                let prefs = crate::app::Prefs::from_config(&harness.state().session.config);
                harness.state_mut().prefs = Some(prefs);
            }
            _ => harness.state_mut().about = true,
        }
        harness.run_steps(4);
        wheel(&mut harness);
        assert_eq!(
            scroll(&harness),
            0,
            "the wheel over {open} scrolled the message"
        );
        harness.state_mut().prefs = None;
        harness.state_mut().about = false;
        harness.run_steps(4);
    }
    // With nothing over it, the same wheel scrolls the message.
    wheel(&mut harness);
    assert!(scroll(&harness) > 0, "the wheel reaches the message");
}

/// The structured row keeps what the default format's columns said:
/// how the mail is addressed to me (mutt's + T C F L) and whether
/// files ride along, both in its name as well as painted.
#[test]
fn the_modern_index_rows_say_who_it_is_for_and_that_files_ride_along() {
    use egui_kittest::kittest::Queryable as _;
    let (dir, _) = fixture(&[]);
    fs::write(
        dir.path().join("cur/0001.rmut:2,"),
        "From: Sam <sam@example.com>\n\
         To: jane@example.com\n\
         Subject: the report\n\
         Date: Mon, 11 Mar 2024 10:00:00 +0000\n\
         Message-ID: <r1@example.com>\n\
         Content-Type: multipart/mixed; boundary=\"b\"\n\
         \n\
         --b\n\
         Content-Type: text/plain\n\
         \n\
         see attached\n\
         --b\n\
         Content-Type: application/pdf; name=\"report.pdf\"\n\
         \n\
         JVBERi0=\n\
         --b--\n",
    )
    .unwrap();
    let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
    session.my_addresses = vec!["jane@example.com".into()];
    let gui = Gui::new(session, Vec::new(), false);
    let env = &gui.session.msgs[gui.session.visible[0]].env;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let name = format!(
        "Sam: the report, {}, to you alone, with attachments",
        rmut_core::message::relative_date(env.date, now)
    );
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 400.0));
    harness.run();
    assert!(
        harness.query_by_label(&name).is_some(),
        "no row named {name}"
    );
}

/// Mail I wrote names who it went to where the sender would be, so a
/// Sent folder is not a column of my own name: the modern look's
/// sender column and the classic look's `%L` alike (R162).
#[test]
fn my_mail_names_its_recipient_in_both_looks() {
    use egui_kittest::kittest::Queryable as _;
    for look in ["modern", "classic"] {
        let (dir, _) = fixture(&[]);
        fs::write(
            dir.path().join("cur/0001.rmut:2,S"),
            "From: Jane <jane@example.com>\n\
             To: Sam Roe <sam@example.com>\n\
             Subject: the report\n\
             Date: Mon, 11 Mar 2024 10:00:00 +0000\n\
             Message-ID: <s1@example.com>\n\
             \n\
             here it is\n",
        )
        .unwrap();
        let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
        session.my_addresses = vec!["jane@example.com".into()];
        session.config.gui.look = Some(look.into());
        let gui = Gui::new(session, Vec::new(), false);
        let mut harness =
            egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
        harness.set_size(eframe::egui::Vec2::new(900.0, 400.0));
        harness.run();
        assert!(
            harness.query_by_label_contains("To Sam Roe").is_some(),
            "{look}: the row names the recipient"
        );
        assert!(
            harness.query_by_label_contains("Jane").is_none(),
            "{look}: the row does not name me"
        );
    }
}

/// A part marker too long for the message pane wraps, and the modern
/// look draws it as one chip whose text wraps, not a chip per row with
/// $markers' `+` in front of the continuations.
#[test]
fn a_wrapped_part_marker_is_one_chip() {
    use egui_kittest::kittest::Queryable as _;
    let (dir, _) = fixture(&[]);
    fs::write(
        dir.path().join("cur/0001.rmut:2,S"),
        "From: Sam <sam@example.com>\n\
         To: jane@example.com\n\
         Subject: photos\n\
         Date: Mon, 11 Mar 2024 10:00:00 +0000\n\
         Message-ID: <p1@example.com>\n\
         Content-Type: multipart/mixed; boundary=\"b\"\n\
         \n\
         --b\n\
         Content-Type: text/plain\n\
         \n\
         see attached\n\
         --b\n\
         Content-Type: application/zip; name=\"photos.zip\"\n\
         \n\
         UEsDBA==\n\
         --b--\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(760.0, 600.0));
    harness.run();
    assert!(
        harness
            .query_by_label_contains("is unsupported (use 'v' to view this part)")
            .is_some(),
        "the marker reads whole in one chip"
    );
    assert_eq!(
        harness.query_all_by_label_contains("part)").count(),
        1,
        "no continuation chip of its own"
    );
}

/// The split layout's divider moves: a drag on the index's right edge
/// makes the index wider (and its rows with it).
#[test]
fn the_split_divider_drags() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let env = &gui.session.msgs[gui.session.visible[1]].env;
    let name = format!(
        "{}: {}, {}",
        env.from,
        env.subject,
        rmut_core::message::relative_date(env.date, now)
    );
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1200.0, 600.0));
    harness.run();
    let before = harness.get_by_label(&name).rect();
    drag_divider(&mut harness, 100.0..900.0, before.center().y, 150.0);
    let after = harness.get_by_label(&name).rect();
    assert!(
        after.width() > before.width() + 100.0,
        "the index grew: {before:?} to {after:?}"
    );
}

/// Drag the first divider found in `xs`, as a hand would: find it
/// where the pointer turns into the resize arrows (probed at y 500,
/// below the rows), grab its inner end at height `y`, over whatever
/// rows are there, and move it `by` to the right.
fn drag_divider(
    harness: &mut egui_kittest::Harness<'_, Gui>,
    xs: std::ops::Range<f32>,
    y: f32,
    by: f32,
) {
    let resize = |harness: &egui_kittest::Harness<'_, Gui>| {
        matches!(
            harness.output().platform_output.cursor_icon,
            eframe::egui::CursorIcon::ResizeHorizontal
                | eframe::egui::CursorIcon::ResizeColumn
                | eframe::egui::CursorIcon::ResizeEast
                | eframe::egui::CursorIcon::ResizeWest
        )
    };
    let mut first = None;
    let mut x = xs.start;
    while x < xs.end && first.is_none() {
        harness.hover_at(eframe::egui::pos2(x, 500.0));
        harness.step();
        if resize(harness) {
            first = Some(x);
        }
        x += 1.0;
    }
    let first = first.expect("no divider to grab");
    let edge = eframe::egui::pos2(first + 1.0, y);
    harness.hover_at(edge);
    harness.run();
    harness.drag_at(edge);
    harness.run();
    for step in 1..=10 {
        harness.hover_at(edge + eframe::egui::vec2(by * step as f32 / 10.0, 0.0));
        harness.run();
    }
    harness.drop_at(edge + eframe::egui::vec2(by, 0.0));
    harness.run();
}

/// The mailbox sidebar's edge moves too: it starts at `[sidebar]
/// width` and a drag widens it.
#[test]
fn the_sidebar_edge_drags() {
    let (_dir, mut gui) = fixture(&["one"]);
    gui.sidebar_visible = true;
    gui.sidebar = vec![("/mail/inbox".into(), 2), ("/mail/lists".into(), 0)];
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1200.0, 600.0));
    harness.run();
    use egui_kittest::kittest::Queryable as _;
    let before = harness.get_by_label("inbox, 2 new").rect();
    drag_divider(&mut harness, 50.0..600.0, before.center().y, 120.0);
    let after = harness.get_by_label("inbox, 2 new").rect();
    assert!(
        after.width() > before.width() + 80.0,
        "the sidebar grew: {before:?} to {after:?}"
    );
}

/// The split layout keeps the index beside an open message: its rows
/// are still there, and a click on another one shows that message.
#[test]
fn the_split_layout_shows_the_index_beside_the_message() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let name_of = |gui: &Gui, vi: usize| {
        let env = &gui.session.msgs[gui.session.visible[vi]].env;
        format!(
            "{}: {}, {}",
            env.from,
            env.subject,
            rmut_core::message::relative_date(env.date, now)
        )
    };
    let other = name_of(&gui, 2);
    let subject = gui.session.msgs[gui.session.visible[2]].env.subject.clone();
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1000.0, 500.0));
    harness.run();
    assert!(matches!(harness.state().mode, Mode::Pager(_)));
    harness.get_by_label(&other).click();
    harness.run();
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!("still reading");
    };
    assert!(
        pager.view.body.contains(&format!("body of {subject}")),
        "{}",
        pager.view.body
    );
}

/// A message dropped on a mailbox in the sidebar is saved there, as
/// `s` and its name would.
#[test]
fn a_message_dropped_on_a_mailbox_is_saved_there() {
    let (dir, mut gui) = fixture(&["one", "two"]);
    let other = dir.path().join("other");
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(other.join(sub)).unwrap();
    }
    let subject = gui.session.msgs[gui.session.visible[1]].env.subject.clone();
    gui.drop_on_mailbox(1, &other.display().to_string());
    let saved: Vec<String> = fs::read_dir(other.join("cur"))
        .unwrap()
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(saved.len(), 1, "{:?}", gui.notice());
    assert!(saved[0].contains(&format!("Subject: {subject}")));
}

/// Over a message the palette runs the pager's own actions (full
/// headers, which the index has no function for), and everywhere the
/// window's own (its preferences); on the compose menu it opens too,
/// with the window's entries.
#[test]
fn the_command_palette_runs_pager_and_window_entries() {
    let (_dir, mut gui) = fixture(&["one"]);
    let ctrl_shift_p = || KeyEvent::new(KeyCode::Char('P'), KeyModifiers::CONTROL);
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter opens the message");
    };
    assert!(!pager.full_headers);
    gui.handle_keys(vec![ctrl_shift_p()]);
    press(&mut gui, "headers");
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("still reading");
    };
    assert!(pager.full_headers, "the pager's headers action ran");
    gui.handle_keys(vec![ctrl_shift_p()]);
    press(&mut gui, "preferences");
    key(&mut gui, KeyCode::Enter);
    assert!(gui.prefs.is_some(), "the window's preferences opened");
}

/// The command palette: Ctrl+Shift+P opens it, letters narrow it,
/// Enter runs the function under the cursor as its key would, and
/// Esc closes it without running anything.
#[test]
fn the_command_palette_finds_and_runs_a_function() {
    let (_dir, mut gui) = fixture(&["one"]);
    let ctrl_shift_p = || KeyEvent::new(KeyCode::Char('P'), KeyModifiers::CONTROL);
    gui.handle_keys(vec![ctrl_shift_p()]);
    assert!(gui.palette.is_some());
    press(&mut gui, "q");
    key(&mut gui, KeyCode::Esc);
    assert!(gui.palette.is_none());
    assert!(!gui.quit, "q was typed into the palette, not run");
    gui.handle_keys(vec![ctrl_shift_p()]);
    press(&mut gui, "group-reply");
    key(&mut gui, KeyCode::Enter);
    assert!(gui.palette.is_none());
    assert!(
        matches!(
            &gui.prompt,
            Some(crate::app::Prompt::Line { .. }) | Some(crate::app::Prompt::Key { .. })
        ),
        "group-reply asked its first question: {:?}",
        gui.notice()
    );
}

/// The compose form: a header row opens the prompt its key would,
/// and Send is a button that sends `y`.
#[test]
fn the_compose_form_rows_open_their_prompts() {
    use egui_kittest::kittest::Queryable as _;
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let gui = compose_menu(dir.path());
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 600.0));
    harness.run();
    harness.get_by_label("Subject: hello").click();
    harness.run();
    match &harness.state().prompt {
        Some(crate::app::Prompt::Line { label, .. }) => {
            assert!(label.starts_with("Subject"), "{label}")
        }
        _ => panic!("the subject prompt opened"),
    }
    assert!(
        harness.query_by_label("Send  y").is_some(),
        "the send button"
    );
}

/// Preferences has a Keys section: the bindings in force, index and
/// pager, narrowed by what is typed, and the window's own shortcuts.
#[test]
fn preferences_list_the_keys_in_force() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    let mut prefs = crate::app::Prefs::from_config(&gui.session.config);
    prefs.section = 3;
    prefs.keys_filter = "headers".into();
    gui.prefs = Some(prefs);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1000.0, 800.0));
    harness.run();
    assert!(
        harness.query_by_label("toggle full headers").is_some(),
        "the pager's binding"
    );
    assert!(
        harness.query_by_label("reply to sender").is_none(),
        "narrowed to what was typed"
    );
    harness.state_mut().prefs.as_mut().unwrap().keys_filter = "zoom".into();
    harness.run();
    assert!(
        harness
            .query_by_label("make everything in the window larger")
            .is_some(),
        "the window's own shortcuts"
    );
}

/// Preferences take effect as they are changed, with no Apply: the
/// window wears a new text size the frame after. Closing (Esc here)
/// keeps them in gui.toml; opening and closing without a change
/// writes nothing.
#[test]
fn preferences_take_effect_at_once_and_closing_keeps_them() {
    let (dir, mut gui) = fixture(&["one"]);
    let file = dir.path().join("gui.toml");
    gui.prefs_file = Some(file.clone());
    let esc = |harness: &mut egui_kittest::Harness<'_, Gui>| {
        harness
            .state_mut()
            .handle_keys(vec![KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)]);
        harness.run();
    };
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1000.0, 700.0));
    // Opened and closed untouched: nothing written.
    let prefs = crate::app::Prefs::from_config(&harness.state().session.config);
    harness.state_mut().prefs = Some(prefs);
    harness.run();
    esc(&mut harness);
    assert!(harness.state().prefs.is_none(), "Esc closes");
    assert!(!file.exists(), "nothing changed, nothing saved");
    // A change takes effect without a button.
    let prefs = crate::app::Prefs::from_config(&harness.state().session.config);
    harness.state_mut().prefs = Some(prefs);
    harness.run();
    harness.state_mut().prefs.as_mut().unwrap().size = 21.0;
    harness.run();
    assert_eq!(harness.state().session.config.gui.size, Some(21.0));
    assert!(!file.exists(), "saved when the dialog closes");
    esc(&mut harness);
    assert!(harness.state().prefs.is_none());
    let saved = fs::read_to_string(&file).expect("closing saved the change");
    assert!(saved.contains("size = 21"), "{saved}");
}

/// The window as the binary runs it: a size remembered from a bigger
/// screen is fitted to the monitor it opens on.
#[test]
fn a_remembered_size_too_big_for_the_monitor_is_fitted() {
    use eframe::egui::{Vec2, ViewportCommand, ViewportId};
    let (_dir, gui) = fixture(&["one"]);
    let saved = crate::geometry::Geometry {
        size: Vec2::new(2400.0, 1400.0),
        maximized: false,
    };
    let window = crate::Window::new(crate::Boot::Ready(Box::new(gui)), Some(saved));
    let mut harness = egui_kittest::Harness::builder()
        .with_size(Vec2::new(2400.0, 1400.0))
        .build_eframe(|_cc| window);
    let viewport = harness
        .input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default();
    // As under Wayland: the monitor is known, the window's place (and
    // so egui's inner_rect) never is; the size is the frame's.
    viewport.monitor_size = Some(Vec2::new(1920.0, 1080.0));
    viewport.inner_rect = None;
    harness.step();
    let commands = &harness.output().viewport_output[&ViewportId::ROOT].commands;
    assert!(
        commands.iter().any(|c| matches!(c,
            ViewportCommand::InnerSize(s) if s.x <= 1920.0 && s.y <= 1080.0)),
        "{commands:?}"
    );
}

/// Preferences sizes the window: the size typed (or a preset) is asked
/// of the window at once, as everything there takes effect.
#[test]
fn preferences_size_the_window() {
    use eframe::egui::{Vec2, ViewportCommand, ViewportId};
    let (_dir, mut gui) = fixture(&["one"]);
    gui.prefs = Some(crate::app::Prefs::from_config(&gui.session.config));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(Vec2::new(1000.0, 700.0));
    harness.run();
    let shown = harness.state().prefs.as_ref().and_then(|p| p.window_size);
    assert!(shown.is_some(), "the dialog shows the window's size");
    // What the sliders hold, let go of.
    harness.state_mut().prefs.as_mut().unwrap().window_size_edit = Some(Vec2::new(1100.0, 720.0));
    harness.step();
    let commands = &harness.output().viewport_output[&ViewportId::ROOT].commands;
    assert!(
        commands
            .iter()
            .any(|c| *c == ViewportCommand::InnerSize(Vec2::new(1100.0, 720.0))),
        "{commands:?}"
    );
}

/// The size sliders stop at the screen: a size past it (typed, or
/// from a bigger screen) comes back within the room the fit allows,
/// and that is what the window is asked for. They are sliders, named
/// for what they size.
#[test]
fn preferences_size_the_window_within_the_screen() {
    use eframe::egui::{Vec2, ViewportId};
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    gui.prefs = Some(crate::app::Prefs::from_config(&gui.session.config));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(Vec2::new(1000.0, 700.0));
    harness
        .input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .monitor_size = Some(Vec2::new(1600.0, 900.0));
    harness.run();
    for what in ["wide", "high"] {
        assert!(
            harness
                .query_by_role_and_label(eframe::egui::accesskit::Role::Slider, what)
                .is_some(),
            "a slider for how {what}"
        );
    }
    harness.state_mut().prefs.as_mut().unwrap().window_size_edit = Some(Vec2::new(3000.0, 3000.0));
    harness.step();
    harness.step();
    let asked = harness.state().prefs.as_ref().unwrap().window_size;
    assert_eq!(
        asked,
        Some(Vec2::new(1520.0, 855.0)),
        "the room: 95% of 1600x900"
    );
}

/// Preferences' Maximize maximizes the window, a real one, which the
/// window then remembers as maximized.
#[test]
fn preferences_maximize_the_window() {
    use eframe::egui::{ViewportCommand, ViewportId};
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    gui.prefs = Some(crate::app::Prefs::from_config(&gui.session.config));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1000.0, 700.0));
    harness.run();
    harness.get_by_label("Maximize").click();
    harness.step();
    let commands = &harness.output().viewport_output[&ViewportId::ROOT].commands;
    assert!(
        commands.contains(&ViewportCommand::Maximized(true)),
        "{commands:?}"
    );
}

/// Applying Preferences without touching the colors leaves them
/// unset, so the modern look keeps its palette; colors chosen in the
/// dialog are written and win.
#[test]
fn preferences_leave_the_palette_alone_unless_asked() {
    let (_dir, mut gui) = fixture(&["one"]);
    let ctx = eframe::egui::Context::default();
    gui.prefs = Some(crate::app::Prefs::from_config(&gui.session.config));
    gui.apply_prefs(&ctx);
    assert_eq!(gui.session.config.gui.background, None);
    assert_eq!(gui.session.config.gui.foreground, None);
    let mut prefs = crate::app::Prefs::from_config(&gui.session.config);
    prefs.custom_colors = true;
    prefs.background = eframe::egui::Color32::from_rgb(0x20, 0x20, 0x30);
    gui.prefs = Some(prefs);
    gui.apply_prefs(&ctx);
    assert_eq!(
        gui.session.config.gui.background.as_deref(),
        Some("#202030")
    );
}

#[test]
fn minus_r_never_writes() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), true);
    assert!(gui.session.read_only && gui.session.read_only_session);
    press(&mut gui, "d");
    let notice = gui.notice().expect("d complains");
    assert!(notice.text().contains("read-only"), "{}", notice.text());
}

#[test]
fn the_window_writes_now() {
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    gui.session.sel = 0;
    press(&mut gui, "d");
    assert!(
        gui.session.msgs[gui.session.visible[0]]
            .env
            .file
            .flags
            .deleted
    );
    assert_eq!(gui.session.sel, 1, "delete advanced");
    press(&mut gui, "z");
    assert!(
        !gui.session.msgs[gui.session.visible[0]]
            .env
            .file
            .flags
            .deleted,
        "undo took the mark back"
    );
    assert_eq!(gui.session.sel, 0, "undo restored the selection too");
    // The pager's own marks work too.
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "F");
    let i = gui.session.visible[gui.session.sel];
    assert!(
        gui.session.msgs[i].env.file.flags.flagged,
        "F in the pager flags"
    );
    press(&mut gui, "d");
    assert!(gui.session.msgs[i].env.file.flags.deleted);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("delete in the pager opened the next message");
    };
    assert!(
        pager.view.body.contains("body of two"),
        "{}",
        pager.view.body
    );
}

#[test]
fn limit_asks_and_narrows() {
    let (_dir, mut gui) = fixture(&["alpha", "beta", "gamma"]);
    press(&mut gui, "l~s beta");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(gui.session.visible.len(), 1, "the limit narrowed");
    // l prefills the standing limit, the way mutt does; Ctrl+U
    // clears the line and an empty answer clears the limit.
    press(&mut gui, "l");
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    key(&mut gui, KeyCode::Enter);
    assert_eq!(gui.session.visible.len(), 3, "an empty limit clears");
}

#[test]
fn help_and_folders_are_screens_of_their_own() {
    let (_dir, mut gui) = fixture(&["one"]);
    press(&mut gui, "?");
    assert!(matches!(gui.mode, Mode::Help { .. }));
    press(&mut gui, "q");
    press(&mut gui, "y");
    assert!(matches!(gui.mode, Mode::Folders(_)));
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Index));
}

#[test]
fn a_frame_lays_out_without_a_display() {
    let (_dir, gui) = fixture(&["one", "two"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    // The pager lays out too.
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)]);
    harness.run();
    assert!(matches!(harness.state().mode, Mode::Pager(_)));
}

/// R160: every screen that only had tests driving its keys gets a
/// frame of its own, in both looks, so a change to the painting (the
/// planned split of `paint.rs` first) cannot break one unseen: each
/// lays out, stays the screen it was, and shows what it is about.
#[test]
fn every_screen_lays_out_in_both_looks() {
    use egui_kittest::kittest::Queryable as _;
    type Reach = fn(&Path) -> Gui;
    type Is = fn(&Mode) -> bool;
    let screens: [(&str, Reach, Is, &str); 6] = [
        (
            "help",
            |dir| {
                let mut gui = gui_in(dir, "");
                press(&mut gui, "?");
                gui
            },
            |m| matches!(m, Mode::Help { .. }),
            "Help",
        ),
        (
            "image",
            |dir| {
                picture_message(dir);
                let mut gui = gui_in(dir, "");
                key(&mut gui, KeyCode::Enter);
                press(&mut gui, "v");
                let Mode::Attach { parts, sel, .. } = &mut gui.mode else {
                    panic!("v lists the parts");
                };
                *sel = parts
                    .iter()
                    .position(|p| p.mimetype == "image/png")
                    .expect("the png is listed");
                key(&mut gui, KeyCode::Enter);
                gui
            },
            |m| matches!(m, Mode::Image { .. }),
            // The picture has no name to find; the screen's key hint does.
            "Back",
        ),
        (
            "recall list",
            |dir| {
                let drafts = dir.join("Drafts");
                for sub in ["cur", "new", "tmp"] {
                    fs::create_dir_all(drafts.join(sub)).unwrap();
                }
                for i in 0..2 {
                    fs::write(
                        drafts.join(format!("cur/{i}.x:2,D")),
                        format!("To: jane@example.com\nSubject: draft {i}\n\nbody\n"),
                    )
                    .unwrap();
                }
                let mut gui = gui_in(dir, "");
                gui.open_postponed();
                // One marked, so its deleted look is drawn too.
                press(&mut gui, "d");
                gui
            },
            |m| matches!(m, Mode::Postponed { .. }),
            "draft 1",
        ),
        (
            "query menu",
            |dir| {
                let mut gui = gui_in(dir, "");
                let now = rmut_core::addresses::now();
                let mut history = rmut_core::addresses::History::default();
                history.record("Sam", "sam@example.com", now);
                history
                    .save(&gui.session.config.address_history_path().unwrap(), now)
                    .unwrap();
                gui.mode = Mode::Query {
                    book: rmut_front::book::Book::open(&gui.session, "sam").unwrap(),
                };
                gui
            },
            |m| matches!(m, Mode::Query { .. }),
            "sam@example.com",
        ),
        (
            "built-in editor",
            |dir| {
                let mut gui = gui_in(dir, "[gui]\neditor = \"builtin\"\n");
                press(&mut gui, "m");
                press(&mut gui, "jane@example.com");
                key(&mut gui, KeyCode::Enter);
                press(&mut gui, "hello");
                key(&mut gui, KeyCode::Enter);
                gui
            },
            |m| matches!(m, Mode::Edit { .. }),
            // The text box has no label to find; its way out does.
            "Abandon",
        ),
        (
            "file browser",
            |dir| {
                let pick = dir.join("pick");
                fs::create_dir(&pick).unwrap();
                for name in ["notes.txt", "report.pdf"] {
                    fs::write(pick.join(name), name).unwrap();
                }
                let mut gui = compose_menu(dir);
                // Tab grows "pi" to the directory; a second Tab on the
                // unchanged line browses it.
                press(&mut gui, "a");
                press(&mut gui, &format!("{}/pi", dir.display()));
                key(&mut gui, KeyCode::Tab);
                key(&mut gui, KeyCode::Tab);
                gui
            },
            |m| matches!(m, Mode::Files { .. }),
            "notes.txt",
        ),
    ];
    for (name, reach, is, shows) in screens {
        for look in ["modern", "classic"] {
            let dir = tempfile::tempdir().unwrap();
            for sub in ["cur", "new", "tmp"] {
                fs::create_dir_all(dir.path().join(sub)).unwrap();
            }
            let mut gui = reach(dir.path());
            gui.session.config.gui.look = Some(look.into());
            assert!(is(&gui.mode), "{name}: the keys reach it");
            // As main.rs does, before the first frame: the image
            // viewer decodes through egui_extras' loaders.
            let mut harness = egui_kittest::Harness::new_ui_state(
                |ui, gui: &mut Gui| {
                    egui_extras::install_image_loaders(ui.ctx());
                    gui.frame(ui);
                },
                gui,
            );
            harness.set_size(eframe::egui::Vec2::new(900.0, 600.0));
            harness.run_steps(3);
            assert!(
                is(&harness.state().mode),
                "{name}, {look}: still the same screen after a frame"
            );
            assert!(
                harness.query_all_by_label_contains(shows).next().is_some(),
                "{name}, {look}: shows {shows:?}"
            );
        }
    }
}

/// A 1x1 PNG, base64 as a message carries it.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// A message whose second part is `PNG`, as pic.png.
fn picture_message(dir: &Path) {
    let text = format!(
        "From: jane@example.com\nTo: sam@example.com\nSubject: picture\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <i1@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nsee the picture\n\
         --b\nContent-Type: image/png; name=\"pic.png\"\n\
         Content-Disposition: attachment; filename=\"pic.png\"\n\
         Content-Transfer-Encoding: base64\n\n{PNG}\n--b--\n"
    );
    fs::write(dir.join("cur").join("0001.x:2,S"), text).unwrap();
}

/// R160: an image part reaches the screen. Its bytes were kept under
/// `bytes://<message>#<index>`, which egui_extras reads as an
/// animated image's frame and looks up without the `#<index>`: the
/// lookup failed, and the image view and the pager's inline images
/// drew egui's error mark instead of the picture.
#[test]
fn an_image_part_loads_through_eguis_loaders() {
    use eframe::egui;
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    picture_message(dir.path());
    let mut gui = gui_in(dir.path(), "");
    key(&mut gui, KeyCode::Enter);
    let (uri, bytes) = gui.pager_image(0).expect("the png leaf decodes");
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    // egui_extras decodes on a thread of its own: frames until the
    // texture is ready or refused, never a fixed count.
    let mut loaded = None;
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(10) {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let image =
                egui::Image::from_bytes(uri.clone(), egui::load::Bytes::Shared(bytes.clone()));
            loaded = Some(
                image
                    .load_for_size(ui.ctx(), egui::Vec2::splat(64.0))
                    .map(|poll| matches!(poll, egui::load::TexturePoll::Ready { .. })),
            );
        });
        output.textures_delta.clear();
        if !matches!(loaded, Some(Ok(false))) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(matches!(loaded, Some(Ok(true))), "{uri}: {loaded:?}");
}

/// A window over the maildir at `dir`, with `config` read as TOML.
fn gui_in(dir: &Path, config: &str) -> Gui {
    let config: Config = toml::from_str(config).unwrap();
    let (session, _) = open_here(dir, config).unwrap();
    Gui::new(session, Vec::new(), false)
}

#[test]
fn gui_config_parses_size_and_font() {
    let config: Config =
        toml::from_str("[gui]\nsize = 18.0\nfont = \"~/fonts/mono.ttf\"\n").unwrap();
    assert_eq!(config.gui.size, Some(18.0));
    assert_eq!(config.gui.font.as_deref(), Some("~/fonts/mono.ttf"));
    let bare: Config = toml::from_str("").unwrap();
    assert_eq!(
        bare.gui.size, None,
        "unset stays unset; the window defaults to 14"
    );
}

#[test]
fn attachments_list_view_and_save() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: parts\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <p1@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nhello body\n\
         --b\nContent-Type: application/octet-stream; name=\"blob.bin\"\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\n\
         Content-Transfer-Encoding: base64\n\nAAEC\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, warnings) = open_here(dir.path(), Config::default()).unwrap();
    assert_eq!(warnings, Vec::<String>::new());
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "v");
    let Mode::Attach { parts, .. } = &gui.mode else {
        panic!("v opens the attachment menu");
    };
    assert_eq!(parts.len(), 2, "two leaves listed");
    // Enter views the text part in a part pager; q returns to the menu.
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter views the part")
    };
    assert!(pager.back.is_some(), "a part pager knows its way back");
    assert!(pager.view.body.contains("hello body"));
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Attach { .. }));
    // s saves the selected (binary) part under its own name.
    press(&mut gui, "j");
    press(&mut gui, "s");
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    let target = dir.path().join("blob.out");
    press(&mut gui, target.to_str().unwrap());
    key(&mut gui, KeyCode::Enter);
    assert_eq!(
        fs::read(&target).unwrap(),
        [0u8, 1, 2],
        "decoded base64 bytes"
    );
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Index));
}

#[test]
fn pager_scrollbar_jumps_the_view() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let mut text = String::from(
        "From: jane@example.com\nTo: sam@example.com\nSubject: long\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <l1@example.com>\n\n",
    );
    for i in 0..200 {
        let _ = writeln!(text, "line {i}");
    }
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(400.0, 300.0));
    harness.run();
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!("still paging");
    };
    assert_eq!(pager.scroll, 0);
    // A click two thirds down the right-edge scrollbar jumps there.
    let pos = eframe::egui::pos2(397.0, 200.0);
    harness.event(eframe::egui::Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.run();
    harness.event(eframe::egui::Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.run();
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!("still paging");
    };
    assert!(pager.scroll > 50, "the view jumped: {}", pager.scroll);
}

#[test]
fn pager_decodes_image_parts_for_inlining() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: picture\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <i1@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nsee the picture\n\
         --b\nContent-Type: image/png; name=\"pic.png\"\n\
         Content-Disposition: attachment; filename=\"pic.png\"\n\
         Content-Transfer-Encoding: base64\n\nAAEC\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter opens the pager");
    };
    assert!(
        pager.view.body.contains("[-- Type: image/png"),
        "{}",
        pager.view.body
    );
    // The first image marker maps to the decoded png leaf; there is
    // no second image.
    let (uri, bytes) = gui.pager_image(0).expect("the png leaf decodes");
    assert!(uri.ends_with("#part1"), "{uri}");
    assert_eq!(&bytes[..], &[0u8, 1, 2], "decoded base64 bytes");
    assert!(gui.pager_image(1).is_none());
    // The frame lays out with the image row on screen, and the
    // config key can turn the drawing off.
    let off: Config = toml::from_str("[gui]\ninline_images = false\n").unwrap();
    assert_eq!(off.gui.inline_images, Some(false));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    assert!(
        harness.state().pager_drew_images,
        "the marker drew its image"
    );
}

/// The formats mail carries pictures in decode, not PNG alone: the
/// window's image loader is the `image` crate's, and it decodes only
/// the formats whose features the build turned on.
#[test]
fn inline_images_decode_jpeg_gif_and_webp() {
    for (name, bytes) in [
        ("png", &include_bytes!("../testdata/red.png")[..]),
        ("jpeg", &include_bytes!("../testdata/red.jpg")[..]),
        ("gif", &include_bytes!("../testdata/red.gif")[..]),
        ("webp", &include_bytes!("../testdata/red.webp")[..]),
    ] {
        let image = egui_extras::image::load_image_bytes(bytes)
            .unwrap_or_else(|e| panic!("{name} does not decode: {e}"));
        assert_eq!(image.resolution(), [2, 2], "{name}");
    }
}

#[test]
fn attach_menu_views_through_mailcap_and_as_text() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    // "aGVsbG8gbWFpbGNhcA==" is base64 for "hello mailcap".
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: parts\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <p2@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nhello body\n\
         --b\nContent-Type: application/octet-stream; name=\"blob.bin\"\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\n\
         Content-Transfer-Encoding: base64\n\naGVsbG8gbWFpbGNhcA==\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let mailcap = dir.path().join("mailcap");
    fs::write(
        &mailcap,
        "application/octet-stream; cat %s; copiousoutput\n",
    )
    .unwrap();
    let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
    session.set_mailcaps(vec![mailcap.clone()]);
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "vj");
    // T: the bytes as text, whatever the type claims.
    press(&mut gui, "T");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("T views the part as text");
    };
    assert!(
        pager.view.body.contains("hello mailcap"),
        "{}",
        pager.view.body
    );
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Attach { .. }), "back to the menu");
    // m: the mailcap viewer; copiousoutput lands in a part pager.
    press(&mut gui, "m");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("m views through mailcap");
    };
    assert!(
        pager.view.body.contains("hello mailcap"),
        "{}",
        pager.view.body
    );
    press(&mut gui, "q");
    // Enter on a type that is not text and has no [filters] entry
    // also goes through mailcap (mutt's view-attach).
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter falls through to mailcap");
    };
    assert!(
        pager.view.body.contains("hello mailcap"),
        "{}",
        pager.view.body
    );
    press(&mut gui, "q");
    // nametemplate shapes the temp file's name (a browser handed an
    // extensionless file shows source): the viewer echoing the path
    // it was given proves the .data suffix arrived.
    fs::write(
        &mailcap,
        "application/octet-stream; printf 'AT %s' %s; copiousoutput; nametemplate=%s.data\n",
    )
    .unwrap();
    press(&mut gui, "m");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("m views through mailcap");
    };
    assert!(
        pager.view.body.contains("blob.bin.data"),
        "{}",
        pager.view.body
    );
    press(&mut gui, "q");
    // With no matching entry, mutt says so and shows text.
    fs::write(&mailcap, "video/mp4; mpv %s\n").unwrap();
    key(&mut gui, KeyCode::Enter);
    let notice = gui.notice().expect("the fallback is said");
    assert!(
        notice.text().contains("viewing as text"),
        "{}",
        notice.text()
    );
    let Mode::Pager(pager) = &gui.mode else {
        panic!("the bytes still show as text");
    };
    assert!(
        pager.view.body.contains("hello mailcap"),
        "{}",
        pager.view.body
    );
    press(&mut gui, "qq");
    assert!(matches!(gui.mode, Mode::Index));
}

#[test]
fn pager_search_finds_and_toggles() {
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "/body");
    key(&mut gui, KeyCode::Enter);
    assert!(gui.pager_search.is_some(), "the search compiled");
    // The only hit is the body line; the next step wraps and says so.
    press(&mut gui, "n");
    let notice = gui.notice().expect("n wraps with a note");
    assert!(notice.text().contains("wrapped"), "{}", notice.text());
    press(&mut gui, "\\");
    assert!(gui.pager_search_off, "backslash hides the highlighting");
    // A missing pattern says so.
    press(&mut gui, "/");
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    key(&mut gui, KeyCode::Enter);
    // The old pattern survives an empty answer, like mutt's prefill.
    assert!(gui.pager_search.is_some());
}

#[test]
fn tab_at_an_empty_mailbox_prompt_opens_the_browser() {
    let (_dir, mut gui) = fixture(&["one"]);
    press(&mut gui, "c");
    assert!(matches!(gui.prompt, Some(crate::app::Prompt::Line { .. })));
    key(&mut gui, KeyCode::Tab);
    assert!(gui.prompt.is_none(), "the prompt made way");
    assert!(
        matches!(gui.mode, Mode::Folders(_)),
        "Tab with nothing typed opens the folder browser"
    );
}

#[test]
fn compose_asks_before_any_editor() {
    let (_dir, mut gui) = fixture(&["one"]);
    press(&mut gui, "m");
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("m asks for the recipients");
    };
    assert!(label.contains("To"), "{label}");
    key(&mut gui, KeyCode::Esc);
    assert!(gui.prompt.is_none(), "Esc calls the compose off");
    assert!(gui.session.draft().is_none(), "no draft was staged");
    // Recalling with nothing postponed says so instead of spawning.
    gui.handle_keys(vec![]);
    press(&mut gui, "m");
    key(&mut gui, KeyCode::Esc);
}

#[test]
fn the_window_wears_its_own_palette() {
    let config: Config = toml::from_str(
        "[colors]\ndeleted = \"blue\"\n[gui]\nbackground = \"#202030\"\n[gui.colors]\ndeleted = \"#ff8000\"\n",
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let (session, _) = open_here(dir.path(), config).unwrap();
    let gui = Gui::new(session, Vec::new(), false);
    use rmut_front::style::Color;
    assert_eq!(
        gui.theme.deleted,
        Color::Rgb(255, 128, 0),
        "[gui.colors] wins in the window"
    );
    assert_eq!(
        gui.session.config.colors.get("deleted").map(String::as_str),
        Some("blue"),
        "the shared [colors] stays as written for the terminal"
    );
}

#[test]
fn the_about_overlay_opens_and_esc_closes() {
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.session.sel = 0;
    gui.about = true;
    press(&mut gui, "j");
    assert_eq!(gui.session.sel, 0, "keys stay out while it is up");
    key(&mut gui, KeyCode::Esc);
    assert!(!gui.about, "Esc closes the overlay");
    press(&mut gui, "j");
    assert_eq!(gui.session.sel, 1, "and the keys are back");
}

#[test]
fn prefs_apply_to_the_live_config() {
    let (_dir, mut gui) = fixture(&["one"]);
    let mut prefs = crate::app::Prefs::from_config(&gui.session.config);
    assert_eq!(prefs.size, 14.0, "the dialog opens on the defaults");
    prefs.size = 18.0;
    prefs.terminal = "foot".into();
    // Colors are written once the dialog's own colors are on.
    prefs.custom_colors = true;
    prefs.background = eframe::egui::Color32::from_rgb(0x20, 0x20, 0x30);
    gui.prefs = Some(prefs);
    gui.apply_prefs(&eframe::egui::Context::default());
    let cfg = &gui.session.config.gui;
    assert_eq!(cfg.size, Some(18.0));
    assert_eq!(cfg.terminal.as_deref(), Some("foot"));
    assert_eq!(cfg.background.as_deref(), Some("#202030"));
    // Esc closes the dialog and keys stay out while it is up.
    let sel = gui.session.sel;
    press(&mut gui, "j");
    assert_eq!(gui.session.sel, sel, "keys wait under the dialog");
    key(&mut gui, KeyCode::Esc);
    // The frame closes it (saving wants the frame's context).
    gui.prefs_frame(&eframe::egui::Context::default(), false);
    assert!(gui.prefs.is_none());
}

#[test]
fn proportional_parses_and_rides_the_overlay() {
    let config: Config = toml::from_str("[gui]\nproportional = true\n").unwrap();
    assert_eq!(config.gui.proportional, Some(true));
    let bare: Config = toml::from_str("").unwrap();
    assert_eq!(bare.gui.proportional, None, "unset means monospace");
}

#[test]
fn each_terminal_gets_its_own_calling_convention() {
    use crate::app::terminal_invocation;
    assert_eq!(terminal_invocation("gnome-terminal"), ["--wait", "--"]);
    assert_eq!(
        terminal_invocation("/usr/bin/gnome-terminal"),
        ["--wait", "--"]
    );
    assert_eq!(terminal_invocation("kitty"), [] as [&str; 0]);
    assert_eq!(terminal_invocation("terminator"), ["-x"]);
    assert_eq!(
        terminal_invocation("xfce4-terminal"),
        ["--disable-server", "-x"]
    );
    assert_eq!(terminal_invocation("foot"), ["-e"]);
    assert_eq!(terminal_invocation("x-terminal-emulator"), ["-e"]);
}

/// $EDITOR in the terminal: the window waits while it runs (keys say
/// so rather than act), and its exit carries the compose flow on to
/// the compose menu, the draft as the editor left it.
#[test]
fn an_external_editor_hands_the_draft_back_when_it_closes() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    // A terminal emulator that runs its command in place, and an
    // editor that types a line.
    let script = |name: &str, body: &str| {
        let path = dir.path().join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let term = script(
        "term.sh",
        "#!/bin/sh\n[ \"$1\" = -e ] && shift\nexec \"$@\"\n",
    );
    let editor = script("ed.sh", "#!/bin/sh\necho 'typed in the editor' >> \"$1\"\n");
    let config: Config = toml::from_str(&format!(
        "[mail]\neditor = \"{}\"\n[gui]\nterminal = \"{}\"\n",
        editor.display(),
        term.display()
    ))
    .unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "m");
    press(&mut gui, "jane@example.com");
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "hello");
    key(&mut gui, KeyCode::Enter);
    assert!(gui.editor.is_some(), "the editor runs in the terminal");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while harness.state().editor.is_some() {
        assert!(
            std::time::Instant::now() < deadline,
            "the editor never closed"
        );
        harness.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let gui = harness.state();
    assert!(
        matches!(gui.mode, Mode::Compose { .. }),
        "on to the compose menu"
    );
    let draft = gui.session.draft().expect("the draft is back");
    let text = fs::read_to_string(&draft.path).unwrap();
    assert!(text.contains("typed in the editor"), "{text}");
}

/// `rmut-egui mailto:...`, as the desktop runs its mail handler: the
/// window opens the mailbox and starts the draft the URL describes.
#[test]
fn a_mailto_url_at_startup_opens_its_draft() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let config: Config = toml::from_str("[gui]\neditor = \"builtin\"\n").unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let plan = crate::Plan {
        mailto: rmut_core::mailto::parse("mailto:sam@example.com?subject=lunch").map(Box::new),
        ..Default::default()
    };
    let gui = crate::boot::ready_gui(session, Vec::new(), &plan);
    let Mode::Edit {
        target: crate::app::EditTarget::Draft(compose),
        ..
    } = &gui.mode
    else {
        panic!("the mailto draft opened in the editor");
    };
    // The headers are withheld from the editor (no $edit_headers).
    let head = compose.hidden_head.as_deref().unwrap_or_default();
    assert!(head.contains("To: sam@example.com"), "{head}");
    assert!(head.contains("Subject: lunch"), "{head}");
}

#[test]
fn the_builtin_editor_carries_the_compose_flow() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let config: Config = toml::from_str("[gui]\neditor = \"builtin\"\n").unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "m");
    press(&mut gui, "jane@example.com");
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "hello");
    key(&mut gui, KeyCode::Enter);
    let Mode::Edit { text, .. } = &mut gui.mode else {
        panic!("the staged draft opened in the built-in editor");
    };
    text.push_str("typed in the window\n");
    // Keymap keys stay out of the editor.
    press(&mut gui, "q");
    assert!(
        matches!(gui.mode, Mode::Edit { .. }),
        "q is just a letter here"
    );
    gui.finish_edit(true);
    assert!(
        matches!(gui.mode, Mode::Compose { .. }),
        "Done lands on the compose menu"
    );
    // Enter previews the body; q returns to the compose menu, not
    // the index - the draft stays reachable.
    key(&mut gui, KeyCode::Enter);
    assert!(
        matches!(gui.mode, Mode::Help { .. }),
        "Enter previews the entry"
    );
    press(&mut gui, "q");
    assert!(
        matches!(gui.mode, Mode::Compose { .. }),
        "q resumes the send flow"
    );
    let draft = gui.session.draft().expect("the draft is set");
    let written = fs::read_to_string(&draft.path).unwrap();
    assert!(written.contains("typed in the window"), "{written}");
    // q from the menu asks about postponing; Esc keeps the draft.
    press(&mut gui, "q");
}

#[test]
fn saving_a_part_never_writes_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: parts\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <p5@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nhello body\n\
         --b\nContent-Type: application/octet-stream; name=\"blob.bin\"\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\n\
         Content-Transfer-Encoding: base64\n\naGVsbG8gbWFpbGNhcA==\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    // A dangling link where the part is to go: exists() says no, and a
    // plain write would have created the file it points at.
    let victim = dir.path().join("victim");
    let link = dir.path().join("saved.bin");
    std::os::unix::fs::symlink(&victim, &link).unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "vjs");
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    press(&mut gui, link.to_str().unwrap());
    key(&mut gui, KeyCode::Enter);
    let said = gui
        .notice()
        .map(|n| n.text().to_string())
        .unwrap_or_default();
    assert!(said.contains("exists, not overwriting"), "{said}");
    assert!(!victim.exists(), "the link was written through");
    // A fresh name saves as before.
    let fresh = dir.path().join("fresh.bin");
    press(&mut gui, "s");
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    press(&mut gui, fresh.to_str().unwrap());
    key(&mut gui, KeyCode::Enter);
    assert_eq!(fs::read_to_string(&fresh).unwrap(), "hello mailcap");
}

#[test]
fn closing_the_window_runs_the_way_out() {
    // However the window goes, dropping the app runs the way out: here
    // a viewer still open, whose private copy of the part must go.
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: parts\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <p4@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nhello body\n\
         --b\nContent-Type: application/octet-stream; name=\"blob.bin\"\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\n\
         Content-Transfer-Encoding: base64\n\naGVsbG8gbWFpbGNhcA==\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let given = dir.path().join("given");
    let mailcap = dir.path().join("mailcap");
    fs::write(
        &mailcap,
        format!(
            "application/octet-stream; echo %s > '{}' && sleep 3\n",
            given.display()
        ),
    )
    .unwrap();
    let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
    session.set_mailcaps(vec![mailcap.clone()]);
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "vj");
    press(&mut gui, "m");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !given.exists() || fs::read_to_string(&given).unwrap().is_empty() {
        assert!(
            std::time::Instant::now() < deadline,
            "the viewer never started"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let temp = std::path::PathBuf::from(fs::read_to_string(&given).unwrap().trim());
    assert!(temp.exists());
    assert_eq!(gui.viewers_running(), 1);
    drop(crate::boot::Boot::Ready(Box::new(gui)));
    assert!(!temp.exists(), "{} outlives the window", temp.display());
    assert!(!temp.parent().unwrap().exists(), "its directory too");
}

#[test]
fn attach_menu_runs_a_windowed_viewer_outside_the_terminal() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: parts\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <p3@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nhello body\n\
         --b\nContent-Type: application/octet-stream; name=\"blob.bin\"\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\n\
         Content-Transfer-Encoding: base64\n\naGVsbG8gbWFpbGNhcA==\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    // A viewer that is neither copiousoutput nor needsterminal is a
    // windowed program: it runs bare, with no terminal wrapped
    // around it and no hold on the window's keys - a browser handed
    // a pdf may live as long as the browser does.
    let out = dir.path().join("seen");
    let given = dir.path().join("given");
    let mailcap = dir.path().join("mailcap");
    fs::write(
        &mailcap,
        format!(
            "application/octet-stream; cp %s '{}' && echo %s > '{}'\n",
            out.display(),
            given.display()
        ),
    )
    .unwrap();
    let (mut session, _) = open_here(dir.path(), Config::default()).unwrap();
    session.set_mailcaps(vec![mailcap.clone()]);
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "vj");
    press(&mut gui, "m");
    assert!(
        gui.notice().is_none(),
        "{:?}",
        gui.notice().map(|n| n.text())
    );
    // Nothing opened in the window, and the menu is still the
    // window's: the keys are not held for the viewer.
    assert!(matches!(gui.mode, Mode::Attach { .. }));
    press(&mut gui, "k");
    press(&mut gui, "j");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        gui.poll_viewers();
        if gui.viewers_running() == 0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the viewer never exits"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(&out).unwrap(), "hello mailcap");
    // The part had its own name in a private directory, and both went
    // with the viewer, the way mutt unlinks after the viewer returns.
    let temp = std::path::PathBuf::from(fs::read_to_string(&given).unwrap().trim());
    assert_eq!(temp.file_name().unwrap(), "blob.bin");
    assert!(!temp.exists(), "{} outlives the viewer", temp.display());
    assert!(!temp.parent().unwrap().exists(), "its directory too");
    assert!(
        gui.notice().is_none(),
        "{:?}",
        gui.notice().map(|n| n.text())
    );
    // A viewer that fails is said.
    fs::write(&mailcap, "application/octet-stream; exit 3\n").unwrap();
    press(&mut gui, "m");
    loop {
        gui.poll_viewers();
        if gui.viewers_running() == 0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the viewer never exits"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let notice = gui.notice().expect("the failure is said");
    assert!(notice.text().contains("viewer failed"), "{}", notice.text());
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Index));
}

#[test]
fn compose_menu_views_an_attachment_as_text_and_through_mailcap() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let attachment = dir.path().join("notes.txt");
    fs::write(&attachment, "the attached words\n").unwrap();
    let mailcap = dir.path().join("mailcap");
    fs::write(&mailcap, "text/plain; cat %s; copiousoutput\n").unwrap();
    let config: Config = toml::from_str("[gui]\neditor = \"builtin\"\n").unwrap();
    let (mut session, _) = open_here(dir.path(), config).unwrap();
    session.set_mailcaps(vec![mailcap.clone()]);
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "m");
    press(&mut gui, "jane@example.com");
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "hello");
    key(&mut gui, KeyCode::Enter);
    let Mode::Edit { text, .. } = &mut gui.mode else {
        panic!("the draft opened in the built-in editor");
    };
    // An unmodified draft aborts (mutt's $abort_unmodified).
    text.push_str("body\n");
    gui.finish_edit(true);
    assert!(matches!(gui.mode, Mode::Compose { .. }));
    press(&mut gui, "a");
    press(&mut gui, attachment.to_str().unwrap());
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "j");
    let Mode::Compose { sel } = gui.mode else {
        panic!("still on the compose menu");
    };
    assert_eq!(sel, 1, "j lands on the attachment row");
    // Esc v: the bytes as text, whatever the type.
    gui.handle_keys(vec![KeyEvent::new(KeyCode::Char('v'), KeyModifiers::ALT)]);
    let Mode::Help { lines, .. } = &gui.mode else {
        panic!("Esc v shows the file as text");
    };
    assert!(
        lines.iter().any(|l| l.contains("the attached words")),
        "{lines:?}"
    );
    press(&mut gui, "q");
    // V: the mailcap viewer; copiousoutput lands in the window. The
    // return from the view put the cursor back on the body row.
    press(&mut gui, "jV");
    let Mode::Help { lines, .. } = &gui.mode else {
        panic!("V shows the copiousoutput viewer's text");
    };
    assert!(
        lines.iter().any(|l| l.contains("the attached words")),
        "{lines:?}"
    );
    press(&mut gui, "q");
    press(&mut gui, "q");
    key(&mut gui, KeyCode::Esc);
}

#[test]
fn real_nvim_round_trips_a_file() {
    // The embedding, end to end against the real binary: no display,
    // just RPC. Skipped quietly where nvim is not installed.
    if std::process::Command::new("nvim")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("draft.txt");
    fs::write(&file, "before\n").unwrap();
    // --clean: the user's own config is theirs to break (a plugin
    // that prompts at startup keeps :wq from ever arriving).
    let mut nvim = crate::nvim::Embedded::start_with(&["--clean"], &file, 60, 15, || {}).unwrap();
    nvim.input("ohello from the grid<Esc>:wq<CR>");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !nvim.finished && std::time::Instant::now() < deadline {
        nvim.pump();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(nvim.finished, "nvim exited on :wq");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("hello from the grid"), "{text}");
    assert!(text.starts_with("before"), "{text}");
}

#[test]
fn an_arrival_below_the_fold_scrolls_into_sight() {
    let (dir, mut gui) = fixture(&["m1", "m2", "m3", "m4", "m5"]);
    // A five-row mailbox on a three-row view, showing the tail.
    gui.index_offset = 2;
    gui.follow_tail(3);
    assert_eq!(gui.index_len, 5, "the first call only takes note");
    assert_eq!(gui.index_offset, 2);
    // A sixth message lands (the mtime bump makes the poll look).
    write_message(dir.path(), 5, "m6");
    for sub in ["new", "cur"] {
        let f = fs::File::open(dir.path().join(sub)).unwrap();
        let t = f.metadata().unwrap().modified().unwrap() + std::time::Duration::from_secs(1);
        f.set_modified(t).unwrap();
    }
    gui.session.check_new_mail();
    assert_eq!(gui.session.visible.len(), 6, "the poll saw it");
    gui.follow_tail(3);
    assert_eq!(gui.index_offset, 3, "the tail view followed the growth");
    // A view scrolled up into history stays where the reader left it.
    gui.index_offset = 0;
    write_message(dir.path(), 6, "m7");
    for sub in ["new", "cur"] {
        let f = fs::File::open(dir.path().join(sub)).unwrap();
        let t = f.metadata().unwrap().modified().unwrap() + std::time::Duration::from_secs(2);
        f.set_modified(t).unwrap();
    }
    gui.session.check_new_mail();
    gui.follow_tail(3);
    assert_eq!(
        gui.index_offset, 0,
        "history reading is not yanked to the tail"
    );
}
/// Reported 2026-09-01: with the mini-index above the pager, a
/// subject wider than the window expanded egui's region past the
/// screen edge, and the scrollbar hung on that edge - painted and
/// clickable in the void. It must stay on the visible edge.
#[test]
fn scrollbar_stays_on_screen_beside_wide_rows() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let mut text = String::from(
        "From: jane@example.com\nTo: sam@example.com\nSubject: a very very very very very very very very very very long subject line indeed truly\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <l2@example.com>\n\n",
    );
    for i in 0..200 {
        let _ = writeln!(text, "line {i}");
    }
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    // Pixel positions below are the classic look's rows.
    let config: Config = toml::from_str(
        "[pager]\nindex_lines = 3\n[gui]\nlook = \"classic\"\nlayout = \"classic\"\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    key(&mut gui, KeyCode::Enter);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(300.0, 300.0));
    harness.run();
    let pos = eframe::egui::pos2(297.0, 200.0);
    harness.event(eframe::egui::Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.run();
    harness.event(eframe::egui::Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.run();
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!()
    };
    assert!(pager.scroll > 50, "narrow window scroll: {}", pager.scroll);
}

/// Asked 2026-09-01: the wheel moves the part it is over - the
/// mini-index with the pointer on its rows, the message below it
/// otherwise - never both at once.
#[test]
fn wheel_scrolls_only_the_hovered_region() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    for i in 0..30 {
        write_message(dir.path(), i, &format!("subject {i}"));
    }
    let mut text = String::from(
        "From: jane@example.com\nTo: sam@example.com\nSubject: zz long\n\
         Date: Mon, 20 Mar 2024 10:00:00 +0000\nMessage-ID: <w1@example.com>\n\n",
    );
    for i in 0..200 {
        let _ = writeln!(text, "line {i}");
    }
    fs::write(dir.path().join("cur").join("0100.x:2,S"), text).unwrap();
    // Pixel positions below are the classic look's rows.
    let config: Config = toml::from_str(
        "[pager]\nindex_lines = 3\n[gui]\nlook = \"classic\"\nlayout = \"classic\"\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    // Open the long message, wherever the date sort put it.
    gui.session.sel = (0..gui.session.visible.len())
        .find(|&v| gui.session.msgs[gui.session.visible[v]].env.subject == "zz long")
        .expect("the long message is listed");
    gui.index_offset = 0;
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(400.0, 400.0));
    harness.run();
    let offset_before = harness.state().index_offset;
    let wheel = |harness: &egui_kittest::Harness<'_, Gui>, pos: eframe::egui::Pos2| {
        harness.event(eframe::egui::Event::PointerMoved(pos));
        harness.event(eframe::egui::Event::MouseWheel {
            unit: eframe::egui::MouseWheelUnit::Point,
            delta: eframe::egui::Vec2::new(0.0, -80.0),
            phase: eframe::egui::TouchPhase::Move,
            modifiers: eframe::egui::Modifiers::NONE,
            source: eframe::egui::MouseWheelSource::Wheel,
        });
    };
    // Deep in the body: the message scrolls, the list stays.
    wheel(&harness, eframe::egui::pos2(200.0, 300.0));
    harness.run();
    harness.run_steps(8);
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!()
    };
    assert!(pager.scroll > 0, "the body scrolled: {}", pager.scroll);
    assert_eq!(
        harness.state().index_offset,
        offset_before,
        "the list stayed put"
    );
    // On the mini-index rows: the list scrolls, the message stays.
    let body_scroll = pager.scroll;
    wheel(&harness, eframe::egui::pos2(200.0, 60.0));
    harness.run();
    harness.run_steps(8);
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!()
    };
    assert_eq!(pager.scroll, body_scroll, "the message stayed put");
    assert!(
        harness.state().index_offset > offset_before,
        "the list scrolled: {}",
        harness.state().index_offset
    );
}

/// Asked 2026-09-01: a click on a mini-index row shows that message,
/// the way j/k move the pager - the body below never goes stale.
#[test]
fn click_on_the_mini_index_opens_that_message() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    for (i, subject) in ["one", "two", "three"].iter().enumerate() {
        write_message(dir.path(), i, subject);
    }
    // Pixel positions below are the classic look's rows.
    let config: Config = toml::from_str(
        "[pager]\nindex_lines = 3\n[gui]\nlook = \"classic\"\nlayout = \"classic\"\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(400.0, 400.0));
    harness.run();
    // The third row of the mini-index (the slice starts at ~52 with
    // ~18.3pt rows at the default size).
    let pos = eframe::egui::pos2(200.0, 95.0);
    for pressed in [true, false] {
        harness.event(eframe::egui::Event::PointerButton {
            pos,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: eframe::egui::Modifiers::NONE,
        });
        harness.run();
    }
    assert_eq!(harness.state().session.sel, 2, "the cursor moved");
    let Mode::Pager(pager) = &harness.state().mode else {
        panic!("still paging");
    };
    assert!(
        pager.view.body.contains("body of three"),
        "the clicked message shows: {}",
        pager.view.body
    );
}

/// Asked 2026-09-01: the pointer's tagging. Ctrl+click toggles the
/// tag on the clicked row (the keyboard's t, advance included);
/// Shift+click tags the run from the cursor to the click as one
/// undo step, cursor landing on the click.
#[test]
fn ctrl_and_shift_clicks_tag_rows() {
    let (_dir, mut gui) = fixture(&["one", "two", "three", "four", "five"]);
    // Pixel positions below are the classic look's rows.
    gui.session.config.gui.look = Some("classic".into());
    gui.session.sel = 0;
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(400.0, 400.0));
    harness.run();
    let click = |harness: &mut egui_kittest::Harness<'_, Gui>,
                 y: f32,
                 modifiers: eframe::egui::Modifiers| {
        harness.event(eframe::egui::Event::ModifiersChanged(modifiers));
        for pressed in [true, false] {
            harness.event(eframe::egui::Event::PointerButton {
                pos: eframe::egui::pos2(200.0, y),
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers,
            });
            harness.run();
        }
        harness.event(eframe::egui::Event::ModifiersChanged(
            eframe::egui::Modifiers::NONE,
        ));
        harness.run();
    };
    // Ctrl+click the third row: tagged, cursor advanced past it.
    click(&mut harness, 95.0, eframe::egui::Modifiers::CTRL);
    let tagged = |gui: &Gui, vi: usize| gui.session.msgs[gui.session.visible[vi]].env.tagged;
    assert!(tagged(harness.state(), 2), "ctrl+click tagged the row");
    assert_eq!(harness.state().session.sel, 3, "t advances");
    // Shift+click the first row: the whole run back up gets tagged.
    click(&mut harness, 58.0, eframe::egui::Modifiers::SHIFT);
    for vi in 0..=3 {
        assert!(tagged(harness.state(), vi), "row {vi} in the run");
    }
    assert!(!tagged(harness.state(), 4), "past the run stays clear");
    assert_eq!(
        harness.state().session.sel,
        0,
        "the cursor lands on the click"
    );
    // The sweep is one undo step: z takes it back, leaving only the
    // ctrl+click's tag (it was a step of its own).
    press(harness.state_mut(), "z");
    assert!(tagged(harness.state(), 2), "the earlier tag survives");
    for vi in [0, 1, 3] {
        assert!(!tagged(harness.state(), vi), "row {vi} untagged by undo");
    }
}

/// The real fix for the stderr logs (asked 2026-09-01): the window
/// is up before the mailbox is - the boot frame draws with no
/// session at all, shows the opening progress, and becomes rmut the
/// moment the session lands from its thread.
#[test]
fn the_window_opens_before_the_session() {
    let (tx, rx) = std::sync::mpsc::channel();
    let boot = crate::Boot::Opening {
        spec: "inbox".into(),
        rx,
        last: String::new(),
        plan: crate::Plan {
            read_only: false,
            commands: Vec::new(),
            postponed: false,
            folders: false,
            config_warning: None,
            mailto: None,
        },
        failed: Default::default(),
        gui: Default::default(),
    };
    let mut harness =
        egui_kittest::Harness::new_ui_state(|ui, boot: &mut crate::Boot| boot.frame(ui), boot);
    // The spinner keeps asking for frames, so step rather than run.
    harness.run_steps(2);
    assert!(matches!(harness.state(), crate::Boot::Opening { .. }));
    tx.send(crate::OpenEvent::Progress("connecting".into()))
        .unwrap();
    harness.run_steps(2);
    let crate::Boot::Opening { last, .. } = harness.state() else {
        panic!("still opening");
    };
    assert_eq!(last, "connecting", "progress shows in the window");
    // The session lands; the window becomes rmut.
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let (session, warnings) = open_here(dir.path(), Config::default()).unwrap();
    tx.send(crate::OpenEvent::Done(Box::new(Ok((session, warnings)))))
        .unwrap();
    harness.run_steps(2);
    harness.run();
    let crate::Boot::Ready(gui) = harness.state() else {
        panic!("the session's arrival made the window rmut");
    };
    assert_eq!(gui.session.visible.len(), 1);
}

/// R143: with no mailbox found, the window still opens and says why
/// (from the desktop, stderr is seen by nobody), and the exit code
/// still says failure.
#[test]
fn no_mailbox_found_opens_the_window_on_the_reason() {
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let boot = crate::Boot::start(
        Err(anyhow::anyhow!("no mailbox found (tried ~/Maildir)")),
        Config::default(),
        crate::Plan::default(),
        failed.clone(),
        &eframe::egui::Context::default(),
    );
    let mut harness =
        egui_kittest::Harness::new_ui_state(|ui, boot: &mut crate::Boot| boot.frame(ui), boot);
    harness.run();
    assert!(matches!(harness.state(), crate::Boot::Failed { .. }));
    use egui_kittest::kittest::Queryable as _;
    assert!(
        harness
            .query_by_label("no mailbox found (tried ~/Maildir)")
            .is_some(),
        "the reason is on screen"
    );
    assert!(failed.load(std::sync::atomic::Ordering::Relaxed));
}

/// Asked 2026-09-01: the html renderer is switchable in Preferences.
/// The checkbox lands in the shared [pager] html (and the [gui]
/// overlay for saving), and the display rebuilds at Apply.
#[test]
fn the_preferences_html_switch_reaches_the_display() {
    let (_dir, mut gui) = fixture(&["one"]);
    assert!(gui.session.display.html_to_text, "rendering is the default");
    let mut prefs = crate::app::Prefs::from_config(&gui.session.config);
    assert!(prefs.html_text);
    prefs.html_text = false;
    gui.prefs = Some(prefs);
    gui.apply_prefs(&eframe::egui::Context::default());
    assert!(
        !gui.session.display.html_to_text,
        "Apply reaches the display"
    );
    assert_eq!(gui.session.config.gui.html.as_deref(), Some("raw"));
    if let Some(prefs) = gui.prefs.as_mut() {
        prefs.html_text = true;
    }
    gui.apply_prefs(&eframe::egui::Context::default());
    assert!(gui.session.display.html_to_text, "and back on");
}

/// Enter on a text/html attachment renders it the way the message
/// pager would (auto_view filter first, then the built-in
/// html-to-text); T keeps showing the raw source.
#[test]
fn enter_on_an_html_part_renders_it() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: page\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <h1@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nsee the page\n\
         --b\nContent-Type: text/html; name=\"page.html\"\n\
         Content-Disposition: attachment; filename=\"page.html\"\n\n\
         <html><body><p>Hello &amp; goodbye</p></body></html>\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "vj");
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter views the part");
    };
    assert!(
        pager.view.body.contains("Hello & goodbye"),
        "{}",
        pager.view.body
    );
    assert!(!pager.view.body.contains("<p>"), "{}", pager.view.body);
    press(&mut gui, "q");
    // T: the source, whatever the renderer thinks.
    press(&mut gui, "T");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("T views the source");
    };
    assert!(
        pager.view.body.contains("<p>Hello &amp; goodbye</p>"),
        "{}",
        pager.view.body
    );
}

/// Asked 2026-09-01: R views the part through the internal html
/// renderer by name, whatever filters or [pager] html say - the way
/// to compare against an auto_view filter.
#[test]
fn r_renders_internally_past_any_filter() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: page\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <h2@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nsee the page\n\
         --b\nContent-Type: text/html; name=\"page.html\"\n\
         Content-Disposition: attachment; filename=\"page.html\"\n\n\
         <html><body><p>Hello &amp; goodbye</p></body></html>\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let config: Config =
        toml::from_str("[filters]\n\"text/html\" = \"printf FILTERED\"\n").unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "vj");
    // Enter: the auto_view filter wins, as in the message pager.
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter views the part");
    };
    assert!(pager.view.body.contains("FILTERED"), "{}", pager.view.body);
    press(&mut gui, "q");
    // R: the internal renderer by name, past the filter.
    press(&mut gui, "R");
    let Mode::Pager(pager) = &gui.mode else {
        panic!("R renders internally");
    };
    assert!(
        pager.view.body.contains("Hello & goodbye"),
        "{}",
        pager.view.body
    );
    assert!(!pager.view.body.contains("FILTERED"), "{}", pager.view.body);
}

#[test]
fn the_pager_saves_and_replies() {
    let (_dir, mut gui) = fixture(&["one", "two"]);
    let target = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(target.path().join(sub)).unwrap();
    }
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    let first = gui.session.visible[0];
    press(&mut gui, "s");
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("s in the pager asks for the mailbox");
    };
    assert_eq!(label, "Save to mailbox: ");
    press(&mut gui, target.path().to_str().unwrap());
    key(&mut gui, KeyCode::Enter);
    let saved: Vec<_> = fs::read_dir(target.path().join("cur"))
        .unwrap()
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(saved.len(), 1, "the message landed in the other maildir");
    assert!(saved[0].contains("body of one"), "{}", saved[0]);
    assert!(
        gui.session.msgs[first].env.file.flags.deleted,
        "a save marks the original deleted"
    );
    // mutt's $resolve on a save: the pager follows to the next
    // undeleted message rather than sitting on the saved one.
    let Mode::Pager(pager) = &gui.mode else {
        panic!("the pager stayed open");
    };
    assert!(
        pager.view.body.contains("body of two"),
        "{}",
        pager.view.body
    );
    // The composing keys reach the same asks from the pager.
    press(&mut gui, "r");
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("r in the pager asks for the recipients");
    };
    assert!(label.contains("To"), "{label}");
    key(&mut gui, KeyCode::Esc);
}

#[test]
fn mark_message_binds_a_stroke_that_jumps_back() {
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    gui.session.sel = 0;
    press(&mut gui, "~");
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("~ asks for the stroke");
    };
    assert!(label.contains("macro stroke"), "{label}");
    press(&mut gui, "1");
    key(&mut gui, KeyCode::Enter);
    // The session reports the binding; the window has to have made
    // it, not just said so.
    gui.session.sel = 2;
    press(&mut gui, "1");
    assert_eq!(gui.session.sel, 0, "the stroke jumped back to the message");
}

#[test]
fn colon_binds_macros_and_pushes_keys() {
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    gui.session.sel = 0;
    // bind: the key table moves and the keymap is rebuilt at once.
    press(&mut gui, ":bind index Z last-entry");
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "Z");
    assert_eq!(gui.session.sel, 2, ":bind took effect");
    // macro: a stroke standing for a sequence.
    press(&mut gui, ":macro index X \"kk\"");
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "X");
    assert_eq!(gui.session.sel, 0, ":macro replayed both keys");
    // push: keys into the queue, no binding involved.
    press(&mut gui, ":push jj");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(gui.session.sel, 2, ":push moved the cursor");
    // A bad name is an error, not a silence.
    press(&mut gui, ":bind index Q nosuchfunction");
    key(&mut gui, KeyCode::Enter);
    let Some(rmut_core::notice::Notice::Error(text)) = gui.notice() else {
        panic!("an unknown function complains");
    };
    assert!(text.contains("nosuchfunction"), "{text}");
}

/// The pager's error-history is the index's: with $error_history at
/// 0 it says the history is off instead of showing an empty screen,
/// and otherwise shows what went wrong.
#[test]
fn the_pagers_error_history_is_the_index_ones() {
    use rmut_front::PagerAction;
    let (_dir, mut gui) = fixture(&["one"]);
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    gui.session.config.ui.error_history = 0;
    gui.run_pager_action(PagerAction::ErrorHistory);
    assert!(matches!(gui.mode, Mode::Pager(_)), "the pager stayed");
    assert_eq!(
        gui.notice(),
        Some(rmut_core::notice::Notice::Error(
            "Error History is disabled.".into()
        ))
    );
    gui.session.config.ui.error_history = 30;
    gui.run_pager_action(PagerAction::ErrorHistory);
    assert!(matches!(gui.mode, Mode::Help { .. }));
}

/// Leaving a mailbox in the window does what leaving does in the
/// terminal: unread mail that arrived and was not read ages to old
/// ($mark_old), and the file moves from new/ to cur/ on the way out.
#[test]
fn leaving_marks_new_mail_old() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    fs::write(
        dir.path().join("new/0001.rmut"),
        "From: s@example.com\nSubject: fresh\nMessage-ID: <f@example.com>\n\nx\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    let other = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(other.path().join(sub)).unwrap();
    }
    press(&mut gui, "c");
    press(&mut gui, other.path().to_str().unwrap());
    key(&mut gui, KeyCode::Enter);
    assert_eq!(gui.session.dir, other.path(), "switched");
    assert_eq!(
        fs::read_dir(dir.path().join("new")).unwrap().count(),
        0,
        "aged to old"
    );
    assert_eq!(fs::read_dir(dir.path().join("cur")).unwrap().count(), 1);
}

/// An address picked in the query menu is the To: of the new message
/// even when $recall asks first: n goes on to a To: that holds it.
#[test]
fn a_queried_address_survives_the_recall_question() {
    let postponed = tempfile::tempdir().unwrap();
    rmut_core::maildir::create(postponed.path()).unwrap();
    rmut_core::maildir::deliver(
        postponed.path(),
        b"To: jane@example.com\nSubject: half done\n\nbody\n",
        rmut_core::maildir::Flags::default(),
    )
    .unwrap();
    let (dir, mut gui) = fixture(&["one"]);
    gui.session.config.mail.postponed = Some(postponed.path().display().to_string());
    // Never the user's own alias file.
    gui.session.config.mail.alias_file = Some(dir.path().join("aliases").display().to_string());
    let now = rmut_core::addresses::now();
    let mut history = rmut_core::addresses::History::default();
    history.record("Sam", "sam@example.com", now);
    history
        .save(&gui.session.config.address_history_path().unwrap(), now)
        .unwrap();
    gui.mode = Mode::Query {
        book: rmut_front::book::Book::open(&gui.session, "sam").unwrap(),
    };
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "n");
    let Some(crate::app::Prompt::Line { label, edit, .. }) = &gui.prompt else {
        panic!("a line prompt after n");
    };
    assert_eq!(label, "To: ");
    assert_eq!(edit.buf, "Sam <sam@example.com>");
}

/// While a program runs in the terminal for the window, a menu click
/// does nothing but say so, as a typed key does: a Reply started
/// under the editor would start a second one and lose the first.
#[test]
fn a_click_under_a_running_editor_waits_for_nothing() {
    let (_dir, mut gui) = fixture(&["one"]);
    let child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    gui.editor = Some((
        crate::app::Editor::Terminal(child),
        crate::app::PendingEdit::Shell("a command".into()),
    ));
    gui.click("m");
    gui.handle_keys(Vec::new());
    assert!(gui.prompt.is_none(), "no compose started under the editor");
    if let Some((crate::app::Editor::Terminal(mut child), _)) = gui.editor.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Two arrivals that read alike ("+1" each time) are two desktop
/// notifications: what counts is the notice, not its words. Focused,
/// the window tells nobody.
#[test]
fn each_arrival_is_notified_once() {
    let (_dir, mut gui) = fixture(&["one"]);
    let arrive = |gui: &mut Gui| {
        use rmut_core::notice::NoticeSink as _;
        gui.notices.notice(rmut_core::notice::Notice::NewMail(
            "new mail in INBOX (+1)".into(),
        ));
    };
    arrive(&mut gui);
    assert!(gui.new_mail_to_notify(false).is_some());
    assert!(gui.new_mail_to_notify(false).is_none(), "once per notice");
    arrive(&mut gui);
    assert!(
        gui.new_mail_to_notify(false).is_some(),
        "the same words, a new arrival"
    );
    arrive(&mut gui);
    assert!(gui.new_mail_to_notify(true).is_none(), "focused: nothing");
    assert!(
        gui.new_mail_to_notify(false).is_none(),
        "seen while focused, not announced once focus goes"
    );
}

/// The desktop notice names what arrived and carries two buttons:
/// Mark read marks those arrivals (and nothing older), Open brings
/// the window up on the first of them. A press on a notice since
/// replaced, or after the mailbox changed, does nothing.
#[test]
fn a_new_mail_notice_names_its_mail_and_answers_its_buttons() {
    use crate::notify::{Event, Notifier};
    let (dir, mut gui) = fixture(&["one"]);
    let (notifier, shown, daemon) = Notifier::detached();
    gui.notifier = Some(notifier);
    fs::write(
        dir.path().join("new").join("77.rmut"),
        "From: Sam <sam@example.com>\nSubject: R&D lunch\nMessage-ID: <n1@example.com>\n\nbody\n",
    )
    .unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    for sub in ["new", "cur"] {
        fs::File::open(dir.path().join(sub))
            .unwrap()
            .set_modified(later)
            .unwrap();
    }
    gui.session.check_new_mail();
    let show = gui.new_mail_to_notify(false).expect("announced");
    assert!(show.summary.contains("new mail"), "{}", show.summary);
    assert!(show.body.contains("Sam: R&D lunch"), "{}", show.body);
    assert_eq!(show.replaces, 0);
    assert_eq!(
        show.actions,
        [("default", "Open"), ("mark-read", "Mark read")]
    );
    gui.notifier.as_ref().unwrap().show(show);
    assert!(shown.try_recv().is_ok());
    let unread = |gui: &Gui| {
        gui.session
            .msgs
            .iter()
            .filter(|m| !m.env.file.flags.seen || m.env.file.is_new)
            .count()
    };
    let before = unread(&gui);
    // A press before the daemon's id came back is no press on this.
    assert!(!gui.notice_event(Event::Action {
        id: 5,
        key: "mark-read".into()
    }));
    assert_eq!(unread(&gui), before);
    daemon.send(Event::Shown(5)).unwrap();
    gui.drain_notifier();
    assert!(
        !gui.notice_event(Event::Action {
            id: 4,
            key: "mark-read".into()
        }),
        "another notice's button"
    );
    assert_eq!(unread(&gui), before);
    assert!(!gui.notice_event(Event::Action {
        id: 5,
        key: "mark-read".into()
    }));
    assert_eq!(unread(&gui), before - 1, "the arrival, and only it");
    // Open: the window comes up, on the arrival.
    gui.session.sel = 0;
    let focus = gui.notice_event(Event::Action {
        id: 5,
        key: "default".into(),
    });
    assert!(focus, "Open raises the window");
    let at = gui.session.visible[gui.session.sel];
    assert_eq!(gui.session.msgs[at].env.subject, "R&D lunch");
    // The next notice replaces this one rather than stacking.
    use rmut_core::notice::NoticeSink as _;
    gui.notices.notice(rmut_core::notice::Notice::NewMail(
        "new mail in elsewhere".into(),
    ));
    let next = gui.new_mail_to_notify(false).expect("announced");
    assert_eq!(next.replaces, 5);
    assert_eq!(
        next.actions,
        [("default", "Open")],
        "no arrivals here to mark"
    );
}

#[test]
fn paging_past_the_end_reads_on() {
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    // mutt's $pager_stop = no: Space on the last page opens the next
    // message rather than sitting there.
    for _ in 0..10 {
        press(&mut gui, " ");
    }
    let Mode::Pager(pager) = &gui.mode else {
        panic!("still a pager");
    };
    assert!(
        pager.view.body.contains("body of two"),
        "{}",
        pager.view.body
    );
    // On the last message it says so and stays.
    for _ in 0..10 {
        press(&mut gui, " ");
    }
    assert!(matches!(gui.mode, Mode::Pager(_)), "the pager stayed");
    assert_eq!(
        gui.notice(),
        Some(rmut_core::notice::Notice::Error("last message".into()))
    );
}

#[test]
fn pager_stop_keeps_the_last_page() {
    let config: Config = toml::from_str("[pager]\npager_stop = true\n").unwrap();
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    for (i, subject) in ["one", "two"].iter().enumerate() {
        write_message(dir.path(), i, subject);
    }
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = crate::app::Gui::new(session, Vec::new(), false);
    gui.session.sel = 0;
    key(&mut gui, KeyCode::Enter);
    for _ in 0..10 {
        press(&mut gui, " ");
    }
    let Mode::Pager(pager) = &gui.mode else {
        panic!("still a pager");
    };
    assert!(
        pager.view.body.contains("body of one"),
        "$pager_stop stayed on the message: {}",
        pager.view.body
    );
}

#[test]
fn esc_then_a_key_is_the_alt_binding() {
    let (_dir, mut gui) = fixture(&["one", "two"]);
    // mutt's Esc / typed as two presses: search-reverse, not search.
    key(&mut gui, KeyCode::Esc);
    assert!(gui.prompt.is_none(), "a lone Esc waits for its second key");
    press(&mut gui, "/");
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("Esc / opens a search prompt");
    };
    assert_eq!(label, "Reverse search: ");
    key(&mut gui, KeyCode::Esc);
    assert!(gui.prompt.is_none(), "Esc still cancels a prompt");
    // The Esc was the prompt's: the / after it is a plain search.
    press(&mut gui, "/");
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("/ opens a search prompt");
    };
    assert_eq!(label, "Search: ");
    key(&mut gui, KeyCode::Esc);
    // In the pager, Esc Esc is Esc's own binding: back to the index.
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    key(&mut gui, KeyCode::Esc);
    assert!(matches!(gui.mode, Mode::Pager(_)), "one Esc only waits");
    key(&mut gui, KeyCode::Esc);
    assert!(matches!(gui.mode, Mode::Index), "Esc Esc leaves the pager");
}

#[test]
fn ctrl_b_in_the_pager_lists_the_message_links() {
    let (dir, _) = fixture(&["plain"]);
    fs::write(
        dir.path().join("cur/0009.rmut:2,S"),
        "From: a@example.com\nSubject: links\nDate: Mon, 20 Mar 2024 10:00:00 +0000\n\n\
         see https://example.com/one and <https://example.com/two>.\n\
         again https://example.com/one\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "*");
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('b'),
        KeyModifiers::CONTROL,
    )]);
    let Mode::Urls { urls, back, .. } = &gui.mode else {
        panic!("Ctrl+B lists the links");
    };
    assert_eq!(
        urls,
        &["https://example.com/one", "https://example.com/two"]
    );
    assert!(back.is_some());
    press(&mut gui, "q");
    assert!(
        matches!(gui.mode, Mode::Pager(_)),
        "q goes back to the message"
    );
    // From the index, urls has no key of its own: :exec names it.
    key(&mut gui, KeyCode::Char('q'));
    press(&mut gui, "k");
    let outcome = gui
        .session
        .run_function(rmut_session::Function::Urls, false, 10);
    assert!(matches!(
        outcome,
        rmut_session::Outcome::Front(rmut_session::FrontOp::Urls)
    ));
}

/// One frame of a hosted rmut, driven with a plain egui context: the
/// window saw `window_events`, the host handed rmut `host_events`.
fn hosted_frame(
    ctx: &eframe::egui::Context,
    gui: &mut Gui,
    window_events: Vec<eframe::egui::Event>,
    host_events: &[eframe::egui::Event],
) {
    use eframe::egui::{Pos2, RawInput, Rect, Vec2};
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
            events: window_events,
            ..Default::default()
        },
        |ui| gui.frame_hosted(ui, host_events),
    );
    output.textures_delta.clear();
}

/// Hosted, the keys are the host's to hand out: a key the window saw
/// but the host kept - typed into some other part of its window - does
/// not move rmut's cursor, and the same key handed over does.
#[test]
fn hosted_rmut_hears_only_the_keys_it_is_handed() {
    use eframe::egui::Event;
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    let ctx = eframe::egui::Context::default();
    hosted_frame(&ctx, &mut gui, Vec::new(), &[]);
    // rmut opens on the newest message, the last row: up is the way
    // there is to go
    let before = gui.session.sel;
    assert!(before > 0, "the fixture opened on the first row");

    hosted_frame(&ctx, &mut gui, vec![Event::Text("k".into())], &[]);
    assert_eq!(gui.session.sel, before, "a key the host kept reached rmut");

    hosted_frame(&ctx, &mut gui, Vec::new(), &[Event::Text("k".into())]);
    assert_eq!(
        gui.session.sel,
        before - 1,
        "the key the host handed over was lost"
    );
}

/// Hosted, the window's look is the host's: rmut styles its own part
/// of it and leaves the context's visuals as the host set them.
#[test]
fn hosted_rmut_leaves_the_hosts_visuals_alone() {
    let (_dir, mut gui) = fixture(&["one"]);
    let ctx = eframe::egui::Context::default();
    let host_fill = eframe::egui::Color32::from_rgb(1, 2, 3);
    ctx.global_style_mut(|style| style.visuals.panel_fill = host_fill);

    hosted_frame(&ctx, &mut gui, Vec::new(), &[]);
    assert_eq!(
        ctx.global_style().visuals.panel_fill,
        host_fill,
        "rmut restyled the host's whole window"
    );
}

/// The compose menu over a fresh draft, through the built-in editor.
fn compose_menu(dir: &Path) -> Gui {
    let config: Config = toml::from_str("[gui]\neditor = \"builtin\"\n").unwrap();
    let (session, _) = open_here(dir, config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "m");
    press(&mut gui, "jane@example.com");
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "hello");
    key(&mut gui, KeyCode::Enter);
    let Mode::Edit { text, .. } = &mut gui.mode else {
        panic!("the draft opened in the built-in editor");
    };
    text.push_str("body\n");
    gui.finish_edit(true);
    assert!(matches!(gui.mode, Mode::Compose { .. }));
    gui
}

/// The names of the draft's attached files.
fn attached(gui: &Gui) -> Vec<String> {
    let full = rmut_session::draft_full(gui.session.draft().unwrap()).unwrap();
    rmut_core::compose::extract_attachments(&full)
        .1
        .iter()
        .map(|a| a.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_attach_prompt_completes_paths_and_browses_files() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let pick = dir.path().join("pick");
    fs::create_dir(&pick).unwrap();
    for name in ["notes.txt", "report.pdf", "zebra.txt"] {
        fs::write(pick.join(name), name).unwrap();
    }
    let mut gui = compose_menu(dir.path());
    // "pi" is the one directory: Tab grows it, slash and all, and a
    // second Tab on the unchanged line browses it.
    press(&mut gui, "a");
    press(&mut gui, &format!("{}/pi", dir.path().display()));
    key(&mut gui, KeyCode::Tab);
    let Some(crate::app::Prompt::Line { edit, .. }) = &gui.prompt else {
        panic!("the prompt stays open");
    };
    assert_eq!(edit.buf, format!("{}/pick/", dir.path().display()));
    key(&mut gui, KeyCode::Tab);
    let Mode::Files { browser, .. } = &gui.mode else {
        panic!("a Tab that changes nothing browses");
    };
    assert_eq!(browser.dir, pick);
    // Past .., tag two and leave: both are attached, the compose
    // menu back.
    press(&mut gui, "jttq");
    assert!(matches!(gui.mode, Mode::Compose { .. }));
    assert!(gui.prompt.is_none());
    assert_eq!(attached(&gui), ["notes.txt", "report.pdf"]);
    // '?' on the empty prompt: the browser where it was left, and
    // Enter on a file attaches just that one.
    press(&mut gui, "a?");
    assert!(matches!(&gui.mode, Mode::Files { browser, .. } if browser.dir == pick));
    press(&mut gui, "jjj");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(attached(&gui), ["notes.txt", "report.pdf", "zebra.txt"]);
    // Leaving with nothing picked gives the prompt back as it was.
    press(&mut gui, "a?q");
    assert!(matches!(gui.mode, Mode::Compose { .. }));
    assert!(gui.prompt.is_some(), "the attach prompt is back");
    key(&mut gui, KeyCode::Esc);
    assert!(gui.prompt.is_none());
}

#[test]
fn files_dropped_on_the_compose_menu_attach() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.pdf");
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let mut gui = compose_menu(dir.path());
    gui.drop_files(vec![a.clone(), b.clone(), dir.path().join("cur")]);
    assert_eq!(attached(&gui), ["a.txt", "b.pdf"]);
    let notice = gui.notice().expect("the directory is refused");
    assert!(notice.text().contains("directory"), "{}", notice.text());
    // Off the compose menu there is nothing to attach to.
    press(&mut gui, "q");
    let (_dir2, mut idle) = fixture(&["one"]);
    idle.drop_files(vec![a]);
    let notice = idle.notice().expect("a drop on the index says why not");
    assert!(notice.text().contains("compose menu"), "{}", notice.text());
}

#[test]
fn q_and_the_close_button_ask_before_quitting() {
    let (_dir, mut gui) = fixture(&["one"]);
    let asking = |gui: &Gui| matches!(&gui.prompt, Some(crate::app::Prompt::Key { label, .. }) if label.starts_with("Quit rmut? ([yes]/no)"));
    // q asks (rmut's default, $quit unset); a second q is no answer.
    press(&mut gui, "q");
    assert!(asking(&gui) && !gui.quit);
    press(&mut gui, "q");
    assert!(
        asking(&gui) && !gui.quit,
        "a stray q leaves the question up"
    );
    press(&mut gui, "n");
    assert!(gui.prompt.is_none() && !gui.quit, "n stays");
    // The close button asks the same; a second click waits for it.
    assert!(!gui.close_requested());
    assert!(asking(&gui));
    assert!(!gui.close_requested());
    press(&mut gui, "y");
    assert!(gui.quit, "y quits");
    assert!(gui.close_requested(), "and the close goes ahead");
}

/// The window closed while the filter bar or the palette had the
/// keyboard: the quit question's y (its Quit button sends the key)
/// was typed into the bar or the palette's query instead of answering.
/// A question asked over them takes the keys until it is answered.
#[test]
fn the_quit_question_answers_over_the_filter_bar_and_the_palette() {
    let (_dir, mut gui) = fixture(&["one"]);
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "on");
    assert!(!gui.close_requested(), "the close asks first");
    press(&mut gui, "n");
    assert!(gui.prompt.is_none() && !gui.quit, "n stays");
    assert_eq!(gui.quick.filter.edit.buf, "on", "the bar keeps its words");
    press(&mut gui, "e");
    assert_eq!(gui.quick.filter.edit.buf, "one", "and the keyboard after");
    assert!(!gui.close_requested());
    press(&mut gui, "y");
    assert!(gui.quit, "y quits");

    let (_dir, mut gui) = fixture(&["one"]);
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('P'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    )]);
    assert!(gui.palette.is_some());
    assert!(!gui.close_requested());
    press(&mut gui, "y");
    assert!(gui.quit, "y quits over the palette");
}

/// A one-key question is a dialog in the modern look, its answers
/// buttons: the close button's "Quit rmut?" is answered by a click on
/// Quit, and Stay keeps the window. Each button says its key.
#[test]
fn a_key_question_is_a_dialog_with_its_answers_as_buttons() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    assert!(!gui.close_requested(), "the close asks first");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    assert!(
        harness.query_by_label("Quit rmut?").is_some(),
        "the question"
    );
    // A dialog of a size to be seen, its buttons of a size to hit, and
    // neither of them more: a middle size.
    let quit = harness.get_by_label("y: Quit").rect();
    let stay = harness.get_by_label("n: Stay").rect();
    assert!((30.0..=38.0).contains(&quit.height()), "{quit:?}");
    assert!(
        (84.0..=104.0).contains(&quit.width()) && (84.0..=104.0).contains(&stay.width()),
        "{quit:?} {stay:?}"
    );
    let question = harness.get_by_label("Quit rmut?").rect();
    assert!(
        (18.0..=22.0).contains(&question.height()),
        "a face between the text's and a heading's: {question:?}"
    );
    harness.get_by_label("n: Stay").click();
    harness.run();
    assert!(harness.state().prompt.is_none(), "answered");
    assert!(!harness.state().quit, "Stay stays");
    assert!(!harness.state_mut().close_requested());
    harness.run();
    harness.get_by_label("y: Quit").click();
    harness.run();
    assert!(harness.state().quit, "Quit quits");
}

/// Asked 2026-10-14: the menus say what their items will do. t, F
/// and the folds toggle, so their labels follow the message; of
/// Delete and Undelete only the one that changes something is on;
/// the Thread items are off outside thread sort; the sort in force
/// is ticked.
#[test]
fn the_menus_follow_the_message_and_the_sort() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (_dir, gui) = fixture(&["one", "two"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(800.0, 400.0));
    harness.run();
    let open = |harness: &mut egui_kittest::Harness<'_, Gui>, menu: &str| {
        harness.key_press(eframe::egui::Key::Escape);
        harness.run();
        harness.get_by_label(menu).click();
        harness.run();
    };
    // A menu item's accessible label carries its shortcut after it.
    fn item<'h>(
        harness: &'h egui_kittest::Harness<'_, Gui>,
        label: &'h str,
    ) -> Option<egui_kittest::Node<'h>> {
        let mut found = harness.query_all_by_label_contains(label).filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
        });
        let first = found.next();
        assert!(found.next().is_none(), "one {label:?} item");
        first
    }
    let disabled = |harness: &egui_kittest::Harness<'_, Gui>, label: &str| {
        item(harness, label)
            .expect(label)
            .accesskit_node()
            .is_disabled()
    };

    open(&mut harness, "Message");
    assert!(item(&harness, "Tag").is_some());
    assert!(item(&harness, "Flag").is_some());
    assert!(!disabled(&harness, "Delete") && disabled(&harness, "Undelete"));

    let sel = harness.state().session.sel;
    let mi = harness.state().session.visible[sel];
    {
        let session = &mut harness.state_mut().session;
        session.msgs[mi].env.tagged = true;
        session.msgs[mi].env.file.flags.flagged = true;
        session.msgs[mi].env.file.flags.deleted = true;
    }
    open(&mut harness, "Message");
    assert!(item(&harness, "Untag").is_some());
    assert!(item(&harness, "Unflag").is_some());
    assert!(disabled(&harness, "Delete") && !disabled(&harness, "Undelete"));

    // Date sort: the Thread items are off, Date is ticked.
    open(&mut harness, "Thread");
    for label in [
        "Collapse thread",
        "Collapse all threads",
        "Next",
        "Previous",
    ] {
        assert!(disabled(&harness, label), "{label} off outside thread sort");
    }
    open(&mut harness, "Sort");
    let ticked = |harness: &egui_kittest::Harness<'_, Gui>, label: &str| {
        item(harness, label)
            .expect(label)
            .accesskit_node()
            .toggled()
            == Some(eframe::egui::accesskit::Toggled::True)
    };
    assert!(ticked(&harness, "Date") && !ticked(&harness, "Threads"));
    assert!(!ticked(&harness, "Reverse date"));

    harness.state_mut().session.sort = rmut_session::SortKey::Threads;
    harness.state_mut().session.apply_sort();
    open(&mut harness, "Sort");
    assert!(ticked(&harness, "Threads") && !ticked(&harness, "Date"));
    open(&mut harness, "Thread");
    assert!(!disabled(&harness, "Collapse thread"));
    assert!(!disabled(&harness, "Collapse all threads"));
}

/// The triage review in the window: an answer that comes in shows over
/// the index, a click ticks or unticks a proposal, Enter applies.
#[test]
fn the_triage_review_ticks_by_click_and_applies() {
    // A proposal's row reads "flag, m1 …, ticked" in the modern look
    // and mutt's "[x] flag m1 …" in the classic one.
    for (look, row) in [("modern", "flag, m1"), ("classic", "[x] flag")] {
        triage_review_ticks_by_click_and_applies(look, row);
    }
}

fn triage_review_ticks_by_click_and_applies(look: &str, row: &str) {
    use egui_kittest::kittest::Queryable as _;
    let (dir, mut gui) = fixture(&["one", "two"]);
    gui.session.config.gui.look = Some(look.into());
    let answer = dir.path().join("answer.txt");
    fs::write(&answer, "Read m2 first.\n@flag m1 -- asks\n@flag m2\n").unwrap();
    gui.session.config.mail.triage_command =
        Some(format!("cat >/dev/null; cat '{}'", answer.display()));
    gui.handle_keys(vec![KeyEvent::new(KeyCode::Char('i'), KeyModifiers::ALT)]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !matches!(gui.mode, Mode::Triage { .. }) {
        assert!(std::time::Instant::now() < deadline, "no review");
        gui.session.tick_outbox();
        gui.run_requests();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 400.0));
    harness.run();
    let first = harness
        .query_all_by_label_contains(row)
        .next()
        .expect("a proposal row");
    first.click();
    harness.run();
    let Mode::Triage { review } = &harness.state().mode else {
        panic!("still reviewing");
    };
    assert_eq!(review.accepted(), 1, "the click unticked one");
    key(harness.state_mut(), KeyCode::Enter);
    let gui = harness.state();
    assert!(matches!(gui.mode, Mode::Index));
    let flagged: Vec<bool> = gui
        .session
        .visible
        .iter()
        .map(|&i| gui.session.msgs[i].env.file.flags.flagged)
        .collect();
    assert_eq!(flagged, [false, true], "only m2's flag applied");
}

/// F1: Mailbox > Run rules… puts the rules' review up, in both looks:
/// a row a rule with its count, a click unticks one, a double click
/// shows a rule's messages, and Enter applies what is ticked as one
/// undo step. With no rules file the item is off and says why.
#[test]
fn the_rules_review_ticks_by_click_and_applies() {
    // A rule's row reads "News, move to …, 2 of 2" in the modern look
    // and "[x] News …" in the classic one; a message's, its sender
    // and subject.
    for (look, news, other, message) in [
        ("modern", "News, move to", "Other, flag", "news two"),
        ("classic", "[x] News", "[x] Other", "news two"),
    ] {
        rules_review_ticks_by_click_and_applies(look, news, other, message);
    }
}

fn rules_review_ticks_by_click_and_applies(look: &str, news: &str, other: &str, message: &str) {
    use egui_kittest::kittest::NodeT as _;
    use egui_kittest::kittest::Queryable as _;
    let (dir, mut gui) = fixture(&["news one", "news two", "other"]);
    gui.session.config.gui.look = Some(look.into());
    let archive = dir.path().join("Archive");
    let rules = dir.path().join("rules.toml");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    // No rules yet: the item is there, and off.
    harness.get_by_label("Mailbox").click();
    harness.run();
    assert!(
        harness
            .get_by_label("Run rules…")
            .accesskit_node()
            .is_disabled(),
        "{look}"
    );
    harness.key_press(eframe::egui::Key::Escape);
    harness.run();
    fs::write(
        &rules,
        format!(
            "[[rules]]\nname = \"News\"\npattern = \"~s news\"\naction = \"move\"\nto = \"{}\"\n\
             [[rules]]\nname = \"Other\"\npattern = \"~s other\"\naction = \"flag\"\n",
            archive.display()
        ),
    )
    .unwrap();
    harness.get_by_label("Mailbox").click();
    harness.run();
    harness.get_by_label("Run rules…").click();
    harness.run();
    assert!(
        matches!(harness.state().mode, Mode::Rules { .. }),
        "{look}: the review is up"
    );
    assert!(
        harness.query_all_by_label_contains(news).next().is_some(),
        "{look}: the first rule's row"
    );
    // A click on the second rule unticks it.
    harness
        .query_all_by_label_contains(other)
        .next()
        .expect("the second rule's row")
        .click();
    harness.run();
    {
        let Mode::Rules { review } = &harness.state().mode else {
            panic!("still reviewing");
        };
        assert_eq!(review.counts(), (3, 2), "{look}: the click unticked one");
    }
    // v opens the first rule on its messages; a click unticks one.
    key(harness.state_mut(), KeyCode::Char('k'));
    key(harness.state_mut(), KeyCode::Char('v'));
    harness.run();
    harness
        .query_all_by_label_contains(message)
        .next()
        .expect("the rule's message row")
        .click();
    harness.run();
    {
        let Mode::Rules { review } = &harness.state().mode else {
            panic!("still reviewing");
        };
        assert_eq!(review.counts(), (3, 1), "{look}: one message unticked");
        assert_eq!(review.entries().len(), 4, "{look}: the rule is open");
    }
    key(harness.state_mut(), KeyCode::Enter);
    let gui = harness.state_mut();
    assert!(matches!(gui.mode, Mode::Index), "{look}");
    let state = |gui: &Gui| -> Vec<(bool, bool)> {
        gui.session
            .visible
            .iter()
            .map(|&i| {
                let m = &gui.session.msgs[i];
                (m.env.file.flags.deleted, m.env.file.flags.flagged)
            })
            .collect()
    };
    assert_eq!(
        state(gui),
        [(true, false), (false, false), (false, false)],
        "{look}: only the first news is to move"
    );
    assert!(!archive.exists(), "{look}: nothing moves before the sync");
    // One undo takes it back.
    press(gui, "z");
    assert_eq!(state(gui), [(false, false); 3], "{look}");
}

/// A rule from a message, in the window: the row's menu opens the
/// dialog on the sender, escaped, with how many messages it matches;
/// the mailbox is picked by a click on a suggestion, and Enter saves
/// it to the rules file. In both looks.
#[test]
fn a_rule_is_made_from_the_row_menu() {
    for look in ["modern", "classic"] {
        rule_from_the_row_menu(look);
    }
}

/// The rules in the fixture's file.
fn saved_rules(gui: &Gui) -> Vec<rmut_core::rules::Rule> {
    gui.session.rules().unwrap().rules
}

fn make_folders(dir: &Path, names: &[&str]) {
    for name in names {
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(dir.join(name).join(sub)).unwrap();
        }
    }
}

fn rule_from_the_row_menu(look: &str) {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use rmut_core::rules::Action;
    let (dir, mut gui) = fixture(&["one", "two", "three"]);
    gui.session.config.gui.look = Some(look.into());
    gui.session.config.mail.folder = Some(dir.path().display().to_string());
    make_folders(dir.path(), &["News", "Archive"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 600.0));
    harness.run();
    harness.get_by_label_contains("two").click_secondary();
    harness.run();
    harness.get_by_label("Create rule from message…").click();
    harness.run();
    let pattern = harness.get_by_label("Pattern").accesskit_node().value();
    assert_eq!(
        pattern.as_deref(),
        Some(r#"~f "s1@example\.com""#),
        "{look}: the message under the pointer"
    );
    assert!(
        harness
            .query_by_label("matches 1 message in this mailbox")
            .is_some(),
        "{look}: the count"
    );
    let save_off =
        |h: &egui_kittest::Harness<Gui>| h.get_by_label("Save").accesskit_node().is_disabled();
    assert!(save_off(&harness), "{look}: no mailbox yet");
    // Another way to match, and back: the pattern is rewritten.
    harness.get_by_label("Recipient").click();
    harness.run();
    assert!(
        harness
            .query_by_label("matches 3 messages in this mailbox")
            .is_some(),
        "{look}: everything is to jane"
    );
    harness.get_by_label("Sender").click();
    harness.run();
    // The mailboxes are a list, one under the other.
    let (first, second) = (
        harness.get_by_label("=Archive").rect(),
        harness.get_by_label("=News").rect(),
    );
    assert!(
        first.left() == second.left() && first.bottom() <= second.top(),
        "{look}: {first:?} {second:?}"
    );
    // Typing in the mailbox's field, which has the keyboard, narrows
    // the list; a click takes one, and nothing typed runs as a key.
    harness.get_by_label("To mailbox").focus();
    harness.run();
    harness.get_by_label("To mailbox").type_text("ne");
    harness.run();
    assert!(
        harness.query_by_label("=Archive").is_none(),
        "{look}: narrowed"
    );
    harness.get_by_label("=News").click();
    harness.run();
    assert!(!save_off(&harness), "{look}: it can be saved");
    let name = harness.get_by_label("Name").accesskit_node().value();
    assert_eq!(
        name.as_deref(),
        Some("From s1@example.com: move to =News"),
        "{look}"
    );
    harness.key_press(eframe::egui::Key::Enter);
    harness.run();
    let gui = harness.state();
    assert!(gui.rule_form.is_none(), "{look}: saved and gone");
    let said = gui.notice().unwrap().text();
    assert!(
        said.starts_with("rule saved: From s1@example.com") && said.contains("matches 1 here"),
        "{look}: {said}"
    );
    let rules = saved_rules(gui);
    assert_eq!(rules.len(), 1, "{look}");
    assert_eq!(rules[0].action, Action::Move("=News".into()));
    assert_eq!(rules[0].pattern, r#"~f "s1@example\.com""#);
    assert!(gui.session.msgs.iter().all(|m| !m.env.file.flags.deleted));
}

/// The dialog by the keyboard alone: the mailbox has it first, Down
/// and Enter pick a suggestion, Enter saves; Tab goes past the list to
/// the name; a rule that is not complete is not saved by Enter, a bad
/// pattern is said, and Esc leaves with nothing written.
#[test]
fn a_rule_is_made_by_the_keyboard() {
    use eframe::egui::Key as K;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use rmut_core::rules::Action;
    let (dir, mut gui) = fixture(&["one", "two"]);
    gui.session.config.mail.folder = Some(dir.path().display().to_string());
    make_folders(dir.path(), &["Archive"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 600.0));
    harness.run();
    let open = |h: &mut egui_kittest::Harness<Gui>| {
        h.state_mut()
            .run_index_action(rmut_session::Function::CreateRule, false);
        h.run();
        h.run();
    };
    open(&mut harness);
    assert!(harness.get_by_label("To mailbox").is_focused());
    harness.key_press(K::Enter);
    harness.run();
    assert!(harness.state().rule_form.is_some(), "no mailbox, not saved");
    assert!(
        harness.get_by_label("To mailbox").is_focused(),
        "still there"
    );
    harness.key_press(K::ArrowDown);
    harness.run();
    harness.key_press(K::Enter);
    harness.run();
    let mailbox = harness.get_by_label("To mailbox").accesskit_node().value();
    assert_eq!(mailbox.as_deref(), Some("=Archive"));
    assert!(saved_rules(harness.state()).is_empty(), "picked, not saved");
    harness.key_press(K::Tab);
    harness.run();
    assert!(harness.get_by_label("Name").is_focused(), "past the list");
    harness.key_press(K::Enter);
    harness.run();
    let rules = saved_rules(harness.state());
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].action, Action::Move("=Archive".into()));
    // A pattern that is no regular expression.
    open(&mut harness);
    harness.state_mut().rule_form.as_mut().unwrap().form.pattern = "~s \"[ci\"".into();
    harness.run();
    assert!(
        harness
            .query_by_label("\"[ci\" is not a regular expression")
            .is_some()
    );
    // The close button's question is answered first, the dialog kept.
    assert!(!harness.state_mut().close_requested());
    harness.run();
    assert!(harness.query_by_label("Pattern").is_none());
    key(harness.state_mut(), KeyCode::Esc);
    harness.run();
    assert!(harness.query_by_label("Pattern").is_some(), "back again");
    harness.key_press(K::Escape);
    harness.run();
    assert!(harness.state().rule_form.is_none(), "Esc leaves");
    assert_eq!(saved_rules(harness.state()).len(), 1);
}

/// Mailbox > Rules…: the saved rules in a list, in both looks, with
/// how many messages each matches; one is turned off, moved, changed
/// through the dialog and deleted, the file following each time.
#[test]
fn the_rules_are_changed_in_their_list() {
    // The rows of the first and the second rule in each look.
    for (look, news, other) in [
        ("modern", "News, flag", "Other, flag"),
        ("classic", "] News", "] Other"),
    ] {
        rules_changed_in_their_list(look, news, other);
    }
}

fn rules_changed_in_their_list(look: &str, news: &str, other: &str) {
    use eframe::egui::Key as K;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (dir, mut gui) = fixture(&["news one", "news two", "other"]);
    gui.session.config.gui.look = Some(look.into());
    // Not the mailbox's: a read-only one has the list too.
    gui.session.read_only = true;
    // The harness's quarter second a step is slower than a double
    // click.
    let mut harness = egui_kittest::Harness::builder()
        .with_step_dt(0.02)
        .build_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1200.0, 600.0));
    harness.run();
    let open = |h: &mut egui_kittest::Harness<Gui>| {
        h.get_by_label("Mailbox").click();
        h.run();
        h.get_by_label("Rules…").click();
        h.run();
        assert!(
            matches!(h.state().mode, Mode::RuleList { .. }),
            "{look}: the list is up"
        );
    };
    // No rules file yet: the list says how to make one.
    open(&mut harness);
    assert!(
        harness
            .query_by_label_contains("No rules yet. n makes one")
            .is_some(),
        "{look}"
    );
    key(harness.state_mut(), KeyCode::Char('q'));
    harness.run();
    assert!(matches!(harness.state().mode, Mode::Index), "{look}");
    fs::write(
        dir.path().join("rules.toml"),
        "[[rules]]\nname = \"News\"\npattern = \"~s news\"\naction = \"flag\"\n\
         [[rules]]\nname = \"Other\"\npattern = \"~s other\"\naction = \"flag\"\n",
    )
    .unwrap();
    open(&mut harness);
    let row = |h: &egui_kittest::Harness<Gui>, rule: &str| -> String {
        let node = h.get_by_label_contains(rule);
        let node = node.accesskit_node();
        node.label().or(node.value()).unwrap_or_default()
    };
    assert!(row(&harness, news).contains("2 messages"), "{look}");
    assert!(row(&harness, other).contains("1 message"), "{look}");
    // A click selects the second rule, t turns it off, and K puts it
    // before the first. The modern look's hints are clicked.
    harness.get_by_label_contains(other).click();
    harness.run();
    let hit = |h: &mut egui_kittest::Harness<Gui>, hint: &str, code: char| {
        match look {
            "modern" => h.get_by_label(hint).click(),
            _ => key(h.state_mut(), KeyCode::Char(code)),
        }
        h.run();
        h.run();
    };
    let state = |h: &egui_kittest::Harness<Gui>| -> Vec<(String, bool)> {
        saved_rules(h.state())
            .into_iter()
            .map(|r| (r.name, r.on))
            .collect()
    };
    let is = |name: &str, on: bool| (name.to_string(), on);
    hit(&mut harness, "t: On/Off", 't');
    assert_eq!(
        state(&harness),
        [is("News", true), is("Other", false)],
        "{look}"
    );
    hit(&mut harness, "K: Up", 'K');
    assert_eq!(
        state(&harness),
        [is("Other", false), is("News", true)],
        "{look}"
    );
    hit(&mut harness, "J: Down", 'J');
    assert_eq!(
        state(&harness),
        [is("News", true), is("Other", false)],
        "{look}"
    );
    // A double click edits: the dialog holds the rule, and saving it
    // comes back to the list, which has it as it is now.
    // Not so soon after the hint's click that it counts as a third.
    harness.run_steps(40);
    harness.get_by_label_contains(news).click();
    harness.get_by_label_contains(news).click();
    harness.run();
    harness.run();
    assert!(harness.query_by_label("Edit rule").is_some(), "{look}");
    let pattern = harness.get_by_label("Pattern");
    assert_eq!(
        pattern.accesskit_node().value().as_deref(),
        Some("~s news"),
        "{look}"
    );
    assert!(pattern.is_focused(), "{look}: a flag has no mailbox");
    pattern.type_text(" ~s two");
    harness.run();
    harness.key_press(K::Enter);
    harness.run();
    assert!(harness.state().rule_form.is_none(), "{look}: saved");
    assert_eq!(saved_rules(harness.state())[0].pattern, "~s news ~s two");
    assert!(
        matches!(harness.state().mode, Mode::RuleList { .. }),
        "{look}: back on the list"
    );
    assert!(row(&harness, news).contains("1 message"), "{look}");
    // A new one, from the selected message, by the same dialog: the
    // cursor is on it.
    key(harness.state_mut(), KeyCode::Char('n'));
    harness.run();
    harness.get_by_label("Mark read").click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    let Mode::RuleList { list } = &harness.state().mode else {
        panic!("{look}: back on the list");
    };
    assert_eq!((list.len(), list.sel), (3, 2), "{look}");
    // d asks; n keeps the rule, y takes it out.
    for (answer, left) in [('n', 3), ('y', 2)] {
        hit(&mut harness, "d: Delete", 'd');
        assert!(harness.state().prompt.is_some(), "{look}: asked first");
        key(harness.state_mut(), KeyCode::Char(answer));
        harness.run();
        assert_eq!(state(&harness).len(), left, "{look}: {answer}");
    }
    assert_eq!(
        state(&harness),
        [is("News", true), is("Other", false)],
        "{look}"
    );
    key(harness.state_mut(), KeyCode::Esc);
    assert!(matches!(harness.state().mode, Mode::Index), "{look}");
}

/// r on the list leaves it and runs the rules: their review comes up.
/// The built-in editor's text is not lost to the list.
#[test]
fn the_rule_list_runs_the_rules_and_spares_the_editor() {
    let (dir, mut gui) = fixture(&["news one", "other"]);
    fs::write(
        dir.path().join("rules.toml"),
        "[[rules]]\nname = \"News\"\npattern = \"~s news\"\naction = \"flag\"\n",
    )
    .unwrap();
    gui.run_index_action(rmut_session::Function::Rules, false);
    press(&mut gui, "r");
    assert!(matches!(gui.mode, Mode::Rules { .. }));
    gui.mode = Mode::Edit {
        text: "a draft".into(),
        target: crate::app::EditTarget::File(dir.path().join("draft")),
    };
    gui.run_index_action(rmut_session::Function::Rules, false);
    assert!(matches!(&gui.mode, Mode::Edit { text, .. } if text == "a draft"));
}

/// The quick filter's "Save as rule…": there while the bar holds a
/// filter, it opens the dialog on the bar's pattern; the palette has
/// it too.
#[test]
fn a_quick_filter_is_saved_as_a_rule() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use rmut_core::rules::Action;
    const PATTERN: &str = r#"(~L "lunch" | ~s "lunch")"#;
    let (_dir, gui) = fixture(&["lunch plans", "budget", "lunch again"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 600.0));
    harness.run();
    assert!(harness.query_by_label("Save as rule…").is_none());
    let listed = |gui: &Gui| {
        gui.palette_entries("save-filter")
            .iter()
            .any(|e| e.name == "save-filter-as-rule")
    };
    assert!(!listed(harness.state()), "nothing to save");
    harness.state_mut().handle_keys(vec![ctrl_shift_k()]);
    press(harness.state_mut(), "lunch");
    harness.run();
    assert!(listed(harness.state()));
    harness.get_by_label("Save as rule…").click();
    harness.run();
    let pattern = harness.get_by_label("Pattern").accesskit_node().value();
    assert_eq!(pattern.as_deref(), Some(PATTERN));
    assert!(
        harness
            .query_by_label("matches 2 messages inside the limit")
            .is_some()
    );
    harness.get_by_label("Mark read").click();
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    let rules = saved_rules(harness.state());
    assert_eq!(rules.len(), 1, "{:?}", harness.state().notice());
    assert_eq!(rules[0].action, Action::Read);
    assert_eq!(rules[0].pattern, PATTERN);
    assert_eq!(rules[0].name, format!("{PATTERN}: mark read"));
    // The palette's entry opens the same.
    harness
        .state_mut()
        .run_pick(rmut_front::palette::Pick::Window("save-filter-as-rule"));
    assert!(harness.state().rule_form.is_some());
}

/// One frame through a plain context, as the window runs it: what the
/// frame put on the clipboard.
fn frame_copies(
    ctx: &eframe::egui::Context,
    gui: &mut Gui,
    events: Vec<eframe::egui::Event>,
) -> Vec<String> {
    use eframe::egui::{OutputCommand, Pos2, RawInput, Rect, Vec2};
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
            events,
            ..Default::default()
        },
        |ui| gui.frame(ui),
    );
    output.textures_delta.clear();
    output
        .platform_output
        .commands
        .into_iter()
        .filter_map(|c| match c {
            OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn copy_fixture() -> (tempfile::TempDir, Gui) {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: plan\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <c1@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain; charset=utf-8\n\
         Content-Transfer-Encoding: quoted-printable\n\n\
         Hi Sam,\n\nthe pl=C3=A1n is below.\n\
         --b\nContent-Type: text/html; name=\"agenda.html\"\n\
         Content-Disposition: attachment; filename=\"agenda.html\"\n\n\
         <p>Agenda <b>today</b></p>\n\
         --b\nContent-Type: image/png; name=\"pic.png\"\n\
         Content-Disposition: attachment; filename=\"pic.png\"\n\
         Content-Transfer-Encoding: base64\n\nAAEC\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let config: Config = toml::from_str("[keys.index]\ncopy-body = \"Y\"\n").unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    (dir, Gui::new(session, Vec::new(), false))
}

/// copy-body from the index (bound by name) and from the pager (`y`)
/// copies the decoded body without the pager's notices; `y` on the
/// attachment menu copies a text part, an HTML one rendered, and
/// refuses an image.
#[test]
fn y_copies_the_body_or_the_part() {
    use eframe::egui::Event;
    let (_dir, mut gui) = copy_fixture();
    let ctx = eframe::egui::Context::default();
    frame_copies(&ctx, &mut gui, Vec::new());
    let from_index = frame_copies(&ctx, &mut gui, vec![Event::Text("Y".into())]);
    assert_eq!(from_index.len(), 1, "{from_index:?}");
    assert!(
        from_index[0].starts_with("Hi Sam,\n\nthe plán is below.\n"),
        "{:?}",
        from_index[0]
    );
    assert!(!from_index[0].contains("[--"), "{:?}", from_index[0]);
    assert!(matches!(gui.mode, Mode::Index), "the index stays");
    key(&mut gui, KeyCode::Enter);
    assert!(matches!(gui.mode, Mode::Pager(_)));
    let from_pager = frame_copies(&ctx, &mut gui, vec![Event::Text("y".into())]);
    assert_eq!(from_pager, from_index);
    let note = gui.notice().expect("the copy is said").text();
    assert!(note.starts_with("copied "), "{note}");
    press(&mut gui, "v");
    let Mode::Attach { parts, .. } = &gui.mode else {
        panic!("v opens the attachment menu");
    };
    assert_eq!(parts.len(), 3);
    let part = frame_copies(&ctx, &mut gui, vec![Event::Text("y".into())]);
    assert_eq!(part, ["Hi Sam,\n\nthe plán is below."], "CRLF made LF");
    press(&mut gui, "j");
    let html = frame_copies(&ctx, &mut gui, vec![Event::Text("y".into())]);
    assert_eq!(html.len(), 1);
    assert!(
        html[0].contains("Agenda") && !html[0].contains("<p>"),
        "{html:?}"
    );
    press(&mut gui, "j");
    let image = frame_copies(&ctx, &mut gui, vec![Event::Text("y".into())]);
    assert!(image.is_empty(), "{image:?}");
    let note = gui.notice().expect("the refusal is said").text();
    assert!(note.contains("image/png is not text"), "{note}");
}

/// A pager over one attachment part refuses what would act on the
/// message behind it, as the terminal's (and mutt's) does: no delete,
/// flag, tag or step to another message from inside a part.
#[test]
fn a_part_view_refuses_message_actions() {
    let (_dir, mut gui) = copy_fixture();
    key(&mut gui, KeyCode::Enter);
    press(&mut gui, "v");
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter opens the part in a pager");
    };
    assert!(pager.back.is_some(), "a part view");
    let flags = |gui: &Gui| {
        let msg = &gui.session.msgs[0];
        (msg.env.file.flags, msg.env.tagged)
    };
    let before = flags(&gui);
    for keys in ["d", "u", "F", "t", "j", "k"] {
        press(&mut gui, keys);
        let said = gui.notice().expect("a refusal").text();
        assert_eq!(said, "Not available in this menu.", "{keys}");
        assert!(matches!(gui.mode, Mode::Pager(_)), "{keys}: still the part");
    }
    assert_eq!(flags(&gui), before, "the message is untouched");
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Attach { .. }), "q goes back");
}

/// The pager's right-click menu: Select page selects the visible rows,
/// Ctrl+C (egui's Copy event) copies them, Copy body copies the body,
/// and a key ends the selection.
#[test]
fn the_pager_menu_selects_and_copies_a_page() {
    use eframe::egui::{Event, OutputCommand, PointerButton, Pos2};
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = copy_fixture();
    // The pager over the whole window: the positions below are its.
    gui.session.config.gui.layout = Some("classic".into());
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)]);
    harness.run();
    let copied = |harness: &egui_kittest::Harness<'_, Gui>| -> Vec<String> {
        harness
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    let menu = |harness: &egui_kittest::Harness<'_, Gui>| match &harness.state().mode {
        Mode::Pager(pager) => (pager.menu.is_some(), pager.page_selected),
        _ => panic!("still the pager"),
    };
    // A right-click on the message text opens the menu.
    let at = Pos2::new(300.0, 200.0);
    for pressed in [true, false] {
        harness.event(Event::PointerMoved(at));
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        });
        harness.step();
    }
    harness.run();
    assert_eq!(menu(&harness), (true, None), "the menu is open");
    harness.get_by_label("Select page").click();
    harness.run();
    let (open, selected) = menu(&harness);
    assert!(!open, "choosing closes the menu");
    assert!(selected.is_some(), "the page is selected");
    harness.event(Event::Copy);
    harness.step();
    let page = copied(&harness);
    assert_eq!(page.len(), 1, "{page:?}");
    // The page as shown: headers and the pager's notices too.
    assert!(page[0].starts_with("Date: "), "{:?}", page[0]);
    assert!(
        page[0].contains("\nFrom: jane@example.com\n"),
        "{:?}",
        page[0]
    );
    assert!(
        page[0].contains("[-- Attachment #2: agenda.html --]"),
        "{:?}",
        page[0]
    );
    assert!(
        page[0].contains("Hi Sam,\n\nthe plán is below.\n"),
        "{:?}",
        page[0]
    );
    // Copy body from the menu, the selection kept until a key.
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        });
        harness.step();
    }
    harness.run();
    harness.get_by_label("Copy body").click();
    let mut bodies = Vec::new();
    for _ in 0..4 {
        harness.step();
        bodies.extend(copied(&harness));
    }
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert!(bodies[0].starts_with("Hi Sam,"), "{:?}", bodies[0]);
    assert!(!bodies[0].contains("From:"), "{:?}", bodies[0]);
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)]);
    harness.run();
    assert_eq!(menu(&harness), (false, None), "a key ends the selection");
    harness.event(Event::Copy);
    harness.step();
    assert!(
        copied(&harness).is_empty(),
        "nothing selected, nothing copied"
    );
}

/// A mouse selection in the pager is egui's own: a drag over the text
/// and Ctrl+C copy what was dragged over, with no page selected.
#[test]
fn a_drag_over_pager_text_copies_with_ctrl_c() {
    use eframe::egui::{Event, OutputCommand, PointerButton};
    use egui_kittest::kittest::Queryable as _;
    let (_dir, gui) = copy_fixture();
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)]);
    harness.run();
    let rect = harness.get_by_label_contains("Hi Sam,").rect();
    let (from, to) = (
        rect.left_top() + eframe::egui::vec2(1.0, 4.0),
        rect.right_bottom(),
    );
    harness.event(Event::PointerMoved(from));
    harness.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    });
    harness.step();
    for step in 1..=4 {
        harness.event(Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        ));
        harness.step();
    }
    harness.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    });
    harness.step();
    harness.event(Event::Copy);
    harness.step();
    let copied: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied.len(), 1, "{copied:?}");
    assert!(copied[0].contains("Sam,"), "{copied:?}");
}

/// The pager open on one message with `body`, in a harness.
fn pager_on(body: &str, layout: &str) -> (tempfile::TempDir, PagerHarness) {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = format!(
        "From: jane@example.com\nTo: sam@example.com\nSubject: plan\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <c1@example.com>\n\n{body}"
    );
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    gui.session.config.gui.layout = Some(layout.into());
    gui.session.config.gui.look = Some(layout.into());
    let mut harness = egui_kittest::Harness::new_ui_state(
        Box::new(|ui: &mut eframe::egui::Ui, gui: &mut Gui| gui.frame(ui)) as PagerFrame,
        gui,
    );
    harness.run();
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)]);
    harness.run();
    (dir, harness)
}

type PagerFrame = Box<dyn FnMut(&mut eframe::egui::Ui, &mut Gui)>;
type PagerHarness = egui_kittest::Harness<'static, Gui>;

fn pointer(
    harness: &mut PagerHarness,
    at: eframe::egui::Pos2,
    button: eframe::egui::PointerButton,
    pressed: bool,
) {
    harness.event(eframe::egui::Event::PointerMoved(at));
    harness.event(eframe::egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Default::default(),
    });
    harness.step();
}

fn drag(harness: &mut PagerHarness, from: eframe::egui::Pos2, to: eframe::egui::Pos2) {
    use eframe::egui::{Event, PointerButton::Primary};
    pointer(harness, from, Primary, true);
    for step in 1..=4 {
        harness.event(Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        ));
        harness.step();
    }
    pointer(harness, to, Primary, false);
    harness.run();
}

/// What the next few frames put on the clipboard.
fn copied_next(harness: &mut PagerHarness) -> Vec<String> {
    let mut out = Vec::new();
    for _ in 0..4 {
        harness.step();
        let commands = &harness.output().platform_output.commands;
        out.extend(commands.iter().filter_map(|c| match c {
            eframe::egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        }));
    }
    out
}

/// The menu item of this name, its shortcut aside.
fn copy_item<'a>(harness: &'a PagerHarness) -> egui_kittest::Node<'a> {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    harness
        .query_all_by_label_contains("Copy")
        .find(|n| {
            let label = n.accesskit_node().label();
            label.is_some_and(|l| l == "Copy" || l.to_lowercase().starts_with("copy ctrl"))
        })
        .expect("a Copy item")
}

/// R161: both menus' Copy takes what the mouse selected, which stays
/// selected while the menu is open and after, and is off with nothing
/// selected; other rows on screen end the selection.
#[test]
fn the_menus_copy_a_dragged_selection() {
    use eframe::egui::{Event, PointerButton::Secondary, vec2};
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    for layout in ["classic", "modern"] {
        let body = format!("Hi Sam, all is well.\n{}", "more\n".repeat(200));
        let (_dir, mut harness) = pager_on(&body, layout);
        harness.get_by_label("Edit").click();
        harness.run();
        assert!(
            copy_item(&harness).accesskit_node().is_disabled(),
            "{layout}: nothing selected"
        );
        harness.get_by_label("Edit").click();
        harness.run();

        let rect = harness.get_by_label_contains("Hi Sam,").rect();
        let from = rect.left_top() + vec2(1.0, 4.0);
        let to = from + vec2(60.0, 60.0);
        drag(&mut harness, from, to);
        harness.event(Event::Copy);
        let by_key = copied_next(&mut harness);
        assert_eq!(by_key.len(), 1, "{layout}: {by_key:?}");

        pointer(&mut harness, from + vec2(20.0, 0.0), Secondary, true);
        pointer(&mut harness, from + vec2(20.0, 0.0), Secondary, false);
        harness.run();
        copy_item(&harness).click();
        assert_eq!(copied_next(&mut harness), by_key, "{layout}: right-click");

        harness.get_by_label("Edit").click();
        harness.run();
        copy_item(&harness).click();
        assert_eq!(copied_next(&mut harness), by_key, "{layout}: Edit");
        harness.event(Event::Copy);
        assert_eq!(copied_next(&mut harness), by_key, "{layout}: still there");

        harness
            .state_mut()
            .handle_keys(vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)]);
        harness.run();
        harness.event(Event::Copy);
        assert!(copied_next(&mut harness).is_empty(), "{layout}: scrolled");
    }
}

/// R161: a mouse selection is copied as the message's lines: a wrapped
/// one is whole, with neither the break, nor $markers' `+`, nor the
/// spaces egui puts around a link.
#[test]
fn a_dragged_selection_copies_lines_not_rows() {
    use eframe::egui::{Event, vec2};
    use egui_kittest::kittest::Queryable as _;
    let words = (1..60).map(|n| format!("word{n}")).collect::<Vec<_>>();
    let long = format!(
        "Start {} see <https://example.com/{}> for more",
        words.join(" "),
        "path/".repeat(50)
    );
    for layout in ["classic", "modern"] {
        let (_dir, mut harness) = pager_on(&format!("{long}\nlast line\n"), layout);
        let from = harness.get_by_label_contains("Start word1").rect();
        let to = harness.get_by_label_contains("last line").rect();
        let end = eframe::egui::pos2(to.right() - 1.0, to.bottom() - 1.0);
        drag(&mut harness, from.left_top() + vec2(1.0, 4.0), end);
        harness.event(Event::Copy);
        let copied = copied_next(&mut harness);
        assert_eq!(copied.len(), 1, "{layout}: {copied:?}");
        // The classic look draws the header in the same label.
        let line = copied[0].lines().find(|l| l.starts_with("Start"));
        assert_eq!(line, Some(long.as_str()), "{layout}");
        assert!(copied[0].contains("\nlast line"), "{layout}: {copied:?}");
    }
}

/// R144: under an open prompt a row's right-click menu is greyed out
/// as the menu bar is, saying why, where its items were refused with
/// a note only once clicked.
#[test]
fn the_row_menu_is_off_under_a_prompt() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (_dir, mut gui) = fixture(&["one", "two"]);
    press(&mut gui, "m");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    harness.get_by_label_contains("two").click_secondary();
    harness.run();
    for label in ["Reply", "Copy body"] {
        let node = harness
            .query_all_by_label_contains(label)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
            })
            .expect(label);
        assert!(node.accesskit_node().is_disabled(), "{label} off");
    }
}

/// R144: the Edit menu. Cut, Copy and Paste work on the line with
/// the keyboard and are off without one; Undo and Search… are the
/// keys' functions, off under a prompt as every such item is.
#[test]
fn the_edit_menu_works_on_the_line_with_the_keyboard() {
    use eframe::egui::OutputCommand;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (_dir, gui) = fixture(&["one", "two"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    let disabled = |harness: &egui_kittest::Harness<'_, Gui>, label: &str| {
        harness
            .query_all_by_label_contains(label)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
            })
            .expect(label)
            .accesskit_node()
            .is_disabled()
    };
    harness.get_by_label("Edit").click();
    harness.run();
    assert!(disabled(&harness, "Cut"), "no line to cut from");
    assert!(disabled(&harness, "Paste"));
    assert!(disabled(&harness, "Undo"), "nothing to undo yet");
    assert!(!disabled(&harness, "Search…"));
    // A prompt open, in a window of its own.
    let (_dir2, mut gui) = fixture(&["one", "two"]);
    press(&mut gui, "m");
    press(&mut gui, "jane");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    assert_eq!(prompt_text(harness.state()), "jane");
    harness.get_by_label("Edit").click();
    harness.run();
    assert!(!disabled(&harness, "Paste"), "the prompt takes a paste");
    assert!(
        disabled(&harness, "Search…"),
        "a key item, off under a prompt"
    );
    harness
        .query_all_by_label_contains("Cut")
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("Cut"))
        })
        .expect("Cut")
        .click();
    let mut copied = Vec::new();
    for _ in 0..3 {
        harness.step();
        copied.extend(
            harness
                .output()
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                }),
        );
    }
    assert_eq!(copied, ["jane"]);
    assert_eq!(prompt_text(harness.state()), "", "cut from the line");
}

/// R147: a line being typed has a selection, as any text field in a
/// window has. Shift with a move or Ctrl+A makes it, typing replaces
/// it, Copy and Cut take it, a drag over the command bar makes one
/// and a double click picks a word; the filter bar and the palette
/// are lines of the same kind.
#[test]
fn a_line_has_a_selection_by_keys_and_by_mouse() {
    use eframe::egui::{Event, Modifiers, OutputCommand, PointerButton};
    use egui_kittest::kittest::Queryable as _;
    let shift = |gui: &mut Gui, code: KeyCode| {
        gui.handle_keys(vec![KeyEvent::new(code, KeyModifiers::SHIFT)]);
    };
    let ctrl = |gui: &mut Gui, c: char| {
        gui.handle_keys(vec![KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)]);
    };
    let (_dir, mut gui) = fixture(&["one", "two"]);
    press(&mut gui, "m");
    press(&mut gui, "jane sam");
    for _ in 0..3 {
        shift(&mut gui, KeyCode::Left);
    }
    let selected = |gui: &Gui| match &gui.prompt {
        Some(crate::app::Prompt::Line { edit, .. }) => edit.selected_text().map(str::to_string),
        _ => panic!("no line prompt"),
    };
    assert_eq!(selected(&gui).as_deref(), Some("sam"));
    press(&mut gui, "bob");
    assert_eq!(
        prompt_text(&gui),
        "jane bob",
        "typing replaces the selection"
    );
    ctrl(&mut gui, 'a');
    assert_eq!(
        selected(&gui).as_deref(),
        Some("jane bob"),
        "Ctrl+A: all of it"
    );
    key(&mut gui, KeyCode::Right);
    // The mouse on the command bar: a drag selects, a double click
    // picks the word under it.
    // Frames a sixtieth of a second apart, as a screen's are: the
    // harness's quarter second is slower than a double click.
    let mut harness = egui_kittest::Harness::builder()
        .with_size(eframe::egui::Vec2::new(900.0, 500.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    let field = harness.get_by_label("To:").rect();
    let (left, right) = (
        eframe::egui::pos2(field.right() - 2.0, field.center().y),
        eframe::egui::pos2(field.left() + field.width() * 0.05, field.center().y),
    );
    let button = |harness: &mut egui_kittest::Harness<'_, Gui>, pos, pressed| {
        harness.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    };
    harness.event(Event::PointerMoved(left));
    button(&mut harness, left, true);
    harness.run();
    for step in 1..=4 {
        let x = left.x + (right.x - left.x) * step as f32 / 4.0;
        harness.event(Event::PointerMoved(eframe::egui::pos2(x, left.y)));
        harness.run();
    }
    button(&mut harness, right, false);
    harness.run();
    let dragged = selected(harness.state());
    assert!(
        dragged
            .as_deref()
            .is_some_and(|t| t.ends_with("bob") && t.len() > 3),
        "a drag selects: {dragged:?}"
    );
    // Copy takes the selection, not the line.
    harness.event(Event::Copy);
    let mut copied = Vec::new();
    for _ in 0..3 {
        harness.step();
        copied.extend(
            harness
                .output()
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                }),
        );
    }
    assert_eq!(copied, [dragged.clone().unwrap()]);
    // A double click on the last word.
    let near_end = eframe::egui::pos2(field.left() + 150.0, field.center().y);
    let gui = harness.state_mut();
    let Some(crate::app::Prompt::Line { edit, .. }) = &mut gui.prompt else {
        panic!("no line prompt");
    };
    edit.set("jane bob");
    harness.event(Event::PointerMoved(near_end));
    harness.step();
    for _ in 0..2 {
        button(&mut harness, near_end, true);
        harness.step();
        button(&mut harness, near_end, false);
        harness.step();
    }
    let word = selected(harness.state());
    assert!(
        matches!(word.as_deref(), Some("jane") | Some("bob")),
        "a double click picks a word: {word:?}"
    );

    // The filter bar: Ctrl+A and a key replace its words.
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "lunch");
    ctrl(&mut gui, 'a');
    press(&mut gui, "t");
    assert_eq!(gui.quick.filter.edit.buf, "t");
    shift(&mut gui, KeyCode::Home);
    key(&mut gui, KeyCode::Backspace);
    assert_eq!(gui.quick.filter.edit.buf, "");
    // The palette: Shift+Left and Backspace take back the last two.
    key(&mut gui, KeyCode::Esc);
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('P'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    )]);
    press(&mut gui, "prefer");
    shift(&mut gui, KeyCode::Left);
    shift(&mut gui, KeyCode::Left);
    key(&mut gui, KeyCode::Backspace);
    assert_eq!(gui.palette.as_ref().unwrap().query.buf, "pref");
}

/// Asked 2026-12-08: Edit's Undo and Find… said nothing of what they
/// do. Undo names the change it takes back (and is off with nothing
/// to undo), and Find is Search…, saying on hover what it searches.
#[test]
fn the_edit_menu_says_what_undo_and_search_do() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (_dir, gui) = fixture(&["one", "two"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    let item = |harness: &egui_kittest::Harness<'_, Gui>, label: &str| {
        harness
            .query_all_by_label_contains(label)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
            })
            .map(|n| n.accesskit_node().is_disabled())
    };
    harness.get_by_label("Edit").click();
    harness.run();
    assert_eq!(item(&harness, "Undo"), Some(true), "nothing to undo yet");
    assert_eq!(item(&harness, "Search…"), Some(false));
    // A delete, in a window of its own (the open menu would take the
    // click that opens it again).
    let (_dir2, mut gui) = fixture(&["one", "two"]);
    press(&mut gui, "d");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    harness.get_by_label("Edit").click();
    harness.run();
    assert_eq!(
        item(&harness, "Undo delete"),
        Some(false),
        "names the change"
    );
}

/// The index's right-click menu offers Copy body: the message under
/// the pointer, selected and copied, without opening it.
#[test]
fn the_row_menu_copies_the_body() {
    use eframe::egui::OutputCommand;
    use egui_kittest::kittest::Queryable as _;
    let (_dir, gui) = fixture(&["one", "two"]);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    harness.get_by_label_contains("two").click_secondary();
    harness.run();
    harness.get_by_label("Copy body").click();
    let mut copied = Vec::new();
    for _ in 0..4 {
        harness.step();
        copied.extend(
            harness
                .output()
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    OutputCommand::CopyText(text) => Some(text.clone()),
                    _ => None,
                }),
        );
    }
    assert_eq!(copied, ["body of two\n"]);
    assert!(matches!(harness.state().mode, Mode::Index), "not opened");
}

/// A file chooser request the portal never answers does not hold the
/// slot for good: soon after, a second one is told the first is open;
/// past the wait, it starts over.
#[test]
fn a_stuck_file_chooser_gives_way() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let mut gui = compose_menu(dir.path());
    let (_tx, rx) = std::sync::mpsc::channel();
    gui.chooser = Some(crate::chooser::Asking {
        answer: rx,
        asked: std::time::Instant::now(),
        withdraw: Default::default(),
    });
    gui.choose_files();
    assert_eq!(
        gui.notice().unwrap().text(),
        "the file chooser is open already"
    );

    let (_tx, rx) = std::sync::mpsc::channel();
    let long_ago = std::time::Instant::now() - std::time::Duration::from_secs(60);
    gui.chooser = Some(crate::chooser::Asking {
        answer: rx,
        asked: long_ago,
        withdraw: Default::default(),
    });
    gui.choose_files();
    assert_eq!(
        gui.notice().unwrap().text(),
        "the file chooser never answered; asking again"
    );
    let asking = gui.chooser.as_ref().expect("a new request is out");
    assert!(asking.asked.elapsed() < std::time::Duration::from_secs(5));
}

/// The Preferences file is TOML that loads back to what was saved,
/// whatever the values hold; it was once written with Rust's escapes,
/// which TOML does not read for a control character.
#[test]
fn the_preferences_file_loads_back() {
    let gui = rmut_core::config::Gui {
        size: Some(13.3),
        proportional: Some(true),
        font: Some("/fonts/odd \"name\"\u{7}.ttf".into()),
        terminal: Some("foot -e".into()),
        ..Default::default()
    };
    let text = crate::app::prefs_toml(&gui);
    assert!(text.contains("size = 13.3\n"), "{text}");
    let back: rmut_core::config::Gui = toml::from_str(&text).unwrap();
    assert_eq!(back.size, Some(13.3));
    assert_eq!(back.proportional, Some(true));
    assert_eq!(back.font, gui.font);
    assert_eq!(back.terminal, gui.terminal);
    assert_eq!(back.html, None);
}

fn ctrl_shift_k() -> KeyEvent {
    KeyEvent::new(KeyCode::Char('K'), KeyModifiers::CONTROL)
}

fn shown_subjects(gui: &Gui) -> Vec<String> {
    gui.session
        .visible
        .iter()
        .map(|&i| gui.session.msgs[i].env.subject.clone())
        .collect()
}

/// The quick filter bar: Ctrl+Shift+K gives it the keyboard, typing
/// narrows the index as it goes (sender or subject, every word),
/// Enter hands the keys back to the index with the filter kept, and
/// Esc empties it and then leaves.
#[test]
fn the_quick_filter_narrows_as_it_is_typed() {
    let (_dir, mut gui) = fixture(&["lunch plans", "budget", "lunch again"]);
    gui.handle_keys(vec![ctrl_shift_k()]);
    assert!(gui.quick.focused);
    press(&mut gui, "lun");
    assert_eq!(shown_subjects(&gui), ["lunch plans", "lunch again"]);
    press(&mut gui, "ch again");
    assert_eq!(shown_subjects(&gui), ["lunch again"]);
    // A sender's name finds too.
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    press(&mut gui, "sender 1");
    assert_eq!(shown_subjects(&gui), ["budget"]);
    key(&mut gui, KeyCode::Enter);
    assert!(!gui.quick.focused, "Enter: back to the index");
    assert_eq!(shown_subjects(&gui), ["budget"], "the filter kept");
    // The keys are the index's again: q is not typed.
    gui.handle_keys(vec![ctrl_shift_k()]);
    key(&mut gui, KeyCode::Esc);
    assert!(gui.quick.focused, "the first Esc empties the text");
    assert_eq!(shown_subjects(&gui).len(), 3);
    key(&mut gui, KeyCode::Esc);
    assert!(!gui.quick.focused);
    assert!(gui.session.limit.is_none());
    // A menu item is its keys for the index, never typed into the bar;
    // a click on a row takes the keyboard back too.
    gui.session.sel = 0;
    gui.handle_keys(vec![ctrl_shift_k()]);
    gui.click("j");
    assert!(!gui.quick.focused);
    gui.handle_keys(Vec::new());
    assert_eq!(gui.session.sel, 1, "j moved the cursor");
    assert!(gui.quick.filter.edit.buf.is_empty());
    gui.handle_keys(vec![ctrl_shift_k()]);
    gui.click_row(0);
    assert!(!gui.quick.focused);
    // The Mailbox menu's item and the palette's entry open it too.
    gui.click("<ctrl+K>");
    gui.handle_keys(Vec::new());
    assert!(gui.quick.focused, "the menu item");
    key(&mut gui, KeyCode::Enter);
    gui.run_pick(rmut_front::palette::Pick::Window("quick-filter"));
    assert!(gui.quick.focused, "the palette entry");
}

/// A toggle on the bar, clicked as a pointer would (found by the name
/// a screen reader hears), narrows to unread mail; the count beside
/// it says how many are left.
#[test]
fn a_quick_filter_toggle_is_a_click() {
    use egui_kittest::kittest::Queryable as _;
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    for (i, subject) in ["read one", "unread one", "read two"].iter().enumerate() {
        write_message(dir.path(), i, subject);
    }
    for i in [0, 2] {
        let from = dir.path().join("cur").join(format!("{i:04}.rmut:2,"));
        fs::rename(
            &from,
            dir.path().join("cur").join(format!("{i:04}.rmut:2,S")),
        )
        .unwrap();
    }
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    let gui = Gui::new(session, Vec::new(), false);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.run();
    harness.get_by_label("Unread").click();
    harness.run();
    assert_eq!(shown_subjects(harness.state()), ["unread one"]);
    assert!(
        harness.query_all_by_label("1 of 3").next().is_some(),
        "the count beside the bar"
    );
    harness.get_by_label("Clear filter").click();
    harness.run();
    assert_eq!(shown_subjects(harness.state()).len(), 3);
}

/// A limit set with `l` stays under the bar, and comes back when the
/// bar is emptied; a new `l` takes over from the bar.
#[test]
fn the_quick_filter_narrows_a_limit_and_gives_way_to_one() {
    let (_dir, mut gui) = fixture(&["lunch plans", "budget lunch", "lunch again", "budget"]);
    press(&mut gui, "l");
    press(&mut gui, "~s lunch");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(shown_subjects(&gui).len(), 3);
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "budget");
    assert_eq!(shown_subjects(&gui), ["budget lunch"]);
    key(&mut gui, KeyCode::Esc);
    assert_eq!(shown_subjects(&gui).len(), 3, "l's limit is back");
    press(&mut gui, "again");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(shown_subjects(&gui), ["lunch again"]);
    // l takes over: the bar lets go of its filter. (Its prompt starts
    // on the limit in place, the bar's included.)
    press(&mut gui, "l");
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )]);
    press(&mut gui, "all");
    key(&mut gui, KeyCode::Enter);
    gui.quick_sync();
    assert!(gui.quick.filter.is_empty());
    assert_eq!(shown_subjects(&gui).len(), 4);
}

/// R144: the bar's Attachments toggle keeps mail with attachments
/// only, and with In body on the words are looked for in the body
/// too, once the typing pauses.
#[test]
fn the_quick_filter_finds_attachments_and_body_text() {
    let (dir, old) = fixture(&["lunch", "budget"]);
    fs::write(
        dir.path().join("cur").join("0002.rmut:2,"),
        "From: Sam <sam@example.com>\nSubject: report\n\
         Date: Mon, 20 Mar 2024 10:00:00 +0000\nMessage-ID: <r@example.com>\n\
         Content-Type: multipart/mixed; boundary=m\n\n\
         --m\nContent-Type: text/plain\n\nsee attached\n\
         --m\nContent-Type: application/pdf\nContent-Disposition: attachment\n\nPDF\n--m--\n",
    )
    .unwrap();
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    drop(old);
    let mut gui = Gui::new(session, Vec::new(), false);
    gui.quick_toggle(crate::app::Toggle::Attachments);
    assert_eq!(shown_subjects(&gui), ["report"]);
    gui.quick_toggle(crate::app::Toggle::Attachments);
    // "of" is in two bodies ("body of lunch") and no subject.
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "of");
    assert_eq!(shown_subjects(&gui).len(), 0, "not in a subject");
    key(&mut gui, KeyCode::Backspace);
    key(&mut gui, KeyCode::Backspace);
    gui.quick_toggle(crate::app::Toggle::Body);
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "of");
    let now = std::time::Instant::now();
    assert!(
        gui.quick_tick(now).is_some(),
        "waits for the typing to pause"
    );
    gui.quick_tick(now + std::time::Duration::from_secs(1));
    assert_eq!(shown_subjects(&gui).len(), 2, "found in the bodies");
}

/// On IMAP, In body asks the server before the limit is set. The
/// limit unchanged meanwhile was taken for `l` taking over: the bar
/// emptied itself, the late answer then set its limit anyway, and the
/// clear button, with nothing on the bar, could not take it off. The
/// bar keeps its words while the server is out, an answer it no
/// longer wants is dropped, and clearing shows everything again.
#[test]
fn the_quick_filter_waits_for_a_body_search() {
    let (dir, old) = fixture(&["lunch", "budget"]);
    let (session, _) = open_here(dir.path(), Config::default()).unwrap();
    drop(old);
    let mut gui = Gui::new(session, Vec::new(), false);
    let server = rmut_session::testing::answered_by_hand(&mut gui.session);
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "of");
    gui.quick_toggle(crate::app::Toggle::Body);
    assert_eq!(server.body_search().as_deref(), Some("of"));
    gui.quick_sync();
    assert_eq!(
        gui.quick.filter.edit.buf, "of",
        "the words stay while the server is out"
    );
    assert!(gui.quick.filter.body);
    server.fail();
    gui.session.poll_network();
    gui.quick_sync();
    assert_eq!(shown_subjects(&gui).len(), 2, "found in the bodies");
    assert_eq!(gui.quick.filter.edit.buf, "of");
    gui.quick_clear();
    assert_eq!(shown_subjects(&gui).len(), 2);
    assert!(
        gui.session.limit.is_none(),
        "the clear button takes the limit off"
    );

    // Body off again before the answer: the answer is not wanted.
    gui.handle_keys(vec![ctrl_shift_k()]);
    press(&mut gui, "lunch");
    gui.quick_toggle(crate::app::Toggle::Body);
    assert_eq!(server.body_search().as_deref(), Some("lunch"));
    gui.quick_sync();
    gui.quick_toggle(crate::app::Toggle::Body);
    assert_eq!(shown_subjects(&gui), ["lunch"]);
    server.fail();
    gui.session.poll_network();
    gui.quick_sync();
    gui.quick_clear();
    assert!(gui.session.limit.is_none(), "the stale answer set no limit");
    assert_eq!(shown_subjects(&gui).len(), 2);
}

/// The classic look is mutt's screen: no bar, and Ctrl+Shift+K is
/// left to the keymap.
#[test]
fn the_classic_look_has_no_quick_filter() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    write_message(dir.path(), 0, "one");
    let config: Config = toml::from_str("[gui]\nlook = \"classic\"\n").unwrap();
    let (session, _) = open_here(dir.path(), config).unwrap();
    let mut gui = Gui::new(session, Vec::new(), false);
    assert!(!gui.quick_shown());
    gui.handle_keys(vec![ctrl_shift_k()]);
    assert!(!gui.quick.focused);
}

/// One frame through a plain context, with these events: what the
/// window asked of the platform (the viewport commands).
fn frame_commands(
    ctx: &eframe::egui::Context,
    gui: &mut Gui,
    events: Vec<eframe::egui::Event>,
) -> Vec<eframe::egui::ViewportCommand> {
    use eframe::egui::{Pos2, RawInput, Rect, Vec2};
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
            events,
            ..Default::default()
        },
        |ui| gui.frame(ui),
    );
    output.textures_delta.clear();
    output
        .viewport_output
        .into_values()
        .flat_map(|v| v.commands)
        .collect()
}

fn prompt_text(gui: &Gui) -> String {
    match &gui.prompt {
        Some(crate::app::Prompt::Line { edit, .. }) => edit.buf.clone(),
        _ => panic!("no line prompt"),
    }
}

/// A paste (Ctrl+V, which egui-winit turns into `Event::Paste` with
/// no key) goes into the open prompt, a copied list of addresses
/// joined at To, in order with what was typed in the same frame; and
/// in the index it is no keys at all: "dq" deletes and quits nothing.
#[test]
fn a_paste_goes_into_the_prompt_and_never_runs_as_keys() {
    use eframe::egui::Event;
    let (_dir, mut gui) = fixture(&["one", "two"]);
    let ctx = eframe::egui::Context::default();
    frame_copies(&ctx, &mut gui, vec![Event::Paste("dq".into())]);
    assert!(!gui.quit);
    assert!(gui.prompt.is_none());
    assert!(gui.session.msgs.iter().all(|m| !m.env.file.flags.deleted));
    press(&mut gui, "m");
    frame_copies(
        &ctx,
        &mut gui,
        vec![Event::Paste("jane@example.com\nsam@example.com\n".into())],
    );
    assert_eq!(prompt_text(&gui), "jane@example.com, sam@example.com");
    frame_copies(
        &ctx,
        &mut gui,
        vec![
            Event::Text(", ".into()),
            Event::Paste("alex".into()),
            Event::Text("@".into()),
            Event::Paste("example.com".into()),
        ],
    );
    assert_eq!(
        prompt_text(&gui),
        "jane@example.com, sam@example.com, alex@example.com"
    );
    // The middle button pastes the primary selection the same way.
    key(&mut gui, KeyCode::Esc);
    press(&mut gui, "m");
    frame_copies(
        &ctx,
        &mut gui,
        vec![Event::MiddleClickPaste {
            pos: eframe::egui::Pos2::new(10.0, 10.0),
            text: "sam@example.com".into(),
        }],
    );
    assert_eq!(prompt_text(&gui), "sam@example.com");
}

/// Shift+Insert and Ctrl+Shift+V, which egui-winit takes for paste
/// only on Windows, ask for the clipboard while a line is open, and
/// are left to the keymap in the index.
#[test]
fn shift_insert_and_ctrl_shift_v_ask_for_the_clipboard() {
    use eframe::egui::{Event, Key, Modifiers, ViewportCommand};
    let chord = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let (_dir, mut gui) = fixture(&["one"]);
    let ctx = eframe::egui::Context::default();
    let asked = |gui: &mut Gui, event: Event| {
        frame_commands(&ctx, gui, vec![event]).contains(&ViewportCommand::RequestPaste)
    };
    assert!(!asked(&mut gui, chord(Key::Insert, Modifiers::SHIFT)));
    press(&mut gui, "m");
    assert!(asked(&mut gui, chord(Key::Insert, Modifiers::SHIFT)));
    assert!(asked(
        &mut gui,
        chord(Key::V, Modifiers::CTRL | Modifiers::SHIFT)
    ));
    assert_eq!(prompt_text(&gui), "", "the chord typed nothing");
}

/// Ctrl+C and Ctrl+X (egui's `Copy` and `Cut`, no key) at a prompt:
/// a prompt line has no selection, so the whole line is copied, and
/// Ctrl+X empties it too. The same in the quick filter bar and the
/// palette, where a paste types as well.
#[test]
fn copy_and_cut_take_the_prompt_line() {
    use eframe::egui::Event;
    let (_dir, mut gui) = fixture(&["lunch plans", "budget"]);
    let ctx = eframe::egui::Context::default();
    press(&mut gui, "m");
    press(&mut gui, "jane@example.com");
    let copied = frame_copies(&ctx, &mut gui, vec![Event::Copy]);
    assert_eq!(copied, ["jane@example.com"]);
    assert_eq!(prompt_text(&gui), "jane@example.com");
    let cut = frame_copies(&ctx, &mut gui, vec![Event::Cut]);
    assert_eq!(cut, ["jane@example.com"]);
    assert_eq!(prompt_text(&gui), "");
    key(&mut gui, KeyCode::Esc);
    // The quick filter bar.
    gui.handle_keys(vec![ctrl_shift_k()]);
    assert!(gui.quick.focused);
    frame_copies(&ctx, &mut gui, vec![Event::Paste("lunch\n".into())]);
    assert_eq!(gui.quick.filter.edit.buf, "lunch");
    assert_eq!(shown_subjects(&gui), ["lunch plans"]);
    assert_eq!(frame_copies(&ctx, &mut gui, vec![Event::Cut]), ["lunch"]);
    assert_eq!(gui.quick.filter.edit.buf, "");
    assert_eq!(shown_subjects(&gui).len(), 2);
    key(&mut gui, KeyCode::Enter);
    // The palette.
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('P'),
        KeyModifiers::CONTROL,
    )]);
    frame_copies(&ctx, &mut gui, vec![Event::Paste("prefer".into())]);
    assert_eq!(gui.palette.as_ref().unwrap().query.buf, "prefer");
    assert_eq!(frame_copies(&ctx, &mut gui, vec![Event::Copy]), ["prefer"]);
}

/// R129: a pointer action runs by queueing its keys, and with a
/// prompt open they went into it: Message › Reply at To typed an `r`,
/// a double click on a row (Enter) answered the prompt, a click moved
/// the selection under it. Now the menus' key items are off while a
/// prompt is open and a click that queues keys is refused with a note.
#[test]
fn a_click_never_types_into_an_open_prompt() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (_dir, mut gui) = fixture(&["one", "two"]);
    press(&mut gui, "m");
    press(&mut gui, "jane");
    let ctx = eframe::egui::Context::default();
    gui.click("r");
    frame_commands(&ctx, &mut gui, Vec::new());
    assert_eq!(prompt_text(&gui), "jane", "nothing typed");
    gui.click("<enter>");
    frame_commands(&ctx, &mut gui, Vec::new());
    assert_eq!(prompt_text(&gui), "jane", "nothing answered");
    let sel = gui.session.sel;
    gui.click_row(1 - sel);
    assert_eq!(gui.session.sel, sel, "the selection stays under the prompt");
    assert_eq!(
        gui.notice().unwrap().text(),
        "answer the prompt first (Esc cancels it)"
    );
    // The menus say so: their key items are off, the window's own
    // chrome (About) is not.
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    let disabled = |harness: &egui_kittest::Harness<'_, Gui>, label: &str| {
        harness
            .query_all_by_label_contains(label)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
            })
            .expect(label)
            .accesskit_node()
            .is_disabled()
    };
    harness.get_by_label("Message").click();
    harness.run();
    assert!(disabled(&harness, "Reply"), "Reply off under a prompt");
    // Esc closes the menu and cancels the prompt; the menus are back.
    for _ in 0..2 {
        harness.key_press(eframe::egui::Key::Escape);
        harness.run();
    }
    assert!(harness.state().prompt.is_none());
    harness.get_by_label("Mailbox").click();
    harness.run();
    assert!(!disabled(&harness, "Open…"));
    // The window's own chrome stays on under a prompt.
    harness.key_press(eframe::egui::Key::Escape);
    harness.run();
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE)]);
    harness.run();
    assert!(harness.state().prompt.is_some());
    harness.get_by_label("Mailbox").click();
    harness.run();
    assert!(disabled(&harness, "Open…"));
    assert!(!disabled(&harness, "Preferences…"), "chrome stays on");
}

/// R129: with the palette open, a click that queues keys typed them
/// into its query (it has no backdrop, the menu bar stays live). A
/// click elsewhere closes the palette, as it closes any popup, and the
/// keys run.
#[test]
fn a_click_closes_the_palette_and_runs() {
    let (_dir, mut gui) = fixture(&["one", "two"]);
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('P'),
        KeyModifiers::CONTROL,
    )]);
    assert!(gui.palette.is_some());
    let sel = gui.session.sel;
    gui.click(if sel == 0 { "j" } else { "k" });
    frame_commands(&eframe::egui::Context::default(), &mut gui, Vec::new());
    assert!(gui.palette.is_none(), "the palette closed");
    assert_ne!(gui.session.sel, sel, "and the key moved the cursor");
}

/// R130: at an address prompt the window suggests as you type, from
/// the second letter: the aliases and the people written to, in the
/// command bar's list, without a Tab; Tab then takes the first.
#[test]
fn an_address_prompt_suggests_as_you_type() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    let now = rmut_core::addresses::now();
    let mut history = rmut_core::addresses::History::default();
    history.record("Petr Novák", "petr@example.com", now);
    history.record("Sam Doe", "sam@example.com", now);
    history
        .save(&gui.session.config.address_history_path().unwrap(), now)
        .unwrap();
    press(&mut gui, "m");
    press(&mut gui, "n");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    assert!(
        harness
            .query_by_label("Petr Novák <petr@example.com>")
            .is_none(),
        "not from one letter"
    );
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE)]);
    harness.run();
    assert!(
        harness
            .query_by_label("Petr Novák <petr@example.com>")
            .is_some(),
        "suggested at \"no\""
    );
    assert!(
        harness
            .query_by_label("Sam Doe <sam@example.com>")
            .is_none()
    );
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)]);
    harness.run();
    assert_eq!(
        prompt_text(harness.state()),
        "Petr Novák <petr@example.com>"
    );
    // Not at a prompt that takes no address.
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)]);
    harness
        .state_mut()
        .handle_keys(vec![KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE)]);
    for c in "no".chars() {
        harness
            .state_mut()
            .handle_keys(vec![KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)]);
    }
    harness.run();
    assert!(
        harness
            .query_by_label("Petr Novák <petr@example.com>")
            .is_none()
    );
}

/// R142: with suggestions on the bar, Down takes the first and the
/// arrows then step them both ways, Shift+Tab backwards; with none up
/// the arrows are the history's.
#[test]
fn the_arrows_step_the_suggestions() {
    let (_dir, mut gui) = fixture(&["one"]);
    let now = rmut_core::addresses::now();
    let mut history = rmut_core::addresses::History::default();
    history.record("Sam Doe", "sam@example.com", now);
    history.record("Sam Roe", "samr@example.com", now);
    history
        .save(&gui.session.config.address_history_path().unwrap(), now)
        .unwrap();
    press(&mut gui, "m");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    let key = |harness: &mut egui_kittest::Harness<Gui>, code, mods| {
        harness
            .state_mut()
            .handle_keys(vec![KeyEvent::new(code, mods)]);
        harness.run();
        prompt_text(harness.state())
    };
    key(&mut harness, KeyCode::Char('s'), KeyModifiers::NONE);
    key(&mut harness, KeyCode::Char('a'), KeyModifiers::NONE);
    let first = key(&mut harness, KeyCode::Down, KeyModifiers::NONE);
    assert!(first.starts_with("Sam "), "Down took a suggestion: {first}");
    let second = key(&mut harness, KeyCode::Down, KeyModifiers::NONE);
    assert!(second.starts_with("Sam ") && second != first, "{second}");
    assert_eq!(key(&mut harness, KeyCode::Up, KeyModifiers::NONE), first);
    assert_eq!(key(&mut harness, KeyCode::Tab, KeyModifiers::SHIFT), second);
}

/// R131: Alt+a at To makes an alias of the suggestion the bar shows
/// for a half-typed word, and gives the To line back as it was.
#[test]
fn alt_a_aliases_the_suggestion() {
    let (dir, mut gui) = fixture(&["one"]);
    let aliases = dir.path().join("aliases");
    gui.session.config.mail.alias_file = Some(aliases.display().to_string());
    let now = rmut_core::addresses::now();
    let mut history = rmut_core::addresses::History::default();
    history.record("Petr Novák", "petr@example.com", now);
    history
        .save(&gui.session.config.address_history_path().unwrap(), now)
        .unwrap();
    let ctx = eframe::egui::Context::default();
    press(&mut gui, "m");
    press(&mut gui, "nov");
    frame_commands(&ctx, &mut gui, Vec::new());
    gui.handle_keys(vec![KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT)]);
    assert!(
        matches!(&gui.prompt, Some(crate::app::Prompt::Line { label, .. }) if label == "Alias as: ")
    );
    assert_eq!(prompt_text(&gui), "petr");
    key(&mut gui, KeyCode::Enter);
    assert_eq!(prompt_text(&gui), "nov", "the To line back");
    assert!(
        fs::read_to_string(&aliases)
            .unwrap()
            .contains("alias petr Petr Novák <petr@example.com>")
    );
    assert_eq!(
        gui.notice().unwrap().text(),
        "added: alias petr Petr Novák <petr@example.com>"
    );
}

/// R132: in the recall list d marks a draft and moves on, and leaving
/// asks to purge the marked ones; Enter is yes.
#[test]
fn the_recall_list_deletes_drafts() {
    let (dir, mut gui) = fixture(&["one"]);
    let drafts = dir.path().join("Drafts");
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(drafts.join(sub)).unwrap();
    }
    for i in 0..2 {
        fs::write(
            drafts.join(format!("cur/{i}.x:2,D")),
            format!("To: jane@example.com\nSubject: draft {i}\n\nbody\n"),
        )
        .unwrap();
    }
    gui.open_postponed();
    assert!(
        matches!(gui.mode, Mode::Postponed { .. }),
        "two drafts: the list"
    );
    press(&mut gui, "d");
    let Mode::Postponed { sel, deleted, .. } = &gui.mode else {
        panic!("still the list");
    };
    assert_eq!((*sel, deleted.as_slice()), (1, &[true, false][..]));
    press(&mut gui, "q");
    assert!(
        matches!(&gui.prompt, Some(crate::app::Prompt::Key { question, .. }) if question == "Purge 1 deleted draft(s)?")
    );
    key(&mut gui, KeyCode::Enter);
    let left = fs::read_dir(drafts.join("cur")).unwrap().count();
    assert_eq!(left, 1, "one draft purged");
    assert_eq!(gui.notice().unwrap().text(), "1 postponed draft deleted");
}

/// The embedded nvim gets a paste (as `nvim_paste`), and Ctrl+C,
/// which egui sends as `Copy` alone: without it, `:wq` would be typed
/// into the text and nvim would never leave. Skipped where nvim is
/// not installed.
#[test]
fn the_embedded_nvim_takes_paste_and_ctrl_c() {
    use eframe::egui::{Event, Key, Modifiers};
    if std::process::Command::new("nvim")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let (dir, mut gui) = fixture(&["one"]);
    let file = dir.path().join("draft.txt");
    fs::write(&file, "").unwrap();
    let nvim = crate::nvim::Embedded::start_with(&["--clean"], &file, 60, 15, || {}).unwrap();
    gui.editor = Some((
        crate::app::Editor::Nvim(nvim),
        crate::app::PendingEdit::File,
    ));
    gui.mode = Mode::NvimEdit;
    let ctx = eframe::egui::Context::default();
    frame_copies(&ctx, &mut gui, vec![Event::Paste("pasted\nlines".into())]);
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame_copies(
        &ctx,
        &mut gui,
        vec![Event::Text("o".into()), Event::Text("more".into())],
    );
    // nvim takes Ctrl+C for an interrupt as well, which throws away
    // the keys still waiting with it: a person's keys come apart.
    let settle = |gui: &mut Gui| {
        for _ in 0..10 {
            frame_copies(&ctx, gui, Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    settle(&mut gui);
    frame_copies(&ctx, &mut gui, vec![Event::Copy]);
    settle(&mut gui);
    frame_copies(&ctx, &mut gui, vec![Event::Text(":wq".into()), enter]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while gui.editor.is_some() && std::time::Instant::now() < deadline {
        frame_copies(&ctx, &mut gui, Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        gui.editor.is_none(),
        "nvim left on :wq after Ctrl+C: {:?} {:?}",
        fs::read_to_string(&file),
        gui.notice()
    );
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("pasted\nlines"), "{text:?}");
    assert!(text.contains("more"), "{text:?}");
}

/// R135: the Mailbox menu's "Learn addresses from sent mail" runs
/// learn-addresses, which has no key; with the history off the item
/// is off.
#[test]
fn the_mailbox_menu_learns_addresses() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (dir, mut gui) = fixture(&["one"]);
    let sent = dir.path().join("Sent");
    for sub in ["cur", "new", "tmp"] {
        std::fs::create_dir_all(sent.join(sub)).unwrap();
    }
    std::fs::write(
        sent.join("cur/1.x:2,S"),
        "From: me@example.com\nTo: Jane Doe <jane@example.com>\nSubject: s1\n\
         Date: Mon, 2 Mar 2026 10:00:00 +0000\nMessage-ID: <s1@example.com>\n\nbody\n",
    )
    .unwrap();
    gui.session.config.mail.sent = Some(sent.display().to_string());
    let label = "Learn addresses from sent mail";
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    harness.get_by_label("Mailbox").click();
    harness.run();
    harness.get_by_label(label).click();
    harness.run();
    // The window's frames take the answer in (a local folder may be
    // read before the first one).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while harness.state().session.learning() {
        assert!(std::time::Instant::now() < deadline, "never done");
        std::thread::sleep(std::time::Duration::from_millis(10));
        harness.run();
    }
    let said = harness.state().notice().unwrap().text().to_string();
    assert!(said.starts_with("learned 1 address(es)"), "{said}");
    let path = harness
        .state()
        .session
        .config
        .address_history_path()
        .unwrap();
    assert!(
        rmut_core::addresses::History::load(&path)
            .find("jane@example.com")
            .is_some()
    );
    harness.state_mut().session.config.mail.address_history = Some(false);
    harness.run();
    harness.get_by_label("Mailbox").click();
    harness.run();
    assert!(harness.get_by_label(label).accesskit_node().is_disabled());
}

/// R136: Q with no query_command opens the address book over the
/// history; its row says how often the address was written to, and
/// d, y forgets it, the list read again.
#[test]
fn the_address_book_forgets_in_the_window() {
    let (dir, mut gui) = fixture(&["one"]);
    // Never the user's own alias file.
    gui.session.config.mail.alias_file = Some(dir.path().join("aliases").display().to_string());
    let path = gui.session.config.address_history_path().unwrap();
    let now = rmut_core::addresses::now();
    let mut history = rmut_core::addresses::History::default();
    history.record("Sam Roe", "sam@exmaple.com", now);
    history.record("Jane Doe", "jane@example.com", now);
    history.record("Jane Doe", "jane@example.com", now);
    history.save(&path, now).unwrap();
    press(&mut gui, "Q");
    assert!(gui.prompt.is_some(), "{:?}", gui.notice());
    key(&mut gui, KeyCode::Enter);
    let Mode::Query { book } = &gui.mode else {
        panic!("the address book: {:?}", gui.notice());
    };
    assert_eq!(book.entries.len(), 2);
    assert_eq!(
        book.parts(0),
        (
            "Jane Doe".to_string(),
            "jane@example.com \u{b7} 2 sent".to_string()
        )
    );
    press(&mut gui, "j");
    press(&mut gui, "d");
    let Some(crate::app::Prompt::Key { label, .. }) = &gui.prompt else {
        panic!("d asks");
    };
    assert_eq!(label, "Forget sam@exmaple.com? (y/n): ");
    press(&mut gui, "y");
    assert!(gui.prompt.is_none());
    let Mode::Query { book } = &gui.mode else {
        panic!("the address book stays");
    };
    assert_eq!(book.entries.len(), 1);
    assert!(
        rmut_core::addresses::History::load(&path)
            .find("sam@exmaple.com")
            .is_none()
    );
}

/// R137: F1 opens the help over the index and Esc brings the index
/// back; over an open prompt the prompt waits and comes back too. In
/// the help, a click on the tree opens a page, `/` searches, Back
/// returns; the menu's Rmut Help opens it as well. The window's own
/// pages (its screens, its keys) all resolve.
#[test]
fn the_help_opens_on_f1_and_gives_the_screen_back() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    key(&mut gui, KeyCode::F(1));
    let Mode::Guide { view, .. } = &gui.mode else {
        panic!("the help");
    };
    // R149: on the index, where everyone starts, the welcome page
    // (R138 opened the index's key table, a wall of keys for a first
    // look).
    assert_eq!(gui.guide.pages.pages[view.page].id, "start-welcome");
    assert_eq!(gui.guide.pages.problems(), Vec::<String>::new());
    assert!(gui.guide.pages.find("keys-compose").is_some());
    key(&mut gui, KeyCode::Esc);
    assert!(matches!(gui.mode, Mode::Index));
    // Over a prompt: the prompt waits.
    press(&mut gui, "l");
    assert!(gui.prompt.is_some());
    key(&mut gui, KeyCode::F(1));
    assert!(gui.prompt.is_none(), "the help has the keyboard");
    assert!(matches!(gui.mode, Mode::Guide { .. }));
    press(&mut gui, "q");
    assert!(matches!(gui.mode, Mode::Index));
    let Some(crate::app::Prompt::Line { label, .. }) = &gui.prompt else {
        panic!("the limit prompt back");
    };
    assert!(label.starts_with("Limit"), "{label}");
    key(&mut gui, KeyCode::Esc);

    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1100.0, 700.0));
    harness.run();
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label_contains("Rmut Help").click();
    harness.run();
    assert!(matches!(harness.state().mode, Mode::Guide { .. }));
    // The menu opens the welcome too: its title, and its place in the
    // tree.
    assert_eq!(harness.query_all_by_label("Welcome to rmut").count(), 2);
    // The tree follows the open page (About, at its end): the page
    // above it is in view.
    harness.state_mut().open_guide("about-help");
    harness.run();
    assert_eq!(harness.query_all_by_label("About this help").count(), 2);
    harness.get_by_label("The window's files").click();
    harness.run();
    let page_id = |h: &egui_kittest::Harness<'_, Gui>| match &h.state().mode {
        Mode::Guide { view, .. } => h.state().guide.pages.pages[view.page].id.clone(),
        _ => panic!("the help"),
    };
    assert_eq!(page_id(&harness), "ref-window-files");
    let state = harness.state_mut();
    press(state, "/mouse");
    key(state, KeyCode::Enter);
    harness.run();
    assert_eq!(page_id(&harness), "keys-window");
    harness.get_by_label("Back").click();
    harness.run();
    assert_eq!(page_id(&harness), "ref-window-files");
}

/// R138: F1 opens the page for what is on screen: a pattern prompt
/// the patterns, the compose menu its keys; each Preferences row with a
/// setting links to an entry that is there, and a click on one closes
/// the dialog and opens the help on it.
#[test]
fn f1_opens_the_page_for_what_is_on_screen() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one"]);
    let page_of = |gui: &Gui| match &gui.mode {
        Mode::Guide { view, .. } => gui.guide.pages.pages[view.page].id.clone(),
        _ => panic!("the help"),
    };
    press(&mut gui, "l");
    key(&mut gui, KeyCode::F(1));
    assert_eq!(page_of(&gui), "ref-patterns");
    key(&mut gui, KeyCode::Esc);
    key(&mut gui, KeyCode::Esc);
    assert!(gui.prompt.is_none());
    for (row, page) in [
        ("Look", "ref-window-configuration"),
        ("Window", "ref-window-the-window"),
        ("Images", "ref-window-configuration"),
        ("Terminal", "ref-window-configuration"),
    ] {
        gui.open_guide("about-help");
        let target = crate::prefs_view::doc_of(row).unwrap();
        let at = gui.guide.pages.target(0, target);
        assert!(at.is_some(), "{row}: {target}");
        assert_eq!(gui.guide.pages.pages[at.unwrap().0].id, page);
        gui.close_guide();
    }
    gui.prefs = Some(crate::app::Prefs::from_config(&gui.session.config));
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1100.0, 700.0));
    harness.run();
    harness.get_by_label("Look").click();
    harness.run();
    harness.run();
    assert!(harness.state().prefs.is_none(), "the dialog closed");
    let state = harness.state();
    let Mode::Guide { view, .. } = &state.mode else {
        panic!("the help");
    };
    assert_eq!(
        state.guide.pages.pages[view.page].id,
        "ref-window-configuration"
    );
    assert_eq!(view.anchor.as_deref().unwrap_or("look"), "look");
}

/// R140: a Try button leaves the help and runs its function on the
/// screen behind it (search asks for what to find); with a question
/// waiting behind the help, the buttons are off.
#[test]
fn a_try_button_runs_its_function() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (_dir, mut gui) = fixture(&["one"]);
    gui.open_guide("start-finding");
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1100.0, 900.0));
    harness.run();
    harness.query_all_by_label("Try it").next().unwrap().click();
    harness.run();
    assert!(matches!(harness.state().mode, Mode::Index), "the help left");
    let Some(crate::app::Prompt::Line { label, .. }) = &harness.state().prompt else {
        panic!("search asks");
    };
    assert!(label.to_lowercase().contains("search"), "{label}");
    // The question waits behind the help: the buttons are off.
    harness.state_mut().open_guide("start-finding");
    harness.run();
    assert!(
        harness
            .query_all_by_label("Try it")
            .all(|n| n.accesskit_node().is_disabled())
    );
}

/// R140: the command palette lists the help's pages that match after
/// its functions; Enter on one opens the help there.
#[test]
fn the_palette_finds_help_pages() {
    let (_dir, mut gui) = fixture(&["one"]);
    gui.handle_keys(vec![KeyEvent::new(
        KeyCode::Char('P'),
        KeyModifiers::CONTROL,
    )]);
    assert!(gui.palette.is_some());
    press(&mut gui, "trash");
    let entries = gui.palette_entries("trash");
    let at = entries
        .iter()
        .position(|e| matches!(e.pick, rmut_front::palette::Pick::Help(_)))
        .expect("a help page");
    assert!(
        entries[at].name.starts_with("help: "),
        "{}",
        entries[at].name
    );
    assert!(
        entries[..at]
            .iter()
            .all(|e| !matches!(e.pick, rmut_front::palette::Pick::Help(_))),
        "the functions first"
    );
    for _ in 0..at {
        key(&mut gui, KeyCode::Down);
    }
    key(&mut gui, KeyCode::Enter);
    let Mode::Guide { view, .. } = &gui.mode else {
        panic!("the help");
    };
    let rmut_front::palette::Pick::Help(target) = &entries[at].pick else {
        unreachable!()
    };
    let page = target.split('#').next().unwrap();
    assert_eq!(gui.guide.pages.pages[view.page].id, page);
}

/// R140: the welcome card's Open the help opens the help's first page,
/// and the card goes; what is new shows the releases and closes on Esc.
#[test]
fn the_start_card_welcomes_and_tells_what_is_new() {
    use egui_kittest::kittest::Queryable as _;
    use rmut_front::guide::news::{Intro, releases};
    let (_dir, mut gui) = fixture(&["one"]);
    gui.intro = Some(Intro::Welcome);
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(1100.0, 800.0));
    harness.run();
    harness.get_by_label("Welcome to rmut");
    harness.get_by_label("Open the help").click();
    harness.run();
    assert!(harness.state().intro.is_none());
    let state = harness.state();
    let Mode::Guide { view, .. } = &state.mode else {
        panic!("the help");
    };
    assert_eq!(state.guide.pages.pages[view.page].id, "start-welcome");
    harness.state_mut().close_guide();
    let news: Vec<_> = releases().into_iter().take(2).collect();
    let newest = news[0].version.clone();
    harness.state_mut().intro = Some(Intro::News(news));
    harness.run();
    harness.get_by_label_contains(&format!("rmut {newest} ("));
    let state = harness.state_mut();
    key(state, KeyCode::Esc);
    assert!(state.intro.is_none());
}

/// R140 (H9): each of the window's own palette entries is named on a
/// written page of the help, as a key or a Try button.
#[test]
fn every_window_entry_is_in_the_help() {
    use rmut_front::guide::{Block, Inline};
    let (_dir, mut gui) = fixture(&["one"]);
    gui.build_guide();
    let mut named = std::collections::HashSet::new();
    for page in &gui.guide.pages.pages {
        for block in &page.blocks {
            let inlines: Vec<&Inline> = match block {
                Block::Para(i) | Block::Note(i) => i.iter().collect(),
                Block::List { items, .. } => items.iter().flatten().collect(),
                Block::Table { head, rows } => {
                    head.iter().chain(rows.iter().flatten()).flatten().collect()
                }
                _ => Vec::new(),
            };
            for inline in inlines {
                if let Inline::Keys { name, .. } | Inline::TryIt(name) = inline {
                    named.insert(name.clone());
                }
            }
        }
    }
    let missing: Vec<&str> = crate::app::WINDOW_ENTRIES
        .iter()
        .map(|e| e.name)
        .filter(|n| !named.contains(&format!("window/{n}")))
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
}

/// R141: a menu item runs its function, not the key it was written
/// with: with `;` rebound, Tagged > Delete still deletes the tagged
/// messages through the key tag-prefix has now, and an item whose
/// function has no key left runs it by name.
#[test]
fn menu_items_follow_a_rebound_key() {
    use egui_kittest::kittest::Queryable as _;
    let (_dir, mut gui) = fixture(&["one", "two", "three"]);
    for bind in [
        ":bind index , tag-prefix",
        ":bind index ; flag",
        ":bind index V flag",
    ] {
        press(&mut gui, bind);
        key(&mut gui, KeyCode::Enter);
    }
    gui.session.msgs[2].env.tagged = true;
    gui.session.sel = 0;
    let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
    harness.set_size(eframe::egui::Vec2::new(900.0, 500.0));
    harness.run();
    harness.get_by_label("Tagged").click();
    harness.run();
    harness.get_by_label_contains("Delete").click();
    harness.run();
    harness.run();
    let flags = |gui: &Gui, i: usize| gui.session.msgs[i].env.file.flags;
    assert!(
        flags(harness.state(), 2).deleted,
        "the tagged message is deleted"
    );
    assert!(
        !flags(harness.state(), 0).flagged,
        "the menu typed ; and flagged"
    );
    assert!(!flags(harness.state(), 0).deleted);
    // show-version has no key now: Help > Version runs it by name.
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label_contains("Version").click();
    harness.run();
    harness.run();
    assert!(
        !flags(harness.state(), 0).flagged,
        "the menu typed V and flagged"
    );
    let said = harness.state().notice().map(|n| n.text().to_string());
    assert!(
        said.as_deref()
            .is_some_and(|s| s.contains(env!("CARGO_PKG_VERSION"))),
        "{said:?}"
    );
}

/// The window's copies reach the desktop's clipboard: eframe is built
/// without its default features, and without `clipboard` egui-winit
/// keeps a copy in a string of its own, so Copy body, Ctrl+C and a
/// copied URL went nowhere and a paste saw only rmut's own copies.
#[test]
fn eframe_is_built_with_the_system_clipboard() {
    let root: toml::Table =
        toml::from_str(include_str!("../../../Cargo.toml")).expect("root Cargo.toml");
    let features = root["workspace"]["dependencies"]["eframe"]["features"]
        .as_array()
        .expect("eframe features");
    assert!(
        features.iter().any(|f| f.as_str() == Some("clipboard")),
        "{features:?}"
    );
}

/// Enter on an attached message (message/rfc822) shows it as a
/// message, its header fields over its body, as mutt's view-attach
/// does (mutt_needs_mailcap says no for TYPEMESSAGE): it went to
/// mailcap, and with no entry showed the message's source.
#[test]
fn the_attachment_menu_shows_an_attached_message_as_a_message() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["cur", "new", "tmp"] {
        fs::create_dir_all(dir.path().join(sub)).unwrap();
    }
    let text = "From: jane@example.com\nTo: sam@example.com\nSubject: fwd: notes\n\
         Date: Mon, 10 Mar 2024 10:00:00 +0000\nMessage-ID: <f1@example.com>\n\
         MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n\
         --b\nContent-Type: text/plain\n\nsee attached\n\
         --b\nContent-Type: message/rfc822\n\n\
         From: sam@example.com\nSubject: the notes\n\
         Content-Type: text/plain\nX-Trace: weeded\n\nthe attached words\n--b--\n";
    fs::write(dir.path().join("cur").join("0001.x:2,S"), text).unwrap();
    let (session, warnings) = open_here(dir.path(), Config::default()).unwrap();
    assert_eq!(warnings, Vec::<String>::new());
    let mut gui = Gui::new(session, Vec::new(), false);
    press(&mut gui, "v");
    press(&mut gui, "j");
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter views the attached message")
    };
    assert!(pager.back.is_some(), "it knows its way back to the menu");
    assert!(
        pager
            .view
            .brief
            .iter()
            .any(|(name, value)| name == "Subject" && value == "the notes"),
        "{:?}",
        pager.view.brief
    );
    assert_eq!(pager.view.body.trim_end(), "the attached words");
    press(&mut gui, "q");
    let Mode::Attach { parts, .. } = &gui.mode else {
        panic!("q goes back to the menu");
    };
    // Its own part is listed under it, and opens like any other.
    let depths: Vec<usize> = parts.iter().map(|p| p.depth).collect();
    assert_eq!(depths, [0, 0, 1]);
    assert_eq!(parts[1].subject.as_deref(), Some("the notes"));
    press(&mut gui, "j");
    key(&mut gui, KeyCode::Enter);
    let Mode::Pager(pager) = &gui.mode else {
        panic!("Enter views the part inside")
    };
    assert_eq!(pager.view.body.trim_end(), "the attached words");
}
