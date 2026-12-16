"""Writing: compose, reply, the compose menu, postpone and send."""

from harness import *  # noqa: F401,F403


def scenario_compose_send_postpone(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent.eml")
    editor = os.path.join(tmp, "editor.sh")
    with open(editor, "w") as f:
        f.write(f'#!/bin/sh\ncp "$1" {tmp}/draft-copy-$$.txt\n'
                f'printf "Hello from e2e\\n" >> "$1"\n')
    sendmail = os.path.join(tmp, "sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    os.chmod(editor, 0o755)
    os.chmod(sendmail, 0o755)
    aliases = os.path.join(tmp, "aliases")
    with open(aliases, "w") as f:
        f.write("alias petr Petr Novak <petr@example.com>\n"
                "alias pete Pete Example <pete@example.org>\n")
    query = script(tmp, "query.sh", "#!/bin/sh\nprintf 'Searching...\\nzdenka@example.com\\tZdenka Q\\n'\n")
    cfg = os.path.join(tmp, "compose-config.toml")
    with open(cfg, "w") as f:
        # edit_headers: this scenario asserts on the header block the
        # editor sees (mutt's edit_headers style).
        f.write(f'[mail]\nquery_command = "{query} %s"\nedit_headers = true\n')
    env = base_env(tmp, {
        "EDITOR": editor,
        "RMUT_SENDMAIL": sendmail,
        "RMUT_ALIASES": aliases,
        "RMUT_CONFIG": cfg,
    })
    r = Rmut(md, env)
    r.expect("Msgs:1")
    # Prompt redraws are cell-diffed, so mid-flow screen asserts are
    # unreliable; keys are processed strictly in order, so type blindly
    # and assert on unique status strings and disk state.
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"petr\re2e test\ry")  # To (alias), Subject, editor runs, send
    wait_for(lambda: os.path.exists(sent_file), desc="sendmail invoked")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "To: Petr Novak <petr@example.com>" in sent
    assert "Subject: e2e test" in sent
    assert "From: alex@example.com" in sent
    assert "Message-ID:" in sent and "Date:" in sent
    assert "Hello from e2e" in sent
    # reply: accept prefilled To/Subject, include the original
    # (Enter = yes at mutt's $include question), discard at the send
    # prompt
    r.keys(b"r\r\r\rqn")  # q asks to postpone; n discards
    r.expect("message discarded")

    def reply_draft():
        for p in os.listdir(tmp):
            if p.startswith("draft-copy-"):
                body = open(os.path.join(tmp, p)).read()
                if "In-Reply-To: <msg1@example.com>" in body:
                    return body
        return None

    wait_for(lambda: reply_draft() is not None, desc="reply draft captured")
    body = reply_draft()
    assert "To: Jane Doe <jane@example.com>" in body
    assert "Subject: Re: Lunch on Friday?" in body
    assert "References: <msg1@example.com>" in body
    assert "> Are you free for lunch on Friday?" in body
    # postpone, recall, send
    postponed_cur = os.path.join(md, ".rmut-postponed", "cur")
    r.keys(b"mx@y\rposty\rP")  # P postpones from the compose menu
    r.expect("postponed to")
    assert os.listdir(postponed_cur)
    r.keys(b"mry")  # recall prompt -> recall -> editor -> send
    wait_for(lambda: "Subject: posty" in open(sent_file).read(), desc="recalled mail sent")
    wait_for(lambda: os.listdir(postponed_cur) == [], desc="postponed original removed")
    # Tab completion at the To prompt: first alias match by prefix...
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"pe\t\rcomp1\ry")
    wait_for(lambda: "Subject: comp1" in open(sent_file).read(), desc="completed send")
    assert "To: Pete Example <pete@example.org>" in open(sent_file).read()
    # ...a second Tab cycles to the next match (2 aliases + the
    # query script's unconditional hit = 3 candidates)...
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"pe\t\t")
    r.expect("match 2/3")
    r.keys(b"\rcomp2\ry")
    wait_for(lambda: "Subject: comp2" in open(sent_file).read(), desc="cycled send")
    assert open(sent_file).read().count("To: Petr Novak <petr@example.com>") == 2
    # ...Down and Up step them both ways, Shift+Tab backwards (R142)...
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"pe\t\x1b[B")
    r.expect("match 2/3")
    r.keys(b"\x1b[A")
    r.expect("match 1/3")
    r.keys(b"\x1b[Z")
    r.expect("match 3/3")
    r.keys(b"\x1b[A")
    r.expect("match 2/3")
    r.keys(b"\rcomp2b\ry")
    wait_for(lambda: "Subject: comp2b" in open(sent_file).read(), desc="stepped send")
    assert open(sent_file).read().count("To: Petr Novak <petr@example.com>") == 3
    # ...and query_command results complete too.
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"zd\t\rcomp3\ry")
    wait_for(lambda: "Subject: comp3" in open(sent_file).read(), desc="query send")
    assert "To: Zdenka Q <zdenka@example.com>" in open(sent_file).read()
    # R20: attach from the send prompt, review, send
    notes = os.path.join(tmp, "notes.txt")
    with open(notes, "w") as f:
        f.write("some notes\n")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"x@y.example.com\rattprompt\r")
    r.keys(b"a")
    r.expect("Attach file:")
    r.keys(notes.encode() + b"\r")
    # the compose menu lists the new attachment
    r.expect("notes.txt", "text/plain")
    r.keys(b"y")
    wait_for(lambda: "Subject: attprompt" in open(sent_file).read(),
             desc="attach-prompt send")
    assert 'filename="notes.txt"' in open(sent_file).read()
    # R20: two postponed drafts -> the recall picker
    r.keys(b"mx@y\rdraft-one\rP")
    r.expect("postponed to")
    r.keys(b"mn")  # postponed exist: answer (n)ew first
    r.keys(b"x@y\rdraft-two\rP")
    wait_for(lambda: len(os.listdir(postponed_cur)) == 2, desc="two drafts")
    r.keys(b"mr")  # recall -> the picker (newest first)
    r.expect("postponed drafts [Found:2]", "draft-one", "draft-two")
    r.keys(b"j\r")  # pick the older draft-one; editor runs, then send
    r.keys(b"y")
    wait_for(lambda: "Subject: draft-one" in open(sent_file).read(),
             desc="picked draft sent")
    # the recalled draft is removed once sendmail is done, after it has
    # read the message: wait, as for the first recall above
    wait_for(lambda: len(os.listdir(postponed_cur)) == 1,
             desc="the picked draft removed, the other kept")
    r.keys(b"q")
    r.close()


def scenario_send_via_config_sendmail(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-config.eml")
    sendmail = script(tmp, "sendmail-cfg.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "true-editor.sh", '#!/bin/sh\nprintf "body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "config2.toml")
    with open(cfg, "w") as f:
        f.write(
            f"""
[identity]
name = "Alex"
email = "alex@example.com"
[mail]
sendmail = "{sendmail}"
editor = "{editor}"
"""
        )
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    env.pop("RMUT_SENDMAIL", None)
    r = Rmut(md, env)
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"a@b\rhello\r")
    r.expect("y:Send")  # the compose menu
    r.keys(b"y")
    r.expect("message sent")
    r.settle()
    sent = open(sent_file).read()
    assert "From: Alex <alex@example.com>" in sent
    r.keys(b"q")
    r.close()


