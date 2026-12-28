"""Saved rules: rules.toml, run-rules, the review, and the moves the
sync carries out."""

from harness import *  # noqa: F401,F403


def scenario_rules_review_and_move(tmp):
    """F1: run-rules puts what each rule would do up for review, v
    opens a rule on its messages, t unticks one, Enter applies the
    rest as marks, and the sync moves the message to its mailbox."""
    md = make_maildir(tmp, "md-rules")
    write_msgs(md, ["ci", "jane", "petr"])
    filed = os.path.join(tmp, "filed")
    rules = os.path.join(tmp, "my-rules.toml")
    with open(rules, "w") as f:
        f.write('[[rules]]\nname = "Builds"\npattern = "~f build-bot"\n'
                f'action = "move"\nto = "{filed}"\n'
                '[[rules]]\nname = "Jane"\npattern = "~f jane@example\\\\.com"\n'
                'action = "flag"\n'
                '[[rules]]\nname = "Broken"\npattern = \'~s "[ci"\'\n'
                'action = "delete"\n')
    cfg = os.path.join(tmp, "rules-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nrules_file = "{rules}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    r.keys(b":exec run-rules\r")
    r.repaint()
    r.expect("Not run (1):", 'Broken: "[ci" is not a regular expression',
             "Rules with something to do (2)", "[x] Builds", "move to " + filed,
             "(1 of 1 messages)", "[x] Jane", "Ticked:2")
    # The first rule's messages, then down past them to the second
    # rule, which t unticks.
    r.keys(b"v")
    r.repaint()
    r.expect("[x] build-bot", "CI failed on main")
    r.keys(b"jjt")
    r.repaint()
    r.expect("[ ] Jane", "Ticked:1")
    r.keys(b"\r")
    r.repaint()
    r.expect("rules: 1 to move; $ carries it out", "Del:1")
    assert not os.path.exists(filed), "nothing moves before the sync"
    r.keys(b"$")
    r.expect("Purge 1 deleted message")
    r.keys(b"y")
    r.expect("synced: 1 deleted")
    wait_for(lambda: os.path.isdir(os.path.join(filed, "cur"))
             and len(os.listdir(os.path.join(filed, "cur"))) == 1,
             desc="the moved message in its mailbox")
    assert len(os.listdir(os.path.join(md, "cur"))) == 1, "only Jane's is left in cur"
    log = open(os.path.join(tmp, "data", "rmut", "rules.log")).read()
    assert "\tBuilds\tmove to " in log and "<msg3@example.com>" in log, log
    # Nothing is left for the rules that ran; the broken one is said.
    r.keys(b":exec run-rules\r")
    r.repaint()
    r.expect("Jane", "Ticked:1")
    r.keys(b"q")
    r.repaint()
    r.expect("rules discarded")
    r.keys(b"x")
    r.close()


def scenario_rules_move_on_imap(tmp):
    """F0/F1: on IMAP a rule's move is the server's: the mark another
    rule set goes first (never \\Deleted, which would arrive in the
    other folder), then one UID MOVE at the purge, and nothing is
    stored or expunged for the message after it has gone."""
    imap = FakeImap()
    imap.capabilities = "IMAP4rev1 IDLE UIDPLUS MOVE"
    for uid, sender, subject, day in ((1, "news@remote.example", "weekly digest", 6),
                                      (2, "sam@remote.example", "a keeper", 7)):
        imap.add(uid, set(), IMAP_MSG.format(
            sender=sender, subject=subject,
            date=f"Mon, {day} Jul 2026 10:00:00 +0200", mid=f"r{uid}",
            body="a body"))
    imap.start()
    rules = os.path.join(tmp, "imap-rules.toml")
    with open(rules, "w") as f:
        f.write('[[rules]]\nname = "Seen"\npattern = "~f news@"\naction = "read"\n'
                '[[rules]]\nname = "News"\npattern = "~f news@"\n'
                'action = "move"\nto = "=News"\n')
    cfg = os.path.join(tmp, "imap-rules-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[identity]
email = "alex@example.com"
[mail]
poll_seconds = 600
folder = "imap:work"
rules_file = "{rules}"
[[accounts]]
name = "work"
user = "jane"
password = "x"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    r = Rmut("imap:work", base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("imap:work/INBOX", "Msgs:2", "weekly digest")
    r.keys(b":exec run-rules\r")
    r.repaint()
    r.expect("[x] Seen", "mark read", "[x] News", "move to imap:work/News", "Ticked:2")
    r.keys(b"\r")
    r.repaint()
    r.expect("rules: 1 to move, 1 marked read", "Del:1")
    assert imap.moved == [], "nothing moves before the sync"
    r.keys(b"$")
    r.expect("Purge 1 deleted message")
    r.keys(b"y")
    r.expect("synced: 1 deleted", timeout=8)
    assert imap.moved == [(1, "News")], (imap.moved, imap.commands)
    ups = [c.split(" ", 1)[1] for c in imap.commands if " " in c]
    stores = [c for c in ups if c.upper().startswith("UID STORE 1 ")]
    assert len(stores) == 1 and "\\Seen" in stores[0] \
        and "\\Deleted" not in stores[0], imap.commands
    move_at = next(i for i, c in enumerate(ups) if c.upper().startswith("UID MOVE"))
    assert ups.index(stores[0]) < move_at, "the mark goes before the move"
    assert not any("EXPUNGE" in c.upper() or c.upper().startswith("UID COPY")
                   for c in ups), imap.commands
    assert 1 not in imap.msgs and 2 in imap.msgs, sorted(imap.msgs)
    r.keys(b"q")
    r.close()


def scenario_rules_made_by_prompts(tmp):
    """F2: create-rule asks for a rule a prompt at a time: what to
    match by, the pattern (a bad one is said and asked again), the
    action, the mailbox, the name; then it is in the rules file, and
    run-rules runs it. Esc on the way saves nothing."""
    md = make_maildir(tmp, "md-make-rule")
    write_msgs(md, ["ci", "jane", "petr"])
    filed = os.path.join(tmp, "filed")
    os.makedirs(os.path.join(filed, "cur"))
    rules = os.path.join(tmp, "made-rules.toml")
    cfg = os.path.join(tmp, "make-rule-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nrules_file = "{rules}"\nmailboxes = ["{filed}"]\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    # Up from the new message to Jane's.
    r.keys(b"k")
    # Called off at the first question, and at a line.
    r.keys(b":exec create-rule\r")
    r.expect("Match mail by: ", "(s)ender", "s(u)bject", "(p)attern")
    r.keys(b"\x07")
    r.repaint()
    r.keys(b":exec create-rule\r")
    r.expect("Match mail by: ")
    r.keys(b"s")
    r.expect("Rule's pattern: ~f \"jane@example\\.com\"")
    r.keys(b"\x07")
    r.repaint()
    assert not os.path.exists(rules), "nothing saved"
    r.keys(b":exec create-rule\r")
    r.expect("Match mail by: ")
    r.keys(b"s")
    r.expect("Rule's pattern: ")
    r.keys(b"\x15~f \"[jane\"\r")
    r.expect("is not a regular expression")
    r.keys(b"\x15~f jane\r")
    r.expect("1 match here. Rule's action: ", "(m)ove")
    r.keys(b"m")
    r.expect("Move to mailbox: ")
    # Tab completes it, as at the save prompt.
    r.keys(filed[:-2].encode() + b"\t")
    r.expect("Move to mailbox: " + filed)
    r.keys(b"\r")
    r.expect("Rule's name: ~f jane: move to " + filed)
    r.keys(b"\x15Jane's\r")
    r.expect("rule saved: Jane's (matches 1 here); run-rules applies it")
    text = open(rules).read()
    assert "Jane's" in text and "~f jane" in text and filed in text, text
    r.keys(b":exec run-rules\r")
    r.expect("[x] Jane's", "move to " + filed, "(1 of 1 messages)")
    r.keys(b"q")
    r.expect("rules discarded")
    r.keys(b"x")
    r.close()


def scenario_rules_in_one_place(tmp):
    """F3: rules lists the saved rules with how many messages each
    matches; t turns one off, J moves it down, e changes it through
    the prompts, n makes one, d deletes one after a question, each
    written to the file at once, and r runs them. A file rmut cannot
    read whole is shown and not written over."""
    md = make_maildir(tmp, "md-rule-list")
    write_msgs(md, ["ci", "jane", "petr"])
    rules = os.path.join(tmp, "list-rules.toml")
    cfg = os.path.join(tmp, "rule-list-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nrules_file = "{rules}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    # No file yet: the list is empty, and says how to begin.
    r.keys(b":exec rules\r")
    r.expect("No rules yet. n makes one", "[Rules:0 On:0]")
    r.keys(b"q")
    r.expect("Msgs:3")
    with open(rules, "w") as f:
        f.write('[[rules]]\nname = "Builds"\npattern = "~f build-bot"\naction = "delete"\n'
                '[[rules]]\nname = "People"\npattern = \'~f "(jane|petr)@"\'\naction = "flag"\n')

    def saved():
        # (name, on) in the file's order; none while it is written.
        with open(rules) as f:
            tables = f.read().split("[[rules]]")[1:]
        return [(t.split('name = "')[1].split('"')[0], "on = false" not in t)
                for t in tables]

    r.keys(b":exec rules\r")
    r.expect("[x] Builds", "1 message  delete", "[x] People", "2 messages  flag",
             "[Rules:2 On:2]")
    r.keys(b"t")
    r.expect("[ ] Builds", "[Rules:2 On:1]")
    assert saved() == [("Builds", False), ("People", True)], saved()
    r.keys(b"J")
    wait_for(lambda: saved() == [("People", True), ("Builds", False)],
             desc="the rule moved down in the file")
    # Up to the other rule and change it: the prompts hold what it has.
    r.keys(b"ke")
    r.expect("Rule's pattern: ~f \"(jane|petr)@\"")
    r.keys(b"\x15~f jane\r")
    r.expect("1 match here. Rule's action: ")
    r.keys(b"\r")
    r.expect("Rule's name: People")
    r.keys(b"\x15Jane\r")
    r.expect("rule saved: Jane (matches 1 here)", "[x] Jane", "flag \u00b7 ~f jane")
    assert saved() == [("Jane", True), ("Builds", False)], saved()
    # A new one, from the selected message (the newest).
    r.keys(b"n")
    r.expect("Match mail by: ")
    r.keys(b"s")
    r.expect("Rule's pattern: ~f \"petr@example\\.com\"")
    r.keys(b"\r")
    r.expect("mark (r)ead")
    r.keys(b"r")
    r.expect("Rule's name: From petr@example.com: mark read")
    r.keys(b"\x15Petr\r")
    r.expect("rule saved: Petr", "[Rules:3 On:2]")
    # The cursor is on it: d asks, Enter keeps it, y does not.
    r.keys(b"d")
    r.expect('Delete rule "Petr"? (y/n): ')
    r.keys(b"\rk")
    r.keys(b"d")
    r.expect('Delete rule "Builds"? (y/n): ')
    assert len(saved()) == 3, saved()
    r.keys(b"y")
    r.expect("rule deleted: Builds", "[Rules:2 On:2]")
    assert saved() == [("Jane", True), ("Petr", True)], saved()
    # Spoilt by hand under the list: said, and left as it is.
    good = open(rules).read()
    spoilt = good + '[[rules]]\nname = "Shred"\npattern = "~A"\naction = "shred"\n'
    with open(rules, "w") as f:
        f.write(spoilt)
    r.keys(b"t")
    r.expect("rules not changed: ", "Not understood (1).", "Shred: unknown action")
    assert open(rules).read() == spoilt, "not written over"
    with open(rules, "w") as f:
        f.write(good)
    r.keys(b"r")
    r.expect("Rules with something to do (2)", "Ticked:2")
    r.keys(b"q")
    r.expect("rules discarded")
    r.keys(b"x")
    r.close()
