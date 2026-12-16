"""IMAP and SMTP against the fake servers: opening, waits, cut-offs."""

from harness import *  # noqa: F401,F403


def scenario_imap(tmp):
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="remote one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="r1", body="body one"))
    imap.add(2, set(), IMAP_MSG.format(
        sender="two@remote.example", subject="remote two",
        date="Tue, 7 Jul 2026 10:00:00 +0200", mid="r2", body="full body two"))
    imap.start()
    smtp = FakeSmtp()
    smtp.start()
    editor = script(tmp, "editor.sh", '#!/bin/sh\nprintf "smtp body line\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "imap-config.toml")
    with open(cfg, "w") as f:
        f.write(
            f"""
[identity]
name = "Alex"
email = "alex@example.com"
[mail]
poll_seconds = 30
editor = "{editor}"
[[accounts]]
name = "test"
user = "jane"
auth = "xoauth2"
token_command = "echo test-token"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
smtp_host = "127.0.0.1"
smtp_port = {smtp.port}
smtp_tls = false
"""
        )
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:test", env)
    # The pre-TUI open narrates its progress on stderr.
    r.expect("connecting to 127.0.0.1...")
    r.expect("fetching message headers... 0/2")
    # Index built from header-only cache files; the login went through
    # SASL XOAUTH2 with the token_command's output.
    r.expect("imap:test/INBOX", "Msgs:2", "New:1", "remote one", "remote two")
    assert imap.auth_payloads, "no AUTHENTICATE payload seen"
    decoded = base64.b64decode(imap.auth_payloads[0]).decode()
    assert "user=jane" in decoded and "auth=Bearer test-token" in decoded
    r.keys(b"\r")  # newest = uid 2: body fetched from the server on view
    r.expect("full body two")
    r.keys(b"i$")  # back, sync: the read-mark goes to the server
    r.expect("synced: 0 deleted, 1 updated")
    wait_for(
        lambda: any("UID STORE 2 FLAGS.SILENT (\\Seen)" in c for c in imap.commands),
        desc="read-mark pushed via UID STORE",
    )
    assert "\\Seen" in imap.msgs[2][0]
    r.keys(b"=d$")  # first = uid 1: delete, sync, confirm the purge
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"y")
    r.expect("synced: 1 deleted")
    wait_for(lambda: 1 not in imap.msgs, desc="message expunged on the server")
    # New mail arrives server-side; IDLE (not the 30 s poll) must be
    # what makes rmut notice it this fast.
    imap.add(3, set(), IMAP_MSG.format(
        sender="three@remote.example", subject="remote three",
        date="Wed, 8 Jul 2026 10:00:00 +0200", mid="r3", body="body three"))
    imap.announce = True
    imap.idle_push = True
    r.expect("remote three", "Msgs:2", timeout=8)
    assert any("IDLE" in c for c in imap.commands), "client never idled"
    # Compose: SMTP submission plus Fcc via APPEND to Sent. A reply to
    # the message never opened, whose cache file holds headers only:
    # the body is fetched for the quote rather than quoted as nothing.
    r.keys(b"/three\r")
    r.keys(b"r")
    r.expect("To:")
    r.keys(b"\r")
    r.expect("Subject:")
    r.keys(b"\r")
    r.expect("Include message in reply?")
    r.keys(b"y")
    r.expect("y:Send")
    r.keys(b"y")
    r.expect("message sent, copy in Sent")
    wait_for(lambda: smtp.message is not None, desc="message on the SMTP server")
    assert "Subject: Re: remote three" in smtp.message
    assert "> body three" in smtp.message, smtp.message
    assert "smtp body line" in smtp.message
    assert any("MAIL FROM:<alex@example.com>" in c for c in smtp.commands)
    assert any("RCPT TO:<three@remote.example>" in c for c in smtp.commands)
    wait_for(lambda: imap.appended, desc="Fcc APPEND on the IMAP server")
    assert "Subject: Re: remote three" in imap.appended[0]
    # R105 on IMAP: the original is marked replied, and the sync
    # stores the server's Answered flag.
    r.keys(b"$")
    r.expect("synced: 0 deleted, 1 updated")
    wait_for(
        lambda: "\\Answered" in imap.msgs[3][0],
        desc="Answered stored on the server",
    )
    # Folder browser lists the account's folders, named as mutt names
    # them under $folder: with one account, no imap:test/ in front.
    # The browser first, and only then a clean screen to look at: a
    # repaint that overtakes the listing draws the index, whose title
    # is imap:test/INBOX.
    r.keys(b"y")
    r.expect("mailboxes [Found:")
    r.buf = ""
    r.repaint()
    r.expect("INBOX", "Sent", absent=("imap:test/",))

    # R69: folder management. Create a remote folder (typed as a
    # spec), subscribe to the selected one, rename it, delete it.
    r.keys(b"Cimap:test/Archive\r")
    r.expect("created imap:test/Archive")
    wait_for(lambda: any('CREATE "Archive"' in c for c in imap.commands),
             desc="CREATE reached the server")
    r.settle()
    # The selection sits on a folder; subscribe/unsubscribe it.
    r.keys(b"s")
    r.expect("subscribed to")
    wait_for(lambda: any("SUBSCRIBE " in c for c in imap.commands),
             desc="SUBSCRIBE reached the server")
    r.settle()
    r.keys(b"u")
    r.expect("unsubscribed from")
    r.settle()
    # Rename the selected folder.
    r.keys(b"rRenamed\r")
    r.expect("renamed to Renamed")
    wait_for(lambda: any("RENAME " in c for c in imap.commands),
             desc="RENAME reached the server")
    r.settle()
    # Delete it, with the confirm.
    r.keys(b"d")
    r.expect("Delete mailbox")
    r.keys(b"y")
    r.expect("deleted imap:test")
    wait_for(lambda: any("DELETE " in c for c in imap.commands),
             desc="DELETE reached the server")
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_network_timeouts(tmp):
    """R54: an unreachable server costs seconds, not the OS default of
    about two minutes, and the message says which host and what it was
    doing. 203.0.113.1 is TEST-NET-3: it black-holes, so the connect
    waits out the timeout rather than being refused."""
    md = make_maildir(tmp, "md-timeout")
    write_msgs(md, ["jane"])
    cfg = os.path.join(tmp, "timeout-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                '[net]\nconnect_timeout = 2\n'
                '[[accounts]]\nname = "slow"\nuser = "alex"\n'
                'password = "x"\nimap_host = "203.0.113.1"\nimap_port = 993\n')
    env = dict(os.environ)
    env.update(base_env(tmp, {"RMUT_CONFIG": cfg}))
    start = time.time()
    proc = subprocess.run([RMUT, "imap:slow"], env=env, capture_output=True,
                          timeout=30)
    took = time.time() - start
    err = proc.stderr.decode()
    assert proc.returncode != 0, err
    assert "timed out after 2s" in err, err
    assert "203.0.113.1:993" in err, err
    # The OS would have taken about two minutes over the same address.
    assert took < 15, f"{took:.1f}s"