def scenario_identities(tmp):
    """R9: recipient/folder identity rules and reverse_name."""
    md = make_maildir(tmp, "md")
    md2 = make_maildir(tmp, "md2")
    # A message addressed to "me" under a display name, for reverse_name.
    with open(os.path.join(md, "cur", "1751790000.9.host:2,S"), "w") as f:
        f.write("From: Jane Doe <jane@example.com>\r\n"
                "To: Boss Me <alex@example.com>\r\n"
                "Subject: status?\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <rev1@example.com>\r\n\r\nAny update?\r\n")
    write_msgs(md2, ["ci"])
    # A third sibling for Tab completion: md/md2/md3 share a prefix.
    md3 = make_maildir(tmp, "md3")
    with open(os.path.join(md3, "cur", "1751790500.7.host:2,S"), "w") as f:
        f.write("From: Tab Test <tab@example.com>\r\n"
                "To: alex@example.com\r\n"
                "Subject: Tab landed here\r\nDate: Mon, 6 Jul 2026 11:00:00 +0200\r\n"
                "Message-ID: <tab1@example.com>\r\n\r\nvia completion\r\n")
    sent_file = os.path.join(tmp, "sent-ids.eml")
    sendmail = script(tmp, "sendmail-ids.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "body-editor.sh", '#!/bin/sh\nprintf "body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "ids-config.toml")
    with open(cfg, "w") as f:
        f.write(
            f"""
[identity]
name = "Alex"
email = "alex@example.com"
reverse_name = true
[mail]
sendmail = "{sendmail}"
editor = "{editor}"
[[identities]]
recipient = "*@work.example.com"
name = "Alex Work"
email = "alex-work@example.com"
[[identities]]
folder = "*md2*"
email = "second@example.com"
"""
        )
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    r.expect("Msgs:1")
    # recipient rule: composing to *@work.example.com switches From
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"petr@work.example.com\rreport\ry")
    wait_for(lambda: os.path.exists(sent_file)
             and "From: Alex Work <alex-work@example.com>" in open(sent_file).read(),
             desc="recipient identity applied")
    # reverse_name: the reply From is the address the mail came to,
    # with the display name the sender used
    r.keys(b"r\r\r\ry")  # the extra Enter answers the include question
    wait_for(lambda: "From: Boss Me <alex@example.com>" in open(sent_file).read(),
             desc="reverse_name applied")
    # folder rule: the same compose from md2 uses its identity
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):")
    r.keys(f"{md2}\r".encode())
    r.expect("CI failed on main")
    r.keys(b"mx@y.example.com\rhello\ry")
    wait_for(lambda: "From: Alex <second@example.com>" in open(sent_file).read(),
             desc="folder identity applied")
    # bugfix: a pending flag change (reading new mail, N, F) must not
    # block c/y/ctrl+o; it syncs silently on the way out, like q
    r.keys(b"N")
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):", absent=("pending changes",))
    r.keys(f"{md}\r".encode())
    r.expect("status?")
    wait_for(lambda: all("S" not in f.split(":2,")[-1]
                         for f in os.listdir(os.path.join(md2, "cur"))),
             desc="flag change written when switching away")
    # Tab at the mailbox prompt: empty opens the folder browser, a
    # prefix completes and repeated Tab cycles the candidates
    r.keys(b"c")
    r.expect("Open mailbox (Tab completes):")
    r.keys(b"\t")
    r.expect("j/k:Move Enter:Open")
    r.keys(b"q")
    r.keys(b"c")
    r.keys(os.path.join(tmp, "md").encode() + b"\t")
    r.expect("match 1/3 (Tab cycles)")
    r.keys(b"\t\t\r")  # cycle md -> md2 -> md3, open it
    r.expect("Tab landed here")
    r.keys(b"q")
    r.close()


def scenario_edit_headers(tmp):
    """The default (edit_headers off, like mutt): the editor sees only
    the body; headers come from the prompts, attachments via the send
    prompt."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-eh.eml")
    sendmail = script(tmp, "sendmail-eh.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    seen = os.path.join(tmp, "editor-saw.txt")
    editor = script(tmp, "eh-editor.sh", f'#!/bin/sh\ncp "$1" {seen}\nprintf "only the body\\n" >> "$1"\n')
    attachment = os.path.join(tmp, "note.txt")
    with open(attachment, "w") as f:
        f.write("attach me\n")
    cfg = os.path.join(tmp, "eh-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nname = "Alex"\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"petr@example.com\rheadless subject\r")
    r.expect("y:Send")  # the compose menu
    saw = open(seen).read()
    assert "To:" not in saw and "Subject:" not in saw, f"headers leaked: {saw!r}"
    r.keys(b"a")
    r.keys(attachment.encode() + b"\r")
    r.expect("text/plain")  # listed in the compose menu
    r.keys(b"\r")  # Enter views the selected entry: the body text
    r.expect("Message body", "only the body")
    r.keys(b"q")  # back to the menu
    r.keys(b"j\r")  # and the attached file
    r.expect("attach me")
    r.keys(b"q")
    r.keys(b"y")
    # Not just there, written: the attachment's part comes last.
    wait_for(lambda: os.path.exists(sent_file)
             and 'filename="note.txt"' in open(sent_file).read(), desc="sendmail ran")
    sent = open(sent_file).read()
    assert "To: petr@example.com" in sent, sent
    assert "Subject: headless subject" in sent, sent
    assert "only the body" in sent, sent
    assert 'filename="note.txt"' in sent, sent
    r.keys(b"q")
    r.close()


def scenario_recall_list_deletes(tmp):
    """R132: d in the recall list marks a draft (a D in its row), u
    takes the mark back, and q asks to purge the marked ones, as
    mutt's postponed menu does; y deletes them, the rest stay."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    drafts = make_maildir(md, ".Drafts")
    for i in range(3):
        with open(os.path.join(drafts, f"cur/17730000{i}.1.host:2,D"), "w") as f:
            f.write(f"To: sam@example.com\r\nSubject: old draft {i}\r\n"
                    f"Date: Mon, {2 + i} Mar 2026 10:00:00 +0000\r\n\r\nbody\r\n")
        os.utime(os.path.join(drafts, f"cur/17730000{i}.1.host:2,D"), (1773000000 + i,) * 2)
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:1")
    r.keys(b"mr")
    r.expect("postponed drafts [Found:3]", "d:Del")
    r.keys(b"d")          # the newest, old draft 2
    r.expect("D Mar")
    r.keys(b"du")         # old draft 1 marked, then old draft 0 left alone
    r.keys(b"q")
    r.expect("Purge 2 deleted draft(s)?")
    r.keys(b"y")
    r.expect("2 postponed drafts deleted")
    left = os.listdir(os.path.join(drafts, "cur"))
    assert left == ["177300000.1.host:2,D"], left
    r.keys(b"q")
    r.close()


