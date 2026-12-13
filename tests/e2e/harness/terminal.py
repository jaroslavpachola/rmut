"""The binary in a pty: the Rmut driver and the screen matching it
asserts with."""

from .paths import *  # noqa: F401,F403


ANSI = re.compile(
    r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-9;?]*[A-Za-z]|\x1b[()][A-Z0-9]|\x1b[78=>]"
)


def squash(raw: str) -> str:
    return re.sub(r"\s+", "", ANSI.sub("", raw))


class Rmut:
    # Every instance a scenario starts: the runner closes and reaps
    # them after it, however it ended, so a failed scenario leaves no
    # rmut running into the next.
    live = []

    def __init__(self, maildir, env=None, rows=30, cols=160, args=()):
        Rmut.live.append(self)
        self.buf = ""
        self.rows, self.cols = rows, cols
        # maildir=None: no positional, so rmut has to find one itself.
        cmd = [RMUT, *args] + ([maildir] if maildir else [])
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.environ["TERM"] = "xterm-256color"
            os.environ.update(env or {})
            os.execvp(cmd[0], cmd)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def keys(self, data: bytes):
        os.write(self.fd, data)

    def _drain(self, wait=0.1):
        r, _, _ = select.select([self.fd], [], [], wait)
        if r:
            try:
                self.buf += os.read(self.fd, 65536).decode("utf-8", "replace")
            except OSError:
                pass

    def expect(self, *needles, timeout=5.0, absent=()):
        # ratatui writes only the cells that changed, so text that
        # replaces text sharing its characters reaches the pty with
        # holes in it. When a needle does not turn up quickly, force a
        # full repaint and keep looking: what is on screen then lands
        # in the buffer whole.
        deadline = time.time() + timeout
        # No redraw up front: it would overtake the keys just sent and
        # repaint the screen as it was before they were read. Once
        # they have had a moment to land, redraw every so often while
        # the needle is missing, an ioctl each.
        next_redraw = time.time() + 0.2
        while time.time() < deadline:
            self._drain()
            text = squash(self.buf)
            if all(squash(n) in text for n in needles):
                for a in absent:
                    at = text.find(squash(a))
                    assert at < 0, (
                        f"unexpected {a!r} on screen, in "
                        f"{text[max(0, at - 200):at + 200]!r}"
                    )
                return
            if time.time() >= next_redraw:
                self._force_redraw()
                next_redraw = time.time() + 0.3
        raise AssertionError(
            f"timed out waiting for {needles!r}; tail: {squash(self.buf)[-400:]!r}"
        )

    def _force_redraw(self):
        """Toggle the window width so ratatui repaints every cell."""
        self.cols = 159 if self.cols == 160 else 160
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ,
                    struct.pack("HHHH", self.rows, self.cols, 0, 0))

    def repaint(self):
        """Settle, then force a full redraw before reading the screen.

        ratatui writes only the cells that changed, so a status line
        sharing characters with the one it replaced arrives in the pty
        stream with holes in it, and expect() cannot see it. A window
        resize makes the whole screen paint again. The status itself
        survives: only a key press clears it, and a resize is not one.
        """
        # Let the keys just sent land first: a resize that overtakes
        # them repaints the screen as it was before they were read.
        self.settle()
        self._force_redraw()
        self.settle()

    def settle(self, wait=0.5):
        end = time.time() + wait
        while time.time() < end:
            self._drain()

    def close(self):
        """Drop the pty (rmut takes the hangup and leaves the way q
        does), then reap it: waited for a moment, killed after that."""
        try:
            os.close(self.fd)
        except OSError:
            pass
        deadline = time.time() + 3
        while True:
            try:
                pid, _ = os.waitpid(self.pid, os.WNOHANG)
            except ChildProcessError:
                return  # reaped already (a scenario waited on it)
            if pid:
                return
            if time.time() >= deadline:
                try:
                    os.kill(self.pid, signal.SIGKILL)
                    os.waitpid(self.pid, 0)
                except (ProcessLookupError, ChildProcessError):
                    pass
                return
            time.sleep(0.02)


def wait_for(cond, timeout=5.0, desc="condition"):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if cond():
            return
        time.sleep(0.1)
    raise AssertionError(f"timed out waiting for {desc}")