def scenario_network_abort(tmp):
    """R55: a slow server does not stop the screen. The connection runs
    on a thread of its own, so the fetch says what it is doing while it
    waits, Ctrl+G gives up on it (mutt's abort), and the next one gets
    a fresh connection."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="slow one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="s1", body="the slow body"))
    imap.start()
    cfg = os.path.join(tmp, "abort-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    # The body is not cached yet, and the server takes its time over
    # it: the message line says so while the screen keeps drawing.
    imap.body_delay = 4
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "slow one")
    r.keys(b"\r")
    # The session's "fetching the message" or, once the connection
    # reports its own progress, "fetching message...": either, with
    # the way out named.
    r.expect("fetching", "Ctrl+G aborts")
    # mutt's Ctrl+G: give up. The key is read, which is the point.
    r.keys(b"\x07")
    r.expect("aborted: fetching the message")
    # The connection recovers: a second try, with the server no longer
    # dawdling, opens the message.
    imap.body_delay = 0
    r.keys(b"\r")
    r.expect("the slow body")
    r.keys(b"ix")
    r.close()


def scenario_switch_away_from_a_slow_fetch(tmp):
    """R108: changing mailbox while the server dawdles over a fetch
    cuts the connection short instead of waiting the fetch out: the
    old connection's thread is joined after its socket goes down."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="slow one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="s1", body="the slow body"))
    imap.start()
    local = make_maildir(tmp, "local")
    write_msgs(local, ["jane"])
    cfg = os.path.join(tmp, "switch-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    imap.body_delay = 20
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "slow one")
    r.keys(b"\r")
    r.expect("fetching", "Ctrl+G aborts")
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):")
    r.keys(f"{local}\r".encode())
    # Well inside the 20 s the fetch would take.
    r.expect("Lunch on Friday?", timeout=5.0)
    imap.body_delay = 0
    r.keys(b"qy")
    r.close()