def scenario_compose_round2(tmp):
    """R29: fast_reply skips the To/Subject prompts, the compose menu
    edits an attachment's description (d), content-type (ctrl+t) and
    the Fcc (f), mime_forward=ask asks, autoedit goes straight to the
    editor; verified in the sent files and the Fcc maildir."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(tmp, "notes.txt"), "w") as f:
        f.write("attach body text\n")
    fcc = make_maildir(tmp, "fcc")
    sent_file = os.path.join(tmp, "sent-c2.eml")
    sendmail = script(tmp, "sendmail-c2.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "c2-editor.sh", '#!/bin/sh\nprintf "reply body here\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "c2-config.toml")
    with open(cfg, "w") as f:
        f.write(
            f'[identity]\nemail = "alex@example.com"\n'
            f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
            f'fast_reply = true\nforward = "ask"\n'
        )
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"r")  # fast_reply: straight to the include question
    r.expect("Include")
    r.keys(b"\r")
    r.expect("y:Send")
    r.keys(b"a")
    r.keys(f"{tmp}/notes.txt\r".encode())
    r.settle()
    r.keys(b"j")  # onto the attachment row
    r.keys(b"d")
    r.settle()
    r.keys(b"quarterly data\r")
    r.expect("(quarterly data)")
    r.settle()
    r.keys(b"\x14\x15")  # ctrl+t, clear the guessed type
    r.settle()
    r.keys(b"application/x-custom\r")
    r.expect("application/x-custom")
    r.settle()
    r.keys(b"f\x15")  # Fcc, clear the default
    r.settle()
    r.keys(f"{fcc}\r".encode())
    r.settle()
    r.keys(b"y")
    wait_for(
        lambda: os.path.exists(sent_file)
        and "To: Jane Doe <jane@example.com>" in open(sent_file).read()
        and "Subject: Re: Lunch on Friday?" in open(sent_file).read()
        and "Content-Type: application/x-custom" in open(sent_file).read()
        and "Content-Description: quarterly data" in open(sent_file).read(),
        desc="fast reply sent with edited attachment fields",
    )
    wait_for(
        lambda: any(os.listdir(os.path.join(fcc, s)) for s in ("cur", "new")),
        desc="Fcc copy in the chosen maildir",
    )
    # mime_forward = ask: the forward flow asks, yes attaches whole.
    r.keys(b"f")
    r.expect("To:")
    r.keys(b"petr@example.com\r")  # fast_reply skips the Subject prompt
    # The "Forward as attachment?" question comes next (its cells
    # overlap the To echo, so assert the outcome on disk instead).
    r.keys(b"y")
    r.settle()
    r.keys(b"y")  # send from the compose menu
    wait_for(
        lambda: "message/rfc822" in open(sent_file).read(),
        desc="ask-forward attached the original",
    )
    r.keys(b"q")
    r.close()

    # autoedit (with edit_headers): no prompts at all, the editor sets
    # the headers itself.
    sent2 = os.path.join(tmp, "sent-auto.eml")
    sendmail2 = script(tmp, "sendmail-auto.sh", f"#!/bin/sh\ncat >> {sent2}\nexit 0\n")
    editor2 = os.path.join(tmp, "auto-editor.sh")
    with open(editor2, "w") as f:
        f.write(
            '#!/bin/sh\nsed -i "s/^To:.*/To: auto@example.com/" "$1"\n'
            'sed -i "s/^Subject:.*/Subject: automatic/" "$1"\n'
            'printf "auto body\\n" >> "$1"\n'
        )
    os.chmod(editor2, 0o755)
    cfg2 = os.path.join(tmp, "auto-config.toml")
    with open(cfg2, "w") as f:
        f.write(
            f'[identity]\nemail = "alex@example.com"\n'
            f'[mail]\nsendmail = "{sendmail2}"\neditor = "{editor2}"\n'
            f'autoedit = true\nedit_headers = true\n'
        )
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg2}))
    r.expect("Msgs:1")
    r.keys(b"m")  # no To/Subject prompts: editor, then the menu
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(
        lambda: os.path.exists(sent2)
        and "To: auto@example.com" in open(sent2).read()
        and "Subject: automatic" in open(sent2).read()
        and "auto body" in open(sent2).read(),
        desc="autoedit message sent",
    )
    r.keys(b"q")
    r.close()


def scenario_message_commands(tmp):
    """R8: | pipe, C copy, Attach: pseudo-headers, b bounce, e resend."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-cmds.eml")
    args_file = os.path.join(tmp, "sendmail-args")
    sendmail = script(tmp, "sendmail-cmds.sh", f'#!/bin/sh\necho "$@" >> {args_file}\ncat >> {sent_file}\nexit 0\n')
    blob = bytes(range(256))
    with open(os.path.join(tmp, "blob.bin"), "wb") as f:
        f.write(blob)
    editor = script(tmp, "attach-editor.sh", f'#!/bin/sh\nprintf "hello attach\\n" >> "$1"\n'
            f'sed -i "1a Attach: {tmp}/blob.bin raw bytes" "$1"\n')
    cfg = os.path.join(tmp, "cmds-config.toml")
    with open(cfg, "w") as f:
        # the editor script writes an Attach: pseudo-header into the
        # draft's header block, so it must be in the buffer
        f.write("[mail]\nedit_headers = true\n")
    r = Rmut(md, base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                                "RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    # | pipes the raw message to a shell command
    piped = os.path.join(tmp, "piped.eml")
    r.keys(b"|")
    r.expect("Pipe to command:")
    r.keys(f"cat > {piped}\r".encode())
    r.expect("piped to")
    assert "Message-ID: <msg1@example.com>" in open(piped).read()
    # C copies without marking the original deleted
    copy_dir = os.path.join(tmp, "copies")
    r.keys(b"C")
    r.expect("Copy to mailbox:")
    r.keys(f"{copy_dir}\r".encode())
    r.expect("copied to", absent=["Del:1"])
    copies = [p for sub in ("cur", "new")
              for p in os.listdir(os.path.join(copy_dir, sub))]
    assert len(copies) == 1, copies
    # an Attach: pseudo-header becomes a base64 multipart/mixed part
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"petr@example.com\rwith attachment\r")
    r.expect("blob.bin")  # the compose menu lists the editor's Attach:
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="sendmail invoked")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "Content-Type: multipart/mixed" in sent
    assert 'filename="blob.bin"' in sent
    assert "Content-Description: raw bytes" in sent
    assert base64.b64encode(blob).decode()[:76] in sent
    assert "Attach:" not in sent  # the pseudo-header never leaves rmut
    # b bounces the original with a Resent-* block, rcpts on the argv
    r.keys(b"b")
    r.expect("Bounce message to:")
    r.keys(b"petr@example.com\r")
    r.expect("petr@example.com? (y/n):")  # the confirmation prompt
    r.keys(b"y")
    wait_for(lambda: "Resent-To: petr@example.com" in open(sent_file).read(),
             desc="bounce sent")
    r.expect("message bounced to petr@example.com")
    sent = open(sent_file).read()
    assert "Resent-From: alex@example.com" in sent
    assert "Subject: Lunch on Friday?" in sent  # original kept as-is
    assert "-oi -- petr@example.com" in open(args_file).read()
    # e resends: the message becomes a fresh draft through the editor
    # (the same editor script attaches the blob again, hence 2 mixed)
    r.keys(b"\x1bey")  # resend is Alt+e now; e edits the raw message
    wait_for(
        lambda: open(sent_file).read().count("Content-Type: multipart/mixed") == 2,
        desc="resent message delivered",
    )
    r.keys(b"q")
    r.close()


