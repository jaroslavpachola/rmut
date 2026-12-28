# rmut

A mutt replacement in Rust: mutt's index/pager workflow and default
keys, a terminal front end (`rmut`) and a window (`rmut-egui`) over one
session library. Five crates, published together on crates.io:
`rmut-core` (mail as data) <- `rmut-session` (an open mailbox, no
screen) <- `rmut-front` (keys, keymap, pager logic; draws nothing) <-
`rmut` and `rmut-egui`.

## Where things are

- `docs/CODE-GUIDE.md` - how the code is built and where it falls
  short: the crates, ownership, types, errors, text, concurrency, the
  two front ends, testing, the code smells. Read it before a change of
  any size. It was first drafted as a Claude Doc against 2.23.0; this
  copy is the one kept up to date. Its line numbers predate the 2.24.0
  file splits: search for the quoted code.
- `docs/PLAN.md` - the roadmap. Rounds are `## Rnnn: title (done,
  x.y.z)` with `[x]`/`[ ]` items; "Still open inside rounds marked
  done" keeps what a done heading hides. Bugs and paper cuts from daily use outrank every
  round; "Beyond mutt" is frozen, picked up only on explicit request.
- `CHANGELOG.md` - the release notes, `## x.y.z (released
  YYYY-MM-DD)` entries newest first, written for users; the window
  builds them in as its help's "What's new" (the plan is not built in).
- **Current plan: "Code health" (R108 to R116)**, from what the code
  guide found. R108 done (2.23.1); R109, R110, R111 done (2.24.0);
  R112 done (2.24.1); R113 (one table per fact) done (2.26.0); R114
  (threads that stop, hot paths) done (2.26.1); R115 (errors as
  values) done (2.25.0); R116 (the last waits on the network) done
  (2.27.0). The round set is finished. Its "Decisions, made going
  in" hold for every change in it: behaviour stays put (a refactor
  that changes a test's expectation is wrong), no new dependencies,
  mechanical before semantic.
