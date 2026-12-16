"""The configuration: settings, hooks, the muttrc import, files rmut keeps."""

from harness import *  # noqa: F401,F403


def scenario_config(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "ci"])
    # A mailing-list message, for %L and %l.
    with open(os.path.join(md, "cur", "1751960000.9.host:2,S"), "w") as f:
        f.write("From: announce-bot@example.com\r\nTo: dev@lists.example.com\r\n"
                "List-Id: <dev.lists.example.com>\r\nSubject: list ping\r\n"
                "Date: Wed, 8 Jul 2026 09:00:00 +0200\r\n"
                "Message-ID: <lp@example.com>\r\n\r\none\r\ntwo\r\n")
    make_maildir(tmp, "Sent")
    cfg = os.path.join(tmp, "config.toml")
    with open(cfg, "w") as f:
        f.write(
            f"""
[identity]
name = "Alex"
email = "alex@example.com"
[mail]
mailboxes = ["{md}"]
sent = "{os.path.join(tmp, 'Sent')}"
poll_seconds = 1
new_mail_command = "echo %f:%n >> {os.path.join(tmp, 'hook.out')}"
[index]
format = "%C|%-4.4F|%l|%L|%s"
[keys.index]
sync = "w"
[macros.index]
L = "l~f jane<enter>"
"""
        )
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("1|buil|1|build-bot@example.com|CI failed on main",
             "2|Jane|5|Jane Doe|Lunch on Friday?",
             "3|anno|2|To dev|list ping")
    r.keys(b"=d")  # first message (CI), mark deleted
    r.keys(b"w")  # remapped sync; confirm the purge
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"y")
    r.expect("synced: 1 deleted")
    wait_for(
        lambda: not any("1751750100" in f for f in os.listdir(os.path.join(md, "cur"))),
        desc="deleted file removed",
    )
    # help screen opens with the index marks, shows the remapped key
    # and, after paging, the patterns
    r.keys(b"?")
    r.expect("N new", "+ only to you")
    r.expect("write changes to the maildir")
    r.keys(b"\x1b[F")  # End: the patterns block sits at the bottom
    r.expect("~p addressed to me")
    r.keys(b"q")
    # the macro replays its sequence through the limit prompt
    r.keys(b"L")
    r.expect("limit:~f jane")
    r.keys(b"l\x15\r")  # clear the limit again
    # new-mail detection: drop a message into new/ and wait for the poll
    write_msgs(md, ["petr"])
    r.expect("new mail in", "+1", timeout=8)
    # ... which also fires new_mail_command with %f/%n expanded
    hook = os.path.join(tmp, "hook.out")
    wait_for(
        lambda: os.path.exists(hook) and f"{md}:1" in open(hook).read(),
        desc="new_mail_command ran",
    )
    r.keys(b"q")
    r.close()


def scenario_sidebar(tmp):
    """R17: the sidebar lists mailboxes with counts; move, open, toggle."""
    md = make_maildir(tmp, "md")
    md2 = make_maildir(tmp, "md2")
    write_msgs(md, ["jane", "ci"])
    write_msgs(md2, ["petr"])  # lands in new/: md2 counts 1
    cfg = os.path.join(tmp, "sidebar-config.toml")
    with open(cfg, "w") as f:
        f.write(
            f"""
[mail]
mailboxes = ["{md}", "{md2}"]
poll_seconds = 1
[sidebar]
visible = true
width = 20
"""
        )
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect(">md", "md2 (1)", "Lunch on Friday?")
    r.keys(b"\x0e\x0f")  # ctrl+n highlights md2, ctrl+o opens it
    r.expect("Schůzka zítra", "[Msgs:1 New:1]")
    # Let a poll set the watch baseline in md2, then mail lands in md.
    r.settle(1.5)
    write_msgs(md, ["petr"])
    r.expect("new mail in", timeout=8)
    r.keys(b"B")     # hide the sidebar...
    r.keys(b"\x0e")  # ...then sidebar keys explain themselves
    r.expect("sidebar is hidden")
    r.keys(b"B")     # showing again repaints the whole pane fresh:
    r.expect(">md2", "md (1)")
    r.keys(b"q")
    r.close()


