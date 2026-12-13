"""Aliases, the address history and the address book."""

from harness import *  # noqa: F401,F403


def scenario_trash_and_alias(tmp):
    """R20: $trash moves purged mail; create-alias appends to the file."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "ci"])
    trash = os.path.join(tmp, "trash")
    cfg = os.path.join(tmp, "trash-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\ntrash = "{trash}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:2")
    r.keys(b"=d$")  # delete CI, sync
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"y")
    r.expect("synced: 1 deleted")
    trashed = [os.path.join(trash, sub, p)
               for sub in ("cur", "new")
               for p in os.listdir(os.path.join(trash, sub))]
    assert len(trashed) == 1, trashed
    assert "CI failed on main" in open(trashed[0]).read()
    assert not any("1751750100" in f
                   for f in os.listdir(os.path.join(md, "cur")))
    # create-alias on the remaining (jane) message
    r.keys(b"a")
    r.expect("Alias as: jane")  # nick prefilled from the address
    r.keys(b"\r")
    r.expect("Address: Jane Doe <jane@example.com>")  # then mutt's Address:
    r.keys(b"\r")
    r.expect("added: alias jane")
    aliases = open(os.path.join(tmp, "no-aliases")).read()
    assert "alias jane Jane Doe <jane@example.com>" in aliases
    r.keys(b"q")
    r.close()


def scenario_address_history(tmp):
    """R130: a send teaches the address history, and a reply teaches
    it the one answered; Tab at a new message's To then finds them by
    part of the name, accents aside, and fills in the whole address.
    The history file is the user's alone."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-ah.eml")
    sendmail = script(tmp, "sendmail-ah.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "ah-editor.sh", '#!/bin/sh\nprintf "ah body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "ah-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\ninclude = "no"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys("Petr Novák <petr@example.com>\r".encode())
    r.expect("Subject:")
    r.keys(b"first\r")
    r.expect("y:Send")
    r.keys(b"y")
    r.expect("message sent")
    # A reply: the one answered is learned too.
    r.keys(b"r")
    r.expect("To:")
    r.keys(b"\r")
    r.expect("Subject:")
    r.keys(b"\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and open(sent_file).read().count("Subject:") == 2,
             desc="both messages sent")
    history = os.path.join(tmp, "data", "rmut", "addresses")
    wait_for(lambda: os.path.exists(history)
             and "jane@example.com" in open(history).read(),
             desc="the reply's address kept")
    assert os.stat(history).st_mode & 0o777 == 0o600
    assert "alex@example.com" not in open(history).read(), "never yourself"
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"nova\t")
    r.expect("To: Petr Novák <petr@example.com>")
    r.keys(b", doe\t")
    r.expect("To: Petr Novák <petr@example.com>, Jane Doe <jane@example.com>")
    r.keys(b"\x07")
    r.keys(b"q")
    r.close()