def scenario_reply_waits_for_its_body(tmp):
    """R116: a reply from the index to a message whose body is not
    cached fetches it without stopping the screen. The message line
    says so, a key typed meanwhile waits for the To: question it
    answers, and Ctrl+G gives up on the fetch with no question put."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="slow one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="r1", body="the quoted body"))
    imap.start()
    cfg = os.path.join(tmp, "reply-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    imap.body_delay = 3
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "slow one")
    # Ctrl+G first: the fetch is given up and nothing is asked.
    r.keys(b"r")
    r.expect("fetching", "Ctrl+G aborts")
    r.keys(b"\x07")
    r.expect("aborted: fetching the message")
    r.settle(1.0)
    assert "To:" not in squash(r.buf), "a question came after the abort"
    # Again, with Enter typed while the body is on its way: it waits,
    # and answers To: when the question comes.
    r.keys(b"r")
    r.expect("fetching", "Ctrl+G aborts")
    r.keys(b"\r")
    r.expect("Subject: Re: slow one", timeout=8)
    r.keys(b"\x07")
    imap.body_delay = 0
    r.keys(b"qy")
    r.close()


def scenario_index_functions_wait_for_the_body(tmp):
    """R116: urls (:exec urls) from the index on a message whose body is
    not cached fetches it without stopping the screen, and the list
    comes up when it lands, a key typed meanwhile kept for it."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="slow links",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="u1",
        body="the docs: https://example.com/docs"))
    imap.start()
    cfg = os.path.join(tmp, "urls-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    imap.body_delay = 3
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "slow links")
    r.keys(b":exec urls\r")
    r.expect("fetching", "Ctrl+G aborts")
    # y, typed while the body is on its way, copies the link once the
    # list is up.
    r.keys(b"y")
    r.expect("links [URLs:1]", timeout=8)
    r.expect("copied https://example.com/docs")
    imap.body_delay = 0
    r.keys(b"q")
    r.keys(b"qy")
    r.close()


def scenario_a_deferred_copy_keeps_its_message(tmp):
    """R117: a copy that waits for its body acts on the message it was
    started on: j typed while the body is on its way moves the cursor
    only after the copy is made, not before, which used to copy the
    next message instead."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="the first one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="c1", body="first body"))
    imap.add(2, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="the second one",
        date="Tue, 7 Jul 2026 10:00:00 +0200", mid="c2", body="second body"))
    imap.start()
    cfg = os.path.join(tmp, "copy-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:2", "the first one", "the second one")
    copy_dir = os.path.join(tmp, "copies")
    imap.body_delay = 3
    r.keys(b"=C")
    r.expect("Copy to mailbox:")
    r.keys(f"{copy_dir}\r".encode())
    r.expect("fetching", "Ctrl+G aborts")
    r.keys(b"j")
    r.expect("copied to", timeout=8)
    imap.body_delay = 0
    copies = [os.path.join(copy_dir, sub, p) for sub in ("cur", "new")
              for p in os.listdir(os.path.join(copy_dir, sub))]
    assert len(copies) == 1, copies
    body = open(copies[0], errors="replace").read()
    assert "the first one" in body, body
    r.keys(b"qy")
    r.close()


def scenario_attachments_wait_for_the_body(tmp):
    """R117: the attachment menu (v) on a message whose body is not
    cached fetches it without stopping the screen, as urls and the
    rest do since R116, and the menu comes up when it lands."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="slow parts",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="v1", body="the only part"))
    imap.start()
    cfg = os.path.join(tmp, "parts-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    imap.body_delay = 3
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "slow parts")
    r.keys(b"v")
    r.expect("fetching", "Ctrl+G aborts")
    r.expect("text/plain", timeout=8)
    imap.body_delay = 0
    r.keys(b"q")
    r.keys(b"qy")
    r.close()


