"""The attachment menu, saving parts, printing and export."""

from harness import *  # noqa: F401,F403


def scenario_print(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    out = os.path.join(tmp, "printed.txt")
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[mail]\nprint = "cat >> {out}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config}))
    r.expect("Msgs:1")
    r.keys(b"p")
    r.expect("Print message?")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(out), desc="print command ran")
    r.expect("printed via")
    printed = open(out).read()
    assert "Subject: Lunch on Friday?" in printed
    assert "Are you free for lunch" in printed
    r.keys(b"q")
    r.close()


def scenario_attach_delete(tmp):
    """R100: d in the attachment menu marks a part, leaving the menu
    asks, and yes rewrites the message with mutt's deleted-attachment
    stub in its place; undo puts the part back."""
    md = make_maildir(tmp, "md")
    path = os.path.join(md, "cur", "1751790000.1.host:2,S")
    original = ("From: jane@example.com\r\nTo: alex@example.com\r\n"
                "Subject: with attachment\r\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <ad1@example.com>\r\nMIME-Version: 1.0\r\n"
                "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n"
                "--b\r\nContent-Type: text/plain\r\n\r\nmain body here\r\n"
                "--b\r\nContent-Type: text/plain; name=\"notes.txt\"\r\n"
                "Content-Disposition: attachment; filename=\"notes.txt\"\r\n\r\n"
                "attached notes text\r\n--b--\r\n")
    with open(path, "w", newline="") as f:
        f.write(original)
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:1", "with attachment")
    r.keys(b"v")
    r.expect("Parts:2", "notes.txt", "d/u:Del/Undel")
    r.keys(b"j")
    r.keys(b"d")
    r.expect(" D [text/plain")
    r.keys(b"q")
    r.expect("Delete 1 attachment from the message? (y/n):")
    r.keys(b"y")
    r.expect("1 attachment deleted")
    text = open(path, newline="").read()
    assert "x-mutt-deleted" in text and "attached notes text" not in text, text
    r.keys(b"\r")
    r.expect("main body here",
             "[-- This text/plain (notes.txt) attachment has been deleted --]")
    r.keys(b"q")
    r.keys(b"z")
    r.expect("undone: delete attachments")
    assert open(path, newline="").read() == original
    r.keys(b"q")
    r.close()


def scenario_attachment_pager(tmp):
    """The pager renders the whole MIME tree (text attachments inline
    under [-- Attachment #N --] markers); the part view returns to
    the attachment menu on space past the end and refuses message
    motion; in the message pager j moves to the next undeleted
    message (mutt's pager default)."""
    md = make_maildir(tmp, "md")
    with open(os.path.join(md, "cur", "1751790000.1.host:2,S"), "w") as f:
        f.write("From: jane@example.com\r\nTo: alex@example.com\r\n"
                "Subject: with attachment\r\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <ap1@example.com>\r\nMIME-Version: 1.0\r\n"
                "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n"
                "--b\r\nContent-Type: text/plain\r\n\r\nmain body here\r\n"
                "--b\r\nContent-Type: text/plain; name=\"notes.txt\"\r\n"
                "Content-Disposition: attachment; filename=\"notes.txt\"\r\n\r\n"
                "attached notes text\r\n--b--\r\n")
    with open(os.path.join(md, "cur", "1751790001.2.host:2,S"), "w") as f:
        f.write("From: jane@example.com\r\nTo: alex@example.com\r\n"
                "Subject: decoy next\r\n"
                "Date: Mon, 6 Jul 2026 11:00:00 +0200\r\n"
                "Message-ID: <ap2@example.com>\r\n\r\ndecoy body\r\n")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:2")
    r.keys(b"k\r")  # up to the older message, open it
    # The whole tree renders: body, marker block, attachment inline.
    r.expect("main body here", "[-- Attachment #2: notes.txt --]",
             "attached notes text")
    r.keys(b"v")
    r.expect("Parts:2")
    r.keys(b"j\r")  # view the attachment part
    r.expect("Content-Type: text/plain")
    r.keys(b"j")    # message motion refuses in a part view
    r.expect("Not available in this menu.", absent=("decoy body",))
    r.keys(b" ")    # space past the end of the short part...
    r.keys(b"s")    # ...lands back in the menu, where s asks for a file
    r.expect("Save to file:", absent=("decoy body",))
    r.keys(b"\x1b")  # cancel the prompt (alone: a chaser would read as alt+)
    r.settle(0.3)
    r.keys(b"q")     # menu -> the message pager
    r.keys(b"j")     # mutt's pager j: open the next undeleted message
    r.expect("decoy body")
    r.close()