def scenario_alternates_my_hdr(tmp):
    """R35: mail.alternates widens who counts as me (the %Z marks, ~p
    and ~P, reverse_name), a group reply drops my own addresses, and
    mail.my_hdr rides on every draft."""
    md = make_maildir(tmp, "md-alt")
    msgs = [
        ("1751791000.30.host:2,S",
         "From: Boss <boss@example.com>\r\n"
         "To: jp@old.example.com\r\n"
         "Subject: only to my old address\r\n"
         "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
         "Message-ID: <alt1@example.com>\r\n\r\nhello\r\n"),
        ("1751791100.31.host:2,S",
         "From: Alex Old <jp@old.example.com>\r\n"
         "To: team@example.com\r\n"
         "Subject: sent by me\r\n"
         "Date: Mon, 6 Jul 2026 11:00:00 +0200\r\n"
         "Message-ID: <mine1@example.com>\r\n\r\nmine\r\n"),
        ("1751791200.32.host:2,S",
         "From: Petr <petr@example.com>\r\n"
         "To: alex@example.com, Team <team@example.com>\r\n"
         "Cc: boss@example.com, jp@old.example.com\r\n"
         "Subject: reply to all of us\r\n"
         "Date: Mon, 6 Jul 2026 12:00:00 +0200\r\n"
         "Message-ID: <grp1@example.com>\r\n\r\nwho is in?\r\n"),
        ("1751791300.33.host:2,S",
         "From: Dev Person <dev-person@example.com>\r\n"
         "To: rmut-dev@lists.example.com\r\n"
         "Subject: on the list\r\n"
         "Date: Mon, 6 Jul 2026 13:00:00 +0200\r\n"
         "Message-ID: <lst1@example.com>\r\n\r\nlist mail\r\n"),
    ]
    for rel, content in msgs:
        with open(os.path.join(md, "cur", rel), "w") as f:
            f.write(content)
    sent_file = os.path.join(tmp, "sent-alt.eml")
    sendmail = script(tmp, "sendmail-alt.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "alt-editor.sh", '#!/bin/sh\nprintf "reply body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "alt-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\nreverse_name = true\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                "alternates = ['jp@old\\.example\\.com']\n"
                'my_hdr = ["Organization: Acme", "Reply-To: alex@example.com"]\n'
                'subscribed = ["rmut-dev@lists.example.com"]\n'
                '[index]\nformat = "[%Z] %s"\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    r.expect("Msgs:4")
    # mutt's $to_chars in the third %Z slot: '+' sole recipient (via an
    # alternate address), 'F' sent by me, 'T' one of several, 'L' to a
    # subscribed list.
    r.expect("[+] only to my old address")
    r.expect("[F] sent by me")
    r.expect("[T] reply to all of us")
    r.expect("[L] on the list")

    # ~p counts an alternate as me; ~P is the mail I sent
    r.keys(b"l~p\r")
    r.expect("Msgs:2/4")
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.keys(b"l~P\r")
    r.expect("Msgs:1/4", "sent by me")
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.expect("Msgs:4")

    # A group reply drops my own addresses (both of them) from the Cc,
    # and my_hdr rides along on the draft.
    r.keys(b"l~i grp1@\r")
    r.expect("Msgs:1/4", "reply to all of us")
    r.keys(b"g")
    r.expect("To:")
    r.keys(b"\r")
    # The Subject prompt overwrites the To prompt character for
    # character, so a redraw-diffed screen can lose letters from it;
    # settle and take the prefill rather than matching on it.
    r.settle()
    r.keys(b"\r")
    r.expect("Include")
    r.keys(b"y")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: Re: reply to all of us" in open(sent_file).read(),
             desc="group reply sent")
    text = open(sent_file).read()
    head = text.split("\n\n")[0]
    assert "To: Petr <petr@example.com>" in head, head
    assert "Cc: Team <team@example.com>, boss@example.com" in head, head
    assert "alex@example.com" not in head.split("Cc:")[1].split("\n")[0], \
        "a group reply does not copy me"
    assert "jp@old.example.com" not in head.split("Cc:")[1].split("\n")[0], \
        "an alternate address is me too"
    assert "Organization: Acme" in head, head
    assert "Reply-To: alex@example.com" in head, head

    # reverse_name picks the alternate the mail was addressed to
    os.truncate(sent_file, 0)
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.keys(b"l~i alt1@\r")
    r.expect("Msgs:1/4", "only to my old address")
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
             and "Subject: Re: only to my old address" in open(sent_file).read(),
             desc="reply to the old address sent")
    head = open(sent_file).read().split("\n\n")[0]
    assert "From: jp@old.example.com" in head, head

    # unalternates at the `:` prompt takes the address back off
    r.keys(b"l")
    r.keys(b"\x15\r")
    r.keys(b":unalternates *\r")
    r.settle()
    r.keys(b"l~p\r")
    r.expect("Msgs:1/4", "reply to all of us")
    r.keys(b"x")
    r.close()


