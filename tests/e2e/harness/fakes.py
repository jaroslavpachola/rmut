"""The fake IMAP and SMTP servers, in process."""

from .paths import *  # noqa: F401,F403


class FakeImap(threading.Thread):
    """Stateful IMAP server: enough of RFC 3501 (+ IDLE) for rmut's
    client. Connections are served concurrently; rmut keeps a second
    one open for IDLE."""

    def __init__(self):
        super().__init__(daemon=True)
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(4)
        self.port = self.sock.getsockname()[1]
        self.msgs = {}  # uid -> [set(flags), bytes]
        self.commands = []
        self.appended = []
        self.announce = False
        self.idle_push = False  # make the idling connection see EXISTS
        self.auth_payloads = []  # SASL responses from AUTHENTICATE
        self.body_delay = 0  # seconds a full-body fetch dawdles
        self.select_delay = 0  # seconds a SELECT dawdles
        self.list_delay = 0  # seconds a LIST dawdles
        self.create_delay = 0  # seconds a CREATE dawdles
        self.copy_delay = 0  # seconds a UID COPY dawdles
        self.append_delay = 0  # seconds an APPEND dawdles
        self.store_delay = 0  # seconds a UID STORE dawdles
        self.noop_delay = 0  # seconds a NOOP (the new-mail check) dawdles
        self.extra_folders = []  # more LIST names, as the server spells them
        self.subscribed = ["INBOX", "Sent"]  # what LSUB answers
        self.capabilities = "IMAP4rev1 IDLE"  # what CAPABILITY answers
        self.moved = []  # (uid, folder) of every UID MOVE
        self.lock = threading.Lock()

    def add(self, uid, flags, content):
        with self.lock:
            self.msgs[uid] = [set(flags), content.encode()]

    def run(self):
        while True:
            try:
                conn, _ = self.sock.accept()
            except OSError:
                return
            threading.Thread(target=self.serve_one, args=(conn,), daemon=True).start()

    def serve_one(self, conn):
        try:
            self.serve(conn)
        except (ConnectionError, OSError):
            pass
        finally:
            conn.close()

    def serve(self, conn):
        rfile = conn.makefile("rb")
        conn.sendall(b"* OK fake ready\r\n")
        while True:
            raw = rfile.readline()
            if not raw:
                return
            line = raw.decode().rstrip("\r\n")
            m = re.search(r"\{(\d+)\}$", line)
            if m:  # client literal (APPEND)
                conn.sendall(b"+ go\r\n")
                lit = rfile.read(int(m.group(1)))
                rfile.readline()  # trailing CRLF
                self.appended.append(lit.decode())
            self.commands.append(line)
            tag, _, cmd = line.partition(" ")
            up = cmd.upper()
            if up.startswith("IDLE"):
                # Wait for DONE, pushing an EXISTS when the test set
                # idle_push meanwhile. select() instead of a socket
                # timeout: a timed-out makefile object breaks on 3.9.
                conn.sendall(b"+ idling\r\n")
                while True:
                    with self.lock:
                        if self.idle_push:
                            self.idle_push = False
                            conn.sendall(f"* {len(self.msgs)} EXISTS\r\n".encode())
                    ready, _, _ = select.select([conn], [], [], 0.1)
                    if not ready:
                        continue
                    raw2 = rfile.readline()
                    if not raw2 or raw2.decode().strip().upper() == "DONE":
                        break
                conn.sendall(f"{tag} OK done\r\n".encode())
                continue
            if up.startswith("AUTHENTICATE"):
                # SASL with one client response (XOAUTH2/OAUTHBEARER).
                conn.sendall(b"+ \r\n")
                payload = rfile.readline().decode().strip()
                self.auth_payloads.append(payload)
                conn.sendall(f"{tag} OK done\r\n".encode())
                continue
            with self.lock:
                if up.startswith("LOGIN"):
                    pass
                elif up.startswith("CAPABILITY"):
                    conn.sendall(f"* CAPABILITY {self.capabilities}\r\n".encode())
                elif up.startswith("STATUS"):
                    m = re.match(r'STATUS "([^"]+)"', cmd, re.I)
                    name = m.group(1) if m else "?"
                    unseen = (
                        sum(1 for f, _ in self.msgs.values() if "\\Seen" not in f)
                        if name == "INBOX"
                        else 0
                    )
                    conn.sendall(f'* STATUS "{name}" (UNSEEN {unseen})\r\n'.encode())
                elif up.startswith("CREATE"):
                    time.sleep(self.create_delay)
                elif up.startswith("UID MOVE"):
                    # RFC 6851: out of this folder, into the other.
                    m = re.match(r'UID MOVE ([\d,]+) "([^"]+)"', cmd, re.I)
                    for uid in (int(u) for u in m.group(1).split(",")):
                        if self.msgs.pop(uid, None) is not None:
                            self.moved.append((uid, m.group(2)))
                elif up.startswith("UID EXPUNGE"):
                    # RFC 4315: only the named messages that are \Deleted.
                    m = re.match(r"UID EXPUNGE ([\d,]+)", cmd, re.I)
                    for uid in (int(u) for u in m.group(1).split(",")):
                        if uid in self.msgs and "\\Deleted" in self.msgs[uid][0]:
                            del self.msgs[uid]
                elif up.startswith("UID COPY"):
                    time.sleep(self.copy_delay)
                elif up.startswith("APPEND"):
                    time.sleep(self.append_delay)
                elif up.startswith("SELECT"):
                    if self.select_delay:
                        time.sleep(self.select_delay)
                    conn.sendall(
                        f"* {len(self.msgs)} EXISTS\r\n"
                        f"* OK [UIDVALIDITY 7] ok\r\n".encode()
                    )
                elif up.startswith("LSUB"):
                    for name in self.subscribed:
                        conn.sendall(f'* LSUB () "/" "{name}"\r\n'.encode())
                elif up.startswith("LIST"):
                    if self.list_delay:
                        time.sleep(self.list_delay)
                    conn.sendall(b'* LIST () "/" "INBOX"\r\n* LIST () "/" "Sent"\r\n')
                    for name in self.extra_folders:
                        conn.sendall(f'* LIST () "/" "{name}"\r\n'.encode())
                elif up.startswith("UID FETCH"):
                    m = re.match(r"UID FETCH ([\d,:*]+) \((.*)\)", cmd, re.I)
                    spec = m.group(1)
                    if spec == "1:*":
                        uids = sorted(self.msgs)
                    elif spec.endswith(":*"):
                        start = int(spec[:-2])
                        uids = [u for u in sorted(self.msgs) if u >= start]
                        if not uids and self.msgs:
                            # the IMAP quirk: N:* returns at least the
                            # last message
                            uids = [max(self.msgs)]
                    else:
                        uids = [int(u) for u in spec.split(",")]
                    for seq, uid in enumerate(uids, 1):
                        if uid not in self.msgs:
                            continue
                        flags, content = self.msgs[uid]
                        fl = " ".join(sorted(flags))
                        attrs = f"UID {uid} FLAGS ({fl})"
                        body = None
                        if "RFC822.SIZE" in m.group(2).upper():
                            attrs += f" RFC822.SIZE {len(content)}"
                        if "BODY.PEEK[HEADER]" in m.group(2).upper():
                            body = content.split(b"\r\n\r\n", 1)[0] + b"\r\n\r\n"
                            attrs += " BODY[HEADER]"
                        elif "BODY.PEEK[]" in m.group(2).upper():
                            if self.body_delay:
                                time.sleep(self.body_delay)
                            body = content
                            attrs += " BODY[]"
                        if body is None:
                            conn.sendall(f"* {seq} FETCH ({attrs})\r\n".encode())
                        else:
                            conn.sendall(
                                f"* {seq} FETCH ({attrs} {{{len(body)}}}\r\n".encode()
                                + body
                                + b")\r\n"
                            )
                elif up.startswith("UID SEARCH BODY"):
                    # A quoted ASCII term, matched as IMAP does: a
                    # case-insensitive substring of the body.
                    m = re.match(r'UID SEARCH BODY "((?:[^"\\]|\\.)*)"', cmd, re.I)
                    term = re.sub(r"\\(.)", r"\1", m.group(1)).lower().encode()
                    hits = [str(uid) for uid, (_, content) in sorted(self.msgs.items())
                            if term in content.split(b"\r\n\r\n", 1)[-1].lower()]
                    conn.sendall(f"* SEARCH {' '.join(hits)}\r\n".replace(" \r", "\r").encode())
                elif up.startswith("UID STORE"):
                    time.sleep(self.store_delay)
                    m = re.match(r"UID STORE ([\d,]+) (\+?)FLAGS\.SILENT \((.*)\)", cmd, re.I)
                    flags = set(m.group(3).split())
                    for uid in (int(u) for u in m.group(1).split(",")):
                        if uid in self.msgs:
                            if m.group(2) == "+":
                                self.msgs[uid][0] |= flags
                            else:
                                self.msgs[uid][0] = set(flags)
                elif up.startswith("EXPUNGE"):
                    for uid in [u for u, v in self.msgs.items() if "\\Deleted" in v[0]]:
                        del self.msgs[uid]
                elif up.startswith("NOOP"):
                    time.sleep(self.noop_delay)
                    if self.announce:
                        self.announce = False
                        conn.sendall(f"* {len(self.msgs)} EXISTS\r\n".encode())
                elif up.startswith("LOGOUT"):
                    conn.sendall(f"* BYE\r\n{tag} OK bye\r\n".encode())
                    return
            conn.sendall(f"{tag} OK done\r\n".encode())