def scenario_folder_commands_do_not_stop_the_screen(tmp):
    """R116: creating a folder on a slow server goes on in the
    background: the message line says so, Ctrl+G is offered, and the
    note comes when the server answers."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="the only one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="f1", body="a body"))
    imap.start()
    cfg = os.path.join(tmp, "manage-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "the only one")
    r.keys(b"y")
    r.expect("INBOX", "Sent")
    imap.create_delay = 3
    r.keys(b"Cimap:slow/Archive\r")
    r.expect("managing folders", "Ctrl+G aborts")
    r.expect("created imap:slow/Archive", timeout=8)
    assert any('CREATE "Archive"' in c for c in imap.commands), imap.commands
    imap.create_delay = 0
    r.keys(b"q")
    r.keys(b"qy")
    r.close()


def scenario_imap_purge_takes_only_its_own(tmp):
    """R152: on a server with UIDPLUS and MOVE, $trash files the
    deleted message with one UID MOVE, which takes it out of the
    folder, and the purge sends nothing more for it (R155: before, a
    UID STORE and UID EXPUNGE of a UID already gone): a message
    another client marked \\Deleted meanwhile is still there
    afterwards (a plain EXPUNGE takes it too)."""
    imap = FakeImap()
    imap.capabilities = "IMAP4rev1 IDLE UIDPLUS MOVE"
    for uid, subject, day in ((1, "for the bin", 6), (2, "a keeper", 7),
                              (3, "theirs to purge", 8)):
        imap.add(uid, {"\\Seen"}, IMAP_MSG.format(
            sender="sam@remote.example", subject=subject,
            date=f"Mon, {day} Jul 2026 10:00:00 +0200", mid=f"p{uid}",
            body="a body"))
    imap.start()
    cfg = os.path.join(tmp, "trash-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
trash = "imap:work/Trash"
[[accounts]]
name = "work"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut("imap:work", env)
    r.expect("imap:work/INBOX", "Msgs:3", "for the bin")
    # Another client marks its own message \Deleted, unseen by rmut.
    with imap.lock:
        imap.msgs[3][0].add("\\Deleted")
    r.keys(b"=d")  # the first message, deleted here
    r.keys(b"$")
    r.expect("Purge 1 deleted message")
    r.keys(b"y")
    r.expect("synced: 1 deleted", timeout=8)
    ups = [c.split(" ", 1)[1].upper() for c in imap.commands if " " in c]
    assert imap.moved == [(1, "Trash")], (imap.moved, imap.commands)
    assert not any(c.startswith("UID COPY") for c in ups), imap.commands
    assert not any("EXPUNGE" in c or c.startswith("UID STORE") for c in ups), \
        imap.commands
    assert 1 not in imap.msgs and 2 in imap.msgs, sorted(imap.msgs)
    assert 3 in imap.msgs, "the other client's message went with the purge"
    r.keys(b"q")
    r.close()


def scenario_imap_trash_does_not_stop_the_screen(tmp):
    """R116: $trash on an IMAP purge copies on the connection's thread:
    the message line says so, Ctrl+G gives up on the copy and purges
    nothing, and a copy that goes through is followed by the purge."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="for the bin",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="t1", body="a body"))
    imap.add(2, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="a keeper",
        date="Tue, 7 Jul 2026 10:00:00 +0200", mid="t2", body="a body"))
    imap.start()
    cfg = os.path.join(tmp, "trash-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
trash = "imap:slow/Trash"
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:2", "for the bin")
    imap.copy_delay = 3
    r.keys(b"=d")  # the first message, deleted
    r.keys(b"$")
    r.expect("Purge 1 deleted message")
    r.keys(b"y")
    r.expect("copying to the trash", "Ctrl+G aborts")
    r.keys(b"\x07")
    r.expect("aborted: copying to the trash")
    r.settle(1.0)
    assert not any("EXPUNGE" in c.upper() for c in imap.commands), imap.commands
    assert 1 in imap.msgs
    # Again, left to finish: the copy, then the purge.
    imap.copy_delay = 2
    r.keys(b"$")
    r.expect("Purge 1 deleted message")
    r.keys(b"y")
    r.expect("copying to the trash", "Ctrl+G aborts")
    r.expect("synced: 1 deleted", timeout=8)
    ups = [c.upper() for c in imap.commands]
    copies = [i for i, c in enumerate(ups) if "UID COPY" in c]
    expunges = [i for i, c in enumerate(ups) if "EXPUNGE" in c]
    assert copies and expunges and copies[-1] < expunges[0], imap.commands
    assert 1 not in imap.msgs and 2 in imap.msgs
    # A purge on the way out: the copy is still out when the screen
    # goes, and the way out waits for it and the purge after it.
    imap.copy_delay = 1
    copied = len(copies)
    r.buf = ""
    r.keys(b"=dq")
    r.expect("Quit rmut?")
    r.keys(b"y")
    r.expect("Purge 1 deleted message")
    r.keys(b"y")
    wait_for(lambda: 2 not in imap.msgs, desc="purged on the way out")
    ups = [c.upper() for c in imap.commands]
    assert len([c for c in ups if "UID COPY" in c]) == copied + 1, imap.commands
    imap.copy_delay = 0
    r.close()


def scenario_fcc_to_another_imap_folder(tmp):
    """R117: an Fcc naming another folder of the open account (here by
    fcc-hook) is appended to that folder on the server; it used to be
    taken for a local path and fail, said as a note."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="a1", body="a body"))
    imap.start()
    sendmail = script(tmp, "sendmail-fcc.sh", "#!/bin/sh\ncat >/dev/null\nexit 0\n")
    editor = script(tmp, "fcc-editor.sh", '#!/bin/sh\nprintf "kept in the archive\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "fcc-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
sendmail = "{sendmail}"
editor = "{editor}"
[[fcc_hooks]]
pattern = '~t @example\\.org'
mailbox = "imap:slow/Archive"
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "one")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"archived\r")
    r.expect("y:Send")
    r.keys(b"y")
    r.expect("message sent, copy in Archive")
    wait_for(lambda: any('APPEND "Archive"' in c for c in imap.commands),
             desc="the Fcc appended to Archive")
    assert any("kept in the archive" in a for a in imap.appended)
    r.keys(b"qy")
    r.close()


def scenario_leaving_waits_for_the_fcc(tmp):
    """R117: a mailbox opened while the Fcc of a sent message is still
    on its way to the server takes over once the copy is kept; it used
    to drop the copy, and the note that the message was sent, with the
    connection. The screen does not stop meanwhile."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="w1", body="a body"))
    imap.start()
    local = make_maildir(tmp, "local")
    write_msgs(local, ["jane"])
    sendmail = script(tmp, "sendmail-wait.sh", "#!/bin/sh\ncat >/dev/null\nexit 0\n")
    editor = script(tmp, "wait-editor.sh", '#!/bin/sh\nprintf "the copy must stay\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "wait-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
sendmail = "{sendmail}"
editor = "{editor}"
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "one")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"kept\r")
    r.expect("y:Send")
    imap.append_delay = 3
    r.keys(b"y")
    r.keys(b"c")
    r.expect("Open mailbox")
    r.keys(f"{local}\r".encode())
    # The local mailbox comes once the copy is kept, and says so.
    r.expect("Lunch on Friday?", timeout=10)
    r.expect("message sent, copy in Sent")
    assert any("the copy must stay" in a for a in imap.appended)
    imap.append_delay = 0
    r.keys(b"qy")
    r.close()


