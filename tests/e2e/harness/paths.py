"""Where things are: the repository, this suite, the binary under
test and its version, and the gpg stub's status-fd line."""

import base64
import email
import json
import os
import pty
import re
import select
import signal
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import fcntl
import time

# tests/e2e, where run.py and the fixtures next to it live.
E2E = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.dirname(os.path.dirname(E2E))


# A gpg stub writes its status lines to fd 3, which this points at the
# file rmut names with --status-file: gpg keeps status apart from its
# diagnostics, which is what makes a spoofed status line on stderr
# harmless.
GPG_STATUS = (
    "prev=\nfor a; do case \"$prev\" in --status-file) exec 3>\"$a\";; esac; "
    "prev=$a; done\n"
)


# The binary cargo built, wherever CARGO_TARGET_DIR puts it.
RMUT = os.path.join(
    os.path.abspath(os.environ.get("CARGO_TARGET_DIR") or os.path.join(REPO, "target")),
    "debug", "rmut",
)


# What V prints, read from the workspace rather than pinned here, so a
# release bump does not fail a scenario about labels.
VERSION = re.search(
    r'^version = "(.*)"', open(os.path.join(REPO, "Cargo.toml")).read(), re.M
).group(1)