class FakeSmtp(threading.Thread):
    """One-shot SMTP submission server; records the DATA payload."""

    def __init__(self):
        super().__init__(daemon=True)
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(1)
        self.port = self.sock.getsockname()[1]
        self.message = None
        self.commands = []
        self.data_delay = 0  # seconds the server dawdles over a message

    def run(self):
        conn, _ = self.sock.accept()
        rfile = conn.makefile("rb")
        conn.sendall(b"220 fake smtp\r\n")
        while True:
            raw = rfile.readline()
            if not raw:
                return
            line = raw.decode().rstrip("\r\n")
            self.commands.append(line)
            up = line.upper()
            if up.startswith("EHLO"):
                conn.sendall(b"250-fake\r\n250 AUTH PLAIN XOAUTH2\r\n")
            elif up.startswith("AUTH XOAUTH2"):
                conn.sendall(b"334 \r\n")
                self.commands.append(rfile.readline().decode().rstrip("\r\n"))
                conn.sendall(b"235 ok\r\n")
            elif up.startswith("AUTH"):
                conn.sendall(b"235 ok\r\n")
            elif up.startswith("MAIL") or up.startswith("RCPT"):
                conn.sendall(b"250 ok\r\n")
            elif up.startswith("DATA"):
                conn.sendall(b"354 go\r\n")
                payload = []
                while True:
                    data_line = rfile.readline().decode()
                    if data_line.rstrip("\r\n") == ".":
                        break
                    payload.append(data_line)
                self.message = "".join(payload)
                time.sleep(self.data_delay)
                conn.sendall(b"250 accepted\r\n")
            elif up.startswith("QUIT"):
                conn.sendall(b"221 bye\r\n")
                return


IMAP_MSG = (
    "From: {sender}\r\nTo: alex@example.com\r\nSubject: {subject}\r\n"
    "Date: {date}\r\nMessage-ID: <{mid}@remote>\r\n\r\n{body}\r\n"
)