def scenario_attach_mailcap(tmp):
    """The attachment menu's mailcap views: m (view-mailcap) runs the
    part's mailcap entry over a temp file, T (view-text) shows the
    decoded bytes whatever the type, and Enter on a non-text part
    with no [filters] entry falls through to mailcap, then to text
    with mutt's complaint (view-attach's order)."""
    md = make_maildir(tmp, "md-attmc")
    with open(os.path.join(md, "cur", "1751790000.1.host:2,S"), "w") as f:
        f.write("From: jane@example.com\r\nTo: alex@example.com\r\n"
                "Subject: odd attachments\r\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <am1@example.com>\r\nMIME-Version: 1.0\r\n"
                "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n"
                "--b\r\nContent-Type: text/plain\r\n\r\nmain body here\r\n"
                "--b\r\nContent-Type: application/x-blob; name=\"blob.dat\"\r\n"
                "Content-Disposition: attachment; filename=\"blob.dat\"\r\n\r\n"
                "fake blob payload\r\n"
                "--b\r\nContent-Type: video/mpeg\r\n\r\n"
                "not a film\r\n--b--\r\n")
    mailcap = os.path.join(tmp, "attach-mailcap")
    with open(mailcap, "w") as f:
        f.write("application/x-blob; printf 'VIEWED ' && cat %s; copiousoutput\n")
    r = Rmut(md, base_env(tmp, {"MAILCAPS": mailcap}))
    r.expect("Msgs:1")
    r.keys(b"v")
    r.expect("Parts:3")
    r.keys(b"jT")   # the decoded bytes as plain text first
    r.expect("fake blob payload", absent=("VIEWED",))
    r.keys(b"q")
    r.keys(b"m")    # the blob through its mailcap viewer
    r.expect("VIEWED fake blob payload")
    r.keys(b"q")
    r.keys(b"\r")   # Enter falls through to mailcap for this type
    r.expect("VIEWED fake blob payload")
    r.keys(b"q")
    r.keys(b"j\r")  # no entry for video/mpeg: the complaint, then text
    r.expect("no matching mailcap entry found, viewing as text",
             "not a film")
    r.keys(b"q")
    r.expect("Parts:3")
    r.close()