def scenario_mime_polish(tmp):
    """R38: alternative_order decides which part of an alternative
    shows, auto_view takes its command from mailcap (copiousoutput
    only, %s through a temp file), and unauto_view takes it off."""
    md = make_maildir(tmp, "md-mime")
    with open(os.path.join(md, "cur", "1752000000.10.host:2,S"), "w") as f:
        f.write("From: Alt Sender <alt@example.com>\r\n"
                "To: alex@example.com\r\n"
                "Subject: two flavours\r\n"
                "Date: Wed, 8 Jul 2026 12:00:00 +0200\r\n"
                "Message-ID: <alt1@example.com>\r\n"
                "MIME-Version: 1.0\r\n"
                'Content-Type: multipart/alternative; boundary="b"\r\n'
                "\r\n"
                "--b\r\nContent-Type: text/plain\r\n\r\n"
                "the plain flavour\r\n"
                "--b\r\nContent-Type: text/html\r\n\r\n"
                "<b>the rich flavour</b>\r\n"
                "--b--\r\n")
    with open(os.path.join(md, "cur", "1751900000.11.host:2,S"), "w") as f:
        f.write("From: Odd Sender <odd@example.com>\r\n"
                "To: alex@example.com\r\n"
                "Subject: odd parts\r\n"
                "Date: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
                "Message-ID: <odd1@example.com>\r\n"
                "MIME-Version: 1.0\r\n"
                'Content-Type: multipart/mixed; boundary="m"\r\n'
                "\r\n"
                "--m\r\nContent-Type: text/plain\r\n\r\n"
                "see the parts below\r\n"
                "--m\r\nContent-Type: application/x-thing\r\n\r\n"
                "the thing payload\r\n"
                "--m\r\nContent-Type: video/mpeg\r\n\r\n"
                "not really a film\r\n"
                "--m--\r\n")
    htmlfilter = script(tmp, "htmlfilter.sh", "#!/bin/sh\nprintf 'FILTEREDHTML '\nsed -e 's/<[^>]*>//g'\n")
    mailcap = os.path.join(tmp, "test-mailcap")
    with open(mailcap, "w") as f:
        f.write("# a test mailcap\n"
                "text/html; false; copiousoutput; test=false\n"
                f"text/html; {htmlfilter}; copiousoutput; test=true\n"
                "application/x-thing; cat %s; \\\n"
                "  copiousoutput\n"
                # needsterminal cannot render into the pager, and there
                # is no other entry: the part stays a stub.
                "video/mpeg; mpv %s; needsterminal\n")
    cfg = os.path.join(tmp, "mime-config.toml")
    with open(cfg, "w") as f:
        # html = "raw": this scenario is about alternative_order and
        # auto_view mechanics, so mutt's literal source view is kept
        # (the built-in renderer has scenario_html_text to itself).
        f.write('[identity]\nemail = "alex@example.com"\n'
                '[pager]\nalternative_order = ["text/html"]\nhtml = "raw"\n'
                '[filters]\n"application/x-thing" = ""\n"video/mpeg" = ""\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg, "MAILCAPS": mailcap})
    r = Rmut(md, env)
    r.expect("Msgs:2", "two flavours")

    # alternative_order asked for html, so html is what shows, raw:
    # no filter is configured for it yet.
    r.keys(b"\r")
    r.expect("<b>the rich flavour</b>")
    r.keys(b"i")

    # auto_view text/html: the command comes from mailcap, skipping
    # the entry whose test= fails.
    r.keys(b":auto_view text/html\r")
    r.settle()
    r.keys(b"\r")
    r.expect("Autoview using", "FILTEREDHTML the rich flavour")
    r.keys(b"i")

    # unauto_view puts it back to raw html, unalternative_order back
    # to the plain part.
    r.keys(b":unauto_view text/html\r:unalternative_order text/html\r")
    r.settle()
    r.keys(b"\r")
    r.expect("the plain flavour")
    r.keys(b"i")

    # The other message: a mailcap command with %s gets the part in a
    # temp file, and a needsterminal entry is passed over.
    r.keys(b"k\r")
    r.expect("the thing payload", "video/mpeg is unsupported")
    r.keys(b"ix")
    r.close()


def scenario_undo_send(tmp):
    """Beyond mutt: undo_send holds a sent message for a few seconds,
    z takes it back to the compose menu, and what is still waiting
    goes out when rmut exits."""
    md = make_maildir(tmp, "md-undosend")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-undosend.eml")
    sendmail = script(tmp, "sendmail-undosend.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "undosend-editor.sh", '#!/bin/sh\nprintf "body of the held message\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "undosend-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                'undo_send = 2\ncopy = false\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")

    def compose(subject):
        r.keys(b"m")
        r.expect("To:")
        r.keys(b"bob@example.org\r")
        r.settle()
        r.keys(subject.encode() + b"\r")
        r.expect("y:Send")
        r.keys(b"y")

    # Sent, but held: z takes it back to the compose menu, and the
    # window passes with nothing sent.
    compose("held then cancelled")
    r.expect("in 2s (z cancels)")
    r.keys(b"z")
    r.expect("cancelled")
    time.sleep(3)
    assert not os.path.exists(sent_file), open(sent_file).read()

    # The draft is intact in the menu: send it again and let it go.
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: held then cancelled" in open(sent_file).read(),
             desc="the held message sent after its window")
    assert "body of the held message" in open(sent_file).read()

    # Quitting is not cancelling: what is still waiting goes out.
    compose("still waiting at exit")
    r.settle()
    r.keys(b"x")
    # The send happens as rmut winds down, so wait for it before
    # dropping the pty (closing it would signal the child first).
    wait_for(lambda: "Subject: still waiting at exit" in open(sent_file).read(),
             desc="the held message sent on the way out")
    r.close()


def scenario_outgoing_envelope(tmp):
    """R67: $hostname sets the Message-ID host, $user_agent adds the
    header, $sig_on_top puts the signature above the quote."""
    md = make_maildir(tmp, "md-envelope")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "envelope-sent.eml")
    editor = os.path.join(tmp, "envelope-editor.sh")
    with open(editor, "w") as f:
        f.write('#!/bin/sh\nprintf "the body of my reply\\n" >> "$1"\n')
    sendmail = os.path.join(tmp, "envelope-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    os.chmod(editor, 0o755)
    os.chmod(sendmail, 0o755)
    sig = os.path.join(tmp, "envelope-sig")
    with open(sig, "w") as f:
        f.write("Alex\n")
    cfg = os.path.join(tmp, "envelope-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\nsignature = "{sig}"\nsig_on_top = true\n'
                'hostname = "mail.example.net"\nuser_agent = true\ninclude = "no"\n')
    r = Rmut(md, base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                                "RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")

    # Reply, send.
    r.keys(b"r")
    r.expect("To:")
    r.keys(b"jane@example.com\r\ry")
    wait_for(lambda: os.path.exists(sent_file), desc="the reply went out")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "Message-ID:" in sent and "@mail.example.net>" in sent, sent
    assert "User-Agent: rmut/" in sent, sent
    # sig_on_top: the signature sits above the body.
    assert "-- \nAlex" in sent, sent
    assert sent.index("Alex") < sent.index("the body of my reply"), sent
    r.keys(b"q")
    r.close()


def scenario_compose_menu(tmp):
    """R71: recall = no goes straight to a new message, and F on the
    compose menu overrides the From header."""
    md = make_maildir(tmp, "md-cmenu")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "cmenu-sent.eml")
    editor = os.path.join(tmp, "cmenu-editor.sh")
    with open(editor, "w") as f:
        f.write('#!/bin/sh\nprintf "the body\\n" >> "$1"\n')
    sendmail = os.path.join(tmp, "cmenu-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    os.chmod(editor, 0o755)
    os.chmod(sendmail, 0o755)
    cfg = os.path.join(tmp, "cmenu-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\nrecall = "no"\n')
    env = base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                         "RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    r.expect("Msgs:1")

    # Compose and postpone, so a draft is waiting.
    r.keys(b"mfirst@example.com\rfirst subject\rP")
    r.expect("postponed to")
    r.settle()

    # recall = no: m goes straight to a new message (the To prompt),
    # never the (n)ew/(r)ecall question.
    r.keys(b"m")
    r.expect("To:", absent=("recall postponed",))
    # New recipient, subject, editor runs, compose menu appears.
    r.keys(b"second@example.com\rsecond subject\r")
    r.settle()
    # F on the menu overrides From, then send.
    r.keys(b"Fboss@example.com\r")
    r.settle()
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file) and "second subject" in open(sent_file).read(),
             desc="the message went out")
    sent = open(sent_file).read()
    assert "From: boss@example.com" in sent, sent
    assert "Subject: second subject" in sent, sent
    r.keys(b"q")
    r.close()


