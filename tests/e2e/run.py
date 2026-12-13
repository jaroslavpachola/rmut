#!/usr/bin/env python3
"""End-to-end tests: drive the rmut binary in a pty and assert on
screens and on-disk maildir state.

Screen matching note: ratatui redraws only changed cells, so captured
output loses spaces between unchanged regions. All assertions therefore
match against whitespace-squashed, ANSI-stripped text.

run.py [-j N] [NAME...]: the scenarios run N at once, each in a
process of its own (the CPU count by default; they mostly wait on a
screen: 34 s for the suite at -j 8, against 4 min); -j 1
runs them one after another in this process.

The suite is laid out (R151) as:
  harness/     paths.py (the binary, the repository), terminal.py (the
               Rmut pty driver, squash, wait_for), fixtures.py (maildirs,
               MSGS, base_env), fakes.py (FakeImap, FakeSmtp), runner.py
  scenarios/   a module per part of rmut; each takes `from harness
               import *`, and every scenario_* function in them is
               found and run: there is no list to add one to.
"""

import sys

from harness.runner import main

if __name__ == "__main__":
    sys.exit(main())
