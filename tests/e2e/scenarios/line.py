"""The line editor and the prompts' keys."""

from harness import *  # noqa: F401,F403


def scenario_line_editor(tmp):
    """R23: mid-line editing (ctrl+a/ctrl+d, arrows) and per-kind
    history (Up recalls) at the prompts; asserts on the sent files."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-le.eml")
    sendmail = script(tmp, "sendmail-le.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "le-editor.sh", '#!/bin/sh\nprintf "le body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "le-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    # ctrl+a jumps home, ctrl+d deletes the stray leading char
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"Xpetr@example.com\x01\x04\r")
    r.keys(b"first subject\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "To: petr@example.com" in open(sent_file).read(),
             desc="ctrl+a/ctrl+d edited address")
    # arrows: insert the missing char mid-line (jne -> jane)
    r.keys(b"m")
    r.keys(b"jne@example.com" + b"\x1b[D" * 14 + b"a\r")
    r.keys(b"arrowmail\r")
    r.keys(b"y")
    wait_for(lambda: "To: jane@example.com" in open(sent_file).read()
             and "Subject: arrowmail" in open(sent_file).read(),
             desc="arrow-edited address sent")
    # history: Up recalls jane (newest), Up again petr
    r.keys(b"m")
    r.keys(b"\x1b[A\x1b[A\r")
    r.keys(b"histmail\r")
    r.keys(b"y")
    wait_for(lambda: "Subject: histmail" in open(sent_file).read(),
             desc="history-recalled send")
    assert open(sent_file).read().count("To: petr@example.com") == 2
    r.keys(b"q")
    r.close()


def scenario_bracketed_paste(tmp):
    """R128: the terminal turns bracketed paste on, and a paste at
    the To prompt goes in as text: a newline in it joins the
    addresses rather than answering the prompt, and nothing pasted
    runs as a key (in the index, a pasted "q" quits nothing)."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    sent_file = os.path.join(tmp, "sent-bp.eml")
    sendmail = script(tmp, "sendmail-bp.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = script(tmp, "bp-editor.sh", '#!/bin/sh\nprintf "bp body\\n" >> "$1"\n')
    cfg = os.path.join(tmp, "bp-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    on = "\x1b[?2004h" in r.buf
    r.keys(b"\x1b[200~q\x1b[201~")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"\x1b[200~jane@example.com\nsam@example.com\n\x1b[201~")
    r.expect("To: jane@example.com, sam@example.com")
    r.keys(b"\r")
    r.keys(b"pasted\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "To: jane@example.com, sam@example.com" in open(sent_file).read(),
             desc="both pasted addresses sent")
    assert on, "bracketed paste is on"
    r.keys(b"q")
    r.close()


def scenario_enter_command(tmp):
    """R32: the `:` prompt applies config commands to the live session:
    set/unset/toggle with a `?` query, bind and macro against the key
    tables, exec and push, and errors reported in the error style."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "ci"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:2")
    # set: a new index_format takes effect on the next draw
    r.keys(b':set index_format="XX %s"\r')
    r.expect("XX Lunch on Friday?", "XX CI failed on")
    # ? queries the value instead of changing it; booleans read back
    # in mutt's no-prefixed spelling
    r.keys(b":set index_format?\r")
    r.expect('index_format="XX %s"')
    r.keys(b":set beep?\r")
    r.expect("beep")
    r.keys(b":unset beep\r")
    r.keys(b":set beep?\r")
    r.expect("nobeep")
    r.keys(b":toggle beep\r")
    r.keys(b":set beep?\r")
    r.expect("beep")
    # a bad option and a bad command both report as errors
    r.keys(b":set nosuchoption=1\r")
    r.expect("unknown or read-only option")
    r.keys(b":frobnicate\r")
    r.expect("unknown command")
    r.keys(b":set pager_index_lines=x\r")
    r.expect("wants a number")
    # macro: mutt syntax, checked against the live key tables
    r.keys(b':macro index L "l~f jane<enter>"\r')
    r.keys(b"L")
    r.expect("Msgs:1/2", "limit:~f jane")
    r.keys(b"l")
    r.keys(b"\x15\r")  # ctrl+u clears the prefilled limit
    r.expect("Msgs:2")
    # bind takes mutt key spellings and mutt function names
    r.keys(b":bind index D delete-message\r")
    r.keys(b"D")
    r.expect("Del:1")
    r.keys(b":bind index nosuchkey quit\r")
    r.expect("no such key")
    r.keys(b":bind index Z nosuchfunction\r")
    r.expect("no such function")
    # exec runs a function straight away, push feeds the input queue
    r.keys(b":exec help\r")
    r.expect("quit (writes changes")
    r.keys(b"q")
    r.keys(b':push "<enter>"\r')
    r.expect("Lunch on Friday?", "Date:")
    r.keys(b"q")
    # ignore/unignore reshape the pager's brief header view
    r.keys(b":unignore message-id\r")
    r.keys(b"\r")
    r.expect("Message-ID: <msg1@example.com>")
    r.keys(b"q")
    r.keys(b"x")
    r.close()


def scenario_last_keys(tmp):
    """R86: what-key names keys until Ctrl+G, error-history shows the
    recent complaints on a screen, and ~ (mark-message) binds a
    stroke that jumps back to the message."""
    md = make_maildir(tmp, "md-lastkeys")
    write_msgs(md, ["jane", "petr", "ci"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")
    r.keys(b":exec what-key\r")
    r.expect("Enter keys (^G to abort)")
    r.keys(b"a")
    r.expect("Char = a, Octal = 141, Decimal = 97")
    r.keys(b"\x07")  # Ctrl+G ends it; the next key is a key again
    # An error to remember, then the history screen.
    r.keys(b"n")
    r.expect("no search pattern")
    r.keys(b":exec error-history\r")
    r.expect("Error history", "no search pattern (use /)")
    r.keys(b"q")
    # mark-message: the stroke becomes a hotkey for this message.
    r.keys(b"=")
    r.keys(b"~")
    r.expect("Enter macro stroke: ")
    r.keys(b"1\r")
    r.expect("Message bound to 1.")
    r.keys(b"*")   # last message
    r.keys(b"1")   # the hotkey: a search for the Message-ID
    r.expect("Msgs:3", absent=["bad pattern", "not found"])
    # The stroke has to have moved the cursor, not merely been
    # reported: the message it opens is the marked one.
    r.keys(b"\r")
    r.expect("Message 1/3", "Job 4812 failed.")
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_esc_prefix(tmp):
    """mutt's Esc x typed as two separate presses: Esc waits for the
    next key and makes it the Alt binding, as mutt's keymap does; in
    the pager Esc Esc is Esc's own binding, back to the index; after a
    run of digits a plain Esc still just cancels the jump."""
    md = make_maildir(tmp)
    write_msgs(md, ["jane", "petr"])
    r = Rmut(md, base_env(tmp))
    r.expect("Lunch on Friday")
    # Far longer than a terminal takes between the two bytes of an
    # Alt key, so the reader cannot merge them itself.
    r.keys(b"\x1b")
    time.sleep(0.5)
    r.buf = ""
    r.keys(b"/")
    r.expect("Reverse search:")
    r.keys(b"\x1b")  # the prompt's Esc: cancel
    r.settle()
    # Digits, then Esc: the jump is cancelled and nothing is held.
    r.keys(b"2")
    r.expect("Jump to message: 2")
    r.keys(b"\x1b")
    time.sleep(0.5)
    r.buf = ""
    r.keys(b"/")
    r.expect("Search:", absent=("Reverse search:",))
    r.keys(b"\x1b")
    r.settle()
    r.keys(b"1\r")
    r.settle()
    r.keys(b"\r")
    r.expect("free for lunch")
    r.keys(b"\x1b")
    time.sleep(0.5)
    r.keys(b"\x1b")
    r.buf = ""
    r.repaint()
    r.expect("Msgs:2")
    r.keys(b"q")
    r.close()


def scenario_prompt_keys(tmp):
    """R95: Ctrl+G leaves a line prompt as Esc does, Alt+b moves back a
    word instead of typing a b, and Delete can be bound. R147: Shift
    with a move selects, and typing replaces the selection."""
    md = make_maildir(tmp, "md-prompt-keys")
    write_msgs(md, ["jane", "petr", "ci"])
    cfg = os.path.join(tmp, "prompt-keys-config.toml")
    with open(cfg, "w") as f:
        f.write('[keys.index]\ndelete = "delete"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:3")
    # Ctrl+G: the prompt goes, and the next key is a command again.
    r.keys(b"lzzz")
    r.expect("zzz")
    r.keys(b"\x07")
    r.settle()
    r.keys(b"V")
    r.expect(f"rmut {VERSION}")
    r.settle()
    # Alt+b (Esc b in a terminal) steps back over "Friday", so the
    # "on " lands before it: ~s on Friday finds the one message.
    r.keys(b"l~s Friday")
    r.settle()
    r.keys(b"\x1bb")
    r.settle()
    r.keys(b"on \r")
    r.expect("Msgs:1", "Lunch on Friday?")
    r.keys(b"l\x15\r")
    r.expect("Msgs:3")
    r.settle()
    # R147: Shift+Left selects "zzz" and typing replaces it.
    r.keys(b"l~s Lunch zzz")
    r.settle()
    r.keys(b"\x1b[1;2D\x1b[1;2D\x1b[1;2D")
    r.settle()
    r.keys(b"on\r")
    r.expect("Msgs:1", "Lunch on Friday?")
    r.keys(b"l\x15\r")
    r.expect("Msgs:3")
    r.settle()
    # The Delete key, bound from the config, marks for deletion.
    r.keys(b"=\x1b[3~")
    r.expect("Del:1")
    r.keys(b"qy")
    r.expect("Purge 1 deleted")
    r.keys(b"n")
    r.close()