def scenario_learn_addresses(tmp):
    """R130: rmut --learn-addresses fills the address history from the
    sent mail, a local Sent folder ([mail] sent) and an IMAP one, from
    the headers alone (no body fetched, no flag written); run twice it
    counts nothing twice; and Tab at To then finds them."""
    sent = make_maildir(tmp, "Sent")
    for i, (to, date) in enumerate([
            ("Jane Doe <jane@example.com>", "Mon, 2 Mar 2026 10:00:00 +0000"),
            ("jane@example.com, =?utf-8?q?Petr_Nov=C3=A1k?= <petr@example.com>",
             "Tue, 3 Mar 2026 10:00:00 +0000")]):
        with open(os.path.join(sent, f"cur/17727{i}.1.host:2,S"), "w") as f:
            f.write(f"From: alex@example.com\r\nTo: {to}\r\nSubject: s{i}\r\n"
                    f"Date: {date}\r\nMessage-ID: <s{i}@example.com>\r\n\r\nbody\r\n")
    cfg = os.path.join(tmp, "learn-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n[mail]\nsent = "{sent}"\n')
    env = dict(os.environ)
    env.update(base_env(tmp, {"RMUT_CONFIG": cfg}))

    def rmut(args):
        return subprocess.run([RMUT, *args], env=env, capture_output=True,
                              timeout=15)

    history = os.path.join(tmp, "data", "rmut", "addresses")

    def entries():
        out = {}
        for line in open(history).read().splitlines():
            addr, name, count, last = line.split("\t")
            out[addr] = (name, int(count))
        return out

    proc = rmut(["--learn-addresses"])
    assert proc.returncode == 0, proc.stderr
    assert b"learned 2 address(es) from 2 message(s)" in proc.stderr, proc.stderr
    assert entries() == {"jane@example.com": ("Jane Doe", 2),
                         "petr@example.com": ("Petr Novák", 1)}, entries()
    assert os.stat(history).st_mode & 0o777 == 0o600
    proc = rmut(["--learn-addresses", "-f", sent])
    assert proc.returncode == 0, proc.stderr
    assert entries()["jane@example.com"] == ("Jane Doe", 2), "counted once"
    proc = rmut(["--learn-addresses", "-s", "x"])
    assert proc.returncode == 1 and b"--learn-addresses reads" in proc.stderr, proc.stderr

    imap = FakeImap()
    imap.add(1, {"\\Seen"}, (
        "From: alex@example.com\r\nTo: Sam Roe <sam@example.com>\r\n"
        "Cc: jane@example.com\r\nSubject: remote\r\n"
        "Date: Wed, 4 Mar 2026 10:00:00 +0000\r\nMessage-ID: <r1@remote>\r\n\r\nbody\r\n"))
    imap.start()
    with open(cfg, "a") as f:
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
    proc = rmut(["--learn-addresses", "-f", "imap:test/Sent"])
    assert proc.returncode == 0, proc.stderr
    assert entries()["sam@example.com"] == ("Sam Roe", 1), entries()
    assert entries()["jane@example.com"] == ("Jane Doe", 2), entries()
    assert not any("BODY.PEEK[]" in c.upper() for c in imap.commands), imap.commands
    assert not any("STORE" in c.upper() for c in imap.commands), imap.commands

    # R134: a Sent folder past the 500 headers a first open mirrors:
    # the oldest message's recipient is learned too.
    big = FakeImap()
    for uid in range(1, 521):
        big.add(uid, {"\\Seen"}, (
            f"From: alex@example.com\r\nTo: p{uid}@example.com\r\n"
            f"Subject: bulk {uid}\r\nDate: Mon, 2 Mar 2026 10:00:00 +0000\r\n"
            f"Message-ID: <b{uid}@remote>\r\n\r\nbody\r\n"))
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
    proc = rmut(["--learn-addresses", "-f", "imap:big/Sent"])
    assert proc.returncode == 0, proc.stderr
    assert b"from 520 message(s)" in proc.stderr, proc.stderr
    assert "p1@example.com" in entries() and "p520@example.com" in entries()

    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    r = Rmut(md, env)
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"roe\t")
    r.expect("To: Sam Roe <sam@example.com>")
    r.keys(b"\x07")
    r.keys(b"q")
    r.close()


