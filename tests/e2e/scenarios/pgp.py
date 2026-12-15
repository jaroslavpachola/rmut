"""PGP through the gpg stub: decrypt, verify, sign, encrypt."""

from harness import *  # noqa: F401,F403


def scenario_pgp(tmp):
    """Decrypt on view and sign on send, against a stub gpg."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751900000.7.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: sealed orders\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <sealed@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/encrypted; boundary="b";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
        )
    gpg = os.path.join(tmp, "gpg.sh")
    recip_log = os.path.join(tmp, "gpg-recipients.txt")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            '  echo "[GNUPG:] GOODSIG AAA Jane <jane@example.com>" >&3\n'
            # The plaintext is a MIME tree of its own: text plus an
            # attachment, which the pager announces like any other.
            "  printf 'Content-Type: multipart/mixed; boundary=\"m\"\\r\\n\\r\\n"
            "--m\\r\\nContent-Type: text/plain\\r\\n\\r\\nthe secret plan\\r\\n"
            "--m\\r\\nContent-Type: application/pdf\\r\\n"
            "Content-Disposition: attachment; filename=\"plan.pdf\"\\r\\n\\r\\n"
            "PDFBYTES\\r\\n--m--\\r\\n' ;;\n"
            "*--detach-sign*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] SIG_CREATED D 1 8 00 12 FPR" >&3\n'
            "  printf -- '-----BEGIN PGP SIGNATURE-----\\nAAAA\\n"
            "-----END PGP SIGNATURE-----\\n' ;;\n"
            "*--encrypt*)\n"
            "  cat >/dev/null\n"
            f'  echo "$*" >> {recip_log}\n'
            "  printf -- '-----BEGIN PGP MESSAGE-----\\nBBBB\\n"
            "-----END PGP MESSAGE-----\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n'
                '[[crypt_hooks]]\naddress = "boss@example.com"\n'
                'key = "0xDEADBEEF"\n')
    editor = script(tmp, "editor.sh", '#!/bin/sh\nprintf "signed body line\\n" >> "$1"\n')
    sent_file = os.path.join(tmp, "sent.eml")
    sendmail = script(tmp, "sendmail.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    env = base_env(tmp, {
        "RMUT_CONFIG": config,
        "EDITOR": editor,
        "RMUT_SENDMAIL": sendmail,
    })
    r = Rmut(md, env)
    r.expect("Msgs:2", "sealed orders")
    r.keys(b"\r")  # newest = the encrypted message
    r.expect("the secret plan", "decrypted", "good signature from Jane",
             "[-- Attachment #2: plan.pdf --]")
    r.keys(b"i")
    # Compose, pick sign from the security menu, send.
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\rsigned subject\r")  # editor appends the body
    r.expect("y:Send")  # the compose menu
    r.keys(b"ps")  # p opens the security menu -> sign; the signed
    # output is asserted on the sent file below (cell-diff redraws
    # make the menu's Security value unreliable to screen-scrape)
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="sendmail invoked")
    r.expect("message sent")
    sent = open(sent_file).read()
    assert "Content-Type: multipart/signed" in sent
    assert "micalg=pgp-sha256" in sent
    assert "BEGIN PGP SIGNATURE" in sent
    assert "signed body line" in sent

    # crypt-hook: the boss is encrypted to their key id, not to their
    # address; everyone else (me, on the Fcc copy) stays an address.
    os.truncate(sent_file, 0)
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"boss@example.com\rsealed\r")
    r.expect("y:Send")
    r.keys(b"pe")  # security menu -> encrypt
    r.keys(b"y")
    # The first --encrypt is the probe for the copy kept (2.16.2).
    wait_for(lambda: os.path.exists(recip_log)
             and "0xDEADBEEF" in open(recip_log).read(),
             desc="gpg asked to encrypt")
    args = open(recip_log).read()
    assert "--recipient 0xDEADBEEF" in args, args
    assert "--recipient boss@example.com" not in args, args
    r.keys(b"q")  # both messages were already seen, so it quits directly
    r.close()


def scenario_pgp_unreadable_copy(tmp):
    """2.16.2: your own address resolving to a key whose secret is
    gone (an old key a keyserver still serves) is asked about before
    sending, and a message encrypted to such a key says which."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751900000.7.host:2,S"), "w") as f:
        f.write(
            "From: Me <me@example.com>\r\nTo: me@example.com\r\n"
            "Subject: sealed to the old key\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <old@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/encrypted; boundary="b";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
        )
    # me@example.com resolves to OLDKEY, whose secret is not here.
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--list-secret-keys*)\n"
            '  echo "sec:u:255:22:NEWKEY:1:::u:::scESC:::+:::23::0:" ;;\n'
            "*--list-only*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] ENC_TO OLDKEY 1 0" >&3\n'
            "  echo '      \"Me <me@example.com>\"' >&2 ;;\n"
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] ENC_TO OLDKEY 1 0" >&3\n'
            '  echo "gpg: encrypted with rsa2048 key, ID OLDKEY, created 2001-01-01" >&2\n'
            "  echo '      \"Me <me@example.com>\"' >&2\n"
            '  echo "[GNUPG:] NO_SECKEY OLDKEY" >&3\n'
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_FAILED" >&3\n'
            '  echo "gpg: decryption failed: No secret key" >&2\n'
            "  exit 2 ;;\n"
            "*--encrypt*)\n"
            "  cat >/dev/null\n"
            "  printf -- '-----BEGIN PGP MESSAGE-----\\nBBBB\\n"
            "-----END PGP MESSAGE-----\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write('[identity]\nname = "Me"\nemail = "me@example.com"\n'
                f'[pgp]\ncommand = "{gpg}"\n')
    editor = script(tmp, "editor.sh", '#!/bin/sh\nprintf "for my eyes\\n" >> "$1"\n')
    sent_file = os.path.join(tmp, "sent.eml")
    sendmail = script(tmp, "sendmail.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    env = base_env(tmp, {
        "RMUT_CONFIG": config,
        "EDITOR": editor,
        "RMUT_SENDMAIL": sendmail,
    })
    r = Rmut(md, env)
    r.expect("Msgs:2", "sealed to the old key")
    r.keys(b"\r")
    r.expect("decryption failed: no secret key for OLDKEY "
             "(Me <me@example.com>, created 2001-01-01)")
    r.keys(b"i")
    r.keys(b"m")
    r.expect("To:")
    r.keys(b"bob@example.org\rsealed\r")
    r.expect("y:Send")
    r.keys(b"pe")  # security menu -> encrypt
    r.keys(b"y")
    r.expect("Your copy goes to OLDKEY (Me <me@example.com>), with no secret key here")
    r.keys(b"n")
    r.expect("not sent; p changes the encryption", "y:Send")
    assert not os.path.exists(sent_file)
    r.keys(b"y")
    r.expect("you could not read it. Send?")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="sendmail invoked")
    r.expect("message sent")
    assert "multipart/encrypted" in open(sent_file).read()
    r.keys(b"q")
    r.close()