def scenario_sidebar_shown_by_set(tmp):
    """R117: a sidebar that starts hidden and is shown by :set lists the
    mailboxes at once; it used to stay empty until the next mailbox
    change, the list only ever built while it was visible."""
    md = make_maildir(tmp, "md")
    md2 = make_maildir(tmp, "otherbox")
    write_msgs(md, ["jane"])
    cfg = os.path.join(tmp, "sidebar-set-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[mail]
mailboxes = ["{md}", "{md2}"]
poll_seconds = 600
[sidebar]
width = 20
""")
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Lunch on Friday?")
    r.keys(b":set sidebar_visible\r")
    r.repaint()
    r.expect("otherbox")
    r.keys(b"q")
    r.close()


def scenario_mbox(tmp):
    """R15: open an mbox spool, flag/delete, write-back, new mail."""
    spool = os.path.join(tmp, "spool")
    with open(spool, "w") as f:
        f.write("From jane@example.com Mon Jul  6 10:00:00 2026\n"
                "From: Jane Doe <jane@example.com>\n"
                "Subject: spool one\nDate: Mon, 6 Jul 2026 10:00:00 +0200\n"
                "Message-ID: <s1@example.com>\nStatus: RO\n\nread already\n\n"
                "From petr@example.com Tue Jul  7 10:00:00 2026\n"
                "From: Petr Novak <petr@example.com>\n"
                "Subject: spool two\nDate: Tue, 7 Jul 2026 10:00:00 +0200\n"
                "Message-ID: <s2@example.com>\n\nfresh in the spool\n\n")
    cfg = os.path.join(tmp, "mbox-config.toml")
    with open(cfg, "w") as f:
        f.write("[mail]\npoll_seconds = 1\n")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut(spool, env)
    r.expect("Msgs:2", "New:1", "spool one", "spool two")
    r.keys(b"\r")  # newest (petr, new) opens in the pager
    r.expect("fresh in the spool")
    r.keys(b"i")
    r.keys(b"F")   # flag it: the ! mark shows in its index line
    r.expect("! Jul  7 Petr")
    r.keys(b"=d")  # first (jane), mark deleted
    r.keys(b"$")
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"y")
    r.expect("synced: 1 deleted")
    # The spool was rewritten: jane gone, petr read + flagged.
    def spool_synced():
        text = open(spool).read()
        return ("spool one" not in text and "Status: RO" in text
                and "X-Status: F" in text)
    wait_for(spool_synced, desc="mbox write-back")
    text = open(spool).read()
    assert text.startswith("From petr@example.com"), text[:60]
    # Delivery appends a message; the poll re-mirrors and announces it.
    with open(spool, "a") as f:
        f.write("From ci@example.com Wed Jul  8 10:00:00 2026\n"
                "From: build-bot@example.com\nSubject: spool three\n"
                "Date: Wed, 8 Jul 2026 10:00:00 +0200\n"
                "Message-ID: <s3@example.com>\n\njob finished\n\n")
    r.expect("new mail in", "+1", timeout=8)
    r.expect("spool three")
    r.keys(b"q")
    r.close()


def scenario_notmuch(tmp):
    """R18: X runs notmuch (stubbed here) and opens the hits as a
    read-only virtual mailbox: view and copy work, delete refuses,
    and leaving the view restores a writable mailbox."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["ci"])
    store = make_maildir(tmp, "store")  # where the "database" hits live
    write_msgs(store, ["jane", "alice"])
    bindir = os.path.join(tmp, "bin")
    os.makedirs(bindir)
    with open(os.path.join(bindir, "notmuch"), "w") as f:
        f.write(f"#!/bin/sh\nls {store}/cur/* | sort\n")
    os.chmod(os.path.join(bindir, "notmuch"), 0o755)
    dest = make_maildir(tmp, "dest")
    r = Rmut(md, base_env(tmp, {"PATH": f"{bindir}:{os.environ['PATH']}"}))
    r.expect("CI failed on main")
    r.keys(b"X")
    r.expect("Notmuch query:")
    r.keys(b"from:jane\r")
    r.expect("notmuch:", "2 matching message(s)")
    r.keys(b"\r")  # newest hit (alice) opens through the symlink
    r.expect("Count me in too!")
    r.keys(b"d")  # the virtual mailbox never writes
    r.expect("Mailbox is read-only.")
    r.keys(b"q")
    r.keys(b"C")  # copying out still works, the original is read
    r.keys(f"{dest}\r".encode())
    wait_for(
        lambda: any(os.listdir(os.path.join(dest, s)) for s in ("cur", "new")),
        desc="message copied out of the notmuch view",
    )
    # Back in a real mailbox the delete works again (read-only was
    # only the virtual view's).
    r.keys(b"c")
    r.keys(f"{md}\r".encode())
    r.keys(b"d$y")
    wait_for(
        lambda: not any(
            "1751750100" in f
            for s in ("cur", "new")
            for f in os.listdir(os.path.join(md, s))
        ),
        desc="delete works after leaving the notmuch view",
    )
    r.keys(b"q")
    r.close()


def scenario_import_muttrc(tmp):
    """--import-muttrc prints reviewable TOML (no pty needed)."""
    muttrc = os.path.join(tmp, "muttrc")
    with open(muttrc, "w") as f:
        f.write(
            "set realname = \"Jan Novak\"\n"
            "set from = alex@example.com\n"
            "set folder = ~/Mail\n"
            "set spoolfile = +inbox\n"
            "bind index \\Cd delete-message\n"
            "set imap_pass = topsecret\n"
            "macro index x \"<limit>~N<enter>\"\n"
            "set sidebar_visible = yes\n"
            "set sidebar_width = 24\n"
            "set imap_idle = yes\n"
            "set header_cache = ~/.cache/mutt\n"
        )
    proc = subprocess.run(
        [RMUT, "--import-muttrc", muttrc],
        capture_output=True, text=True, timeout=10,
    )
    assert proc.returncode == 0, proc.stderr
    out = proc.stdout
    assert 'name = "Jan Novak"' in out
    assert 'email = "alex@example.com"' in out
    assert 'mailboxes = ["~/Mail/inbox"]' in out
    assert 'delete = "ctrl+d"' in out
    assert "macro index x" in out  # surfaced as a comment
    assert "topsecret" not in out  # passwords never leak
    assert "(redacted)" in out
    # R57: what rmut has is imported, and what it answers its own way
    # says so rather than reading as a hole.
    assert "[sidebar]" in out and "width = 24" in out, out
    assert "rmut IDLEs whenever the server offers it" in out, out
    assert "# rmut does these its own way:" in out, out
    not_imported = out.split("# not imported:")[-1] if "# not imported:" in out else ""
    assert "sidebar_visible" not in not_imported, out
    assert "header_cache" not in not_imported, out

    # The parity fixture: the muttrc the roadmap measures itself
    # against. What it still cannot carry is the list the next round
    # works from, so the count is a ratchet and not a claim.
    parity = os.path.join(E2E, "muttrc-parity.rc")
    proc = subprocess.run(
        [RMUT, "--import-muttrc", parity],
        capture_output=True, text=True, timeout=10,
    )
    assert proc.returncode == 0, proc.stderr
    out = proc.stdout
    unclaimed = [l for l in out.split("# not imported:")[-1].splitlines()
                 if l.startswith("#   set")]
    assert len(unclaimed) == 6, "\n".join(unclaimed)
    # Settings now, or answered by what rmut already does. The ratchet
    # a round has to move: R72 claimed assumed_charset and the crypt
    # reply defaults, leaving six real holes.
    for name in ("signature", "sig_dashes", "forward_quote", "reply_to",
                 "abort_nosubject", "abort_unmodified", "honor_followup_to",
                 "mark_old", "beep_new", "wait_key", "print",
                 "reverse_realname", "timeout", "crypt_replysign",
                 "crypt_replyencrypt", "assumed_charset"):
        assert not any(f"set {name} " in l for l in unclaimed), name


def scenario_hooks(tmp):
    """R36: folder-hook runs any command line on open, message-hook
    applies while its message is selected and is taken back off when
    it stops matching, reply-hook shapes a reply's From, and fcc-hook
    picks where the sent copy goes."""
    md = make_maildir(tmp, "md-hooks")
    work = make_maildir(tmp, "md-work")
    ext_sent = make_maildir(tmp, "ext-sent")
    default_sent = make_maildir(tmp, "default-sent")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751795000.40.host:2,S"), "w") as f:
        f.write("From: Boss <boss@example.com>\r\n"
                "To: alex@example.com\r\n"
                "Subject: budget\r\n"
                "Date: Mon, 6 Jul 2026 18:00:00 +0200\r\n"
                "Message-ID: <boss1@example.com>\r\n\r\nnumbers\r\n")
    with open(os.path.join(work, "cur", "1751795100.41.host:2,S"), "w") as f:
        f.write("From: Colleague <col@work.example.com>\r\n"
                "To: alex@work.example.com\r\n"
                "Subject: standup\r\n"
                "Date: Mon, 6 Jul 2026 19:00:00 +0200\r\n"
                "Message-ID: <work1@example.com>\r\n\r\nnotes\r\n")
    sent_file = os.path.join(tmp, "sent-hooks.eml")
    sendmail = script(tmp, "sendmail-hooks.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "hooks-editor.sh", '#!/bin/sh\nprintf "body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "hooks-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                f'sent = "{default_sent}"\n'
                f'mailboxes = ["{md}", "{work}"]\n'
                '[index]\nformat = "<%s>"\n'
                '[[folder_hooks]]\n'
                'folder = "*md-work*"\ncommand = \'set index_format="WORK %s"\'\n'
                '[[message_hooks]]\n'
                'pattern = "~f boss@example.com"\n'
                'command = \'set index_format="BOSS %s"\'\n'
                '[[reply_hooks]]\n'
                'pattern = "~f boss@example.com"\n'
                'command = "set from=alex@work.example.com"\n'
                '[[fcc_hooks]]\n'
                "pattern = '~t @external\\.example\\.com'\n"
                f'mailbox = "{ext_sent}"\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    # Newest message is the boss's, so its message-hook is in force.
    r.expect("Msgs:2", "BOSS budget", "BOSS Lunch on Friday?")
    # Move off it and the hook is taken back off, format and all.
    r.keys(b"=")
    r.expect("<Lunch on Friday?>", "<budget>")
    r.keys(b"*")
    r.expect("BOSS budget")

    # reply-hook: replying to the boss uses the work From
    r.keys(b"r")
    r.expect("To:")
    r.keys(b"\r")
    r.settle()
    r.keys(b"\r")
    r.expect("Include")
    r.keys(b"y")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: Re: budget" in open(sent_file).read(),
             desc="reply to the boss sent")
    head = open(sent_file).read().split("\n\n")[0]
    assert "From: alex@work.example.com" in head, head
    # and the hook is undone once the draft is built
    r.expect("BOSS budget")

    # fcc-hook: a message to the matching domain lands in ext-sent,
    # not in the [mail] sent maildir the reply's copy went to
    os.truncate(sent_file, 0)
    default_cur = os.path.join(default_sent, "cur")
    # the copy is written once sendmail is done, after it has read the
    # message: wait for it rather than count it the moment the reply lands
    wait_for(lambda: len(os.listdir(default_cur)) == 1,
             desc="the reply's copy went to [mail] sent")
    before = 1
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"someone@external.example.com\r")
    r.settle()
    r.keys(b"outside\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: outside" in open(sent_file).read(),
             desc="external message sent")
    wait_for(lambda: os.listdir(os.path.join(ext_sent, "cur")),
             desc="fcc-hook copy in ext-sent")
    copy = os.path.join(ext_sent, "cur", os.listdir(os.path.join(ext_sent, "cur"))[0])
    assert "Subject: outside" in open(copy).read()
    assert len(os.listdir(default_cur)) == before, \
        "the fcc-hook target wins over [mail] sent"

    # folder-hook: opening the work mailbox runs its command line
    r.keys(b"c")
    r.expect("Open mailbox")
    r.keys(work.encode() + b"\r")
    r.expect("WORK standup")
    r.keys(b"x")
    r.close()