def scenario_a_slow_send_does_not_stop_the_screen(tmp):
    """R117: a message goes out over SMTP in the background: the screen
    answers keys while a slow server takes it, the message line says
    so with Ctrl+G offered, and "message sent" comes when it is taken.
    It used to stop the screen for the whole submission."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="s1", body="a body"))
    imap.start()
    smtp = FakeSmtp()
    smtp.data_delay = 6
    smtp.start()
    editor = script(tmp, "slow-send-editor.sh", '#!/bin/sh\nprintf "takes a while\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "slow-send-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
editor = "{editor}"
copy = false
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
smtp_host = "127.0.0.1"
smtp_port = {smtp.port}
smtp_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "one")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"slow server\r")
    r.expect("y:Send")
    r.keys(b"y")
    r.expect("sending", "Ctrl+G aborts")
    # The screen is the user's meanwhile: a prompt comes up at once.
    r.keys(b"/")
    r.expect("Search:", timeout=3)
    # Esc, not Ctrl+G: Ctrl+G would give up on the send.
    r.keys(b"\x1b")
    r.expect("message sent", timeout=10)
    assert "takes a while" in smtp.message
    r.keys(b"qy")
    r.close()


def scenario_ctrl_g_gives_up_on_a_send(tmp):
    """R117: Ctrl+G on a send out over SMTP cuts the connection, says
    the send failed, and puts the draft back in the compose menu."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    smtp = FakeSmtp()
    smtp.data_delay = 20
    smtp.start()
    editor = script(tmp, "abort-send-editor.sh", '#!/bin/sh\nprintf "never mind\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "abort-send-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
editor = "{editor}"
copy = false
[[accounts]]
name = "out"
user = "jane"
password = "x"
smtp_host = "127.0.0.1"
smtp_port = {smtp.port}
smtp_tls = false
""")
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Lunch on Friday?")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"given up\r")
    r.expect("y:Send")
    r.keys(b"y")
    r.expect("sending", "Ctrl+G aborts")
    r.keys(b"\x07")
    r.expect("send failed", timeout=5)
    r.expect("y:Send")
    r.keys(b"qy")
    r.close()


def scenario_held_send_does_not_wait_for_a_fetch(tmp):
    """R116: a message held by undo_send goes out when its window ends,
    even with a slow fetch out on the IMAP connection; it used to wait
    for the fetch to finish, with the screen stopped meanwhile."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="sam@remote.example", subject="slow one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="h1", body="a body"))
    imap.start()
    sent_file = os.path.join(tmp, "sent-held.eml")
    sendmail = script(tmp, "sendmail-held.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "held-editor.sh", '#!/bin/sh\nprintf "body of the held message\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "held-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
sendmail = "{sendmail}"
editor = "{editor}"
undo_send = 2
copy = false
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "slow one")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"held past a fetch\r")
    r.expect("y:Send")
    r.keys(b"y")
    r.expect("in 2s (z cancels)")
    # The fetch takes far longer than the window: the send goes out
    # when the window ends, the fetch still out.
    imap.body_delay = 20
    r.keys(b"\r")
    # The window's note is unread, so no progress line replaces it:
    # the server says the fetch is out.
    wait_for(lambda: any("BODY.PEEK[]" in c.upper() for c in imap.commands),
             desc="the body fetch reached the server")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: held past a fetch" in open(sent_file).read(),
             timeout=10, desc="the held message sent with the fetch out")
    # sendmail has read it, but "message sent" comes once it exits, and
    # would then cover the abort's line: wait for it first
    r.expect("message sent")
    r.keys(b"\x07")
    r.expect("aborted: fetching the message")
    imap.body_delay = 0
    r.keys(b"qy")
    r.close()


