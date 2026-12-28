"""The index: moving, marking, threads, tags, limits and sync."""

from harness import *  # noqa: F401,F403


def scenario_sync_delete_flag_limit(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "petr", "ci"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")
    r.keys(b"\r")  # read Petr's (new/) message
    r.keys(b"i")
    r.keys(b"$")
    r.expect("synced: 0 deleted, 1 updated")
    assert os.listdir(os.path.join(md, "new")) == []
    assert os.path.exists(os.path.join(md, "cur", "1751866200.2.host:2,S"))
    r.keys(b"=")  # first (CI)
    r.keys(b"d")
    r.expect("Del:1")
    r.keys(b"$")  # deletions pending -> purge prompt
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"y")
    r.expect("synced: 1 deleted")
    assert not any("1751750100" in f for f in os.listdir(os.path.join(md, "cur")))
    r.keys(b"*F$")  # flag newest, sync
    flagged = os.path.join(md, "cur", "1751866200.2.host:2,FS")
    wait_for(lambda: os.path.exists(flagged), desc="flagged rename on disk")
    r.keys(b"l~f jane\r")
    r.expect("Msgs:1/2", "limit:~f jane")
    r.keys(b"l")
    r.keys(b"\x15\r")  # ctrl+u clears the prefilled limit
    r.expect("Msgs:2")
    # patterns v2: OR, negation, and error reporting
    r.keys(b"l~f jane|~f petr\r")
    r.expect("limit:~f jane|~f petr")
    r.keys(b"l\x15!~f jane\r")
    r.expect("limit:!~f jane")
    r.keys(b"l\x15~J\r")
    r.expect("bad pattern: unknown pattern ~J")
    r.keys(b"l\x15\r")  # back to all
    r.keys(b"q")
    r.close()