def scenario_compose_functions(tmp):
    """R75: the heavier compose-menu functions: A attaches the tagged
    (or current) message as message/rfc822, Ctrl+O renames a file for
    sending, u marks it to be unlinked, w writes the message to a
    mailbox without sending, and the send honours all of it."""
    md = make_maildir(tmp, "md-cfn")
    write_msgs(md, ["jane"])
    archive = make_maildir(tmp, "md-cfn-archive")
    sent_file = os.path.join(tmp, "cfn-sent.eml")
    editor = os.path.join(tmp, "cfn-editor.sh")
    with open(editor, "w") as f:
        f.write('#!/bin/sh\nprintf "the body\\n" >> "$1"\n')
    sendmail = os.path.join(tmp, "cfn-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    os.chmod(editor, 0o755)
    os.chmod(sendmail, 0o755)
    doomed = os.path.join(tmp, "cfn-doomed.txt")
    with open(doomed, "w") as f:
        f.write("going, going\n")
    env = base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail})
    r = Rmut(md, env)
    r.expect("Msgs:1")
    r.keys(b"mto@example.com\rfunctions\r")
    r.settle()
    r.expect("-- Attachments")
    # A: the message under the cursor, as message/rfc822.
    r.keys(b"A")
    r.expect("attached 1 message(s)", "message/rfc822")
    # a file, then Ctrl+O renames it and u marks it for unlinking.
    r.keys(b"a" + doomed.encode() + b"\r")
    r.expect("cfn-doomed.txt")
    r.keys(b"jj")   # onto the file (body, message, file)
    r.keys(b"\x0f")
    r.expect("Send attachment with name: ")
    r.keys(b"\x15renamed.txt\r")  # ctrl+u clears the prefill
    r.expect("as renamed.txt")
    r.keys(b"u")
    r.expect("[unlink]", "deleted after sending")
    # w: written to the archive, not sent, the draft still here.
    r.keys(b"w")
    r.expect("Write message to mailbox: ")
    r.keys(b"\x15" + archive.encode() + b"\r")
    r.expect("Message written to")
    written = [p for sub in ("cur", "new")
               for p in os.listdir(os.path.join(archive, sub))]
    assert len(written) == 1, written
    assert not os.path.exists(sent_file)
    # y: sent with the renamed part inline the message, and the file
    # is gone.
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="the message went out")
    sent = open(sent_file).read()
    assert 'filename="renamed.txt"' in sent, sent
    assert "Content-Type: message/rfc822" in sent, sent
    assert "Subject: Lunch on Friday?" in sent, "the attached message rides whole"
    wait_for(lambda: not os.path.exists(doomed), desc="the unlinked file went")
    r.keys(b"q")
    r.close()