def scenario_pgp_nested(tmp):
    """2.16.5: PGP/MIME inside a multipart/mixed, the way a mailing
    list delivers it with its footer appended, is decrypted in place
    and shown with the footer after it."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751900000.7.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: crew@lists.example.com\r\n"
            "Subject: sealed via the list\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <listed@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/mixed; boundary="o"\r\n\r\n'
            "--o\r\n"
            'Content-Type: multipart/encrypted; boundary="b";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
            "--o\r\nContent-Type: text/plain\r\n\r\n"
            "crew mailing list footer\r\n--o--\r\n"
        )
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            "  printf 'Content-Type: multipart/mixed; boundary=\"m\"\\r\\n\\r\\n"
            "--m\\r\\nContent-Type: text/plain\\r\\n\\r\\nthe listed secret\\r\\n"
            "--m\\r\\nContent-Type: application/pdf\\r\\n"
            "Content-Disposition: attachment; filename=\"plan.pdf\"\\r\\n\\r\\n"
            "PDFBYTES\\r\\n--m--\\r\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config}))
    r.expect("Msgs:2", "sealed via the list")
    r.keys(b"\r")
    r.expect("PGP: decrypted", "the listed secret", "plan.pdf",
             "crew mailing list footer")
    r.keys(b"q")
    r.close()


def scenario_pgp_attached_message(tmp):
    """2.50.0: an encrypted message forwarded as an attachment (a
    message/rfc822 part) is decrypted where it stands, as mutt's
    message_handler does; Enter on it in the attachment menu shows it
    as a message, not its source, and the menu lists its own parts
    under it."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751900000.7.host:2,S"), "w") as f:
        f.write(
            "From: Sam Roe <sam@example.com>\r\nTo: jane@example.com\r\n"
            "Subject: fwd: sealed\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <fwd@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/mixed; boundary="o"\r\n\r\n'
            "--o\r\nContent-Type: text/plain\r\n\r\nsee attached\r\n"
            "--o\r\nContent-Type: message/rfc822\r\n\r\n"
            "From: Sam Roe <sam@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: the sealed original\r\n"
            'Content-Type: multipart/encrypted; boundary="b";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
            "--o--\r\n"
        )
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            "  printf 'Content-Type: text/plain\\r\\n\\r\\nthe forwarded secret\\r\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config}))
    r.expect("Msgs:2", "fwd: sealed")
    r.keys(b"\r")
    r.expect("PGP: attached message: decrypted", "see attached",
             "Subject: the sealed original", "the forwarded secret")
    r.keys(b"v")
    # The attached message by its subject, what it holds under it.
    r.expect("Parts:3", "message/rfc822", "the sealed original",
             "`-> (inline)")
    r.keys(b"j\r")
    r.expect("Subject: the sealed original", "the forwarded secret",
             absent=("BEGIN PGP", "no matching mailcap entry"))
    r.keys(b"q")
    r.keys(b"j\r")
    r.expect("Content-Type: text/plain", "the forwarded secret")
    r.keys(b"q")
    r.keys(b"d")
    r.expect("a part inside an attached message cannot be deleted")
    r.keys(b"q")
    r.keys(b"q")
    r.close()


