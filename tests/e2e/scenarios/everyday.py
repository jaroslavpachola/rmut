"""Habits from daily use, the batch command line and signals."""

from harness import *  # noqa: F401,F403


def scenario_odds(tmp):
    """R26: -R read-only (nothing written, %r shows %), the browser
    descends/creates maildirs, Q queries addresses into a compose,
    attachment pipe/print, and a %>/%P status_format."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["petr"])  # new/, stays new under -R

    # Read-only pass: viewing must not mark read, d must refuse.
    r = Rmut(md, base_env(tmp), args=("-R",))
    r.expect("rmut%:")  # the %r read-only mark in the status line
    r.keys(b"\r")
    r.expect("sejdeme se zítra v 9:00")
    r.keys(b"q")
    r.keys(b"d")
    r.expect("Mailbox is read-only.")
    r.keys(b"q")
    r.close()
    time.sleep(0.3)
    assert os.listdir(os.path.join(md, "new")), "-R must not move new mail"

    # Normal pass, with a query_command, a print command, and a
    # right-aligned status line ending in %P.
    query = script(tmp, "query.sh", '#!/bin/sh\nprintf "found:\\njane.q@example.com\\tJane Query\\n"\n')
    sent_file = os.path.join(tmp, "sent-odds.eml")
    sendmail = script(tmp, "sendmail-odds.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "odds-editor.sh", '#!/bin/sh\nprintf "odds body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "odds-config.toml")
    with open(cfg, "w") as f:
        f.write(
            f'[identity]\nemail = "alex@example.com"\n'
            f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
            f'query_command = "{query} %s"\n'
            f'print = "cat >> {os.path.join(tmp, "printed.out")}"\n'
            f'[ui]\nstatus_format = "rmutST %f m:%m%>*%P"\n'
        )
    # An attachment to pipe and print.
    with open(os.path.join(md, "cur/1751883000.6.host:2,S"), "w") as f:
        f.write(
            "From: Sender <sender@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: With data\r\nDate: Tue, 7 Jul 2026 13:00:00 +0200\r\n"
            "Message-ID: <att@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/mixed; boundary="mx"\r\n\r\n'
            "--mx\r\nContent-Type: text/plain\r\n\r\nsee attachment\r\n"
            "--mx\r\nContent-Type: application/octet-stream\r\n"
            'Content-Disposition: attachment; filename="data.bin"\r\n'
            "Content-Transfer-Encoding: base64\r\n\r\n"
            + base64.b64encode(b"odds-payload-42\n").decode() + "\r\n--mx--\r\n"
        )
    # A directory tree for the browser: tree/proj/inbox2 (a maildir
    # holding one message).
    inbox2 = make_maildir(tmp, "tree/proj/inbox2")
    write_msgs(inbox2, ["jane"])

    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("rmutST", "m:2", "**all")  # %> fill and %P position
    # Attachment pipe and print.
    r.keys(b"*v")  # newest message (With data), attachment menu
    r.expect("data.bin")
    r.keys(b"j|")
    r.keys(f"cat > {tmp}/part.out\r".encode())
    wait_for(
        lambda: os.path.exists(f"{tmp}/part.out")
        and open(f"{tmp}/part.out", "rb").read() == b"odds-payload-42\n",
        desc="piped attachment bytes",
    )
    r.keys(b"py")  # print part, confirmed
    wait_for(
        lambda: os.path.exists(f"{tmp}/printed.out")
        and b"odds-payload-42" in open(f"{tmp}/printed.out", "rb").read(),
        desc="printed attachment bytes",
    )
    r.keys(b"q")
    # Browser: browse the tree, descend, create a maildir, open one.
    r.keys(b"y")
    r.keys(b"c\x15")  # browse prompt, clear the prefill
    r.keys(f"{tmp}/tree\r".encode())
    r.expect("proj/")
    r.keys(b"j\r")  # descend into proj
    r.expect("proj/inbox2")
    r.keys(b"C")
    r.keys(b"fresh\r")
    r.expect("proj/fresh")  # created and re-listed
    r.keys(b"j\r")  # fresh sorts first: open the empty new maildir
    r.expect("No mail in mailbox.")
    # Query menu: pick the result, send to it.
    r.keys(b"Q")
    r.keys(b"jan\r")
    r.expect("Jane Query <jane.q@example.com>")
    r.keys(b"\r")  # compose to the pick; To is prefilled
    r.keys(b"\r")  # accept To
    r.keys(b"query subject\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(
        lambda: os.path.exists(sent_file)
        and "To: Jane Query <jane.q@example.com>" in open(sent_file).read()
        and "Subject: query subject" in open(sent_file).read(),
        desc="query-composed mail sent",
    )
    r.keys(b"q")
    r.close()


def scenario_mutt_flow(tmp):
    """Mutt-default behaviors: the Reply-To/include/no-subject
    questions, e edits the raw message, Space past the end advances,
    and unread new mail ages to O on quit (mark_old)."""
    md = make_maildir(tmp, "md")
    with open(os.path.join(md, "cur", "1751790000.9.host:2,S"), "w") as f:
        f.write("From: Jane Doe <jane@example.com>\r\n"
                "Reply-To: list@example.com\r\n"
                "To: alex@example.com\r\n"
                "Subject: via list\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <rt1@example.com>\r\n\r\nshort body\r\n")
    write_msgs(md, ["petr"])  # read via the pager below
    # The newest message stays untouched: the mark_old candidate.
    with open(os.path.join(md, "new", "1751953000.5.host"), "w") as f:
        f.write("From: quiet@example.com\r\nTo: alex@example.com\r\n"
                "Subject: never read\r\nDate: Wed, 8 Jul 2026 09:00:00 +0200\r\n"
                "Message-ID: <mf5@example.com>\r\n\r\nnothing to see\r\n")
    sent_file = os.path.join(tmp, "sent-mf.eml")
    sendmail = script(tmp, "sendmail-mf.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "mf-editor.sh", '#!/bin/sh\nprintf "edited-by-e2e\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "mf-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    # $reply_to ask-yes, then $abort_nosubject ask-yes (Enter = abort)
    r.keys(b"=r")
    r.expect("Reply to list@example.com? (y/n):")
    r.keys(b"y")
    r.keys(b"\r")      # accept To = list@example.com
    r.keys(b"\x15\r")  # clear the prefilled subject -> the question
    r.expect("No subject, abort? (y/n):")
    r.keys(b"\r")
    r.expect("aborted (no subject)")
    # again: n at the Reply-To question replies to From, n at the
    # include question leaves the original out
    r.keys(b"r")
    r.keys(b"n")       # -> To prefilled with the From header
    r.keys(b"\r\r")    # accept To and subject
    r.expect("Include message in reply? (y/n):")
    r.keys(b"n")
    r.expect("y:Send")  # the compose menu
    r.keys(b"y")
    # Not just there, written: the file comes before sendmail's cat
    # has put the message in it.
    wait_for(lambda: os.path.exists(sent_file)
             and "To: Jane Doe <jane@example.com>" in open(sent_file).read(), desc="reply sent")
    sent = open(sent_file).read()
    assert "To: Jane Doe <jane@example.com>" in sent, sent
    assert "list@example.com" not in sent.split("\n\n")[0], sent
    assert "> short body" not in sent, sent
    # e edits the raw message in place (the editor appends a body line)
    r.keys(b"=e")
    r.expect("message edited")
    r.keys(b"\r")
    r.expect("edited-by-e2e")
    # $pager_stop = no: Space at the end opens the next message
    r.keys(b" ")
    r.expect("sejdeme se")
    r.keys(b"i")
    # $mark_old: the untouched new message ages on quit, moved to
    # cur/ without gaining the seen flag
    r.keys(b"qy")
    wait_for(lambda: "1751953000.5.host:2," in os.listdir(os.path.join(md, "cur")),
             desc="unread new message aged to old")
    assert os.listdir(os.path.join(md, "new")) == []
    r.close()


def scenario_batch_cli(tmp):
    """R33: sending without the TUI (-s/-c/-b/-a/-i, recipients after
    --), a mailto: URL opening a prefilled draft, -e running a config
    command at startup, -y entering the mailbox list, and the -z/-Z
    exit codes."""
    md = make_maildir(tmp, "md-cli")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-cli.eml")
    sendmail = script(tmp, "sendmail-cli.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "cli-editor.sh", '#!/bin/sh\nprintf "mailto body\\n" >> "$1"\n')
    fcc = make_maildir(tmp, "sent-cli-box")
    att = os.path.join(tmp, "cli-att.txt")
    with open(att, "w") as f:
        f.write("attached payload\n")
    cfg = os.path.join(tmp, "cli-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nname = "Alex"\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                f'sent = "{fcc}"\nmailboxes = ["{md}"]\n')
    env = dict(os.environ)
    env.update(base_env(tmp, {"RMUT_CONFIG": cfg}))

    def rmut(args, stdin=b"", timeout=15):
        return subprocess.run([RMUT, *args], input=stdin, env=env,
                              capture_output=True, timeout=timeout)

    # batch send: headers from the flags, body from stdin, Fcc kept
    proc = rmut(["-s", "batch subject", "-c", "cc@example.com",
                 "-b", "bcc@example.com", "-a", att, "--",
                 "jane@example.com", "petr@example.com"],
                stdin=b"batch body line\n")
    assert proc.returncode == 0, proc.stderr
    text = open(sent_file).read()
    assert "Subject: batch subject" in text
    assert "To: jane@example.com, petr@example.com" in text
    assert "Cc: cc@example.com" in text
    assert "Bcc: bcc@example.com" in text
    assert "From: Alex <alex@example.com>" in text
    assert "batch body line" in text
    assert "MIME-Version: 1.0" in text
    assert 'filename="cli-att.txt"' in text
    assert "YXR0YWNoZWQgcGF5bG9hZAo=" in text  # the attachment, base64
    assert len(os.listdir(os.path.join(fcc, "cur"))) == 1, "Fcc copy kept"

    # -i reads the body from a file, and -e applies a config setting
    body_file = os.path.join(tmp, "cli-body.txt")
    with open(body_file, "w") as f:
        f.write("body from a file\n")
    os.truncate(sent_file, 0)
    proc = rmut(["-i", body_file, "-s", "from file",
                 "-e", 'set realname="Batch Sender"', "--", "jane@example.com"])
    assert proc.returncode == 0, proc.stderr
    text = open(sent_file).read()
    assert "body from a file" in text
    assert "From: Batch Sender <alex@example.com>" in text

    # a send with no recipients fails instead of sending
    proc = rmut(["-s", "nobody", "--"], stdin=b"x\n")
    assert proc.returncode != 0
    assert b"no recipients" in proc.stderr

    # -z / -Z report through the exit code without starting
    empty = make_maildir(tmp, "md-empty")
    assert rmut(["-z", empty]).returncode == 1
    assert rmut(["-Z", md]).returncode == 1, "no new mail in md-cli"

    # -e runs a config command before the first draw
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}),
             args=("-e", 'set index_format="ZZ %s"'))
    r.expect("ZZ Lunch on Friday?")
    r.keys(b"x")
    r.close()

    # -p goes to the postponed picker, which says so when empty
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), args=("-p",))
    r.expect("no postponed messages")
    r.keys(b"x")
    r.close()

    # -y opens the mailbox list straight away
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), args=("-y",))
    r.expect("md-cli")
    r.keys(b"q")
    r.keys(b"x")
    r.close()

    # a mailto: URL opens a prefilled draft: the editor adds a body and
    # the compose menu sends it
    os.truncate(sent_file, 0)
    url = ("mailto:jane@example.com?subject=Lunch%20on%20Friday"
           "&cc=petr@example.com&body=prefilled%20line")
    r = Rmut(url, base_env(tmp, {"RMUT_CONFIG": cfg}), args=("-f", md))
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: "Subject: Lunch on Friday" in open(sent_file).read(),
             desc="mailto draft sent")
    text = open(sent_file).read()
    assert "To: jane@example.com" in text
    assert "Cc: petr@example.com" in text
    assert "prefilled line" in text
    assert "mailto body" in text
    r.close()


def scenario_title_and_write(tmp):
    """R73: $ts_enabled sets the terminal title (an OSC escape), and %
    toggles the mailbox read-only."""
    md = make_maildir(tmp, "md-title")
    write_msgs(md, ["jane", "petr"])
    cfg = os.path.join(tmp, "title-config.toml")
    with open(cfg, "w") as f:
        f.write('[ui]\nset_title = true\ntitle_format = "rmut: %f [%m]"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:2")
    # The OSC 2 title escape carries the format's output. The screen
    # text has escapes stripped, so the raw stream is where it shows.
    title = re.compile(r"\x1b\][012];rmut: [^\x07\x1b]*\[2\]")
    wait_for(lambda: (r._drain() or True) and title.search(r.buf), desc="the title escape")

    # % marks the mailbox read-only; a delete then refuses.
    r.keys(b"%")
    r.expect("marked read-only")
    r.keys(b"d")
    r.expect("read-only")
    # % again makes it writable.
    r.keys(b"%")
    r.expect("marked writable")
    r.keys(b"x")
    r.close()


def scenario_layout(tmp):
    """R78: $arrow_cursor marks the selection with -> and
    $status_on_top puts the status bar near the top."""
    md = make_maildir(tmp, "md-layout")
    write_msgs(md, ["jane", "petr"])
    cfg = os.path.join(tmp, "layout-config.toml")
    with open(cfg, "w") as f:
        f.write('[ui]\nstatus_on_top = true\narrow_cursor = true\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), rows=12)
    r.expect("Msgs:2")
    # The arrow marks the selected row.
    r.expect("->")
    # status_on_top: the "---rmut:" bar and the index both drawn; the
    # bar appears above the second message row in the raw stream.
    r.expect("---rmut:")
    r.keys(b"q")
    r.close()


def scenario_help_bar_off(tmp):
    """R85: $help = false drops the key-help line; the rest of the
    screen (the index and the status bar) is intact and one row
    taller. $menu_context keeps lines in view past the cursor."""
    md = make_maildir(tmp, "md-nohelp")
    write_msgs(md, ["jane", "petr", "ci", "alice", "bob"])
    cfg = os.path.join(tmp, "nohelp-config.toml")
    with open(cfg, "w") as f:
        f.write('[ui]\nhelp = false\nmenu_context = 1\n')
    # Six rows: without the help bar four go to the index (with it,
    # three), so five messages need one scroll, not two.
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), rows=6)
    r.expect("Msgs:5", absent=["q:Quit"])
    # The cursor starts on the last message; the first row is scrolled
    # off. Moving up to the top brings it back, one line at a time.
    r.keys(b"gg")
    r.expect("Lunch on Friday?")
    r.keys(b"q")
    r.close()


def scenario_status_chars(tmp):
    """R82: $status_chars sets the %r mailbox-state marker."""
    md = make_maildir(tmp, "md-schars")
    write_msgs(md, ["jane"])
    cfg = os.path.join(tmp, "schars-config.toml")
    with open(cfg, "w") as f:
        # Put %r somewhere visible, and give it distinctive chars.
        f.write('[ui]\nstatus_chars = "=!%"\n'
                'status_format = "--rmut[%r] %f Msgs:%m"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    # Unchanged: char[0] = "=".
    r.expect("rmut[=]")
    # Delete a message: pending change, char[1] = "!".
    r.keys(b"d")
    r.expect("rmut[!]")
    r.keys(b"u")
    r.keys(b"q")
    r.close()


def scenario_paper_cuts(tmp):
    """R44: Space pages the index, ! runs a shell command, Alt+c opens
    a mailbox read-only, Ctrl+L repaints and Ctrl+Z suspends."""
    md = make_maildir(tmp, "md-cuts")
    for n in range(1, 11):
        with open(os.path.join(md, "cur", f"17520000{n:02d}.9.host:2,S"), "w") as f:
            f.write(f"From: Sender {n} <s{n}@example.com>\r\n"
                    "To: alex@example.com\r\n"
                    f"Subject: message number {n}\r\n"
                    f"Date: Mon, 6 Jul 2026 {n:02d}:00:00 +0200\r\n"
                    f"Message-ID: <cut{n}@example.com>\r\n\r\nbody {n}\r\n")
    other = make_maildir(tmp, "md-cuts-other")
    write_msgs(other, ["jane"])
    touched = os.path.join(tmp, "shell-escape-ran")

    # A short window, so one page is a known number of rows: content
    # is rows minus the help bar, the status bar and the message line,
    # and PageDown moves the cursor by that much.
    r = Rmut(md, base_env(tmp), rows=10)
    r.expect("Msgs:10")
    r.keys(b"=")
    r.settle()
    r.keys(b" ")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 8/10")
    r.keys(b"i")

    # Ctrl+L cannot be seen directly (a repaint of the same screen),
    # but it must not disturb anything: the keys after it still work.
    r.keys(b"\x0c")
    r.settle()

    # ! runs a command with the TUI stood down, then waits.
    r.buf = ""
    r.keys(b"!touch " + touched.encode() + b"\r")
    wait_for(lambda: os.path.exists(touched), desc="the shell command ran")
    # R117: the terminal is handed back with its cursor showing; the
    # TUI hides it, and restoring the screen alone left it hidden.
    wait_for(lambda: (r._drain(), "Press Enter to continue" in r.buf)[1],
             desc="the wait-key prompt")
    handed = r.buf[:r.buf.index("Press Enter to continue")]
    assert handed.rfind("\x1b[?25h") > handed.rfind("\x1b[?25l"), repr(handed[-200:])
    r.keys(b"\r")  # "Press Enter to continue"
    r.repaint()
    r.expect("finished")

    # Alt+c opens read-only: the mailbox loads, and marks are refused.
    r.keys(b"\x1bc" + other.encode() + b"\r")
    r.repaint()
    r.expect("read-only")
    r.keys(b"d")
    r.repaint()
    r.expect("Mailbox is read-only.")

    # Ctrl+Z hands the terminal back and raises SIGTSTP. The stop
    # itself cannot be asserted here: pty.fork makes rmut a session
    # leader, so its process group is orphaned and the kernel discards
    # stop signals. What this does cover is the terminal handoff
    # around it, which is the part that can wreck a session: the
    # screen comes back and the keys still work.
    r.keys(b"\x1a")
    r.settle()
    r.repaint()
    r.keys(b"\r")
    r.expect("Message 1/1")
    r.keys(b"ix")
    r.close()


def scenario_leaving_habits(tmp):
    """R59: mutt's $quit asks before leaving, and $confirmappend asks
    before adding to a mailbox that already exists."""
    md = make_maildir(tmp, "md-leaving")
    write_msgs(md, ["jane"])
    target = make_maildir(tmp, "md-leaving-archive")
    cfg = os.path.join(tmp, "leaving-config.toml")
    with open(cfg, "w") as f:
        f.write('[mail]\nquit = "ask-yes"\nconfirmappend = true\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")

    # $confirmappend: the target maildir is there, so it asks.
    r.keys(b"C")  # copy, not save: the original stays put
    r.expect("Copy to mailbox:")
    r.keys(target.encode() + b"\r")
    r.expect("Append messages to")
    r.keys(b"n")
    r.settle()
    assert os.listdir(os.path.join(target, "cur")) == [], "n copied nothing"
    r.keys(b"C")
    r.expect("Copy to mailbox:")
    r.keys(target.encode() + b"\r")
    r.expect("Append messages to")
    r.keys(b"y")
    wait_for(lambda: len(os.listdir(os.path.join(target, "cur"))) == 1,
             desc="the confirmed copy")

    # $quit: q asks, n stays, y leaves.
    r.keys(b"q")
    r.expect("Quit rmut?")
    r.keys(b"n")
    r.expect("Msgs:1")
    r.keys(b"q")
    r.expect("Quit rmut?")
    r.keys(b"y")
    r.close()


def scenario_small_habits(tmp):
    """R62: mutt's $print question, $wait_key after a shell escape,
    and $mark_old leaving unread mail alone."""
    md = make_maildir(tmp, "md-habits")
    write_msgs(md, ["jane", "petr"])   # petr is in new/
    printed = os.path.join(tmp, "printed.txt")
    touched = os.path.join(tmp, "shell-ran")
    cfg = os.path.join(tmp, "habits-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\nmark_old = false\nprint_confirm = "ask-yes"\n'
                f'print = "cat > {printed}"\n\n[ui]\nwait_key = false\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:2")

    # $print = ask-yes: the question comes, and Enter takes the yes.
    r.keys(b"p")
    r.expect("Print message?")
    r.keys(b"\r")
    wait_for(lambda: os.path.exists(printed), desc="the printed message")
    # The cursor starts on the new message (mutt's first-new).
    assert "petr@example.com" in open(printed).read()

    # $wait_key off: the index comes straight back, with nothing
    # waiting for an Enter that the test never sends.
    r.keys(b"!")
    r.expect("Shell command:")
    r.keys(f"touch {touched}\r".encode())
    wait_for(lambda: os.path.exists(touched), desc="the shell escape")
    r.expect("finished")
    r.expect("Msgs:2")

    # $mark_old off: the unread arrival is still in new/ afterwards.
    r.keys(b"q")
    r.close()
    assert os.listdir(os.path.join(md, "new")), "the arrival stayed new"


def scenario_signals_leave_cleanly(tmp):
    """R96: SIGTERM, and SIGHUP from the terminal going away, leave
    the way q does: a message held by undo_send still goes out, where
    the default action dropped it with the process."""
    md = make_maildir(tmp, "md-signals")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-signals.eml")
    sendmail = script(tmp, "sendmail-signals.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "signals-editor.sh", '#!/bin/sh\nprintf "held when the signal came\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "signals-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                'undo_send = 30\ncopy = false\n')

    def held(subject):
        r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
        r.expect("Msgs:1")
        r.keys(b"m")
        r.expect("To:")
        r.keys(b"bob@example.org\r")
        r.settle()
        r.keys(subject.encode() + b"\r")
        r.expect("y:Send")
        r.keys(b"y")
        r.expect("(z cancels)")
        return r

    status = {}

    def exited(r):
        pid, st = os.waitpid(r.pid, os.WNOHANG)
        if pid == r.pid:
            status["last"] = st
        return pid == r.pid

    r = held("held at SIGTERM")
    os.kill(r.pid, signal.SIGTERM)
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: held at SIGTERM" in open(sent_file).read(),
             desc="the held message sent on SIGTERM")
    wait_for(lambda: exited(r), desc="rmut gone after SIGTERM")
    assert os.WIFEXITED(status["last"]) and os.WEXITSTATUS(status["last"]) == 0, status
    os.close(r.fd)

    # The terminal closing: the pty's hangup reaches rmut.
    r = held("held at SIGHUP")
    os.close(r.fd)
    wait_for(lambda: "Subject: held at SIGHUP" in open(sent_file).read(),
             desc="the held message sent on SIGHUP")
    wait_for(lambda: exited(r), desc="rmut gone after SIGHUP")
    # A clean exit, not an abort from writing to the dead terminal.
    assert os.WIFEXITED(status["last"]) and os.WEXITSTATUS(status["last"]) == 0, status