def scenario_imap_utf7_folders(tmp):
    """2.16.8: IMAP folder names in modified UTF-7 show as text in the
    browser, and a name typed with accents goes to the server encoded."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="the only one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="u1", body="a body"))
    imap.extra_folders = ["Odeslan&AOE- po&AWE-ta"]
    imap.start()
    cfg = os.path.join(tmp, "utf7-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "cz"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:cz", env)
    r.expect("imap:cz/INBOX", "Msgs:1", "the only one")
    r.keys(b"y")
    r.expect("Odeslaná pošta", absent=("&AOE-",))
    # T: only what LSUB names (INBOX and Sent here), T again: all.
    r.keys(b"T")
    r.expect("subscribed folders only")
    r.buf = ""
    r.repaint()
    r.expect("Sent", absent=("Odeslaná",))
    r.keys(b"T")
    r.expect("every folder", "Odeslaná pošta")
    r.keys(b"q")
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):")
    r.keys("imap:cz/Odeslaná pošta\r".encode())
    r.expect("imap:cz/Odeslaná pošta")
    wait_for(lambda: any('SELECT "Odeslan&AOE- po&AWE-ta"' in c
                         for c in imap.commands),
             desc="the encoded SELECT")
    r.keys(b"q")
    r.close()


def scenario_network_open(tmp):
    """R55, the rest: opening a folder, the browser's list and a save
    to the server no longer stop the screen. Keys typed while a folder
    opens wait for it, Ctrl+G gives up on the open and leaves the old
    folder working, and the browser shows up at once, filling in when
    the server's list lands."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="the only one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="o1", body="an open body"))
    imap.start()
    cfg = os.path.join(tmp, "open-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
[[accounts]]
name = "slow"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {
        "RMUT_CONFIG": cfg,
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
    })
    r = Rmut("imap:slow", env)
    r.expect("imap:slow/INBOX", "Msgs:1", "the only one")
    # A slow SELECT: the message line says so, and the l typed
    # meanwhile is held for the folder that is coming.
    imap.select_delay = 3
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):")
    r.keys(b"imap:slow/Sent\r")
    r.expect("opening Sent", "Ctrl+G aborts")
    r.buf = ""
    r.keys(b"l")
    r.settle(1.0)
    assert "Limit" not in squash(r.buf), "a key ran before the folder opened"
    r.expect("imap:slow/Sent", "Limit (", timeout=8)
    r.keys(b"\r")  # an empty limit: all of them
    # Ctrl+G on an open: this folder stays, and still works.
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):")
    r.keys(b"imap:slow/INBOX\r")
    r.expect("opening INBOX")
    r.keys(b"\x07")
    r.expect("aborted: opening the folder")
    imap.select_delay = 0
    r.repaint()
    r.expect("imap:slow/Sent")
    selects = len([c for c in imap.commands if "SELECT" in c.upper()])
    r.keys(b"\r")
    r.expect("an open body")
    # The abort left the server on INBOX's SELECT; the connection went
    # back to Sent before fetching anything from it.
    later = [c for c in imap.commands if "SELECT" in c.upper()][selects - 1:]
    assert any('"Sent"' in c or " Sent" in c for c in later), later
    r.keys(b"i")
    # The browser opens at once and fills in when LIST answers.
    imap.list_delay = 2
    r.keys(b"y")
    r.expect("j/k:Move Enter:Open")
    r.expect("imap:slow/INBOX", timeout=6)
    r.keys(b"q")
    # A save to a folder on the server goes the same way.
    r.keys(b"C")
    r.expect("Copy to mailbox:")
    r.keys(b"\x15imap:slow/Archive\r")
    r.expect("copied to imap:slow/Archive")
    assert any("an open body" in a for a in imap.appended), imap.appended
    r.keys(b"q")
    r.close()