def scenario_pgp_opened_everywhere(tmp):
    """2.16.7: the attachment menu and a reply's quote read encrypted
    mail decrypted, as the pager shows it, not the ciphertext."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751900000.7.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: sealed orders\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <sealed@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/encrypted; boundary="b";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
        )
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            "  printf 'Content-Type: multipart/mixed; boundary=\"m\"\\r\\n\\r\\n"
            "--m\\r\\nContent-Type: text/plain\\r\\n\\r\\nthe secret plan\\r\\n"
            "--m\\r\\nContent-Type: application/pdf\\r\\n"
            "Content-Disposition: attachment; filename=\"plan.pdf\"\\r\\n\\r\\n"
            "PDFBYTES\\r\\n--m--\\r\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n')
    editor = script(tmp, "editor.sh", f'#!/bin/sh\ncp "$1" {tmp}/draft-copy-$$.txt\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config, "EDITOR": editor}))
    r.expect("Msgs:2", "sealed orders")
    r.keys(b"\r")
    r.expect("the secret plan", "plan.pdf")
    r.keys(b"v")
    r.expect("Parts:2", "plan.pdf", absent=("pgp-encrypted",))
    saved = os.path.join(tmp, "plan.pdf")
    r.keys(b"j")
    r.keys(b"s")
    r.expect("Save to file:")
    r.keys(b"\x15" + saved.encode() + b"\r")  # ^U clears the name offered
    wait_for(lambda: os.path.exists(saved), desc="part saved")
    assert open(saved, "rb").read() == b"PDFBYTES", open(saved, "rb").read()
    r.keys(b"q")  # menu -> pager
    r.keys(b"i")  # pager -> index
    r.keys(b"r\r\ry")  # reply: To, Subject, include the original
    # The editor leaves the draft as it was, so rmut drops it.
    r.expect("aborted unmodified message")

    def reply_draft():
        for p in os.listdir(tmp):
            if p.startswith("draft-copy-"):
                return open(os.path.join(tmp, p)).read()
        return None

    wait_for(lambda: reply_draft() is not None, desc="reply draft captured")
    body = reply_draft()
    assert "> the secret plan" in body, body
    assert "BEGIN PGP MESSAGE" not in body, body
    r.keys(b"q")
    r.close()


def scenario_pgp_shapes(tmp):
    """2.16.7: Exchange's rewrite of PGP/MIME as multipart/mixed is
    decrypted, and inline armor after a greeting is found and read in
    the charset its part declares."""
    md = make_maildir(tmp, "md")
    with open(os.path.join(md, "cur", "1751900000.1.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: through exchange\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <exch@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/mixed; boundary="b"\r\n\r\n'
            "--b\r\nContent-Type: text/plain\r\n\r\n\r\n"
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nMIME\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
        )
    with open(os.path.join(md, "cur", "1751900001.2.host:2,S"), "w") as f:
        f.write(
            "From: Petr Novak <petr@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: inline latin2\r\nDate: Tue, 7 Jul 2026 13:00:00 +0200\r\n"
            "Message-ID: <inl@example.com>\r\nMIME-Version: 1.0\r\n"
            "Content-Type: text/plain; charset=iso-8859-2\r\n\r\n"
            "Ahoj,\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nINLINE\r\n-----END PGP MESSAGE-----\r\n"
        )
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        # "šťastný žák" in iso-8859-2 for the inline one.
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--decrypt*)\n"
            '  in=$(cat)\n'
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            '  case "$in" in\n'
            "  *INLINE*) printf '\\271\\273astn\\375 \\276\\341k\\n' ;;\n"
            "  *) printf 'Content-Type: text/plain\\r\\n\\r\\nexchange secret\\r\\n' ;;\n"
            "  esac ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config}))
    r.expect("Msgs:2", "through exchange", "inline latin2")
    r.keys(b"\r")  # newest: the inline one
    r.expect("PGP: decrypted", "Ahoj,", "[-- BEGIN PGP MESSAGE --]",
             "šťastný žák", "[-- END PGP MESSAGE --]")
    r.keys(b"i")
    r.keys(b"k\r")
    r.expect("PGP: decrypted", "exchange secret")
    r.keys(b"q")
    r.close()


def scenario_pgp_protected_subject(tmp):
    """2.16.8: an encrypted subject ("..." outside) shows for real once
    the message is opened, in the pager and the index, and ~b finds
    the words of a message opened decrypted, after its flags change."""
    md = make_maildir(tmp, "md")
    write_msgs(md, ["jane"])
    with open(os.path.join(md, "cur", "1751900000.7.host:2,"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: ...\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <hidden@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/encrypted; boundary="b";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--b\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--b--\r\n"
        )
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] BEGIN_DECRYPTION" >&3\n'
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            "  printf 'Content-Type: text/plain; protected-headers=\"v1\"\\r\\n"
            "Subject: the real plan\\r\\n\\r\\nmeet at the quarry\\r\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n')
    r = Rmut(md, base_env(tmp, {"RMUT_CONFIG": config}))
    r.expect("Msgs:2", "Lunch on Friday?", absent=("the real plan",))
    r.keys(b"l~b quarry\r")  # not opened yet: the ciphertext has no quarry
    r.expect("limit:~b quarry", "No messages match the limit")
    r.keys(b"l\x15\r")
    r.expect("Msgs:2")
    r.keys(b"\r")  # newest: the encrypted one
    r.expect("Subject: the real plan", "meet at the quarry")
    r.keys(b"i")
    r.expect("the real plan")
    r.keys(b"$")  # the read mark goes to disk: the file is renamed
    read = os.path.join(md, "cur", "1751900000.7.host:2,S")
    wait_for(lambda: os.path.exists(read), desc="seen rename on disk")
    r.keys(b"l~b quarry\r")
    r.expect("limit:~b quarry", "Msgs:1/2", "the real plan")
    r.keys(b"l\x15~B quarry\r")
    r.expect("limit:~B quarry", "Msgs:1/2")
    r.keys(b"q")
    r.close()


def scenario_pgp_keys_and_copies(tmp):
    """R99: Ctrl+K imports the key a message carries, Esc k mails a
    public key as an attachment, and decrypt-copy keeps a decrypted
    copy of encrypted mail."""
    md = make_maildir(tmp, "md")
    with open(os.path.join(md, "cur", "1751900000.1.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: my key\r\nDate: Tue, 7 Jul 2026 12:00:00 +0200\r\n"
            "Message-ID: <key@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/mixed; boundary="b"\r\n\r\n'
            "--b\r\nContent-Type: text/plain\r\n\r\nhere it is\r\n"
            "--b\r\nContent-Type: application/pgp-keys; name=jane.asc\r\n\r\n"
            "-----BEGIN PGP PUBLIC KEY BLOCK-----\r\nKEYDATA\r\n"
            "-----END PGP PUBLIC KEY BLOCK-----\r\n--b--\r\n"
        )
    with open(os.path.join(md, "cur", "1751900001.2.host:2,S"), "w") as f:
        f.write(
            "From: Jane Doe <jane@example.com>\r\nTo: alex@example.com\r\n"
            "Subject: sealed orders\r\nDate: Tue, 7 Jul 2026 13:00:00 +0200\r\n"
            "Message-ID: <sealed@example.com>\r\nMIME-Version: 1.0\r\n"
            'Content-Type: multipart/encrypted; boundary="e";\r\n'
            '\tprotocol="application/pgp-encrypted"\r\n\r\n'
            "--e\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n"
            "--e\r\nContent-Type: application/octet-stream\r\n\r\n"
            "-----BEGIN PGP MESSAGE-----\r\nZZZ\r\n-----END PGP MESSAGE-----\r\n"
            "--e--\r\n"
        )
    imported = os.path.join(tmp, "imported.txt")
    gpg = os.path.join(tmp, "gpg.sh")
    with open(gpg, "w") as f:
        f.write(
            '#!/bin/sh\n' + GPG_STATUS + 'case "$*" in\n'
            "*--import*)\n"
            f"  cat > {imported}\n"
            '  echo "[GNUPG:] IMPORT_RES 1 0 1 0 0 0 0 0 0 0 0 0 0 0 0" >&3 ;;\n'
            "*--export*)\n"
            "  printf -- '-----BEGIN PGP PUBLIC KEY BLOCK-----\\nMYKEY\\n"
            "-----END PGP PUBLIC KEY BLOCK-----\\n' ;;\n"
            "*--list-keys*)\n"
            '  echo "pub:u:255:22:AAAA1111BBBB2222:1:::u:::scESC::::::23::0:"\n'
            '  echo "fpr:::::::::0000AAAA1111BBBB2222:"\n'
            '  echo "uid:u::::1::H::Alex <alex@example.com>::::::::::0:" ;;\n'
            "*--decrypt*)\n"
            "  cat >/dev/null\n"
            '  echo "[GNUPG:] DECRYPTION_OKAY" >&3\n'
            "  printf 'Content-Type: text/plain\\r\\n\\r\\nthe secret plan\\r\\n' ;;\n"
            "esac\nexit 0\n"
        )
    os.chmod(gpg, 0o755)
    config = os.path.join(tmp, "config.toml")
    with open(config, "w") as f:
        f.write(f'[pgp]\ncommand = "{gpg}"\n[keys.index]\n"decrypt-copy" = "Y"\n')
    editor = script(tmp, "editor.sh", '#!/bin/sh\nprintf "my key, attached\\n" >> "$1"\n')
    sent_file = os.path.join(tmp, "sent.eml")
    sendmail = script(tmp, "sendmail.sh", f"#!/bin/sh\ncat >> {sent_file}\nexit 0\n")
    r = Rmut(md, base_env(tmp, {
        "RMUT_CONFIG": config,
        "EDITOR": editor,
        "RMUT_SENDMAIL": sendmail,
    }))
    r.expect("Msgs:2", "my key", "sealed orders")
    # The newest is selected: the encrypted one. Its decrypted copy:
    copies = os.path.join(tmp, "copies")
    r.keys(b"Y")
    r.expect("Decrypt-copy to mailbox:")
    r.keys(b"\x15" + copies.encode() + b"\r")

    def copied():
        cur = os.path.join(copies, "cur")
        if not os.path.isdir(cur) or not os.listdir(cur):
            return None
        return open(os.path.join(cur, os.listdir(cur)[0])).read()

    wait_for(lambda: copied() is not None, desc="decrypted copy delivered")
    text = copied()
    assert "the secret plan" in text and "multipart/encrypted" not in text, text
    assert "Subject: sealed orders" in text, text
    # Ctrl+K on the key message imports its key.
    r.keys(b"k")
    r.keys(b"\x0b")
    r.expect("1 key imported, 0 unchanged")
    assert "KEYDATA" in open(imported).read()
    # Esc k mails a key: the id asked for, then a draft with it on.
    r.keys(b"\x1bk")
    r.expect("Mail the PGP key of")
    r.keys(b"alex@example.com\r")
    r.expect("To:")
    r.keys(b"bob@example.org\r")
    r.expect("PGP key 0xAAAA1111BBBB2222")
    r.keys(b"\r")
    r.expect("y:Send", "0xAAAA1111BBBB2222.asc")
    r.keys(b"y")
    wait_for(lambda: os.path.exists(sent_file), desc="sendmail invoked")
    sent = open(sent_file).read()
    assert "Subject: PGP key 0xAAAA1111BBBB2222" in sent, sent
    msg = email.message_from_string(sent)
    key = [p for p in msg.walk() if p.get_content_type() == "application/pgp-keys"]
    assert key and key[0].get_filename() == "0xAAAA1111BBBB2222.asc", sent
    assert b"MYKEY" in key[0].get_payload(decode=True), sent
    r.keys(b"q")
    r.close()