def scenario_history_file(tmp):
    """R79: $history_file persists prompt history across sessions."""
    md = make_maildir(tmp, "md-hist")
    write_msgs(md, ["jane", "petr"])
    histfile = os.path.join(tmp, "rmut-history")
    cfg = os.path.join(tmp, "hist-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[ui]\nhistory_file = "{histfile}"\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})

    # First session: run a limit search, then quit.
    r = Rmut(md, env)
    r.expect("Msgs:2")
    r.keys(b"l~f jane\r")
    r.expect("Msgs:1")
    r.keys(b"l\r")   # clear the limit
    r.expect("Msgs:2")
    r.keys(b"qy")     # quit (writes the history on the way out)
    wait_for(lambda: os.path.exists(histfile), desc="history file written")
    r.close()
    saved = open(histfile).read()
    assert "pattern\t~f jane" in saved, saved

    # Second session: the limit prompt's Up recalls it.
    r = Rmut(md, env)
    r.expect("Msgs:2")
    r.keys(b"l")            # open the limit prompt
    r.expect("Limit")
    r.keys(b"\x1b[A\r")    # Up recalls "~f jane", Enter applies it
    r.expect("Msgs:1")
    r.keys(b"q")
    r.close()


def scenario_getting_started(tmp):
    """R47: with no mailbox on the command line rmut looks where mutt
    looks, says what to do when it finds nothing, and --import-muttrc
    -w saves the config instead of printing it."""
    home = os.path.join(tmp, "start-home")
    make_maildir(os.path.join(home, "Mail"), "inbox")
    write_msgs(os.path.join(home, "Mail", "inbox"), ["jane"])
    env = base_env(tmp, {"HOME": home, "MAIL": "", "USER": "nobody"})

    # ~/Mail is mutt's $folder, and a directory of maildirs answers
    # with its inbox.
    r = Rmut(None, env)
    r.expect("Msgs:1", "Lunch on Friday?")
    r.keys(b"x")
    r.close()

    # Nothing anywhere: the failure says where it looked and what to
    # do about it.
    empty = os.path.join(tmp, "start-empty")
    os.makedirs(empty, exist_ok=True)
    r = Rmut(None, base_env(tmp, {"HOME": empty, "MAIL": "", "USER": "nobody"}))
    r.expect("no mailbox found", "Looked in:", "mkdir -p")
    r.close()

    # An mbox spool named by $MAIL is a mailbox too, file and all.
    spool = os.path.join(tmp, "start-spool")
    with open(spool, "w") as f:
        f.write("From jane@example.com Mon Jul  6 10:00:00 2026\n"
                "From: Jane Doe <jane@example.com>\nTo: alex@example.com\n"
                "Subject: spooled mail\nDate: Mon, 6 Jul 2026 10:00:00 +0200\n\n"
                "hello from the spool\n\n")
    r = Rmut(None, base_env(tmp, {"HOME": empty, "MAIL": spool, "USER": "nobody"}))
    r.expect("spooled mail")
    r.keys(b"x")
    r.close()

    # --import-muttrc -w writes the config, creating the directory,
    # and will not overwrite one that is already there.
    muttrc = os.path.join(tmp, "start-muttrc")
    with open(muttrc, "w") as f:
        f.write('set realname = "Started Here"\nset folder = ~/Mail\n'
                'alias petr Petr Novak <petr@example.com>\n')
    out = os.path.join(tmp, "start-config", "config.toml")
    aliases = os.path.join(tmp, "start-config", "aliases")
    env = base_env(tmp, {"RMUT_CONFIG": out, "RMUT_ALIASES": aliases})
    r = Rmut(None, env, args=("--import-muttrc", "-w", muttrc))
    r.expect("wrote " + out)
    r.close()
    assert 'name = "Started Here"' in open(out).read()
    # Aliases live in a mutt-format file of their own, so the import
    # writes that too rather than leaving them commented out.
    assert open(aliases).read() == "alias petr Petr Novak <petr@example.com>\n"
    assert "alias" not in open(out).read(), open(out).read()
    # An imported config carries whatever set imap_pass held, so both
    # files are written for their owner only.
    assert oct(os.stat(out).st_mode)[-3:] == "600", oct(os.stat(out).st_mode)
    assert oct(os.stat(aliases).st_mode)[-3:] == "600"
    r = Rmut(None, env, args=("--import-muttrc", "-w", muttrc))
    r.expect("already exists")
    r.close()


def scenario_password_permissions(tmp):
    """A config holding a plaintext password, readable by anyone, is
    worth saying out loud at startup."""
    md = make_maildir(tmp, "md-secret")
    write_msgs(md, ["jane"])
    cfg = os.path.join(tmp, "secret-config.toml")
    with open(cfg, "w") as f:
        f.write('[[accounts]]\nname = "work"\nuser = "jane"\n'
                'password = "hunter2"\nimap_host = "imap.example.com"\n')
    os.chmod(cfg, 0o644)
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), cols=200)
    r.expect("chmod 600", "others can read it")
    r.keys(b"x")
    r.close()

    # Shut the bits and it says nothing.
    os.chmod(cfg, 0o600)
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), cols=200)
    r.expect("Msgs:1")
    r.settle()
    assert "chmod 600" not in squash(r.buf), "warned about a 600 config"
    r.keys(b"x")
    r.close()


