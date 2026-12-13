"""The pager: reading a message, its parts, quotes and searches."""

from harness import *  # noqa: F401,F403


def scenario_view_and_pager(tmp):
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "petr", "ci"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3", "New:1", "Lunch on Friday?", "Schůzka zítra", "CI failed on main")
    r.keys(b"y")  # the folder browser counts Petr's message in new/
    r.expect("(1 new)")
    r.keys(b"q")
    r.keys(b"\r")  # newest (Petr, new) opens in the pager
    r.expect("sejdeme se zítra v 9:00", "Message 3/3")
    r.keys(b"K")  # previous message
    r.expect("Are you free for lunch")
    r.keys(b"i")
    r.keys(b"q")  # read-marks are written silently on quit, like mutt
    r.close()


def scenario_pager_save_advances(tmp):
    # mutt's $resolve in the pager (pager.c OP_SAVE): a successful
    # save opens the next undeleted message instead of staying on the
    # saved one.
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "petr", "ci"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")
    r.keys(b"\r")  # newest (Petr) opens in the pager
    r.expect("sejdeme se zítra v 9:00")
    r.keys(b"K")  # back to Jane's lunch question
    r.expect("Are you free for lunch")
    r.keys(b"s")
    r.expect("Save to")
    r.keys(os.path.join(tmp, "archive").encode() + b"\r")
    # The save advanced, and the pager followed to the next message.
    r.expect("saved to", "sejdeme se zítra v 9:00")
    r.keys(b"i")
    r.keys(b"x")
    r.close()


def scenario_pager_save_last_exits(tmp):
    # mutt's pager on a last-message save: next-undeleted finds
    # nothing and falls out to the index (curs_main.c in_pager break)
    # instead of keeping the saved message on screen.
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane", "petr", "ci"])
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")
    r.keys(b"\r")  # newest (Petr) is the last message; open it
    r.expect("sejdeme se zítra v 9:00")
    r.keys(b"s")
    r.expect("Save to")
    r.keys(os.path.join(tmp, "archive").encode() + b"\r")
    r.expect("saved to")
    # Back on the index, not in the pager: judge the repainted screen
    # alone, not the accumulated pty history.
    r.buf = ""
    r.expect("Msgs:3", "CI failed on main", absent=("Message 3/3",))
    r.keys(b"x")
    r.close()