- **R117 (what the second review found broken) done (2.28.1), R118
  (code health, second pass) done (2.29.0)**, from a review of the
  whole code after 2.27.2. **The window, modernized (R120 to R123)**
  done (2.30.0 to 2.33.0), and **R124 (what it left out)** done
  (2.34.0), checked on a GNOME/Wayland desktop: their decisions are
  in the plan, and the classic look and layout stay one setting away.
  **The window, on par with Thunderbird** (proposed 2026-12-06,
  T0 to T9, each picked up only as asked): T0 as R126 and T2 as R127
  done (2.36.0). R128 to R131 (paste, clicks under a prompt, an address
  history learned from sent mail, aliases when wanted) done (2.37.0);
  the help (R137 to R140) done (2.41.0 to 2.44.0); R141 (2.44.1) and
  R142 (the arrows over suggested addresses, 2.45.0) from daily use;
  R143 (what the plan held open) done (2.45.1); R144 (the quick
  fixes, ~X and the filter's Attachments and In body, an Edit menu)
  done (2.46.0); R145 (the quick filter's In body over IMAP) done
  (2.46.1); R146 (the quit question under the filter bar) done
  (2.46.2); R147 (a selection in the lines you type) done (2.47.0);
  R148 (Edit's Undo and Search say what they do) done (2.47.1);
  R149 (the help for a newcomer) done (2.48.0); R150 (hygiene from
  a review: no password in debug output, the release notes moved
  to CHANGELOG.md) done (2.48.1); R151 (the end-to-end suite in
  modules) done (2.48.2); R152 (the IMAP extensions a purge needs:
  UIDPLUS, MOVE) done (2.49.0); R153 (a big folder does not stop
  the window) done (2.49.1); R154 (a big folder's first open on a
  spinning disk) done (2.49.2); R155 (what a review of R150 to R154
  found) done (2.49.3); R156 to R159 (the window's copies reach the
  desktop, encrypted messages attached to others) done (2.49.4 to
  2.52.0); R160 (what a review of an outside agent playbook found:
  the unwrap lint, the code guide checked again, an audit of the
  window's rendered tests) done (2.52.1); R161 (the menus copy what
  the mouse selected, as lines) done (2.52.2); R162 (a Sent folder
  names who the mail went to, mutt's `make_from`) done (2.52.3).
  **Saved rules** (proposed 2026-12-28, F0 to F5 in the plan, each
  picked up only as asked): F0 to F3 as R163 to R166 done (2.53.0):
  marks on a given message and a move that waits for the sync,
  `rules.toml` and `run-rules` with a review grouped by rule,
  `create-rule` (one form for both front ends, a dialog in the
  window) and `rules`, the list they are changed in; R167 (a rule
  that tags) done (2.54.0). F4 (rules on
  arrival) and F5 (rules without the interface) are open. No round
  is queued:
  bugs and paper cuts from daily use come first, then whatever the
  plan's "Still open" list holds.
- `docs/rmut.1`, `docs/rmut-egui.1` - the man pages; a new option or
  setting is documented there.
- `tests/e2e/run.py` - the end-to-end suite: the real terminal binary in
  a pty, fake IMAP and SMTP servers in process. The harness lives in
  `tests/e2e/harness/`, the scenarios in `tests/e2e/scenarios/`, a
  module per part of rmut; a `scenario_*` function there is found and
  run, with no list to add it to.

## Commands

```sh
just run [ARGS]            # the terminal front end from the checkout
just gui [ARGS]            # the window
just test                  # cargo test --workspace
just lint                  # clippy -D warnings, rustfmt --check, rustdoc -D warnings
just e2e                   # builds, then the whole e2e suite
just e2e -j 1 urls signals # one at a time, only scenarios with these words in the name
just check                 # test, lint, e2e: what CI runs on every push
just publish               # the five crates to crates.io, core first
```

`run.py -j N` runs the scenarios N at once, each in a process of its
own (the CPU count by default). Under that load a check made after a
fixed wait fails now and then: wait for the screen with
`r.expect("...")` (it forces a repaint when text is missing) or for
a condition with `wait_for(...)`, rather than a fixed sleep. CI pins its toolchain (the check job's
clippy, and an MSRV job on the workspace's rust-version); moving
the pin is a commit of its own. `just publish` refuses anything but
a clean checkout of the version's tag.

## How a change is made

- **A test that fails first.** A bug fix starts with a test that fails
  on the old code: a unit test where the logic lives (core, session,
  rmut-front), a kittest for the window, an e2e scenario when the bug
  shows on the terminal's screen. Run it against the unfixed code once.
- **`just check` passes after every commit.**
- **Test data is generic**: `jane@example.com`, `sam@example.com` and
  the like, never a real address, name or message. The repo is public;
  grep the diff before committing.
- **Session tests that deliver mail and then poll** call `touch_dirs`
  first (new-mail detection compares directory mtimes, and a file
  written in the fixture's clock tick is invisible to it).
- **mutt is the reference**, and "as mutt does" is checked in mutt's
  source (quote the function), not remembered.
- **The plan follows the code**: the item's `[ ]` becomes `[x]` with a
  line on what was done and what was found on the way, in the commit
  that does it or a `- PLAN.md: ...` commit right after; a finished
  round's heading reads `(done, unreleased)` until a release names it.
  Something found and not fixed goes into the plan as an item.
- **The help names it.** A new function, pager action, window palette
  entry or `set` option is named on a page of the window's help
  (`crates/rmut-front/guide/*.md`, or the man pages it is built from);
  `nothing_ships_unnamed` and `every_window_entry_is_in_the_help`
  fail until it is.
- **No version bump per commit.** A release is one commit,
  `released X.Y.Z: <what users get>`, that bumps `version` and the
  three path dependencies' versions in the root `Cargo.toml` (plus
  `Cargo.lock`), the `.TH` lines of both man pages, the rounds'
  `(done, unreleased)` to `(done, X.Y.Z)`, and adds the
  `## X.Y.Z (released YYYY-MM-DD)` notes at the top of `CHANGELOG.md`,
  written for users. Patch for fixes only, minor for new behaviour.
  Then tag `vX.Y.Z`, push master and the tag (the release workflow builds the
  tarball), and `just publish` from a clean checkout of the tag:
  2.0.1 once went out from a checkout 14 commits behind.
- **Commit messages**: one long line, `- <what changed>`, lowercase, in
  plain words: what was wrong, why, what changed, what the tests hold,
  and the plan round at the end, e.g. `(R112)`. Prefixes: `- bugfix:`
  for a bug, `- testing:` for the test suites (`- testing: bugfix:`
  for a flaky test), `- nitpick:` for trivial cleanups, `- PLAN.md:`
  or `- plan:` for plan-only changes, `- docs:` for docs. No
  Co-Authored-By or other attribution trailer: the message ends with
  the message.

## Code

- Edition 2024, `rust-version` 1.95; lint policy lives in
  `[workspace.lints]` in the root `Cargo.toml`, and every `unsafe`
  block carries a `// SAFETY:` comment.
- Dependencies stay light (regex-lite, rustls with ring, no async
  runtime): background work is `std::thread` plus `mpsc`, polled from
  the UI loop.
- `rmut-core` and `rmut-session` own no screen: the session reports
  through `Outcome`, `FrontOp` and the notice sink, and never writes to
  the terminal. What both front ends do to the session lives once in
  `rmut-front`; each front end keeps only drawing and I/O.
- Errors: `anyhow` with `.context(..)` that keeps the cause in the
  chain; never decide anything from an error's words (downcast to
  `io::Error` and match its kind). Error text is lowercase, no final
  period.
- Input from outside (servers, messages, files) is hostile: no fixed
  byte slices of network strings, bounded allocations, checked
  arithmetic on sizes.
- A panic outside tests is an `.expect("..")` that names the invariant
  it relies on, never a bare `.unwrap()` (clippy's `unwrap_used`;
  tests may unwrap, see `clippy.toml`). Input from outside never
  reaches one.
- A function in a front end that dispatches an enum from another crate
  (`FrontOp`, `PagerAction`) carries
  `#[deny(clippy::wildcard_enum_match_arm)]`, as `run_front_op` and
  `run_pager_action` do in both: a new variant then fails the build
  until that front end says what it does with it.
- `match b { true => .., false => .. }` is house style; leave it.