def scenario_file_picker(tmp):
    """mutt's file prompt at compose's a: Tab grows the path to what
    the directory agrees on, a Tab that changes nothing opens the file
    browser there, t tags several and q attaches them; '?' on the
    empty prompt opens the browser where it was left, and Enter on a
    file attaches that one."""
    md = make_maildir(tmp, "md-picker")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-picker.eml")
    sendmail = script(tmp, "sendmail-picker.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    pick = os.path.join(tmp, "pick")
    os.makedirs(os.path.join(pick, "docs"))
    os.makedirs(os.path.join(pick, "downloads"))
    for name in ["notes.txt", "report.pdf", "zebra.txt"]:
        with open(os.path.join(pick, "docs", name), "w") as f:
            f.write(name + "\n")
    editor = script(tmp, "picker-editor.sh", '#!/bin/sh\necho "Files below." >> "$1"\n')
    cfg = os.path.join(tmp, "picker-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\ncopy = false\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"picked\r")
    r.expect("y:Send")

    # "do" is docs or downloads: Tab says so and keeps the line.
    r.keys(b"a" + pick.encode() + b"/do\t")
    r.repaint()
    r.expect("2 matches; Tab again lists them")
    # "doc" is docs alone, with its slash; Tab again browses it.
    r.keys(b"c\t")
    r.settle()
    r.keys(b"\t")
    r.repaint()
    r.expect("Enter:Select t:Tag", "notes.txt", "report.pdf", "zebra.txt")
    # Down past .., tag the first two files, leave: both attach.
    r.keys(b"jtt")
    r.repaint()
    r.expect("Tagged:2")
    r.keys(b"q")
    r.repaint()
    r.expect("y:Send", "notes.txt", "report.pdf", "[Atts:2]")

    # '?' on the empty prompt: the browser where it was left, and
    # Enter on a file attaches just that one.
    r.keys(b"a?")
    r.repaint()
    r.expect("Enter:Select", "zebra.txt")
    r.keys(b"jjj\r")
    r.repaint()
    r.expect("y:Send", "[Atts:3]")

    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: picked" in open(sent_file).read(),
             desc="the message with its attachments")
    sent = open(sent_file).read()
    for name in ["notes.txt", "report.pdf", "zebra.txt"]:
        assert f'filename="{name}"' in sent, name


def scenario_attach_reminder(tmp):
    """Beyond mutt (neomutt's $abort_noattach): a body that mentions
    an attachment with none attached is asked about, unless the
    mention is in quoted text or a signature."""
    md = make_maildir(tmp, "md-attach")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-attach.eml")
    sendmail = script(tmp, "sendmail-attach.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    # The body comes from a file the editor appends, so each draft can
    # say something different.
    body = os.path.join(tmp, "attach-body.txt")
    editor = script(tmp, "attach-editor.sh", f'#!/bin/sh\ncat {body} >> "$1"\n')
    attachment = os.path.join(tmp, "the-file.txt")
    with open(attachment, "w") as f:
        f.write("the actual file\n")
    cfg = os.path.join(tmp, "attach-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                'abort_noattach = "ask"\ncopy = false\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")

    def compose(subject):
        r.keys(b"m")
        r.expect("To:")
        r.keys(b"bob@example.org\r")
        r.settle()
        r.keys(subject.encode() + b"\r")
        r.expect("y:Send")
        r.keys(b"y")

    # Mentioned, not attached: asked, and n goes back to the menu.
    with open(body, "w") as f:
        f.write("The report is attached.\n")
    compose("one")
    r.repaint()
    r.expect("mentions an attachment and none is attached")
    r.keys(b"n")
    r.repaint()
    r.expect("a attaches a file")
    assert not os.path.exists(sent_file), "sent despite the reminder"

    # Attach the file it was asking about, and it goes without a word.
    r.keys(b"a" + attachment.encode() + b"\r")
    r.settle()
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: one" in open(sent_file).read(),
             desc="the message with its attachment")
    # The file rides along base64-encoded, so look for its name.
    assert 'filename="the-file.txt"' in open(sent_file).read()

    # A mention only in quoted text or under the signature is not a
    # forgotten attachment: this one sends straight out.
    os.truncate(sent_file, 0)
    with open(body, "w") as f:
        f.write("> did you see the attachment?\nNo.\n-- \nsent with an attachment opener\n")
    compose("two")
    wait_for(lambda: "Subject: two" in open(sent_file).read(),
             desc="the quoted mention sent without a question")

    # And y at the question sends it as it is.
    os.truncate(sent_file, 0)
    with open(body, "w") as f:
        f.write("Attached you will find nothing.\n")
    compose("three")
    r.repaint()
    r.expect("Send? (y/n)")
    r.keys(b"y")
    wait_for(lambda: "Subject: three" in open(sent_file).read(),
             desc="sent anyway on y")
    r.keys(b"x")
    r.close()


def scenario_reply_text(tmp):
    """R56: the three strings mutt users change. $attribution and
    $indent_string shape a quoted reply, $forward_format the subject a
    forward carries, $include decides the quote without asking, and
    $askcc puts a Cc prompt between To and Subject. A sent reply
    marks the original replied (R105)."""
    md = make_maildir(tmp, "md-reply-text")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-reply-text.eml")
    sendmail = script(tmp, "sendmail-reply-text.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "reply-text-editor.sh", '#!/bin/sh\nprintf "my answer\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "reply-text-config.toml")
    with open(cfg, "w") as f:
        f.write(
            f'[identity]\nemail = "alex@example.com"\n'
            f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
            f'attribution = "%n wrote (%{{%Y}}):"\n'
            f'indent_string = "| "\n'
            f'forward_format = "Fwd: %s"\n'
            f'include = "yes"\n'
            f'ask_cc = true\n'
        )
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")

    # Reply: To, then the Cc prompt $askcc adds, then Subject. No
    # include question: $include said yes.
    r.keys(b"r")
    r.expect("To:")
    r.keys(b"\r")
    r.expect("Cc:")
    r.keys(b"cc@example.com\r")
    r.expect("Subject:")
    r.keys(b"\r")
    r.expect("y:Send", "Cc: cc@example.com")
    r.keys(b"y")
    # The file is there before sendmail's cat has written to it: wait
    # for the editor's line, the reply's last.
    wait_for(lambda: os.path.exists(sent_file) and "my answer" in open(sent_file).read(),
             desc="the reply sent")
    text = open(sent_file).read()
    assert "Jane Doe wrote (20" in text, text
    assert "| Hi Alex," in text, text
    assert "Cc: cc@example.com" in text, text

    # R105: the sent reply marks the original replied, and $ writes
    # the mark to the file as mutt's R flag. The mark is set once
    # sendmail exits, after it has read the reply: a $ before that
    # has nothing to write.
    r.expect("message sent", "Msgs:1")
    r.keys(b"$")

    def replied_on_disk():
        for sub in ("cur", "new"):
            for name in os.listdir(os.path.join(md, sub)):
                if "R" in name.rpartition(":2,")[2]:
                    return True
        return False

    wait_for(replied_on_disk, desc="the original marked replied")

    # Forward: the subject comes from $forward_format.
    r.expect("Msgs:1")
    r.keys(b"f")
    r.expect("To:")
    r.keys(b"petr@example.com\r")
    r.expect("Cc:")  # $askcc asks on every compose, as mutt does
    r.keys(b"\r")
    r.expect("Subject:", "Fwd: Lunch on Friday?")
    r.keys(b"\x1b")  # Esc: the draft is not needed
    r.keys(b"x")
    r.close()


def scenario_signature_and_send_questions(tmp):
    """R61: mutt's $signature ends a draft, $forward_quote indents the
    forwarded message, and $abort_unmodified drops an untouched one."""
    md = make_maildir(tmp, "md-signature")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "signature-sent.eml")
    quiet = os.path.join(tmp, "edit-nothing")
    editor = os.path.join(tmp, "signature-editor.sh")
    with open(editor, "w") as f:
        # With the marker there the editor is a :q: the file comes
        # back exactly as it was handed over.
        f.write(f'#!/bin/sh\n[ -f {quiet} ] && exit 0\n'
                f'printf "a word of my own\\n" >> "$1"\n')
    sendmail = os.path.join(tmp, "signature-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    os.chmod(editor, 0o755)
    os.chmod(sendmail, 0o755)
    sig = os.path.join(tmp, "signature")
    with open(sig, "w") as f:
        f.write("Alex\nexample.com\n")
    cfg = os.path.join(tmp, "signature-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\nsignature = "{sig}"\nforward_quote = true\n'
                'indent_string = "| "\n')
    r = Rmut(md, base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                                "RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")

    # A forward: recipient, the prefilled subject, editor, send.
    r.keys(b"f")
    r.expect("To:")
    r.keys(b"someone@example.com\r\ry")
    wait_for(lambda: os.path.exists(sent_file), desc="the forward went out")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "| Are you free for lunch on Friday?" in sent, sent
    assert "----- End forwarded message -----" in sent, sent
    # The signature is under the forwarded text, where the editor
    # found it and typed on past it.
    assert "\n-- \nAlex\nexample.com\n" in sent, sent
    assert sent.index("-- \nAlex") > sent.index("End forwarded message"), sent

    # $abort_unmodified: an editor that changes nothing is not a
    # message, and the draft never reaches the compose menu.
    open(quiet, "w").close()
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"someone@example.com\rnothing to say\r")
    r.expect("aborted unmodified message")
    r.keys(b"q")
    r.close()