def scenario_private_files(tmp):
    """R93: the draft the editor opens is the user's alone (0600), and
    attachment names a quoted string cannot carry, a quote or a
    non-ASCII letter, go out RFC 2231-encoded."""
    md = make_maildir(tmp, "md-private")
    write_msgs(md, ["jane"])
    for name in ('say"hi".txt', "Zpráva.txt"):
        with open(os.path.join(tmp, name), "w") as f:
            f.write("x\n")
    headers = os.path.join(tmp, "private-headers")
    with open(headers, "w") as f:
        f.write(f'Attach: {tmp}/say"hi".txt\nAttach: {tmp}/Zpráva.txt notes\n')
    mode_file = os.path.join(tmp, "private-mode")
    editor = os.path.join(tmp, "private-editor.sh")
    with open(editor, "w") as f:
        f.write(f'#!/bin/sh\nstat -c %a "$1" > {mode_file}\n'
                f'printf "hello\\n" >> "$1"\nsed -i "1r {headers}" "$1"\n')
    sent_file = os.path.join(tmp, "private-sent.eml")
    sendmail = os.path.join(tmp, "private-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat > {sent_file}\nexit 0\n")
    for script in (editor, sendmail):
        os.chmod(script, 0o755)
    cfg = os.path.join(tmp, "private-config.toml")
    with open(cfg, "w") as f:
        f.write("[mail]\nedit_headers = true\n")
    r = Rmut(md, base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                                "RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\rfiles\r")
    r.expect("y:Send", "Zpráva.txt")
    assert open(mode_file).read().strip() == "600", open(mode_file).read()
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="the send")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "filename*=utf-8''say%22hi%22.txt" in sent, sent
    assert "filename*=utf-8''Zpr%C3%A1va.txt" in sent, sent
    assert "Content-Description: notes" in sent, sent
    r.keys(b"q")
    r.close()