def scenario_pager_search(tmp):
    """R24: / inside the pager searches the displayed text
    (case-insensitive), n/N step through the hits and wrap with a
    status note; a miss reports Not found."""
    md = make_maildir(tmp, "md")
    lines = [f"filler {i:02}" for i in range(1, 41)]
    lines[29] = "the target alpha"
    lines[37] = "the target beta"
    with open(os.path.join(md, "cur/1751790000.9.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: A long report\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
            "Message-ID: <long@example.com>\r\n\r\n"
            + "\r\n".join(lines) + "\r\n"
        )
    # An older second message, for the cross-message n behavior below.
    with open(os.path.join(md, "cur/1751789000.8.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: Earlier note\r\nDate: Mon, 6 Jul 2026 09:00:00 +0200\r\n"
            "Message-ID: <early@example.com>\r\n\r\n"
            "gamma filler\r\nthe target gamma\r\n"
        )
    r = Rmut(md, base_env(tmp))
    r.expect("A long report")
    r.keys(b"\r")
    r.expect("filler 01")  # the hits start off-screen (40 body lines, 28 rows)
    r.keys(b"/")
    r.expect("Search for:")
    r.keys(b"TARGET\r")  # case-insensitive, like the index patterns
    r.expect("the target alpha")
    r.keys(b"n")
    r.expect("the target beta")
    r.keys(b"n")  # past the last hit: around to the first
    r.expect("Search wrapped to top.")
    # Enter (next-line) clears the status (else "bottom." diffs against
    # "top." and only changed cells reach the pty); the first N
    # re-finds alpha above.
    r.keys(b"\rNN")  # backwards from the first hit: around to the last
    r.expect("Search wrapped to bottom.")
    r.keys(b"/")
    r.keys(b"zebra\r")
    r.expect("Not found.")
    # Crossing to another message ends the search, like mutt: n
    # re-prompts, prefilled with the last pattern.
    r.keys(b"k")  # previous undeleted message
    r.expect("gamma filler")
    r.buf = ""
    r.keys(b"n")
    r.expect("zebra▁")  # the prompt, prefilled, cursor at the end
    r.keys(b"\x15absent\r")  # ctrl+u clears the prefill; new search runs
    r.expect("Not found.")
    # R80: \\ toggles the search highlighting off and back on.
    r.keys(b"/gamma\r")
    r.expect("the target gamma")
    r.keys(b"\\")
    r.expect("search highlighting off")
    r.keys(b"\\")
    r.expect("search highlighting on")
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_pager_quotes(tmp):
    """R27: quoted-line handling in the pager: S skips past the
    quoted block, T hides quoted lines (the tail behind a long quote
    becomes visible), and quoted text is tinted (raw ANSI check)."""
    md = make_maildir(tmp, "md")
    quotes1 = "".join(f"> quoted filler {i:02}\r\n" for i in range(1, 36))
    with open(os.path.join(md, "cur/1751790000.1.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: Quote heavy\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
            "Message-ID: <qh@example.com>\r\n\r\n"
            "intro-line-one\r\n" + quotes1 + "tail-after-quotes\r\n"
        )
    quotes2 = "".join(f"> block {i:02}\r\n" for i in range(1, 36))
    with open(os.path.join(md, "cur/1751876400.2.host:2,S"), "w") as f:
        f.write(
            "From: Petr <petr@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: Skip test\r\nDate: Tue, 7 Jul 2026 10:00:00 +0200\r\n"
            "Message-ID: <st@example.com>\r\n\r\n"
            "start-line\r\n" + quotes2 + "after-skip-target\r\n"
        )
    r = Rmut(md, base_env(tmp))
    r.expect("Quote heavy", "Skip test")
    r.keys(b"\r")  # newest: Skip test
    r.expect("start-line")
    # The default theme tints quoted lines cyan (crossterm emits it as
    # 38;5;6 on the default background), so check the raw output, since
    # assertions otherwise strip ANSI.
    assert "\x1b[38;5;6;49m" in r.buf, "quoted lines should be tinted"
    r.keys(b"S")  # skip past the quoted block: its end scrolls to top
    r.expect("after-skip-target")
    r.keys(b"K")  # previous message (Quote heavy)
    r.expect("intro-line-one")
    r.keys(b"T")  # hide quoted: the tail fits on screen now
    r.expect("tail-after-quotes")
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_pager_polish(tmp):
    """R28: ignore/unignore/hdr_order weed and order the brief header
    view, [pager] format renders the bottom line (with %> fill and
    %P), wrap narrows the text, tilde pads below end-of-message."""
    md = make_maildir(tmp, "md")
    with open(os.path.join(md, "cur/1751790000.1.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: Order test\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
            "X-Topic: budget\r\nMessage-ID: <ot@example.com>\r\n\r\n"
            "alpha beta gamma delta epsilon zeta\r\nplain tail\r\n"
        )
    cfg = os.path.join(tmp, "polish-config.toml")
    with open(cfg, "w") as f:
        f.write(
            '[pager]\nignore = ["*"]\nunignore = ["subject", "x-topic"]\n'
            'hdr_order = ["x-topic", "subject"]\n'
            'format = "PGRFMT %C/%m %s%>-%P"\nwrap = 20\ntilde = true\n'
        )
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Order test")
    r.keys(b"\r")
    # Weeded brief view: X-Topic surfaced and ordered before Subject.
    r.expect("X-Topic: budget", "plain tail")
    s = squash(r.buf)
    assert s.index("X-Topic:budget") < s.index("Subject:Ordertest"), "hdr_order"
    # $wrap at 20 columns: the long line breaks with a + marker.
    r.expect("+delta epsilon zeta")
    # $tilde pads the empty rows; the custom format fills with - up
    # to the right-aligned position.
    r.expect("~~~~~", "PGRFMT 1/1", "--all")  # mutt's %P: the message fits
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_format_flowed(tmp):
    """R37: a format=flowed part is put back into paragraphs and
    wrapped at the display width (reflow_text = false leaves it
    alone), and text_flowed declares and space-stuffs what goes out."""
    md = make_maildir(tmp, "md-flowed")
    long_tail = " ".join(f"word{n}" for n in range(1, 13))
    with open(os.path.join(md, "cur", "1751797000.50.host:2,S"), "w") as f:
        f.write("From: Flow Sender <flow@example.com>\r\n"
                "To: alex@example.com\r\n"
                "Subject: flowed mail\r\n"
                "Date: Mon, 6 Jul 2026 20:00:00 +0200\r\n"
                "Message-ID: <flow1@example.com>\r\n"
                "MIME-Version: 1.0\r\n"
                "Content-Type: text/plain; charset=us-ascii; format=flowed\r\n"
                "\r\n"
                "This sentence was \r\n"
                "cut in three \r\n"
                f"by the sender: {long_tail}\r\n"
                "\r\n"
                "> quoted and \r\n"
                "> continued\r\n"
                "-- \r\n"
                "Flow\r\n")
    sent_file = os.path.join(tmp, "sent-flowed.eml")
    sendmail = script(tmp, "sendmail-flowed.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    editor = os.path.join(tmp, "flowed-editor.sh")
    # A body whose lines need space-stuffing on the way out.
    with open(editor, "w") as f:
        f.write('#!/bin/sh\nprintf ">not a quote\\n indented\\n" >> "$1"\n')
    os.chmod(editor, 0o755)
    cfg = os.path.join(tmp, "flowed-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                f'[mail]\nsendmail = "{sendmail}"\neditor = "{editor}"\n'
                'text_flowed = true\n'
                '[pager]\nwrap = 40\n')
    env = base_env(tmp, {"RMUT_CONFIG": cfg})
    r = Rmut(md, env)
    r.expect("Msgs:1", "flowed mail")
    r.keys(b"\r")
    # The sender's two quoted lines are one paragraph again: no second
    # "> " in the middle. (Assertions run on whitespace-squashed text,
    # so the quote marks are what tells the two renderings apart.)
    r.expect("> quoted and continued")

    # reflow_text = false puts the sender's line breaks back
    r.keys(b":set noreflow_text\r")
    r.settle()
    r.keys(b"i")      # out to the index and back in, to re-render
    r.keys(b"\r")
    r.expect("> quoted and > continued")
    r.keys(b"i")

    # text_flowed on the way out: the part is declared and stuffed
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.settle()
    r.keys(b"flowing out\r")
    r.expect("y:Send")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file)
             and "Subject: flowing out" in open(sent_file).read(),
             desc="flowed message sent")
    sent = open(sent_file).read()
    assert "Content-Type: text/plain; charset=utf-8; format=flowed" in sent, sent
    assert " >not a quote" in sent, sent
    assert "  indented" in sent, sent
    r.keys(b"x")
    r.close()


def scenario_html_text(tmp):
    """The built-in html-to-text: an html-only message renders as
    readable text by default (entities decoded, links keeping their
    targets, blockquotes as > prefixes), no lynx or mailcap needed;
    [pager] html = "raw" restores mutt's literal source view."""
    md = make_maildir(tmp, "md-html")
    with open(os.path.join(md, "cur", "1751790000.1.host:2,S"), "w") as f:
        f.write("From: jane@example.com\r\nTo: alex@example.com\r\n"
                "Subject: html only\r\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <ht1@example.com>\r\nMIME-Version: 1.0\r\n"
                "Content-Type: text/html\r\n\r\n"
                "<html><head><style>p{color:red}</style></head><body>"
                "<p>Hello &amp; goodbye</p>"
                "<p>see <a href=\"https://example.com/x\">the docs</a></p>"
                "<blockquote>quoted words</blockquote>"
                "</body></html>\r\n")
    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:1")
    r.keys(b"\r")
    r.expect("Hello & goodbye", "the docs <https://example.com/x>",
             "> quoted words", absent=("<p>", "color:red"))
    r.keys(b"iq")
    r.close()

    cfg = os.path.join(tmp, "raw-config.toml")
    with open(cfg, "w") as f:
        f.write('[identity]\nemail = "alex@example.com"\n'
                '[pager]\nhtml = "raw"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("Msgs:1")
    r.keys(b"\r")
    r.expect("<p>Hello &amp; goodbye</p>")
    r.keys(b"iq")
    r.close()


def scenario_tagged_and_pager(tmp):
    """R41: ; hands the tagged set to save, pipe and print, refuses
    the functions that take one message, and the pager can mark a
    message rather than only delete it."""
    md = make_maildir(tmp, "md-tagged")
    write_msgs(md, ["jane", "petr", "ci"])  # oldest first: ci, jane, petr
    target = os.path.join(tmp, "md-tagged-archive")
    piped = os.path.join(tmp, "tagged-pipe.txt")

    def files():
        return [os.path.join(md, sub, n)
                for sub in ("cur", "new")
                for n in os.listdir(os.path.join(md, sub))]

    r = Rmut(md, base_env(tmp))
    r.expect("Msgs:3")

    # Tag the first two (t advances), then hand them to save.
    r.keys(b"=tt")
    r.settle()
    # The bar says Tag- while the prefix waits for its function, the
    # way mutt's message line does, with how many it will take; the
    # prompt counts them again.
    r.keys(b";")
    r.repaint()
    r.expect("Tag- (2 messages)")
    r.keys(b"s")
    r.expect("Save 2 tagged messages to mailbox:")
    r.keys(target.encode() + b"\r")
    r.expect("saved 2 to")
    wait_for(lambda: len(os.listdir(os.path.join(target, "cur"))) == 2,
             desc="both copies delivered")

    # One undo step takes both copies and both delete marks back.
    r.keys(b"z")
    wait_for(lambda: os.listdir(os.path.join(target, "cur")) == [],
             desc="both copies removed")
    r.keys(b"$")
    r.settle()
    assert len(files()) == 3, files()

    # A function that takes one message says so instead of quietly
    # doing one of the twelve.
    r.keys(b";e")
    r.expect("edit does not take the tagged set")

    # Pipe gets them concatenated, in one run of the command.
    r.keys(b";|cat >> " + piped.encode() + b"\r")
    r.expect("piped 2 messages to")
    wait_for(lambda: os.path.exists(piped)
             and "CI failed on main" in open(piped, encoding="utf-8").read()
             and "Lunch on Friday" in open(piped, encoding="utf-8").read(),
             desc="both messages piped")

    # ;t toggles the tag on the tagged, which is how mutt clears them.
    r.keys(b";t")
    r.settle()

    # The pager can tag, and z takes that back from the pager too.
    r.keys(b"=\r")
    r.settle()
    r.keys(b"t")
    r.settle()
    r.keys(b"z")
    r.expect("undone: tag (1 message(s))")

    # It can flag, and undelete what the index marked.
    r.keys(b"F")
    r.settle()
    r.keys(b"i")
    r.keys(b"dk\r")
    r.settle()
    r.keys(b"u")
    r.settle()
    r.keys(b"i$")
    r.expect("synced: 0 deleted")
    ci = [f for f in files() if "CI failed on main" in open(f, encoding="utf-8").read()]
    assert len(ci) == 1, ci
    assert "F" in os.path.basename(ci[0]).split(":2,")[-1], ci[0]
    r.keys(b"x")
    r.close()


def scenario_decode_family(tmp):
    """R65: Alt+s decode-saves the decoded message to a mailbox."""
    md = make_maildir(tmp, "md-decode")
    with open(os.path.join(md, "cur", "1751000000.1.host:2,S"), "w") as f:
        f.write("From: Jane <jane@example.com>\r\nTo: me@example.com\r\n"
                "Subject: encoded\r\nDate: Mon, 10 Mar 2024 10:00:00 +0000\r\n"
                "Message-ID: <enc@example.com>\r\nMIME-Version: 1.0\r\n"
                "Content-Type: text/plain\r\nContent-Transfer-Encoding: base64\r\n\r\n"
                "aGVsbG8gZnJvbSBiYXNlNjQK\r\n")
    out = os.path.join(tmp, "decoded")
    r = Rmut(md, base_env(tmp))
    r.expect("encoded")
    r.keys(b"\x1bs")
    r.expect("Decode-save to mailbox:")
    r.keys(out.encode() + b"\r")
    r.expect("saved to")
    r.settle()
    cur = os.path.join(out, "cur")
    files = os.listdir(cur)
    assert len(files) == 1, files
    with open(os.path.join(cur, files[0])) as f:
        body = f.read()
    assert "hello from base64" in body, body
    assert "aGVsbG8" not in body, body
    r.keys(b"q")
    r.close()


def scenario_search_context(tmp):
    """R83: $search_context keeps a few lines above a pager search hit."""
    md = make_maildir(tmp, "md-sctx")
    body = [f"line {i:02}" for i in range(1, 41)]
    body[29] = "the needle here"
    with open(os.path.join(md, "cur/1751790000.9.host:2,S"), "w") as f:
        f.write("From: Jane <jane@example.com>\r\nSubject: report\r\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\nMessage-ID: <r@x>\r\n\r\n"
                + "\r\n".join(body) + "\r\n")
    cfg = os.path.join(tmp, "sctx-config.toml")
    with open(cfg, "w") as f:
        f.write('[pager]\nsearch_context = 3\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), rows=20)
    r.expect("report")
    r.keys(b"\r")
    r.expect("line 01")
    r.keys(b"/needle\r")
    # With 3 lines of context, the hit is not the top line: lines 27-29
    # (three above) are visible above "the needle here".
    r.expect("the needle here", "line 27")
    r.keys(b"qq")
    r.close()


def scenario_control_chars(tmp):
    """A tab in a header used to be written to the terminal as it
    stood: the terminal expanded it, pushing the rest of the index row
    past the window edge and wrapping it onto a second line."""
    md = make_maildir(tmp, "md-ctrl")
    with open(os.path.join(md, "cur", "1751790000.1.host:2,S"), "w") as f:
        f.write("From: Tabbed\tSender <t@example.com>\r\n"
                "To: alex@example.com\r\n"
                "Subject: before\ttab after\r\n"
                "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
                "Message-ID: <ctrl1@example.com>\r\n\r\nbody\r\n")
    env = base_env(tmp)
    r = Rmut(md, env)
    r.expect("before tab after")
    assert "\t" not in r.buf, "a raw tab reached the terminal"
    r.keys(b"\r")
    r.expect("Subject: before tab after")
    assert "\t" not in r.buf, "a raw tab reached the terminal from the pager"
    r.keys(b"ix")
    r.close()

    # The header cache keeps the parsed subject, so a second run must
    # not serve the tab back from it.
    r = Rmut(md, env)
    r.expect("before tab after")
    assert "\t" not in r.buf, "a raw tab came back out of the header cache"
    r.keys(b"x")
    r.close()


def scenario_reading_habits(tmp):
    """R58: mutt's reading options. $pager_stop keeps Space on the last
    page instead of opening the next message, and $markers = false
    takes the + off wrapped continuation lines."""
    md = make_maildir(tmp, "md-habits")
    write_msgs(md, ["jane", "petr"])
    # A message with one long line, so there is something to wrap.
    with open(os.path.join(md, "cur", "1751790900.4.host:2,S"), "w") as f:
        f.write("From: long@example.com\r\nTo: alex@example.com\r\n"
                "Subject: a long one\r\nDate: Wed, 8 Jul 2026 12:00:00 +0200\r\n"
                "Message-ID: <long1@example.com>\r\n\r\n"
                + ("wrapped " * 40) + "\r\n")
    cfg = os.path.join(tmp, "habits-config.toml")
    with open(cfg, "w") as f:
        f.write('[pager]\npager_stop = true\nmarkers = false\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}), cols=40)
    r.expect("Msgs:3")
    r.keys(b"*\r")  # the newest message: the long one
    r.expect("a long one", "wrapped")
    # markers = false: no + at the start of a continuation line.
    assert "+wrapped" not in r.buf, r.buf[-400:]
    # $pager_stop: Space on the last page stays put.
    r.keys(b" " * 6)
    r.settle()
    r.expect("Message 3/3")
    r.keys(b"ix")
    r.close()


def scenario_urls(tmp):
    """R91: the pager's URLs are OSC 8 hyperlinks, a wrapped one linked
    whole from each of its rows; Ctrl+B lists the message's links, y
    copies one through OSC 52 and Enter opens it with url_command;
    set hyperlinks=no turns the links off."""
    md = make_maildir(tmp, "md-urls")
    long_url = "https://example.com/" + "a" * 200
    with open(os.path.join(md, "cur", "1751960000.9.host:2,S"), "w") as f:
        f.write(
            "From: Ann <ann@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: two links\r\nDate: Wed, 8 Jul 2026 11:00:00 +0200\r\n"
            "Message-ID: <links@example.com>\r\n\r\n"
            "the docs: https://example.com/docs.\r\n"
            f"and the long one {long_url}\r\n"
        )
    opened = os.path.join(tmp, "opened")
    opener = script(tmp, "opener.sh", f'#!/bin/sh\necho "$1" > {opened}\n')
    cfg = os.path.join(tmp, "urls-config.toml")
    with open(cfg, "w") as f:
        f.write(f'[ui]\nurl_command = "{opener}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": cfg}))
    r.expect("two links")
    r.keys(b"\r")
    r.expect("the docs")
    short = "\x1b]8;id=rmut0;https://example.com/docs\x1b\\"
    wait_for(lambda: (r._drain() or True) and short in r.buf, desc="the docs link")
    # The long URL wraps at 160 columns: both rows link to all of it,
    # under the same id.
    wrapped = f";{long_url}\x1b\\"
    wait_for(lambda: (r._drain() or True) and r.buf.count(wrapped) >= 2,
             desc="both rows of the wrapped link")
    # The link closes right after "docs": the full stop stays out.
    plain = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", r.buf)
    assert "https://example.com/docs\x1b]8;;\x1b\\" in plain, "the full stop stays out"

    r.keys(b"\x02")  # Ctrl+B
    r.expect("links [URLs:2]", "https://example.com/docs")
    r.buf = ""
    r.keys(b"y")
    b64 = base64.b64encode(b"https://example.com/docs").decode()
    wait_for(lambda: (r._drain() or True) and f"\x1b]52;c;{b64}\x07" in r.buf,
             desc="the OSC 52 copy")
    r.expect("copied https://example.com/docs")
    r.keys(b"j\r")
    wait_for(lambda: os.path.exists(opened), desc="url_command run")
    assert open(opened).read().strip() == long_url
    r.keys(b"q")
    r.expect("the docs")

    # Off: a redraw writes no hyperlinks.
    r.keys(b":set hyperlinks=no\r")
    r.settle()
    r.buf = ""
    r.repaint()
    r.expect("the docs")
    assert "\x1b]8;" not in r.buf, "no links once they are off"
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_long_header_wraps(tmp):
    """2.22.3: a Cc longer than the screen wraps into indented rows,
    so its last address is on screen rather than cut off at the edge."""
    md = make_maildir(tmp, "md")
    cc = ", ".join(f"Person {i} <person{i}@example.com>" for i in range(1, 15))
    cc += ", Last One <zz-last@example.com>"
    with open(os.path.join(md, "cur/1751790000.1.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            f"Cc: {cc}\r\nSubject: Many people\r\n"
            "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
            "Message-ID: <many@example.com>\r\n\r\nhello all\r\n"
        )
    r = Rmut(md, base_env(tmp))
    r.expect("Many people")
    r.keys(b"\r")
    r.expect("person14@example.com", "zz-last@example.com", "hello all")
    r.keys(b"q")
    r.keys(b"q")
    r.close()