def scenario_send_odds(tmp):
    """R89: the envelope reaches sendmail (-f, -N, -R), $fcc_clear keeps
    the copy of a signed message in the clear, $forward_edit = no goes
    from a forward straight to the compose menu, and f in the
    attachment menu forwards the part under the cursor, a picture as
    a file ($mime_forward_rest)."""
    md = make_maildir(tmp, "md-odds")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751960000.9.host:2,S"), "w") as f:
        f.write(
            "From: Ann <ann@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: the photo\r\nDate: Wed, 8 Jul 2026 11:00:00 +0200\r\n"
            "Message-ID: <photo@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/mixed; boundary="b"\r\n\r\n'
            "--b\r\nContent-Type: text/plain\r\n\r\nhere it is\r\n"
            "--b\r\nContent-Type: image/png; name=cat.png\r\n"
            "Content-Disposition: attachment; filename=cat.png\r\n"
            "Content-Transfer-Encoding: base64\r\n\r\niVBORw0K\r\n--b--\r\n"
        )
    gpg = os.path.join(tmp, "odds-gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'cat >/dev/null\n'
            'echo "[GNUPG:] SIG_CREATED D 1 8 00 12 FPR" >&3\n'
            "printf -- '-----BEGIN PGP SIGNATURE-----\\nAAAA\\n"
            "-----END PGP SIGNATURE-----\\n'\n"
        )
    editor = os.path.join(tmp, "odds-editor.sh")
    with open(editor, "w") as f:
        f.write('#!/bin/sh\nprintf "typed in the editor\\n" >> "$1"\n')
    sent_file = os.path.join(tmp, "odds-sent.eml")
    args_file = os.path.join(tmp, "odds-args")
    sendmail = os.path.join(tmp, "odds-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f'#!/bin/sh\necho "$@" > {args_file}\ncat > {sent_file}\nexit 0\n')
    for script in (gpg, editor, sendmail):
        os.chmod(script, 0o755)
    sent_dir = make_maildir(tmp, "Sent")
    cfg = os.path.join(tmp, "odds-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\nsent = "{sent_dir}"\ninclude = "no"\n'
                'use_envelope_from = true\n'
                'dsn_notify = "failure,delay"\ndsn_return = "hdrs"\n'
                'fcc_clear = true\nforward_edit = "no"\n'
                f'[pgp]\ncommand = "{gpg}"\n')
    r = Rmut(md, base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                                "RMUT_CONFIG": cfg}))
    r.expect("Msgs:2", "the photo")

    def sent_copies():
        cur = os.path.join(sent_dir, "cur")
        return [open(os.path.join(cur, n)).read() for n in sorted(os.listdir(cur))]

    # A signed message: the envelope on sendmail's command line, the
    # signature on the wire, and none in the copy kept.
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\rsigned\r")
    r.expect("y:Send")
    r.keys(b"ps")
    r.keys(b"y")
    wait_for(lambda: len(sent_copies()) == 1, desc="the signed send and its copy")
    args = open(args_file).read().split()
    assert args[:6] == ["-f", "alex@example.com", "-N", "failure,delay", "-R", "hdrs"], args
    assert "BEGIN PGP SIGNATURE" in open(sent_file).read()
    copy = sent_copies()[0]
    assert "typed in the editor" in copy, copy
    assert "BEGIN PGP SIGNATURE" not in copy, copy

    # forward_edit = no: the forward lands on the compose menu with the
    # editor never run.
    r.keys(b"f")
    r.expect("To:")
    r.keys(b"bob@example.org\r\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: len(sent_copies()) == 2, desc="the forward")
    sent = open(sent_file).read()
    assert "here it is" in sent, sent
    assert "typed in the editor" not in sent, sent

    # The attachment menu: f on the picture forwards it as a file.
    r.keys(b"v")
    r.expect("image/png")
    r.keys(b"j")
    r.keys(b"f")
    r.expect("To:")
    r.keys(b"bob@example.org\r\r")
    r.expect("y:Send", "cat.png")
    r.keys(b"y")
    wait_for(lambda: len(sent_copies()) == 3, desc="the forwarded part")
    sent = open(sent_file).read()
    assert "Content-Type: image/png" in sent, sent
    assert 'filename="cat.png"' in sent or "filename=cat.png" in sent, sent
    assert "iVBORw0K" in sent, sent
    r.keys(b"q")
    r.close()


def scenario_markdown(tmp):
    """R92: M in the compose menu makes the draft markdown: it goes out
    as multipart/alternative, the text as typed and html rendered from
    it, under a PGP signature too; the choice survives a postpone."""
    md = make_maildir(tmp, "md-markdown")
    write_msgs(md, ["jane"])
    gpg = os.path.join(tmp, "md-gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'cat >/dev/null\n'
            'echo "[GNUPG:] SIG_CREATED D 1 8 00 12 FPR" >&3\n'
            "printf -- '-----BEGIN PGP SIGNATURE-----\\nAAAA\\n"
            "-----END PGP SIGNATURE-----\\n'\n"
        )
    editor = os.path.join(tmp, "md-editor.sh")
    with open(editor, "w") as f:
        f.write('#!/bin/sh\nprintf "the **plan**, see https://example.com/p\\n" >> "$1"\n')
    sent_file = os.path.join(tmp, "md-sent.eml")
    sendmail = os.path.join(tmp, "md-sendmail.sh")
    with open(sendmail, "w") as f:
        f.write(f"#!/bin/sh\ncat > {sent_file}\nexit 0\n")
    for script in (gpg, editor, sendmail):
        os.chmod(script, 0o755)
    drafts = make_maildir(tmp, "Drafts")
    cfg = os.path.join(tmp, "md-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[mail]\npostponed = "{drafts}"\n[pgp]\ncommand = "{gpg}"\n')
    r = Rmut(md, base_env(tmp, {"EDITOR": editor, "RMUT_SENDMAIL": sendmail,
                                "RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\rplan\r")
    r.expect("y:Send", "Markdown: no")
    r.keys(b"M")
    r.expect("Markdown: yes (text and html)")
    r.keys(b"ps")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="the markdown send")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "multipart/signed" in sent, sent
    assert sent.index("multipart/signed") < sent.index("multipart/alternative"), sent
    assert "the **plan**" in sent, sent
    assert "<strong>plan</strong>" in sent, sent
    assert 'href=3D"https://example.com/p"' in sent, sent
    assert "X-Rmut-Markdown" not in sent, sent

    # Postponed as markdown, recalled as markdown.
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\rlater\r")
    r.expect("y:Send")
    r.keys(b"M")
    r.expect("Markdown: yes")
    r.keys(b"P")
    r.expect("postponed")
    r.keys(b"m")
    r.expect("(r)ecall postponed")
    r.keys(b"r")
    r.expect("y:Send", "Markdown: yes (text and html)")
    r.keys(b"q")
    r.expect("Postpone this message? ([yes]/no)")
    # A second q is no answer: the question stands, over the compose
    # menu, and n discards.
    r.keys(b"q")
    r.repaint()
    r.expect("Postpone this message? ([yes]/no)", "y:Send")
    r.keys(b"n")
    r.repaint()
    r.expect("message discarded", "m:New")
    r.keys(b"q")
    r.close()


def scenario_postpone_from_mirror(tmp):
    """R94: a draft postponed from an IMAP folder goes to rmut's data
    dir, not into the folder's cache mirror, and one an older rmut
    left in the mirror comes along."""
    imap = FakeImap()
    imap.add(1, {"\\Seen"}, IMAP_MSG.format(
        sender="one@remote.example", subject="mirror one",
        date="Mon, 6 Jul 2026 10:00:00 +0200", mid="m1", body="body one"))
    imap.start()
    editor = script(tmp, "mirror-editor.sh", '#!/bin/sh\nprintf "for later\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "mirror-config.toml")
    with open(cfg, "w") as f:
        f.write(f"""
[mail]
editor = "{editor}"
[[accounts]]
name = "test"
user = "jane"
auth = "xoauth2"
token_command = "echo test-token"
imap_host = "127.0.0.1"
imap_port = {imap.port}
imap_tls = false
""")
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    legacy = os.path.join(env["XDG_CACHE_HOME"], "rmut", "imap", "test", "INBOX",
                          ".rmut-postponed")
    for sub in ("cur", "new", "tmp"):
        os.makedirs(os.path.join(legacy, sub))
    with open(os.path.join(legacy, "cur", "1.old:2,DS"), "w") as f:
        f.write("To: bob@example.org\nSubject: old draft\n\nfrom before\n")
    kept = os.path.join(env["XDG_DATA_HOME"], "rmut", "postponed", "cur")
    r = Rmut("imap:test", env)
    r.expect("Msgs:1", "mirror one")
    r.keys(b"m")
    r.expect("(r)ecall postponed")  # the old draft, found and moved
    assert os.listdir(kept) == ["1.old:2,DS"], os.listdir(kept)
    assert os.listdir(os.path.join(legacy, "cur")) == []
    r.keys(b"n")
    r.expect("To:")
    r.keys(b"bob@example.org\rnew draft\r")
    r.expect("y:Send")
    r.keys(b"P")
    r.expect("postponed")
    wait_for(lambda: len(os.listdir(kept)) == 2, desc="the new draft kept")
    r.keys(b"q")
    r.close()