def scenario_threads_and_fold(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "petr", "ci", "alice"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:4")
    r.keys(b"ot")
    r.expect("sorted by threads", "└>")
    # The cursor starts on Petr (first new, like mutt); move to Alice
    # in Jane's thread before folding.
    r.keys(b"*k")
    r.keys(b"\x1bv")  # Alt+v: fold the thread under the cursor (Alice -> Jane's thread)
    r.expect("(1 hidden)")
    r.keys(b"\x1bv")
    r.expect("Re: Lunch on Friday?")
    r.keys(b"q")
    r.close()


def scenario_triage(tmp):
    """R25: Tab/Alt+Tab jump to the next/previous new-or-unread
    message (wrapping), and D/U/T/ctrl+t apply delete/undelete/tag/
    untag to every pattern match; verified on disk after the purge."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "ci"])  # both seen
    with open(os.path.join(md, "cur/1751882400.7.host:2,"), "w") as f:
        f.write(
            "From: Ops Bot <ops@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: Disk almost full\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <msg7@example.com>\r\n\r\n"
            "Please replace the disk before nine.\r\n"
        )
    with open(os.path.join(md, "cur/1752022800.8.host:2,"), "w") as f:
        f.write(
            "From: Night Runner <night@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: Night build done\r\nDate: Thu, 9 Jul 2026 01:00:00 +0200\r\n"
            "Message-ID: <msg8@example.com>\r\n\r\n"
            "The night build finished green.\r\n"
        )

    def on_disk(base):
        return any(
            f.startswith(base)
            for sub in ("cur", "new")
            for f in os.listdir(os.path.join(md, sub))
        )

    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:4", "Disk almost full", "Night build done")
    # No new mail, so the index starts on the last message (night,
    # unread). Tab wraps around to the other unread one (urgent).
    r.keys(b"\t\r")
    r.expect("Please replace the disk before nine.")
    r.keys(b"q")
    r.keys(b"\t\r")  # forward, no wrap: night is still unread
    r.expect("The night build finished green.")
    r.keys(b"q")
    # Mark jane unread again, jump back to her with Alt+Tab from the end.
    r.keys(b"=jN*")
    r.keys(b"\x1b\t\r")
    r.expect("Are you free for lunch on Friday?")
    r.keys(b"q")
    # Tag everything, untag the ops message, delete the tagged rest.
    r.keys(b"T")
    r.keys(b"!~s zzznothing\r")
    r.expect("4 tagged")
    r.keys(b"\x14")  # ctrl+t untag-pattern
    r.keys(b"~f ops\r")
    r.expect("1 untagged")
    r.keys(b";d")  # deletes the 3 still-tagged (ci, jane, night)
    # Undelete jane by pattern, re-delete the ops message by pattern.
    r.keys(b"U")
    r.keys(b"~s lunch\r")
    r.keys(b"D")
    r.keys(b"~f ops\r")
    r.settle()
    r.keys(b"$y")  # purge ci, night, urgent
    wait_for(
        lambda: not on_disk("1751750100.3")
        and not on_disk("1752022800.8")
        and not on_disk("1751882400.7"),
        desc="pattern-deleted messages purged",
    )
    assert on_disk("1751790000.1"), "undelete-pattern should have saved jane"
    r.keys(b"q")
    r.close()


def scenario_tag_save_sort(tmp):
    """Config sort/date_format, tagging with ;-prefix, save to mailbox."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "petr", "ci"])
    save_dir = os.path.join(tmp, "archive")
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write('[index]\nsort = "reverse-date"\ndate_format = "%Y|%m"\n\n'
                f'[mail]\nsave = "{save_dir}"\n\n'
                '[ui]\nstatus_format = '
                '"---rmut: %f [Msgs:%?M?%M/?%m %?t?Tagged:%t&no tags?'
                '%?d? Del:%d?] (sort:%s)"\n\n'
                '[[color_index]]\npattern = "~f jane"\nfg = "yellow"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config}))
    r.expect("Msgs:3", "(sort:date-rev)", "2026|07", "no tags")
    r.keys(b"=")    # first entry (newest, reverse-date)
    r.keys(b"t")    # tag the first; t advances
    r.expect("Tagged:1")  # the custom status_format counts it
    r.keys(b"t")    # tag the second
    r.keys(b";d")   # delete all tagged
    # mutt's $delete_untag: the marks take the tags off with them.
    r.expect("applied to 2", "Del:2", "no tags")
    r.keys(b"=tt")  # tag both again (t advances)
    r.expect("Tagged:2")
    r.keys(b";u")   # and undelete them again (Del:1 below proves it)
    r.keys(b"s")    # save the selected message
    r.expect("Save to mailbox:")
    r.keys(b"\r")   # accept the configured default
    r.expect("saved to", "Del:1")
    msgs = [p for sub in ("cur", "new")
            for p in os.listdir(os.path.join(save_dir, sub))]
    assert len(msgs) == 1, msgs
    r.keys(b"qy")   # quit, and the pending deletion asks to purge
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"n")    # keep it marked deleted; flags are written, rmut quits
    r.close()


def scenario_patterns_v3(tmp):
    """R31's pattern terms reach the index through the keys: the limit
    prompt (`l`) and a pattern-op (`T`). Which messages each term
    matches is asserted in the session tests, where it is a value
    rather than a screen scrape (rmut-session/src/tests.rs)."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "ci"])
    # A message carrying an unusual header, so the limit has something
    # only ~h finds.
    with open(os.path.join(md, "cur", "1751790500.9.host:2,S"), "w") as f:
        f.write("From: bulk@example.com\r\nTo: alex@example.com\r\n"
                "Subject: newsletter\r\nDate: Mon, 6 Jul 2026 11:00:00 +0200\r\n"
                "Message-ID: <msg9@example.com>\r\n"
                "X-Spam-Score: 9.5\r\n\r\nbody\r\n")
    # A duplicate of jane's message: same Message-ID, different file.
    with open(os.path.join(md, "cur", "1751790600.10.host:2,S"), "w") as f:
        f.write("From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
                "Subject: Lunch on Friday? (dup)\r\n"
                "Date: Mon, 6 Jul 2026 12:00:00 +0200\r\n"
                "Message-ID: <msg1@example.com>\r\n\r\nsecond copy\r\n")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:4")
    # The limit prompt takes a pattern and the status bar shows it.
    r.keys(b"l~h x-spam\r")
    r.expect("Msgs:1/4", "limit:~h x-spam")
    # Ctrl+U clears the prefill, and an empty limit is all of them.
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.expect("Msgs:4")
    # A pattern-op takes the same terms.
    r.keys(b"T~=\r")
    r.expect("2 tagged")
    r.keys(b"x")
    r.close()


def scenario_mailing_lists(tmp):
    """R34: mail.lists/subscribed drive ~l, L replies to the list only
    (List-Post, else a known list address in To/Cc), a group reply
    honours the sender's Mail-Followup-To, and mail to a subscribed
    list carries one."""
    md = make_maildir(tmp, "md-lists")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751791000.20.host:2,S"), "w") as f:
        f.write("From: Dev Person <dev-person@example.com>\r\n"
                "To: rmut-dev@lists.example.com\r\n"
                "Subject: patch review\r\n"
                "Date: Mon, 6 Jul 2026 13:00:00 +0200\r\n"
                "Message-ID: <list1@example.com>\r\n"
                "List-Id: Dev talk <rmut-dev.lists.example.com>\r\n"
                "List-Post: <mailto:rmut-dev@lists.example.com>\r\n\r\n"
                "please review\r\n")
    with open(os.path.join(md, "cur", "1751791100.21.host:2,S"), "w") as f:
        f.write("From: Careful Sender <careful@example.com>\r\n"
                "To: alex@example.com\r\nCc: petr@example.com\r\n"
                "Subject: reply here please\r\n"
                "Date: Mon, 6 Jul 2026 14:00:00 +0200\r\n"
                "Message-ID: <mft1@example.com>\r\n"
                "Mail-Followup-To: followup@example.com\r\n\r\n"
                "use the followup address\r\n")
    sent_file = os.path.join(tmp, "sent-lists.eml")
    sendmail = script(tmp, "sendmail-lists.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "lists-editor.sh", '#!/bin/sh\nprintf "reply body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "lists-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                f'subscribed = ["rmut-dev@lists.example.com"]\n'
                f'lists = ["announce@lists.example.com"]\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    r.expect("Msgs:3")
    # ~l limits to mail addressed to a known list
    r.keys(b"l~l\r")
    r.expect("Msgs:1/3", "patch review")
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.expect("Msgs:3")

    # L on a non-list message refuses instead of mailing the author
    r.keys(b"=")  # oldest first: jane's message
    r.expect("Lunch on Friday?")
    r.keys(b"L")
    r.expect("not a message from a known mailing list")

    # L on the list message replies to the list alone, and being
    # subscribed puts a Mail-Followup-To on it without my address
    r.keys(b"l~l\r")
    r.expect("Msgs:1/3")
    r.keys(b"L")
    r.expect("To:")
    r.keys(b"\r")       # take the prefilled list address
    r.expect("Subject:")
    r.keys(b"\r")       # take "Re: patch review"
    r.expect("Include")
    r.keys(b"y")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: Re: patch review" in open(sent_file).read(),
             desc="list reply sent")
    text = open(sent_file).read()
    assert "To: rmut-dev@lists.example.com" in text
    assert "dev-person@example.com" not in text.split("\n\n")[0], \
        "a list reply does not go to the author"
    assert "Mail-Followup-To: rmut-dev@lists.example.com" in text
    assert "alex@example.com" not in text.split("Mail-Followup-To:")[1].split("\n")[0], \
        "subscribed: my address stays out of Mail-Followup-To"

    # a group reply honours the sender's Mail-Followup-To
    os.truncate(sent_file, 0)
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.keys(b"l~i mft1@\r")
    r.expect("Msgs:1/3", "reply here please")
    r.keys(b"g")
    r.expect("To:")
    r.keys(b"\r")
    r.expect("Subject:")
    r.keys(b"\r")
    r.expect("Include")
    r.keys(b"y")        # include the original, as the list reply did
    r.expect("Atts:0")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: Re: reply here please" in open(sent_file).read(),
             desc="group reply sent")
    text = open(sent_file).read()
    assert "To: followup@example.com" in text
    assert "Cc:" not in text, "Mail-Followup-To replaces the recipient set"
    r.keys(b"x")
    r.close()


def scenario_undo(tmp):
    """Beyond mutt: `z` walks back the last step from the index, the
    pager and after a save, and a sync puts the changes out of its
    reach. What each step restores is asserted in the session tests;
    this is about the key reaching it (rmut-session/src/tests.rs)."""
    md = make_maildir(tmp, "md-undo")
    write_msgs(md, ["jane", "petr", "ci"])
    target = os.path.join(tmp, "md-undo-archive")

    def files():
        return sorted(os.listdir(os.path.join(md, "cur"))
                      + os.listdir(os.path.join(md, "new")))

    start = files()
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")

    # One delete, walked back.
    r.keys(b"d")
    r.expect("Del:1")
    r.keys(b"z")
    r.expect("undone: delete (1 message(s))")

    # A pattern delete is one step, however many it marked.
    r.keys(b"D~A\r")
    r.expect("3 deleted")
    r.keys(b"z")
    r.expect("undone: deleted by pattern (3 message(s))")

    # A delete from the pager lands on the same stack (the oldest
    # message is already seen, so opening it changes nothing else).
    r.keys(b"=\r")
    r.settle()
    r.keys(b"d")
    r.settle()
    r.keys(b"iz")
    r.settle()

    # A save leaves a copy behind and marks the original deleted;
    # undoing takes both back.
    r.keys(b"s")
    r.expect("Save to mailbox:")
    r.keys(target.encode() + b"\r")
    r.expect("original marked deleted")
    wait_for(lambda: len(os.listdir(os.path.join(target, "cur"))) == 1,
             desc="the saved copy")
    # (No screen assertion here: the status that replaces "saved to
    # ..." shares its characters, and ratatui redraws only changed
    # cells, so the accumulated pty text is not a reliable witness.
    # The copy going away, and the sync below, are.)
    r.keys(b"z")
    wait_for(lambda: os.listdir(os.path.join(target, "cur")) == [],
             desc="the saved copy removed")

    # Nothing is pending after all that, so the sync writes nothing:
    # the maildir is byte for byte where it started, flag suffixes
    # included. (A status assertion would be unreliable here, for the
    # cell-diff reason above.)
    r.keys(b"$")
    r.settle()
    assert files() == start, files()

    # A written change is out of undo's reach.
    r.keys(b"d$y")
    wait_for(lambda: len(files()) == len(start) - 1, desc="the purge")
    r.keys(b"z")
    r.expect("nothing to undo")
    r.keys(b"x")
    r.close()


def scenario_search_direction(tmp):
    """R45: Alt+/ searches backwards and n keeps going that way, which
    is what makes a ./, macro pair step through the messages marked
    for deletion in both directions and rescue one from the middle."""
    md = make_maildir(tmp, "md-searchdir")
    # Oldest first: 1 ci, 2 jane, 3 petr, 4 alice. Three of them get
    # marked, so forward and backward from the same place land on
    # different messages and the test can tell the two apart.
    write_msgs(md, ["ci", "jane", "petr", "alice"])
    cfg = os.path.join(tmp, "searchdir-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                '[macros.index]\n'
                '"." = "/~D<enter>"\n'
                '"," = "<alt+/>~D<enter>"\n')

    def files():
        return [os.path.join(md, sub, n)
                for sub in ("cur", "new")
                for n in os.listdir(os.path.join(md, sub))]

    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:4")

    r.keys(b"D~s CI\r")
    r.expect("1 deleted")
    r.keys(b"D~f petr\r")
    r.keys(b"D~f alice\r")
    r.settle()

    # Sitting on the unmarked message at 2: . walks forward to the
    # marked one at 3, and , from there walks backwards to 1, not
    # forward to 4. The pager's "Message n/m" is what tells them
    # apart, since either direction would find something.
    r.keys(b"=j")
    r.settle()
    r.keys(b".")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 3/4")
    r.keys(b"i,")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 1/4", "CI failed on main")
    r.keys(b"i")

    # Rescue that one from the middle of the run, and purge the rest.
    r.keys(b"u")
    r.settle()
    r.keys(b"$y")
    wait_for(lambda: len(files()) == 2, desc="the other two purged")
    left = [open(f, encoding="utf-8", errors="replace").read() for f in files()]
    assert not any("petr@example.com" in t or "alice@example.com" in t for t in left), left
    assert any("CI failed on main" in t for t in left), left
    r.keys(b"x")
    r.close()


def scenario_thread_ops(tmp):
    """R42: Alt+d/u/t act on the whole thread, Ctrl+D/Ctrl+U on the
    subthread under the cursor, and Alt+n/Alt+p step between threads.
    All of it needs thread sort, as it does in mutt."""
    md = make_maildir(tmp, "md-threads")
    # ci, then Jane's thread (jane -> alice -> bob), then petr:
    # 5 rows, 3 thread roots.
    write_msgs(md, ["jane", "petr", "ci", "alice", "bob"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:5")

    # Without thread sort they refuse, like mutt.
    r.keys(b"\x1bd")
    r.expect("thread operations need thread sort")

    r.keys(b"ot")
    r.expect("sorted by threads")

    # Alt+n / Alt+p walk the roots: row 1 ci, row 2 jane, row 5 petr.
    r.keys(b"=\x1bn")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 2/5")
    r.keys(b"i\x1bn")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 5/5")
    r.keys(b"i\x1bp\x1bp")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 1/5")
    r.keys(b"i")

    # Alt+d takes the thread the cursor sits in, all three of it, and
    # one z brings it back.
    r.keys(b"=j\x1bd")
    r.expect("3 deleted")
    r.keys(b"z")
    r.repaint()
    r.expect("undone: delete thread (3 message(s))")

    # Ctrl+D takes the message under the cursor and its replies only.
    r.keys(b"j\x04")
    r.repaint()
    r.expect("2 deleted")
    r.keys(b"z")
    r.repaint()
    r.expect("undone: delete subthread (2 message(s))")

    # Alt+t tags the thread, and follows the cursor's tag like mutt:
    # a second press untags it.
    r.keys(b"k\x1bt")
    r.repaint()
    r.expect("3 tagged")
    r.keys(b"\x1bt")
    r.repaint()
    r.expect("3 untagged")

    # Nothing reached disk: every mark was walked back.
    r.keys(b"$")
    r.repaint()
    r.expect("synced: 0 deleted")
    r.keys(b"x")
    r.close()


def scenario_thread_surgery(tmp):
    """R63: # breaks a thread at the cursor, & links the tagged
    messages under it, Ctrl+R marks a thread read, P climbs to the
    parent; the file is rewritten and z writes it back."""
    md = make_maildir(tmp, "md-surgery")
    # jane -> alice -> bob is one thread; petr and ci stand alone.
    write_msgs(md, ["jane", "petr", "ci", "alice", "bob"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:5")
    r.keys(b"ot")
    r.expect("sorted by threads")

    # P from bob (row 4) climbs to alice, then jane, then refuses.
    r.keys(b"=jjj")
    r.settle()
    r.keys(b"P")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 3/5")
    r.keys(b"iP")
    r.settle()
    r.keys(b"\r")
    r.expect("Message 2/5")
    r.keys(b"iP")
    r.expect("no parent message")

    # Ctrl+R marks Jane's thread read; z takes it back.
    r.keys(b"\x12")
    r.expect("3 marked read")
    r.keys(b"z")
    r.expect("undone: read thread (3 message(s))")

    # # on alice: alice and bob become a thread of their own, and the
    # file no longer says In-Reply-To.
    alice = os.path.join(md, "cur", MSGS["alice"][0].split("/")[-1])
    r.keys(b"j#")
    r.expect("thread broken")
    r.settle()
    with open(alice) as f:
        text = f.read()
    assert "In-Reply-To" not in text, text
    assert "Count me in too" in text, text

    # & hangs the tagged alice back under jane. Tag advances the
    # cursor (mutt's tag-entry), so after breaking, alice sits at row
    # 4: tag her, climb to jane at row 2, link.
    r.keys(b"tkkk&")
    r.expect("1 linked")
    r.settle()
    with open(alice) as f:
        text = f.read()
    assert "In-Reply-To: <msg1@example.com>" in text, text

    # Back down the stack: the link, the tag the `t` key made, then
    # the break, each its own step.
    r.keys(b"z")
    r.expect("undone: link threads (1 message(s))")
    r.keys(b"z")
    r.expect("undone: tag (1 message(s))")
    r.keys(b"z")
    r.expect("undone: break thread (1 message(s))")
    with open(alice) as f:
        text = f.read()
    assert "In-Reply-To: <msg1@example.com>" in text, text
    assert "References: <msg1@example.com>" in text, text

    # The thread patterns: only Jane's thread has bob in it.
    r.keys(b"l~(~f bob)\r")
    r.expect("Msgs:3")
    r.keys(b"l\r")
    r.expect("Msgs:5")
    r.keys(b"x")
    r.close()


def scenario_labels_and_flags(tmp):
    """R64: Y sets an X-Label that ~y finds, %y shows and o y sorts by;
    V shows the version; the pattern table gains ~R/~O/~Q and refuses
    the crypto terms by name."""
    md = make_maildir(tmp, "md-labels")
    write_msgs(md, ["jane", "petr", "ci"])
    cfg = os.path.join(tmp, "labels-config.toml")
    with open(cfg, "w") as f:
        f.write('[index]\nformat = "%4C %Z %-6d %-10y %s"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")

    # Y labels the message under the cursor; %y shows it in the index.
    r.keys(b"=Ywork\r")
    r.expect("labelled 1 message(s)", "work")
    r.settle()

    # ~y finds it.
    r.keys(b"l~y work\r")
    r.expect("Msgs:1")
    r.settle()
    r.keys(b"l\x15\r")  # ctrl+u clears the line, enter drops the limit
    r.expect("Msgs:3")
    r.settle()

    # V shows the version.
    r.keys(b"V")
    r.expect(f"rmut {VERSION}")
    r.settle()

    # A refused pattern names itself.
    r.keys(b"l\x15~G\r")
    r.expect("~G is not supported")
    r.keys(b"x")
    r.close()


def scenario_navigation(tmp):
    """R68: number-jump moves to a message by index, @ shows the
    sender's full address, o o sorts by To."""
    md = make_maildir(tmp, "md-nav")
    write_msgs(md, ["jane", "petr", "ci", "alice"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:4")

    # Type 3 then Enter: jump to message 3.
    r.keys(b"3")
    r.expect("Jump to message: 3")
    r.keys(b"\r")
    r.settle()
    r.keys(b"\r")  # open it
    r.expect("Message 3/4")
    r.keys(b"i")

    # @ shows the full From address of the selected message.
    r.keys(b"=@")
    r.expect("@example.com")

    # Sort by To (o then o).
    r.keys(b"oo")
    r.expect("sorted by to")

    # A number past the end says so.
    r.keys(b"99\r")
    r.expect("no message 99")
    r.keys(b"x")
    r.close()


def scenario_simple_search(tmp):
    """R74: $simple_search expands a bare word; adding ~b %s makes a
    bare search find the body too."""
    md = make_maildir(tmp, "md-simple")
    # "budget" is in one subject and one body.
    with open(os.path.join(md, "cur", "1751000001.1.host:2,S"), "w") as f:
        f.write("From: a@x\r\nSubject: the budget\r\nDate: Mon, 10 Mar 2024 10:00:00 +0000\r\n"
                "Message-ID: <s1@x>\r\n\r\nhello\r\n")
    with open(os.path.join(md, "cur", "1751000002.2.host:2,S"), "w") as f:
        f.write("From: a@x\r\nSubject: lunch\r\nDate: Tue, 11 Mar 2024 10:00:00 +0000\r\n"
                "Message-ID: <s2@x>\r\n\r\nthe budget is tight\r\n")
    cfg = os.path.join(tmp, "simple-config.toml")
    with open(cfg, "w") as f:
        f.write('[mail]\nsimple_search = "~f %s | ~s %s | ~b %s"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:2")
    # A bare word, with the body in the template, finds both.
    r.keys(b"lbudget\r")
    r.expect("Msgs:2")
    r.keys(b"l\r")
    r.expect("Msgs:2")
    r.keys(b"x")
    r.close()


def scenario_page_motion(tmp):
    """R77: H and M jump to the top and middle of the visible page."""
    md = make_maildir(tmp, "md-page")
    # Enough messages to fill more than a screen.
    for i in range(20):
        with open(os.path.join(md, "cur", f"17510000{i:02d}.1.host:2,S"), "w") as f:
            f.write(f"From: a@x\r\nSubject: msg {i:02d}\r\n"
                    f"Date: Mon, 10 Mar 2024 10:00:00 +0000\r\nMessage-ID: <m{i}@x>\r\n\r\nbody\r\n")
    r = Rmut(md, base_env(tmp), rows=14)
    r.expect("Msgs:20")

    def opened_number():
        # Drop the scrollback first, so we read this frame's number,
        # not one left in the cumulative buffer. Sync on "/20" (a clean
        # render; a stale cell-diff artifact reads "Message2020").
        r.buf = ""
        r.expect("/20")
        return int(re.findall(r"Message(\d+)/20", squash(r.buf))[-1])

    # Jump to the last message: the page scrolls to the bottom.
    r.keys(b"*\r")
    assert opened_number() == 20
    r.keys(b"i")
    r.settle()
    # H moves to the top of that scrolled page -- off the bottom, but
    # not all the way back to message 1.
    r.keys(b"H\r")
    top = opened_number()
    assert 1 < top < 20, top
    r.keys(b"i")
    r.settle()
    # M is the middle of the page: below the top, above the bottom.
    r.keys(b"M\r")
    mid = opened_number()
    assert top < mid < 20, (top, mid)
    r.keys(b"ix")
    r.close()


def scenario_subject_threading(tmp):
    """R90: mail that carries no References at all still reads as one
    thread, the way mutt's pseudo-threading has it; $strict_threads
    turns it off, and # takes one message out of the group for good."""
    md = make_maildir(tmp, "md-subject")
    # A notification robot: a fresh Message-ID every time, no
    # References anywhere, one subject.
    subject = "epog-devel | mediator error logging (!1661)"
    for i, hour in enumerate((10, 11, 12)):
        prefix = "" if i == 0 else "Re: "
        with open(os.path.join(md, "cur", f"175179000{i}.{i}.host:2,S"), "w") as f:
            f.write(f"From: gitlab@example.com\r\nTo: alex@example.com\r\n"
                    f"Subject: {prefix}{subject}\r\n"
                    f"Date: Mon, 6 Jul 2026 {hour}:00:00 +0200\r\n"
                    f"Message-ID: <note{i}@example.com>\r\n\r\nnote {i}\r\n")
    with open(os.path.join(md, "cur", "1751790009.9.host:2,S"), "w") as f:
        f.write("From: jane@example.com\r\nSubject: lunch?\r\n"
                "Date: Mon, 6 Jul 2026 13:00:00 +0200\r\n"
                "Message-ID: <lunch@example.com>\r\n\r\nfree friday?\r\n")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:4")
    r.keys(b"ot")
    r.expect("sorted by threads")
    # The two replies hang under the first, and the tree stars them:
    # mutt's mark for a message placed by its subject.
    r.expect("└*")
    r.keys(b"=\x1bv")           # Alt+v folds the thread at the cursor
    r.expect("(2 hidden)")
    r.keys(b"\x1bv")

    # $strict_threads takes the grouping away again. The buffer is
    # cumulative, so drop what is in it before asking for a screen
    # without the star on it.
    r.keys(b":set strict_threads=yes\r")
    r.repaint()
    r.buf = ""
    r.repaint()
    r.expect("lunch?", absent=("└*",))
    r.keys(b":set strict_threads=no\r")
    r.repaint()
    r.expect("└*")

    # # on a grouped message takes it out and keeps it out: the file
    # says so, which is how it survives a restart.
    r.keys(b"=j#")
    r.expect("thread broken")
    r.settle()
    text = open(os.path.join(md, "cur", "1751790001.1.host:2,S")).read()
    assert "X-Rmut-Thread: broken" in text, text
    r.keys(b"z")
    r.expect("undone: break thread (1 message(s))")
    r.keys(b"x")
    r.close()


def scenario_folder_shorthand(tmp):
    """R43: =x and +x name a mailbox under [mail] folder, whether
    typed at a prompt, replayed from a macro, or written in the
    config."""
    root = os.path.join(tmp, "Mail")
    md = make_maildir(root, "inbox")
    make_maildir(root, "archive")
    write_msgs(md, ["jane", "ci"])
    cfg = os.path.join(tmp, "shorthand-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nfolder = "{root}"\n'
                'mailboxes = ["=inbox", "=archive"]\n'
                'trash = "=trash"\n'
                '[macros.index]\n'
                'A = "s=archive<enter>"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:2")

    # Typed at the save prompt.
    r.keys(b"=s")
    r.expect("Save to mailbox:")
    r.keys(b"=archive\r")
    r.repaint()
    r.expect("saved to " + os.path.join(root, "archive"))
    wait_for(lambda: len(os.listdir(os.path.join(root, "archive", "cur"))) == 1,
             desc="the copy under =archive")
    r.keys(b"z")
    r.repaint()

    # Replayed from a macro, which is how an imported mutt config
    # reaches it: "<save-message>=archive<enter>".
    r.keys(b"A")
    r.repaint()
    r.expect("original marked deleted")
    wait_for(lambda: len(os.listdir(os.path.join(root, "archive", "cur"))) == 1,
             desc="the copy the macro saved")

    # Configured: the trash mailbox is =trash, and purging creates it
    # there rather than in a directory called "=trash". The saved
    # message has its home and passes the trash by, as in mutt; the
    # one deleted goes there.
    r.keys(b"d")
    r.repaint()
    r.expect("Del:2")
    r.keys(b"$y")
    wait_for(lambda: os.path.isdir(os.path.join(root, "trash", "cur"))
             and len(os.listdir(os.path.join(root, "trash", "cur"))) == 1,
             desc="the purged message in =trash")
    # A literal "=trash" directory would mean the expansion never ran;
    # it would land in the process's cwd, so that is where to look.
    assert not os.path.exists("=trash"), "a literal =trash directory was created"

    # And at the change-folder prompt.
    r.keys(b"c=archive\r")
    r.repaint()
    r.expect(os.path.join(root, "archive"))
    r.keys(b"x")
    r.close()


def scenario_triage_command(tmp):
    """rmut's triage (Alt+i): the visible messages go to
    $triage_command, its digest and proposed marks come up for review,
    t unticks one, Enter applies the rest."""
    md = make_maildir(tmp, "md-triage-cmd")
    write_msgs(md, ["ci", "jane", "petr"])
    got = os.path.join(tmp, "triage-input.txt")
    answer = os.path.join(tmp, "triage-answer.txt")
    with open(answer, "w") as f:
        f.write("Jane asks about lunch (m2).\n"
                "@tag m1 -- a build notice\n"
                "@flag m2 -- needs an answer\n"
                "@read m3 -- seen it\n")
    cfg = os.path.join(tmp, "triage-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\ntriage_command = "cat > {got}; cat {answer}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    r.keys(b"\x1bi")
    r.repaint()
    r.expect("Jane asks about lunch (m2).", "Proposed marks (3)",
             "[x] tag", "[x] flag", "[x] read", "Ticked:3")
    sent = open(got).read()
    assert "=== m2\nFrom: Jane Doe <jane@example.com>" in sent, sent[:400]
    assert "Are you free for lunch on Friday?" in sent
    # The cursor starts on the first proposal: t unticks the tag.
    r.keys(b"t")
    r.repaint()
    r.expect("[ ] tag", "Ticked:2")
    r.keys(b"\r")
    r.repaint()
    r.expect("triage: 1 flagged, 1 marked read")


def scenario_purge_question(tmp):
    """mutt's $delete is ask-yes: Enter takes the yes, and delete=yes
    skips the question. Enter used to call the purge off silently."""
    def mailbox(name, n=3):
        md = make_maildir(tmp, name)
        for i in range(1, n + 1):
            with open(os.path.join(md, "cur", f"17517900{i:02d}.{i}.host:2,S"), "w") as f:
                f.write(f"From: S{i} <s{i}@example.com>\nTo: alex@example.com\n"
                        f"Subject: purge {i}\nDate: Mon, 6 Jul 2026 1{i}:00:00 +0200\n"
                        f"Message-ID: <pg{i}{name}@x>\n\nbody\n")
        return md

    def count(md):
        return len(os.listdir(os.path.join(md, "cur")))

    # Enter at the question purges, like mutt's ask-yes.
    md = mailbox("md-purge")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")
    r.keys(b"d$")
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"\r")
    wait_for(lambda: count(md) == 2, desc="purged on Enter")
    r.keys(b"x")
    r.close()

    # n keeps the mark, as before.
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:2")
    r.keys(b"d$")
    r.expect("Purge 1 deleted message(s)?")
    r.keys(b"n")
    r.repaint()
    r.expect("synced: 0 deleted")
    assert count(md) == 2, count(md)
    r.keys(b"x")
    r.close()

    # delete = "yes": no question at all.
    md2 = mailbox("md-purge-yes")
    cfg = os.path.join(tmp, "purge-config.toml")
    with open(cfg, "w") as f:
        f.write('[mail]\ndelete = "yes"\n')
    r = Rmut(md2, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    r.keys(b"d$")
    wait_for(lambda: count(md2) == 2, desc="purged without asking")
    r.keys(b"x")
    r.close()


def scenario_copy(tmp):
    """The pager's y (copy-body) puts the decoded body on the clipboard
    through OSC 52, without the pager's notices; y on the attachment
    menu copies a text part and refuses an image."""
    md = make_maildir(tmp, "md-copy")
    with open(os.path.join(md, "cur", "1751960000.10.host:2,S"), "w") as f:
        f.write(
            "From: Ann <ann@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: the plan\r\nDate: Wed, 8 Jul 2026 11:00:00 +0200\r\n"
            "Message-ID: <copy@example.com>\r\nMIME-Version: 1.0\r\n"
            "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n"
            "--b\r\nContent-Type: text/plain; charset=utf-8\r\n"
            "Content-Transfer-Encoding: quoted-printable\r\n\r\n"
            "Hi Alex,\r\n\r\nthe pl=C3=A1n is below.\r\n"
            "--b\r\nContent-Type: image/png; name=\"pic.png\"\r\n"
            "Content-Disposition: attachment; filename=\"pic.png\"\r\n"
            "Content-Transfer-Encoding: base64\r\n\r\nAAEC\r\n--b--\r\n"
        )
    r = Rmut(md, base_env(tmp))
    r.expect("the plan")
    r.keys(b"\r")
    r.expect("Hi Alex")
    r.buf = ""
    r.keys(b"y")
    body = "Hi Alex,\n\nthe plán is below.\n".encode()
    b64 = base64.b64encode(body).decode()
    wait_for(lambda: (r._drain() or True) and f"\x1b]52;c;{b64}\x07" in r.buf,
             desc="the body through OSC 52")
    r.expect("copied 3 lines (OSC 52)")
    r.keys(b"v")
    r.expect("pic.png")
    r.buf = ""
    r.keys(b"y")
    part = base64.b64encode("Hi Alex,\n\nthe plán is below.".encode()).decode()
    wait_for(lambda: (r._drain() or True) and f"\x1b]52;c;{part}\x07" in r.buf,
             desc="the text part through OSC 52")
    r.keys(b"j")
    r.buf = ""
    r.keys(b"y")
    r.expect("image/png is not text")
    assert "\x1b]52;" not in r.buf, "an image is not copied"
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_long_lists_scroll(tmp):
    """R117: the URL list (and the attachment, query and postponed
    lists drawn the same way) keeps the selection on screen: with more
    entries than rows, j used to walk the cursor off the bottom, and
    Enter then opened a link nobody could see."""
    md = make_maildir(tmp, "links")
    body = "".join(f"see https://example.com/page{i:02}\r\n" for i in range(40))
    with open(os.path.join(md, "cur", "1.host:2,S"), "w") as f:
        f.write("From: Jane <jane@example.com>\r\nTo: alex@example.com\r\n"
                "Subject: many links\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <links@example.com>\r\n\r\n" + body)
    r = Rmut(md, base_env(tmp), rows=12)
    r.expect("many links")
    r.keys(b":exec urls\r")
    r.expect("page00")
    r.keys(b"j" * 30)
    r.repaint()
    r.expect("page30")
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_label_after_reopen(tmp):
    """2.11.1: a label written into a message whose name carries its
    size (,S=) still shows after a reopen, where the header cache
    used to hand back the envelope from before the rewrite."""
    md = make_maildir(tmp, "md-sized")
    content = MSGS["jane"][1]
    name = f"1.host,S={len(content.encode())}:2,S"
    with open(os.path.join(md, "cur", name), "w") as f:
        f.write(content)
    cfg = os.path.join(tmp, "sized-config.toml")
    with open(cfg, "w") as f:
        f.write('[index]\nformat = "%4C %-10y %s"\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    r.expect("Msgs:1")
    r.keys(b"Yrelabelled\r")
    r.expect("labelled 1 message(s)", "relabelled")
    r.keys(b"q")
    r.close()
    r = Rmut(md, env)
    r.expect("Msgs:1", "relabelled")
    r.keys(b"q")
    r.close()


def scenario_sync_while_busy(tmp):
    """R94: the IMAP sync against keys that keep working. A flag
    changed while a sync is out still reaches the server; c with
    changes pending opens its prompt at once; q behind a new-mail
    check still sends its sync before rmut exits."""
    imap = FakeImap()
    for uid, flags, subj in [(1, {"\\Seen"}, "busy one"), (2, set(), "busy two"),
                             (3, {"\\Seen"}, "busy three")]:
        imap.add(uid, flags, IMAP_MSG.format(
            sender=f"{uid}@remote.example", subject=subj,
            date=f"Mon, {5 + uid} Jul 2026 10:00:00 +0200", mid=f"b{uid}",
            body=f"body {uid}"))
    imap.start()
    cfg = os.path.join(tmp, "busy-config.toml")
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
    env = base_env(tmp, {"RMUT_CONFIG": cfg,
                         "XDG_CACHE_HOME": os.path.join(tmp, "cache")})

    def stores():
        return [c.split(" ", 1)[1] for c in imap.commands if "UID STORE" in c]

    r = Rmut("imap:test", env)
    r.expect("Msgs:3", "busy three")
    # A flag toggled while the sync is out is not written off with it.
    imap.store_delay = 1.5
    r.keys(b"=N$")
    wait_for(lambda: len(stores()) == 1, desc="the first sync's STORE")
    r.keys(b"jN")
    r.expect("synced", timeout=8)
    imap.store_delay = 0
    r.keys(b"$")
    wait_for(lambda: len(stores()) == 2, desc="the late change, synced")
    changed = [uid for uid, (flags, _) in imap.msgs.items()
               if flags != ({"\\Seen"} if uid != 2 else set())]
    assert len(changed) == 2, (stores(), imap.msgs)

    # c with a change pending: the prompt comes at once, not on the
    # second try once the sync is back.
    imap.store_delay = 1
    r.keys(b"N")
    r.keys(b"c")
    r.expect("Open mailbox")
    wait_for(lambda: len(stores()) == 3, desc="the sync c asked for")
    imap.store_delay = 0
    r.settle(1.5)
    r.keys(b"\x1b")  # Esc: off the prompt
    r.settle()

    # q while a new-mail check is out: the sync queued behind it goes
    # before the exit.
    imap.noop_delay = 2
    r.keys(b"N")
    r.keys(b"G")
    wait_for(lambda: any("NOOP" in c for c in imap.commands), desc="the check")
    r.keys(b"qy")
    wait_for(lambda: len(stores()) == 4, timeout=10, desc="the sync q asked for")
    r.close()
