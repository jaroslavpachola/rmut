"""What a scenario starts from: maildirs and the sample messages,
scripts, the sandboxed environment."""

from .paths import *  # noqa: F401,F403


def script(tmp, name, text):
    """An executable script `name` in tmp holding `text`; its path."""
    path = os.path.join(tmp, name)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, 0o755)
    return path


def make_maildir(root, name=""):
    d = os.path.join(root, name) if name else root
    for sub in ("cur", "new", "tmp"):
        os.makedirs(os.path.join(d, sub), exist_ok=True)
    return d


MSGS = {
    "jane": (
        "cur/1751790000.1.host:2,S",
        "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
        "Subject: Lunch on Friday?\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\n"
        "Message-ID: <msg1@example.com>\r\n\r\n"
        "Hi Alex,\r\n\r\nAre you free for lunch on Friday?\r\n\r\nJane\r\n",
    ),
    "petr": (
        "new/1751866200.2.host",
        "From: =?utf-8?q?Petr_Nov=C3=A1k?= <petr@example.com>\r\nTo: alex@example.com\r\n"
        "Subject: =?utf-8?q?Sch=C5=AFzka_z=C3=ADtra?=\r\nDate: Tue, 7 Jul 2026 08:30:00 +0200\r\n"
        "Message-ID: <msg2@example.com>\r\nMIME-Version: 1.0\r\n"
        'Content-Type: multipart/alternative; boundary="b1"\r\n\r\n'
        "--b1\r\nContent-Type: text/plain; charset=utf-8\r\n"
        "Content-Transfer-Encoding: quoted-printable\r\n\r\n"
        "Ahoj, sejdeme se z=C3=ADtra v 9:00?\r\n\r\nPetr\r\n"
        "--b1\r\nContent-Type: text/html\r\n\r\n<p>html</p>\r\n--b1--\r\n",
    ),
    "ci": (
        "cur/1751750100.3.host:2,S",
        "From: build-bot@example.com\r\nSubject: CI failed on main\r\n"
        "Date: Sun, 5 Jul 2026 23:15:00 +0200\r\nMessage-ID: <msg3@example.com>\r\n\r\n"
        "Job 4812 failed.\r\n",
    ),
    "alice": (
        "cur/1751952000.4.host:2,S",
        "From: Alice <alice@example.com>\r\nTo: alex@example.com\r\n"
        "Subject: Re: Lunch on Friday?\r\nDate: Wed, 8 Jul 2026 09:00:00 +0200\r\n"
        "Message-ID: <msg4@example.com>\r\nIn-Reply-To: <msg1@example.com>\r\n"
        "References: <msg1@example.com>\r\n\r\nCount me in too!\r\nAlice\r\n",
    ),
    "bob": (
        "cur/1752038400.5.host:2,S",
        "From: Bob <bob@example.com>\r\nTo: alex@example.com\r\n"
        "Subject: Re: Lunch on Friday?\r\nDate: Thu, 9 Jul 2026 09:00:00 +0200\r\n"
        "Message-ID: <msg5@example.com>\r\nIn-Reply-To: <msg4@example.com>\r\n"
        "References: <msg1@example.com> <msg4@example.com>\r\n\r\nSo am I.\r\nBob\r\n",
    ),
}


def write_msgs(maildir, names):
    for name in names:
        rel, content = MSGS[name]
        with open(os.path.join(maildir, rel), "w") as f:
            f.write(content)


def base_env(tmp, extra=None):
    env = {
        "RMUT_CONFIG": os.path.join(tmp, "no-config.toml"),
        "RMUT_ALIASES": os.path.join(tmp, "no-aliases"),
        "EMAIL": "alex@example.com",
        # Keep header/mirror caches inside the sandbox, away from the
        # user's real ~/.cache.
        "XDG_CACHE_HOME": os.path.join(tmp, "cache"),
        # And drafts postponed from a mirror away from ~/.local/share.
        "XDG_DATA_HOME": os.path.join(tmp, "data"),
    }
    env.update(extra or {})
    return env