def scenario_learning_from_the_start(tmp):
    """R135: Tab with nothing learned says how to learn; :exec
    learn-addresses learns from the Sent folder in the background,
    and Tab then finds the person; a first start with no history file
    learns by itself."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent = make_maildir(tmp, "Sent")
    with open(os.path.join(sent, "cur/1772700000.1.host:2,S"), "w") as f:
        f.write("From: alex@example.com\r\nTo: Sam Roe <sam@example.com>\r\n"
                "Subject: s1\r\nDate: Mon, 2 Mar 2026 10:00:00 +0000\r\n"
                "Message-ID: <s1@example.com>\r\n\r\nbody\r\n")
    cfg = os.path.join(tmp, "learn-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n[mail]\nsent = "{sent}"\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    history = os.path.join(tmp, "data", "rmut", "addresses")
    # The runner's empty history: nothing learned, no first start.
    r = Rmut(md, env)
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"roe\t")
    r.expect("no addresses learned yet", ":exec learn-addresses")
    r.keys(b"\x07")
    r.keys(b":exec learn-addresses\r")
    r.expect("learned 1 address(es) from 1 message(s)")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"roe\t")
    r.expect("To: Sam Roe <sam@example.com>")
    r.keys(b"\x07")
    r.keys(b"q")
    r.close()
    # No history file: the first start learns by itself.
    os.remove(history)
    r = Rmut(md, env)
    r.expect("learned 1 address(es) for Tab", "address_history = false")
    assert "sam@example.com" in open(history).read()
    r.keys(b"q")
    r.close()


def scenario_address_book(tmp):
    """R136: Q with no query_command lists the aliases and the address
    history (an empty query lists all), saying which is an alias and
    how often each was written to; d forgets a typo once sent and
    removes an alias, after a question; a makes an alias again; Enter
    composes to the entry."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    history = os.path.join(tmp, "data", "rmut", "addresses")
    with open(history, "w") as f:
        f.write("jane@example.com\tJane Doe\t3\t1772000000\n"
                "sam@exmaple.com\tSam Roe\t1\t1772000000\n")
    aliases = os.path.join(tmp, "no-aliases")
    with open(aliases, "w") as f:
        f.write("alias jane Jane Doe <jane@example.com>\n")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:1")
    r.keys(b"Q")
    r.expect("Query:")
    r.keys(b"\r")
    r.expect("address book [Found:2]", "a:Alias d:Forget",
             "Jane Doe <jane@example.com>  (alias jane, 3 sent)",
             "Sam Roe <sam@exmaple.com>  (1 sent)")
    r.keys(b"j")
    r.keys(b"d")
    r.expect("Forget sam@exmaple.com? (y/n)")
    r.keys(b"y")
    r.expect("forgot sam@exmaple.com", "[Found:1]")
    assert "sam@exmaple.com" not in open(history).read()
    r.keys(b"a")
    r.expect("already an alias: jane")
    r.keys(b"d")
    r.expect("Remove alias jane? (y/n)")
    r.keys(b"y")
    r.expect("removed alias jane", "Jane Doe <jane@example.com>  (3 sent)")
    assert "alias jane" not in open(aliases).read()
    r.keys(b"a")
    r.expect("Alias as: jane")
    r.keys(b"\r")
    r.expect("added: alias jane", "(alias jane, 3 sent)")
    r.keys(b"\r")
    r.expect("To: Jane Doe <jane@example.com>")
    r.keys(b"\x07")
    r.keys(b"q")
    r.close()


def scenario_alias_when_needed(tmp):
    """R131: Alt+a at To makes an alias of the address Tab filled in
    and gives the To line back; create-alias asks mutt's two questions
    and refuses a nick already taken, in mutt's words."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    history = os.path.join(tmp, "data", "rmut", "addresses")
    with open(history, "w") as f:
        f.write("petr@example.com\tPetr Novák\t3\t1772000000\n")
    aliases = os.path.join(tmp, "no-aliases")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"nov\t")
    r.expect("To: Petr Novák <petr@example.com>")
    r.keys(b"\x1ba")
    r.expect("Alias as: petr")
    r.keys(b"\r")
    r.expect("added: alias petr")
    r.expect("To: Petr Novák <petr@example.com>")
    r.keys(b"\x07")
    wait_for(lambda: "alias petr Petr Novák <petr@example.com>"
             in open(aliases).read(), desc="the alias written")
    r.keys(b"a")
    r.expect("Alias as: jane")
    r.keys(b"\r")
    r.expect("Address: Jane Doe <jane@example.com>")
    r.keys(b"\r")
    r.expect("added: alias jane")
    r.keys(b"a")
    r.expect("Alias as: jane")
    r.keys(b"\r")
    r.expect("You already have an alias defined with that name!")
    assert open(aliases).read().count("alias jane") == 1
    r.keys(b"q")
    r.close()