def scenario_export(tmp):
    """R106: rmut --export writes what a pattern matches, with no
    TUI: JSON lines or Markdown, to stdout or a private file, from a
    maildir and from IMAP, where a ~b goes to the server, the bodies
    are fetched with PEEK, and nothing is marked read."""
    md = make_maildir(tmp, "md-export")
    write_msgs(md, ["jane", "petr"])
    env = dict(os.environ)
    env.update(base_env(tmp))

    def rmut(args):
        return subprocess.run([RMUT, *args], env=env, capture_output=True,
                              timeout=15)

    proc = rmut(["--export", "~f jane", md])
    assert proc.returncode == 0, proc.stderr
    lines = proc.stdout.decode().splitlines()
    assert len(lines) == 1, lines
    rec = json.loads(lines[0])
    assert rec["message_id"] == "<msg1@example.com>", rec
    assert rec["subject"] == "Lunch on Friday?", rec
    assert "Are you free for lunch on Friday?" in rec["body"], rec
    assert rec["uid"] is None and rec["mailbox"] == md, rec
    assert b"exported 1 message(s)" in proc.stderr, proc.stderr

    out = os.path.join(tmp, "export.md")
    proc = rmut(["--export", "all", "--format", "md", "-o", out, "-f", md])
    assert proc.returncode == 0, proc.stderr
    text = open(out).read()
    assert text.count("\n## ") + text.startswith("## ") == 2, text
    assert "- From: Jane Doe <jane@example.com>" in text, text
    assert os.stat(out).st_mode & 0o777 == 0o600, oct(os.stat(out).st_mode)

    proc = rmut(["--export", "~(", md])
    assert proc.returncode == 1 and b"bad pattern" in proc.stderr, proc.stderr
    proc = rmut(["--format", "md", md])
    assert proc.returncode == 1 and b"go with --export" in proc.stderr, proc.stderr

    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="invoice one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="r1",
        body="Invoice total 10.\r\n> quoted invoice\r\n"))
    imap.add(2, set(), IMAP_MSG.format(
        sender="two@remote.example", subject="lunch",
        date="Tue, 7 Jul 2026 10:00:00 +0200", mid="r2", body="Noon on Friday?"))
    imap.add(3, set(), IMAP_MSG.format(
        sender="three@remote.example", subject="reminder",
        date="Wed, 8 Jul 2026 10:00:00 +0200", mid="r3",
        body="The INVOICE is due."))
    imap.start()
    cfg = os.path.join(tmp, "export-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[[accounts]]
name = "test"
user = "jane"
auth = "xoauth2"
token_command = "echo test-token"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env["RMUT_CONFIG"] = cfg

    proc = rmut(["--export", "~b invoice", "imap:test"])
    assert proc.returncode == 0, proc.stderr
    recs = [json.loads(l) for l in proc.stdout.decode().splitlines()]
    assert [r["uid"] for r in recs] == [1, 3], recs
    assert recs[0]["body"] == "Invoice total 10.\n", recs[0]
    assert recs[1]["body"] == "The INVOICE is due.\n", recs[1]
    assert recs[1]["status"] == ["unread"], recs[1]
    assert recs[0]["mailbox"] == "imap:test/INBOX", recs[0]
    assert any("UID SEARCH BODY" in c.upper() for c in imap.commands), imap.commands
    # Read-only: bodies fetched with PEEK, no flag written back.
    assert not any("STORE" in c.upper() for c in imap.commands), imap.commands
    assert "\\Seen" not in imap.msgs[3][0]

    # ~B is never asked of the server: every body comes down first,
    # so a header-only cache file cannot hide a match.
    proc = rmut(["--export", "~B friday", "imap:test"])
    assert proc.returncode == 0, proc.stderr
    recs = [json.loads(l) for l in proc.stdout.decode().splitlines()]
    assert [r["subject"] for r in recs] == ["lunch"], recs
    assert not any("STORE" in c.upper() for c in imap.commands), imap.commands

    # A folder past the 500 headers a first open mirrors at once: the
    # TUI leaves the rest to a background backfill, export fetches it,
    # so `all` really is all.
    big = FakeImap()
    for uid in range(1, 521):
        big.add(uid, {"\\Seen"}, IMAP_MSG.format(
            sender=f"s{uid}@remote.example", subject=f"bulk {uid}",
            date="Mon, 6 Jul 2026 10:00:00 +0200", mid=f"b{uid}",
            body=f"bulk body {uid}"))
    big.start()
    with open(cfg, "a") as f:
        f.write(f"""
[[accounts]]
name = "big"
user = "jane"
auth = "xoauth2"
token_command = "echo test-token"
imap_host = "127.0.0.1"
imap_port = {big.port}
imap_tls = false
""")
    # --no-body first, while no body is cached: the headers alone,
    # and not one message downloaded.
    proc = rmut(["--export", "all", "--no-body", "imap:big/INBOX"])
    assert proc.returncode == 0, proc.stderr
    recs = [json.loads(l) for l in proc.stdout.decode().splitlines()]
    assert len(recs) == 520, len(recs)
    assert all("body" not in r and "attachments" not in r for r in recs), recs[0]
    assert recs[0]["subject"].startswith("bulk "), recs[0]
    assert not any("BODY.PEEK[]" in c.upper() for c in big.commands), \
        [c for c in big.commands if "BODY.PEEK[]" in c.upper()][:3]
    proc = rmut(["--no-body", md])
    assert proc.returncode == 1 and b"go with --export" in proc.stderr, proc.stderr

    proc = rmut(["--export", "all", "imap:big/INBOX"])
    assert proc.returncode == 0, proc.stderr
    recs = [json.loads(l) for l in proc.stdout.decode().splitlines()]
    assert sorted(r["uid"] for r in recs) == list(range(1, 521)), len(recs)
    assert all(r["body"] == f"bulk body {r['uid']}\n" for r in recs)


def scenario_save_part_no_follow(tmp):
    """R97: saving a part never writes through a link at the target
    name; a dangling one read as free and was followed."""
    md = make_maildir(tmp, "md-save-part")
    with open(os.path.join(md, "cur", "1.host:2,S"), "w") as f:
        f.write("From: jane@example.com\nTo: alex@example.com\nSubject: parts\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\nMessage-ID: <sp1@example.com>\n"
                "MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b\"\n\n"
                "--b\nContent-Type: text/plain\n\nhello body\n"
                "--b\nContent-Type: application/octet-stream; name=\"blob.bin\"\n"
                "Content-Disposition: attachment; filename=\"blob.bin\"\n"
                "Content-Transfer-Encoding: base64\n\naGVsbG8gcGFydA==\n--b--\n")
    victim = os.path.join(tmp, "victim")
    link = os.path.join(tmp, "saved.bin")
    os.symlink(victim, link)
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:1")
    r.keys(b"v")
    r.expect("blob.bin")
    r.keys(b"j")
    r.settle()
    r.keys(b"s")
    r.expect("Save to file:")
    r.keys(b"\x15" + link.encode() + b"\r")
    r.expect("exists, not overwriting")
    assert not os.path.exists(victim), "the link was written through"
    fresh = os.path.join(tmp, "fresh.bin")
    r.keys(b"s")
    r.expect("Save to file:")
    r.keys(b"\x15" + fresh.encode() + b"\r")
    wait_for(lambda: os.path.exists(fresh), desc="the part saved to a new name")
    assert open(fresh).read() == "hello part"
    r.keys(b"q")
    r.keys(b"q")
    r.close()