def scenario_password_command_in_the_open(tmp):
    """2.16.1: a password_command is named while it runs, and before
    the full screen it has the terminal: what it (pass, gpg's
    pinentry) says shows, where it used to wait in silence."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="behind a password",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="pw1", body="body"))
    imap.start()
    slow = os.path.join(tmp, "slow-pass.sh")
    with open(slow, "w") as f:
        f.write("#!/bin/sh\necho 'pinentry: waiting for the passphrase' >&2\n"
                "sleep 1.5\necho secret\n")
    failing = os.path.join(tmp, "failing-pass.sh")
    with open(failing, "w") as f:
        f.write("#!/bin/sh\necho 'gpg: decryption failed: No secret key' >&2\nexit 2\n")
    for script in (slow, failing):
        os.chmod(script, 0o755)

    def config(command):
        cfg = os.path.join(tmp, "pw-config.toml")
        with open(cfg, "w") as f:
            f.write(f"""
[[accounts]]
name = "work"
user = "jane"
password_command = "{command}"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
        return base_env(tmp, {"RMUT_CONFIG": cfg})

    r = Rmut("imap:work", config(slow))
    # Named while it runs, and its own words on the terminal.
    r.expect("work: running password_command", "pinentry: waiting for the passphrase")
    r.expect("Msgs:1", "behind a password", timeout=8)
    r.keys(b"q")
    r.close()

    r = Rmut("imap:work", config(failing))
    r.expect("No secret key")
    r.close()
