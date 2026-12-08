# rmut roadmap

Goal: a daily-drivable mutt replacement: mutt's index/pager workflow,
message manipulation, and compose, with mutt default keybindings
throughout. That goal is met: R1–R15 shipped maildir, IMAP/SMTP with
IDLE and OAuth2, mbox, PGP, the muttrc importer, patterns, identities,
macros, and completion. From here, bugs and paper cuts found in daily
use outrank everything below; the remaining milestones are ranked
nice-to-haves, none committed until picked up.

**1.0 declared** (2026-07) after R1–R5. Remaining milestones below are
post-1.0.

## R1: read-only browser (done, 0.1)

- [x] Workspace: `rmut-core` (maildir scan, message parsing via
      mailparse) + `rmut` (the ratatui binary crate; `rmut-tui` until 2.0)
- [x] Maildir `new/` + `cur/` scan with filename flag parsing (S/R/F/T/D)
- [x] Index: mutt-style line (number, status char, date, from, subject),
      date sort, j/k/PgUp/PgDn/=/* navigation, bold new/unseen
- [x] Pager: decoded headers + first text/plain body, scroll, percent
      indicator, J/K to move between messages
- [x] Unit tests for flag parsing, MIME text extraction, RFC 2047

## R2: a real MUA index (done, 0.2)

- [x] Body line wrapping in the pager (word wrap at terminal width)
- [x] Mark for deletion `d`, undelete `u`, sync `$` (rename/remove in
      maildir; move new/ → cur/ with S flag after reading)
- [x] Flag toggle `F`, mark read/unread `N`
- [x] Sort orders `o` (date, from, subject, size; uppercase = reverse)
- [x] Limit `l` and search `/`+`n` with mutt-ish patterns
      (~f, ~s, ~b, ~N, ~F, ~D, ~U, bare word = subject|from)
- [x] Mailbox switching `c`, folder browser `y` (children + siblings)
- [x] `h` full-header view in pager; attachment list `v`, view text
      parts with Enter, save part `s`

## R3: threading and compose (done, 0.3)

- [x] Threaded index (References/In-Reply-To, JWZ-style in
      `core::thread`; subject grouping not done), sort by threads
      (`o t`), thread folding (Alt+v one thread, Alt+V all)
- [x] Compose `m`, reply `r`, group reply `g`, forward `f`: To/Subject
      prompts (prefilled from the original), $EDITOR on a draft, send
      via sendmail(1) `-t -oi` ($RMUT_SENDMAIL overrides; From/Date/
      Message-ID added when missing; In-Reply-To/References set)
- [x] Postponed messages (send prompt `p`; recalled from `m`, stored in
      a Drafts maildir or .rmut-postponed), Fcc copy to a Sent maildir
      when one exists nearby
- [x] Address aliases file (`alias nick addr` in $RMUT_ALIASES or
      ~/.config/rmut/aliases, expanded at the To prompt)

## R4: config and polish (done, 0.4)

- [x] Config file (TOML, $RMUT_CONFIG or ~/.config/rmut/config.toml):
      identity (From), mailboxes, sent/postponed maildirs, sendmail,
      editor, poll interval, index format string (`%C %Z %d %F %c %s`
      with mutt-ish width/precision), color overrides, key remaps
      ([keys.index]/[keys.pager], action = "key")
- [x] Themes: "default" (mutt's look) and "mono", plus [colors]
      overrides (status_fg/status_bg/deleted/flagged/header)
- [x] New-mail detection while running (mtime polling of new/ and cur/,
      poll_seconds, pending changes survive the rescan)
- [x] Help screen `?` generated from the live keymap (remaps show up);
      pty e2e suite in tests/e2e/run.py (`just e2e`, part of
      `just check`)

## R5: IMAP and SMTP (done, 0.5)

- [x] Account config in config.toml: `[[accounts]]` with imap
      host/port/tls, username, `password_command` (pass(1)-style, never
      a plaintext password), smtp host/port
- [x] IMAP connection over TLS (rustls); LIST folders into the folder
      browser `y`, SELECT + FETCH envelopes/flags to build the index
- [x] Body fetch on view, with a local header/body cache so the index
      stays fast and re-opening a message is free
- [x] Sync `$` maps index ops to IMAP: flags via STORE (Seen/Flagged/
      Answered/Deleted), delete via EXPUNGE
- [x] New-mail polling per account (reuse poll_seconds; IDLE later)
- [x] SMTP send as an alternative to sendmail(1): submission with
      STARTTLS or implicit TLS, AUTH PLAIN/LOGIN; Fcc via IMAP APPEND
      to the Sent folder

## R6: PGP/GPG (done, 1.1)

- [x] Decrypt on view: PGP/MIME (multipart/encrypted) and inline PGP
      via gpg(1), decrypted body shown in the pager
- [x] Verify signatures (multipart/signed + inline), good/bad/unknown
      status line in the pager
- [x] Compose: sign, encrypt, or both from the send prompt (mutt-style
      security menu), recipient key lookup by address, encrypt-to-self
- [x] Config: `[pgp]` section: gpg command, default signing key,
      sign_by_default / encrypt_by_default

## R7: muttrc importer (done, 1.2)

- [x] `rmut --import-muttrc [FILE]`: translate a muttrc into rmut TOML
      on stdout (review-and-save, never writes the config itself)
- [x] set: identity, folder/spoolfile/mailboxes (+/= expansion),
      record/postponed/sendmail/editor/mail_check, index_format,
      pgp_sign_as/crypt_autosign/crypt_autoencrypt
- [x] bind (index/pager function + \C/\e/<name> key translation),
      color (status/header/~D/~F slots), source includes, alias
      passthrough (rmut reads mutt alias files as-is)
- [x] everything untranslatable surfaces as `# not imported:` comments;
      imap_pass imports as the account's stored `password` (1.3),
      secrets are never echoed into comments

## 1.3–1.6: mutt-parity batches (done, no milestone)

Driven by real-world muttrc imports rather than planned up front:
stored `password` on accounts (1.3); IMAP STARTTLS and the first
"implement missing" batch (ssl_starttls/force_tls, smtp_pass,
smtp_authenticators (AUTH LOGIN fallback), print_command) in 1.4; the
second batch was sort/sort_aux, date_format, mime_forward,
pager_index_lines/context, ~T pattern + tagged color, imap_peek,
auto_view filters, extra binds (1.5); index_format `%?X?then&else?`
conditionals, `%L`, 3-char `%Z` (1.6); mutt-style quit/purge prompts.

## R8: compose attachments and message commands (done, 1.7)

The biggest daily-use gap: rmut could not attach a file to outgoing
mail.

- [x] Attach files: `Attach: <path> [description]` pseudo-headers in
      the draft, collected at send into multipart/mixed (base64,
      content-type guessed from the extension); works for compose,
      reply, and forward; attachment count shown at the send prompt
- [x] PGP over the assembled multipart, lifting the old "no PGP with
      an attached forward" restriction (RFC 3156 wraps any entity)
- [x] `C` copy to mailbox, like `s` save but without marking the
      original deleted
- [x] `|` pipe the raw message to a shell command
- [x] `b` bounce (Resent-\* block prepended, recipients on the
      sendmail argv / SMTP envelope) and `e` edit the message as a
      new draft (mutt's resend)

## R9: identities and hook basics (done, 1.8)

One global `[identity]` before; mutt users switch From per folder and
per recipient via folder-hook/send-hook.

- [x] Per-account identity on `[[accounts]]` (`identity = { name,
      email }`): From follows the open mailbox's account
- [x] mutt's `reverse_name`: replying uses whichever of our addresses
      the original was addressed to, display name kept
- [x] `[[identities]]` rules: `folder` and/or `recipient` globs,
      layered over `[identity]` in order (folder-hook + send-hook in
      one mechanism); the draft gets a visible, editable From line
- [x] Importer: `reverse_name` and folder-hook/send-hook lines that
      only set from/realname translate (regex → glob for the easy
      shapes); anything else stays `# not imported`

## R10: patterns v2 (done, 1.9)

- [x] Real pattern parser: `!` negation, `|` OR, `()` grouping
      (adjacent terms stay implicit AND); parse errors reach the
      status line instead of matching nothing
- [x] `~d` date ranges (`~d 01/06/2026-30/06/2026`, open ends, `<1w`,
      `>2d`, `=3d`; units y m w d H M)
- [x] `~t` to, `~c` cc, `~C` to-or-cc, `~e` sender (header read on
      demand), `~p` addressed-to-me
- [x] String arguments are case-insensitive regexes (regex-lite); an
      invalid regex degrades to the old substring match

## R11: new-mail awareness and IDLE (done, 1.10)

- [x] Track new mail across the configured local mailboxes (mutt's
      `mailboxes` notion): the poll watches their new/ and hints
      "new mail in ..." in the status line when one grows
- [x] Counts in the folder browser `y` (local: scan `new/`; IMAP:
      STATUS UNSEEN, the open folder from its cache); folders with
      new mail show bold
- [x] IMAP IDLE on the open folder (RFC 2177, dedicated connection,
      re-issued before the half-hour limit, stops on mailbox switch);
      NOOP polling stays as the fallback when the server lacks it

## R12: address completion (done, 1.11)

- [x] Tab at the To prompt (compose and bounce) completes the word
      under the cursor against alias nicks by prefix; repeated Tab
      cycles multiple matches, with a match counter shown behind the
      input
- [x] `query_command` (khard/abook/LDAP): run on Tab with the current
      word (`%s` or appended, shell-quoted), mutt's tab-separated
      output parsed (first line skipped, `addr<TAB>name` rows);
      imported 1:1 from a muttrc

**1.11 tagged and released** (2026-07) after R12; the whole gap-review
roadmap (R8–R12) is shipped. The milestones below are the former
unscoped candidates, ranked; none is committed until picked up.

**1.13 tagged and released** (2026-07) after R14 (macros + OAuth2).

**1.14 tagged and released** (2026-07) after R15 (mbox).

**1.16 tagged and released** (2026-07) after R17 (index polish +
sidebar). R18–R22 below are the second round of nice-to-haves, ranked;
daily-use findings still outrank them all.

## R13: macros (done, 1.12)

The last thing the importer routinely skipped: `macro` lines.

- [x] Config: `[macros.index]` / `[macros.pager]`, `key = "sequence"`,
      a key that replays a sequence of keys (mutt semantics:
      macros feed the input queue, so they can drive prompts); a
      macro shadows a binding on the same key; `?` lists them
- [x] Replay engine: queued key events run ahead of real input, a
      macro fired mid-replay expands in place; a queue cap breaks
      self-referencing macros
- [x] Key-sequence syntax: literal characters plus the existing key
      names in angle brackets (`<enter>`, `<esc>`, `<ctrl+x>`...)
- [x] Importer: `macro index/pager KEY "sequence"` translates when
      the sequence is plain keys/prompt input (`\n`/`\t`/`\e`/`\Cx`
      escapes converted); mutt function names inside stay
      `# not imported`

## R14: OAuth2 (done, 1.13)

For Gmail/O365 accounts, where app passwords are dying out.

- [x] SASL XOAUTH2 and OAUTHBEARER (RFC 7628) for IMAP AUTHENTICATE
      and SMTP AUTH; no SASL-IR, so any server works; a failure
      challenge is answered with an empty line to surface the NO
- [x] Account config: `auth = "xoauth2"/"oauthbearer"` +
      `token_command` (like password_command, prints an access token;
      refresh is the external tool's business: oauth2ms,
      mutt_oauth2.py). Tokens expire, so it runs per connection,
      never cached
- [x] Importer: `imap_authenticators`/`smtp_authenticators` naming
      oauthbearer/xoauth2 become `auth` + a token_command placeholder;
      a stored imap_pass is then dropped (redacted note) instead of
      emitted alongside

## R15: mbox (done, 1.14)

- [x] Open `/var/mail/$USER` and friends: From_-line splitting with
      mboxrd `>From` unquoting, mirrored into a cache maildir (like
      IMAP) so the index/pager work unchanged; messages keyed by
      content hash, so cache flags survive re-mirrors; new deliveries
      picked up by the poll
- [x] Write support: `$` sync rewrites the file in place under an
      exclusive flock: purged messages dropped, Status:/X-Status:
      rewritten (RO/AF), quoting preserved; refuses when the spool
      changed since the mirror (refresh with G, sync again)

## R16: %l and %L index polish (done, 1.15)

Small, closed the two documented index_format gaps.

- [x] `%l`: body line count, counted on envelope parse and cached;
      header-only IMAP cache files show the `%?l?…&…?` else branch
      until the body is fetched (and update on first view)
- [x] `%L`: list-name detection via List-Id, "To <name>" (the header
      display name, else the id's first label) instead of the author
      for mailing-list traffic; falls back to %F
- [x] Importer: imported index_format strings no longer carry the
      "%l is never set" caveat

## R17: sidebar (done, 1.16)

- [x] Optional left pane listing `mail.mailboxes` with new/unseen
      counts (the open mailbox always included, marked `>`); `B`
      toggles at runtime, `[sidebar]` config (visible, width); bold
      when a mailbox holds new mail
- [x] Ctrl+N/Ctrl+P move the highlight, Ctrl+O opens it without
      leaving the index (all remappable); the toggle state survives
      mailbox switches
- [x] R11's counting reused (local new/ scan, IMAP STATUS for the
      open account's folders), refreshed by the regular poll

## R18: notmuch search (done, 1.28)

Shell out to notmuch(1), mutt-kz style, with no linking and no new deps.

- [x] `X` prompts for a query and runs
      `notmuch search --output=files --limit=1000`; the hits open as
      a virtual read-only mailbox (symlinks into a cache maildir,
      like the mbox mirror); `[mail] notmuch = false` disables the
      key, otherwise notmuch just has to be installed
- [x] Message operations that make sense there work: view, reply,
      copy, pipe; flag changes and deletes refuse (the R26 read-only
      machinery, the real copies live elsewhere), and leaving the
      view restores a writable mailbox
- [x] Setup documented in the man page: notmuch new in a hook or
      cron, rmut for reading; the maildir scan follows symlinks now

## R19: daily-driver hardening (done, 1.17)

Robustness debts that only show up in long sessions and big mailboxes.

- [x] IMAP reconnect: a dead socket no longer poisons the session:
      every operation reconnects + re-SELECTs transparently once and
      retries (all wrapped ops are idempotent); a changed UIDVALIDITY
      refuses with "reopen the mailbox". The IDLE watcher now truly
      respawns dropped sessions (60 s pause; only "no IDLE support"
      gives up)
- [x] Incremental refresh: NOOP responses are classified; arrivals
      alone fetch `UID FETCH <last>:*` (the N:* returns-last quirk
      filtered); flag changes/expunges still reconcile fully
- [x] Header cache: parsed envelopes persist under
      $XDG_CACHE_HOME/rmut/headers keyed by base name + length, so
      reopening a big maildir parses only new files; flag renames
      keep the key, a partial IMAP file gaining its body re-parses
- [x] mbox safety: the spool is copied to `<cache>/.backup` before
      the in-place rewrite, removed on success

## R20: compose and message-flow niceties (done, 1.18)

- [x] Review attachments at the send prompt: `v` lists the draft's
      `Attach:` files (name, size, type, description; the forwarded
      original too) before committing to y
- [x] `a` at the send prompt appends an `Attach:` line without
      re-opening the editor (missing files rejected, spaces quoted)
- [x] Create-alias: `a` on the index/pager appends
      `alias <nick> <From>` to the alias file, nick prompted with the
      address's local part prefilled
- [x] Trash (mutt's $trash): `[mail] trash = "..."` makes the purge
      move messages there first (maildir delivery locally, UID COPY
      on IMAP) and aborts if that fails; purging inside the trash
      deletes for real; imported from `set trash`
- [x] Postponed picker: with several postponed drafts, recalling
      offers a date+subject list (newest first) instead of silently
      taking the newest

## R21: color patterns and status format (done, 1.19)

Patterns v2 made mutt's coloring model implementable.

- [x] `[[color_index]]` rules: `pattern` + `fg`/`bg`, evaluated with
      the R10 engine per index line; first match wins over the slot
      colors, broken patterns/colors warn and drop
- [x] Importer: `color index FG BG PATTERN` lines translate for any
      pattern the engine parses (~D/~F/~T keep their slots, "default"
      colors are dropped)
- [x] `[ui] status_format`: mutt-style bottom line: %f %m %M %n %u
      %d %F %t %s %V %r %v with conditionals, sharing the index
      format's renderer (`render_with`); the default reproduces the
      classic layout exactly; imported from `set status_format`
- [x] `%M` collapsed-thread count in index_format; the "(n hidden)"
      subject suffix steps aside when the format places %M itself

## R22: distribution (done, 1.20)

Make it installable without a checkout.

- [x] CI: GitHub Actions running `just check` (fmt, clippy -D,
      tests, e2e) on push/PR
- [x] Publish rmut-core, rmut-session and rmut to crates.io
      (`cargo install rmut`): `just publish` after `cargo login`, in
      dependency order (core, session, tui). 2.0.0 went up on
      2026-08-27. 2.0.1 went up from a checkout that was 14 commits
      behind, so it is missing the 2.0 cut; 2.0.2 supersedes it and
      the stale version can be yanked
- [x] A man page (rmut.1, hand-rolled) covering keys, config,
      patterns, formats, and the muttrc importer; `--help` stays the
      short form
- [x] Release automation: tag `vX.Y.Z` → GitHub release with a
      prebuilt x86_64-linux binary + man page tarball

**Mutt-parity round** (2026-07, after 1.20): defaults and flows
aligned with mutt: edit_headers (off), mutt's index_format and
date, $resolve advance, first-new positioning, forward_format,
$mark_old aging, pager + markers and $pager_stop, the ask-yes
compose questions (Reply-To / include / no-subject), e edits the raw
message (Alt+e resends), and the compose menu (with Enter viewing
the selected entry). R23–R26 below are the UX gaps left from that
audit, ranked; daily-use findings still outrank them all.

## R23: prompt line editor (done, 1.22)

Mutt's prompts are a real line editor; rmut's only appended.

- [x] Cursor movement and mid-line editing at every prompt:
      left/right, Home/End (and ctrl+a/ctrl+e), insert and delete at
      the cursor (Del/ctrl+d), ctrl+u to start, ctrl+k to end,
      ctrl+w word delete, the cursor marker drawn where it is
- [x] History per prompt kind (patterns, addresses, mailboxes,
      files, commands, subjects): Up/Down recalls newest first,
      stepping back restores the line being typed; 100 entries,
      in-memory for the session

## R24: pager body search (done, 1.23)

- [x] `/` inside the pager searches the displayed text
      (case-insensitive, regex like patterns), scrolls the hit to the
      top line (even past the usual bottom, like mutt); `n` repeats,
      `N` reverses, both wrap with a status note; remappable pager
      actions (search/search-next/search-prev), the importer maps
      mutt's search/search-next/search-opposite
- [x] The index `/` stays message-level; the `?` help and the man
      page note the difference; the pattern shares the index search's
      prompt history

## R25: triage keys (done, 1.24)

- [x] Tab / Alt+Tab in the index: jump to the next / previous
      new-or-unread message, wrapping with a status note (mutt's
      next-new-then-unread); remappable (next-new / previous-new),
      the importer maps mutt's next-new-then-unread family
- [x] Pattern-wide operations: `D` delete-pattern, `U`
      undelete-pattern, `T` tag-pattern, ctrl+t untag-pattern:
      prompt for a pattern, apply to every match within the active
      limit (folded-away thread members included), report the count

## R26: browser, attachments, and odds (done, 1.25)

- [x] Folder browser: `c` browses any directory, Enter descends into
      plain ones (`..` up) and opens maildirs, `C` creates a maildir
      (relative to the browsed directory)
- [x] Attachment menu: `|` pipes the decoded part to a command, `p`
      prints it via the print command (confirmed)
- [x] Read-only mode (`rmut -R`): nothing written, not even read
      marks; mutating keys refuse with a note, `%r` shows `%`
- [x] Query menu: `Q` prompts, lists query_command results, Enter
      composes to the pick (To prefilled, normal chain after)
- [x] status_format `%>X` right-alignment and `%P` position
      (all/top/bot/NN%), so mutt's exact default status line
      renders; a status message shortens a full-width line instead
      of falling off the edge

**Third round** (2026-07, after 1.25): the parity audit's ranked list
is empty, so R27–R30 below collect what daily use and a fresh look at
mutt still surface: the pager's missing colors, header weeding,
compose paper cuts, and big-mailbox speed. Ranked; R18 (notmuch)
slotted in after R28 and shipped with 1.28; daily-use findings still
outrank everything.

## R27: pager colors and motion (done, 1.26)

The last big *visual* gap: rmut's pager was monochrome where mutt
tints quotes, hits, and URLs.

- [x] Quoted-line coloring: mutt's $quote_regexp default
      (`^([ \t]*[|>:}#])+`) classifies quoted lines, nesting depth
      cycles the `[colors]` quoted/quoted1… palette (default cyan);
      `[pager] quote_regexp` overrides, importer takes
      `color quotedN` and `set quote_regexp`
- [x] `[[color_body]]` rules: regex + fg/bg applied to matching body
      spans in the pager (URLs, diff lines); imported from
      `color body FG BG REGEX`
- [x] Search-hit highlighting: the R24 pager search paints every
      match (search_fg/search_bg, reverse video by default,
      imported from `color search`)
- [x] Motion: ctrl+d/ctrl+u half-page, `T` hides quoted lines,
      `S` skips past the quoted block below (all remappable, the
      importer maps half-down/half-up/toggle-quoted/skip-quoted)

## R28: header weeding and pager polish (done, 1.27)

- [x] ignore/unignore lists drive the brief header view (prefix
      matching, `*` = all; the default keeps Date/From/To/Cc/
      Subject), `hdr_order` sorts it; `[pager]` ignore/unignore/
      hdr_order in TOML, all three imported from muttrc
- [x] `[pager] format`: mutt's $pager_format renders the pager's
      bottom line (%C %m %n %s %Z %P %f; the default keeps the
      classic "---Message n/m"), sharing the status renderer and its
      %>/%P machinery; imported from `set pager_format`
- [x] `$wrap`: wrap at N columns instead of the full width (negative
      N = right margin), rows/search/scroll math all honor it;
      imported
- [x] `~` tilde padding below end-of-message (`[pager] tilde`,
      mutt's $tilde; off by default like mutt); imported

## R29: compose round 2 (done, 1.29)

- [x] `$fast_reply` (replies skip the To/Subject prompts, forwards
      the Subject; the ask-yes questions still run) and `$autoedit`
      (with edit_headers: no prompts or questions at all, straight
      into the editor, compose menu after), both imported
- [x] Compose menu: `d` edits an attachment's description, ctrl+t
      its content-type (mutt's edit-type); both live on the Attach:
      line as `Attach: path [type/subtype] [description]` and reach
      the sent MIME part
- [x] `mime_forward = "ask"` (`[mail] forward = "ask"`): the forward
      flow asks "Forward as attachment?" (yes = attach whole, no =
      inline quote); mutt's ask-yes/ask-no import; $forward_decode
      is inherent (inline quotes are always decoded)
- [x] `f` edits Fcc in the compose menu (a maildir path; empty =
      keep no copy); `$copy = no` (imported as `[mail] copy =
      false`) skips the sent copy by default, an explicit Fcc wins

## R30: big mailboxes (done, 1.30)

- [x] IMAP server-side search: plain-substring `~b` terms in
      limit/search/pattern-ops run as UID SEARCH on the open folder
      instead of fetching every body; regex/non-ASCII terms and any
      server failure fall back to local matching
- [x] Progressive open: a folder with more than 500 unmirrored
      messages fetches the newest 500 synchronously and backfills
      the tail on a background connection; the poll rescan
      integrates the files as they land (the count climbs), and the
      server check pauses meanwhile so nothing double-fetches
- [x] `new_mail_command`: shell hook on arrivals in the open or
      watched mailboxes (`%f` mailbox, `%n` count), fire-and-forget;
      imported from neomutt's option
- [x] Header-cache hygiene: entry pruning and compaction were
      already inherent in the rewrite; what lingered were cache
      files of vanished maildirs, which a weekly sweep (marker-limited)
      drops, keyed by the mailbox path now stored in each file

## Proposed rounds (2026-07, from the mutt-parity gap analysis)

Ranked by how soon a mutt veteran trips over the gap; none committed
until picked up, and daily-use paper cuts still outrank all of them.

## R31: patterns v3 (done, 1.32)

- [x] `~h` any header (the decoded header block, read from disk like
      `~e`), `~i` Message-ID, and `~x` References. The plan said `~x`
      already existed; it did not, so it shipped here
- [x] `~r` received date, sharing the `~d` spec vocabulary (ranges and
      `<`/`>`/`=` offsets) but reading the file's delivery time, with
      the Date header standing in when the file cannot be stat'ed
- [x] `~m` index ranges (`~m 10-20`, `~m 5-`, `~m -20`, `~m 7`) over
      the numbering on screen, with mutt's `.` (selected) and `$`
      (last) usable at either end
- [x] `~z` size ranges (`~z >100K`, `~z <2M`, `~z 1K-2M`, `~z 500`),
      K/M/G suffixes in mutt's powers of 1024
- [x] `~=` duplicate messages: the Message-ID occurs more than once
      in the mailbox
- [x] Everywhere patterns go: limit, search, pattern-ops, and
      color_index rules. `~m`/`~=` need the list around a message, so
      matching takes a `Position` (number, selected, last, duplicate);
      matching one message without a list leaves both false.
      Identities match on folder/recipient globs, not patterns, so
      there was nothing to extend there

## R32: enter-command (done, 1.31)

- [x] `:` in the index and the pager opens a command prompt (the R23
      line editor, with its own history bucket) taking one config
      line for the session; the config file is never rewritten
- [x] `set`/`unset`/`toggle` over the runtime-changeable options in
      mutt's spelling, including `set nofoo`, `set invfoo`, several
      assignments per line, and `set foo?` reporting the value
- [x] `bind` and `macro` against the live key tables, taking mutt key
      spellings (`\Cd`, `<esc>`) and mutt function names
      (`delete-message`) as well as rmut's own action names;
      `index`, `pager`, `generic`, and comma-joined menu lists
- [x] `color` into the same slots the importer uses (named slots, the
      quoted palette, `color index PATTERN`, `color body REGEX`),
      `ignore`/`unignore`, and `alias` appending to the alias file
- [x] `push` feeds the input queue, `exec` runs one function straight
      away in the menu on screen; every failure reports in the error
      style and stops the line
- [x] Changed config recompiles in place: theme, key tables, color
      rules, quote regexp, header rules, and a resort when the sort
      order moved. `command::parse` + `command::apply` are the halves
      a folder-hook with arbitrary commands would reuse

## R33: batch and CLI round (done, 1.33)

- [x] `rmut -s subj [-c cc] [-b bcc] [-a file]... [-i file] -- addr`
      sends with no terminal work at all: identity from `[identity]`
      plus any recipient-matching `[[identities]]` rule, transport
      from `mail.sendmail` or the first SMTP account, body from stdin
      (or `-i`), Fcc into a local `mail.sent`, and an exit code a
      script can read. `-s`/`-c`/`-b`/`-a`/`-i` or a bare `--` is
      what puts rmut in send mode
- [x] `mailto:` argument (RFC 6068: to, cc, bcc, subject, body,
      percent-decoding, `+` for space) opens a prefilled draft with
      the mailbox still open behind it, so it postpones as usual; a
      crafted subject cannot inject headers
- [x] `-p` postponed picker, `-y` mailbox list, `-z`/`-Z` exit 1
      instead of starting when the mailbox is empty / has no new mail
- [x] `-e command` runs an enter-command line before the first draw,
      repeatable; in send mode the config half applies and the
      TUI-only commands are ignored. `-f MAILBOX` joins them, since a
      mutt hand reaches for it
- [x] Batch send keeps no IMAP Fcc: an APPEND needs the account
      opened, which is the interactive path's job. A local
      `mail.sent` maildir is used, and a remote one is skipped
      rather than silently dropped

## R34: mailing lists (done, 1.34)

- [x] `[mail] lists` and `[mail] subscribed`: address patterns (the
      pattern engine's case-insensitive regexes) naming known and
      subscribed lists, imported from mutt's `lists`, `subscribe`,
      `unlists` and `unsubscribe`
- [x] `~l`: addressed to a known list. Matching now takes a `Scope`
      (my addresses, the list patterns, the position) instead of a
      bare `me` slice, since `~p`, `~l`, `~m` and `~=` all need
      something the message alone cannot answer
- [x] `L` list-reply in index and pager: the List-Post address when
      the list published one, else the first To/Cc address matching a
      configured list. With no list to reply to it refuses rather
      than quietly mailing the author, which is the mistake
      list-reply exists to prevent
- [x] Group replies honor a sender's Mail-Followup-To: it is the
      recipient set they asked for, so it replaces To and no Cc is
      added
- [x] $followup_to: mail to a known list carries a Mail-Followup-To.
      Subscribed leaves my own address out (the list copy is the one
      I get), not subscribed keeps it in
- [x] Fixed on the way: list replies did not ask mutt's "Include
      message in reply?" question that Reply and GroupReply ask,
      though they quoted the original anyway

## R35: alternates and my_hdr (done, 1.35)

Goal: rmut knows which addresses are "me" and what extra headers to
send.

- [x] `alternates` (config regex list + importer): reply-to-all
      dedup, the `+`/`T` index marks, reverse_name lookups. One
      `pattern::Me` (identity addresses plus the alternates regexes)
      now answers every "is this me?" question, so `~p`, the marks,
      reverse_name, the group-reply dedup and Mail-Followup-To all
      agree; `unalternates` in the importer and at the `:` prompt
      takes patterns back off
- [x] `my_hdr`/`unmy_hdr`: default headers merged into every compose
      (edit_headers shows them). The merge happens where a draft is
      staged, so replies, forwards, mailto: drafts and batch sends
      all carry them; an entry naming a header rmut already wrote
      replaces it (`From:`, `Reply-To:`), while To/Cc/Bcc gain the
      address instead of losing the old one, like mutt. One entry per
      header name: a later `my_hdr` for the same header wins
- [x] Added on the way: `~P` (mail I sent), mutt's `$metoo` (keep my
      address in a group reply), and the rest of mutt's `$to_chars`
      in the third `%Z` slot: `F` for mail I sent and `L` for mail to
      a subscribed list
- [x] Fixed on the way: a group reply put every original recipient in
      the Cc, my own addresses and the person already in To included,
      so replying to all mailed me a copy and the sender two; `+` now
      means mutt's sole recipient (one To and no Cc) rather than any
      single To address

## R36: hooks round 2 (done, 1.36)

Goal: the per-context hooks daily mutt configs actually use.

All four are message patterns (or a folder glob) plus a payload, and
the three that carry a command line reuse R32's `command::parse` +
`command::apply`, so a hook can say anything `:` can say.

- [x] fcc-hook / fcc-save-hook (pattern → Fcc mailbox):
      `[[fcc_hooks]]`, matched against the draft as it stands after
      the editor, so the compose menu's Fcc line already shows where
      the copy is going; an Fcc picked by hand still wins. Batch
      sends honour it too. `compose::draft_envelope` is what lets a
      pattern match outgoing mail, with Bcc folded into the Cc
      addresses so a hook on `~c` sees a blind recipient
- [x] message-hook (pattern → display-time settings) and reply-hook:
      `[[message_hooks]]` are in force while their message is the
      selected one and are taken back off the moment the match set
      changes, so a display setting really is per-message;
      `[[reply_hooks]]` apply while a reply's draft is built, which
      covers `set from`, edit_headers and my_hdr
- [x] crypt-hook: per-recipient PGP key selection, `[[crypt_hooks]]`
      mapping a recipient address regex to the key id gpg encrypts to
- [x] folder-hook running arbitrary commands (on top of R32):
      `[[folder_hooks]]` run their line when a matching mailbox
      opens, at startup as well as on a switch. Like mutt, nothing is
      undone on the way out, so a catch-all entry is how a setting
      goes back; a from/realname folder-hook still imports to an
      `[[identities]]` rule, where it layers properly
- [x] Added on the way: `~A` (every message), which mutt's
      `$default_hook` expansion needs, and that expansion itself, so
      a bare `fcc-hook boss@example.com` imports to what mutt means
      by it: `(~f "boss@example.com" !~P) | (~P ~C "boss@example.com")`

## R37: format=flowed (done, 1.37)

Goal: f=f both ways. RFC 3676 lives in `core::flowed`: `unflow` for
what comes in, `space_stuff` for what goes out.

- [x] display: reflow flowed paragraphs to the wrap width, keeping
      quote depth. A flowed part goes back to one logical line per
      paragraph and the pager's own wrapper lays it out, so `$wrap`
      and the window width govern as they do everywhere else. Quote
      depth bounds a paragraph and survives as `>` marks, so quoted
      text still colours and folds; space-stuffing is undone, DelSp
      is honoured, and `-- ` stays a fixed line (RFC 3676 4.3).
      mutt's `$reflow_text` turns it off
- [x] compose: optionally send text/plain; format=flowed
      ($text_flowed), space-stuffing included. One `compose::
      text_entity` now builds the text part everywhere it appears
      (plain, multipart/mixed, and inside the PGP layers), so the
      declaration and the stuffing cannot disagree; a draft going out
      with no MIME wrapper at all gets its Content-Type from
      `compose::flow_plain`. The paragraphs are the editor's doing,
      like mutt: rmut adds no trailing spaces of its own

## R38: MIME polish (done, 1.38)

Goal: the remaining display-selection knobs. What the pager needs to
turn a message into text now travels as one `message::Display`
(filters, header rules, $reflow_text, $alternative_order) instead of
a lengthening argument list.

- [x] alternative_order / unalternative_order (importer too),
      slotting into pick_alternative. MIME types most wanted first,
      `text/*` wildcards included, consulted before the auto_view
      filters and before the built-in text ranking, which still has
      the last word when a message carries none of the listed types.
      Both work at the `:` prompt
- [x] unauto_view; read ~/.mailcap for filters when [filters] has no
      entry (copiousoutput entries only). `core::mailcap` reads
      RFC 1524: continuation lines, escaped semicolons, `type/*`
      wildcards, `test=` (run, must succeed) and `needsterminal`
      (passed over, it cannot render into the pager), from $MAILCAPS
      or mutt's default list. A `%s` command gets a temporary file
      holding the part, since only stdin filters can be piped.
      Resolution happens where the config is compiled, so a type
      whose mailcap entry is missing simply does not autoview.
      `auto_view` and `unauto_view` work at the `:` prompt, and the
      importer no longer guesses a command for text/html: an
      auto_view type imports as an empty `[filters]` entry, which is
      exactly mutt's "the command is in my mailcap"
- [x] decrypted PGP/MIME entities render through the full tree
      (attachments inside encrypted mail), not just their first text
      part. `pgp::View` hands back either `Body::Text` (inline PGP,
      plain text) or `Body::Entity` (PGP/MIME, a MIME tree), and
      `message::render_entity` renders the tree the way the pager
      renders any message, so an attachment inside encrypted mail is
      announced like any other

## R39: undo (done, 1.39)

Goal: a way back from the last change to the messages, the first
"Beyond mutt" item and the one it ranked highest on value-per-effort.
Asked for by name; the rest of that list stays frozen.

- [x] `z` in the index walks back the last step: delete, undelete,
      flag, read toggle, tag, a `D`/`U`/`T`/Ctrl+T pattern sweep, a
      save or a copy, and `d` from the pager. One action is one step
      however many messages it touched, so a pattern delete over the
      whole mailbox comes back in one keystroke
- [x] A step keeps a snapshot per message it touched (flags, is_new,
      tagged, dirty) keyed by path, plus the files it created and
      where the cursor was, also by path so a resort cannot move it.
      Undoing restores the snapshot, removes a save's delivered copy,
      and puts the cursor back. A copy that went to an IMAP folder
      says so rather than pretending: APPEND is not taken back
- [x] Writing the mailbox ends what can be undone: `sync` drops the
      stack, since the marks are on disk and the paths the stack keyed
      on have been renamed away. Bounded at 32 steps and 100k
      snapshots, oldest out first, so a sweep over a huge mailbox
      cannot pin memory
- [x] No redo: the stack goes one way, which is what a "that was
      wrong" key is for; e2e scenario_undo

## R40: undo send (done, 1.40)

Goal: the second "Beyond mutt" item, asked for by name. Mail waits a
few seconds before it goes anywhere, and the same `z` takes it back.

- [x] `[mail] undo_send` (seconds, 0 = off, settable at the `:`
      prompt): a sent message is finalized as usual and then parked
      in an outbox instead of handed to sendmail/SMTP. The main
      loop's one-second tick delivers what is due and counts the rest
      down on the status line
- [x] Cancelling is not just "not sending": the held entry keeps the
      whole `Compose`, so `z` puts the compose menu back with the
      draft as it was, ready to edit and send again. A resend
      re-finalizes, so the Message-ID and Date are the new ones
- [x] `z` reaches a held send before the mark history, in both index
      and pager: the send is the most recent thing done, which is
      what a single undo key should take back first
- [x] The timer running out sends it, and so does leaving rmut:
      quitting is not cancelling. Trouble during that last send has
      no status line left to appear on, so it is printed to stderr
      once the terminal is back. Batch sends never hold, having no
      terminal to press `z` at; e2e scenario_undo_send

## Proposed rounds (2026-08, from the ergonomics review against mutt)

Where the daily feel still differs from mutt, worst first. The first
round leads because those are the two places where a mutt hand's keys
do something other than what they mean, rather than nothing at all.

## R41: tagged and pager parity (done, 1.42)

Goal: `;` and the pager stop lying about what they did.

- [x] `;` reaches every function that can take a set: save, copy,
      pipe, print, bounce. The prefix is remembered across the prompt
      in `tag_op`, cleared at the top of every index action so an
      abandoned prompt cannot leak into the next one, and `op_targets`
      is what the operations iterate. Save and copy do one prompt, one
      undo step (all the marks and all the delivered files in it), and
      keep going when one message fails rather than stranding the
      copies already made; pipe and print concatenate into a single
      run of the command, which is mutt with $pipe_split unset; bounce
      sends each to the same addresses, and the y/n counts what it is
      about to do. Not resend or edit: those open a draft or an
      editor, of which rmut has one at a time
- [x] An action that cannot take the prefix says so ("resend takes
      one message, not the tagged set"), rather than quietly acting on
      the current message
- [x] The pager gains `u`, `F` and `t` (undelete, flag, tag), which
      mutt's pager has and rmut's lacked: it could delete and nothing
      else, though the pager is where triage happens. toggle-new is
      there as a function but unbound, since `N` is rmut's backwards
      pager search; `:bind pager KEY toggle-new` gives it a key
- [x] Both go on R39's undo stack, one step per keystroke, like their
      index twins; e2e scenario_tagged_and_pager

## R42: thread operations (done, 1.43, minus the postponed box)

Goal: act on the thread, not the message. `thread_root` and
`thread_depth` are already maintained and folding sits on Alt+v /
Alt+V (mutt's `Esc v`), so half the map is drawn.

- [x] Alt+d / Alt+u delete and undelete the whole thread, Alt+t tags
      it (mutt's `Esc d` / `Esc u` / `Esc t`: a terminal sends
      `Esc x` as Alt+x, so the keys match by construction). Tagging
      follows the cursor's own tag, like mutt, so a second Alt+t
      untags; deleting advances to the next undeleted message
      ($resolve), which is what makes clearing thread after thread
      one repeated key, while a rescue stays where it is
- [x] Ctrl+D / Ctrl+U for the subthread, the selected message and its
      descendants (mutt's delete-subthread / undelete-subthread).
      Thread sort lays the messages out depth-first, so the replies
      are the run after the message that stays deeper than it
- [x] Alt+n / Alt+p jump to the next / previous thread root, over the
      same `wrap_order` walk as every other motion
- [x] One undo step per thread operation, however many messages it
      touched, which is what makes "delete this thread" safe to try.
      All of them refuse without thread sort, as mutt does;
      e2e scenario_thread_ops, which also needed a reply-to-the-reply
      fixture so a subthread is not the whole thread
- [x] (R100, as next-tagged / previous-tagged) Postponed from R45, only if the macros do not carry it: promote
      next/previous-marked to real motions with a key of their own,
      rather than `/~D` and Alt+/ driven from `[macros.index]`. What
      a key would buy over the macro is not typing the pattern and
      not clobbering `last_search`; what it costs is deciding what
      "marked" means, and it should mean deleted only, not
      `Msg::pending()`, or the motion lands on messages nobody wants
      to revisit

## R43: the = and + folder shorthand (done, 1.44)

Goal: mutt's $folder-relative mailbox names, everywhere a mailbox is
named.

- [x] `[mail] folder`, imported from `set folder`: the importer read
      it already, but only to expand +/= at import time, and now
      carries it over so the running rmut knows it too. An account
      spec works as the folder ("imap:work"), so `=Archive` is that
      account's folder
- [x] `config::expand_folder` is the one expansion, reached two ways:
      `Config::expand_folders` rewrites every mailbox the config
      names (mailboxes, sent, postponed, trash, save, fcc-hook
      targets) once at load, after the `-e` commands and after any
      `:set`, and `run_line_prompt` expands what was typed at the
      mailbox prompts before anything reads it. Everything
      downstream keeps seeing plain paths and imap: specs, so
      `expand_tilde` and `parse_spec` did not have to learn anything
- [x] It also unbreaks imported macros: a macro's keys go through the
      same prompt, so `macro index S "<save-message>=archive<enter>"`
      now files where it means to instead of into a maildir named,
      literally, `=archive`
- [x] Known limit, matching where the work stops: Tab completion at a
      mailbox prompt still completes real paths, not `=` names;
      e2e scenario_folder_shorthand

## R44: paper cuts (done, 1.45)

Goal: small mutt keys rmut does not have. Any of these can ride along
with an earlier round instead of waiting for its own.

- [x] Space pages down in the index (it already does in the pager;
      in mutt it does in every menu)
- [x] Ctrl+L redraws, for when a filter or an editor scribbles on the
      terminal and nothing repaints it. It is an action in the index
      and pager keymaps, so it shows in `?` and can be rebound, plus
      a fallback in `handle_key` for the menus that have no keymap of
      their own (compose, attachments, browser, help)
- [x] `!` runs a shell command with the TUI stood down, the same
      terminal handoff the editor uses, and waits for Enter before
      painting over whatever it printed
- [x] `Alt+c` opens a mailbox read-only (mutt's `Esc c`; `-R` stays
      the session-wide version). Fixed on the way: `-R` was lost on
      any mailbox switch, since `open_mailbox_spec` replaces the App
      wholesale, so a read-only session quietly became writable. The
      session flag now rides across the switch and the per-mailbox
      one does not
- [x] Not a one-liner, kept here for company: Ctrl+Z suspends (mutt's
      $suspend, on by default), which needs SIGTSTP with the terminal
      saved and restored around it. The stop itself cannot be
      exercised by the e2e suite: `pty.fork` makes rmut a session
      leader, so its process group is orphaned and the kernel
      discards stop signals. The scenario covers the handoff around
      it, which is the part that can wreck a session;
      e2e scenario_paper_cuts

## R45: search direction (done, 1.41)

Goal: taken out of R44 early, because backwards was the missing half
of stepping through the messages marked for deletion.

- [x] `Alt+/` searches backwards (mutt's `Esc /`, search-reverse) and
      `n` then repeats backwards too: the direction is remembered
      with the pattern, so one key covers both ways
- [x] `search_next` now walks `wrap_order`, the same helper
      `jump_new` uses, instead of its own forward-only loop: one
      tested walk under every motion
- [x] No new motion key for "next marked message": `/~D` then `n`
      already is one, and `[macros.index]` turns it into `.` and `,`
      (`"." = "/~D<enter>"`, `"," = "<alt+/>~D<enter>"`). Documented
      in the README and the man page, next to the rest of the answer
      to "rescue one message out of a run of deletions": deleted
      messages stay in the index so `j`/`k` reach them, `U PATTERN`
      undeletes a set, `l ~D` limits to the marked ones
- [x] e2e scenario_search_direction, with three of four messages
      marked so forward and backward land on different ones and the
      test can actually tell the directions apart

## R46: the attachment reminder (done, 1.46)

Goal: the third "Beyond mutt" item, asked for by name. A draft that
talks about an attachment and carries none gets questioned before it
goes. neomutt has this one, so it takes neomutt's names and imports
from a muttrc.

- [x] `[mail] abort_noattach`: "no" (default) never looks, "ask"
      questions the send, "yes" refuses it. neomutt's quadoption
      ask-yes and ask-no both mean "ask" here, since rmut's y/n
      prompts have one shape. Answering no returns to the compose
      menu, where `a` attaches the file that was forgotten; the
      answer is remembered for that draft, so a second y sends
- [x] `[mail] attach_keyword` ($abort_noattach_regex), compiled with
      the other Derived regexes and warning like them when it does
      not compile. mutt's `\<` / `\>` word edges are translated to
      `\b` on import, so the common imported value works instead of
      warning at every start
- [x] Quoted lines (the same $quote_regexp the pager uses) and
      anything below a `-- ` signature do not count: a reply to
      someone else's "see attached" and a signature advertising an
      attachment opener are the two false alarms worth ruling out
- [x] The check sits at the top of `send_draft`, before anything is
      finalized, so it also covers a draft going out with $undo_send
      holding it. Batch sends never ask, having no terminal to answer
      at; e2e scenario_attach_reminder

## R47: getting started (done, 1.47)

Goal: two rough edges hit on a fresh machine, reported from real use.
rmut could not find a mailbox that mutt would have found, and
`--import-muttrc` printed a config to the terminal and wrote nothing,
which reads as "it did not work".

- [x] The startup search looks where mutt looks: configured
      mailboxes, `[mail] folder`, `$MAIL` (a maildir or, as it
      classically is, an mbox file), `~/Maildir`, `~/Mail`, `~/mail`,
      then the `/var/mail/$USER` and `/var/spool/mail/$USER` spools.
      A directory of maildirs answers with its inbox, since that is
      what a mutt-style `~/Mail` usually is
- [x] Finding nothing says what to do (give a path, set
      `[mail] mailboxes`, point `$MAIL`), lists the places it tried,
      and shows the mkdir that makes a maildir. `find_default_mailbox`
      takes the environment as an argument, so a unit test can point
      it at a directory of its own
- [x] `--import-muttrc -w` writes the config instead of printing it,
      creating `~/.config/rmut/` and refusing to overwrite what is
      there. Printing at a terminal now says so too, since the output
      scrolls past and nothing was saved
- [x] Running without a terminal says so instead of panicking inside
      ratatui's init
- [x] Fixed on the way: the e2e `repaint()` helper raced the keys it
      followed, so a resize could repaint the screen as it was before
      they were read. Two scenarios were failing at random; it settles
      first now. e2e scenario_getting_started

## R48: the message line (done, 1.48)

Goal: mutt's four regions, not three. rmut had the help bar, the
content and one bottom line doing two jobs, which is why a note
truncated the status bar to fit, R40's send countdown competed with
ordinary notes, and `Tag-` had to be appended to the mailbox line
instead of sitting under it. Reported from use, and right.

- [x] The layout gains a message line under the status bar, always
      there, empty when there is nothing to say. `draw_bottom_line`
      splits into `draw_status_bar` (the format line, unconditional)
      and `draw_message_line` (the prompt, or the note, or the error
      in its colour). The status bar now always says which mailbox
      you are in, whatever else is happening
- [x] A page is three rows shorter than the window, not two
- [x] Fixed on the way: the e2e suite scrapes the screen, and a
      message on a line of its own is a worse case for ratatui's
      cell-diff than one appended to a changing bar, so a dozen
      scenarios started reading text with holes in it. `expect` now
      forces a redraw (an ioctl toggling the width) when a needle has
      not turned up after 0.2s, and again every 0.3s while it waits,
      which fixes the whole class instead of scattering `repaint()`
      calls. No redraw before that: one sent immediately would
      overtake the keys just typed and repaint the screen as it was
      before they were read

## R49: credentials (done, 1.49)

Goal: stop the import from leaving a password where anyone can read
it, and say plainly where a secret should live instead. Found in use:
an imported config sat at mode 664 in ~/.config with an IMAP password
in it.

- [x] `--import-muttrc -w` writes the config and the alias file with
      `create_new` at mode 600, rather than letting the umask decide
      what an imported `set imap_pass` is worth
- [x] A config that holds a plaintext `password` and is readable by
      group or other says so at startup, with the imperative first
      ("chmod 600 <path> ...") because the message line clips at the
      window edge and the path is the long part. Quiet at 600, and
      quiet when the account uses `password_command`
- [x] README and man page grew a Credentials section: what
      `password_command` is for, that it runs once per session and
      fails closed, and four one-liners that cover the usual stores
      (pass, a gpg file, libsecret, an encrypted volume);
      e2e scenario_password_permissions

## The session split (proposed, 2026-08)

Goal: rmut's logic in a library, with the TUI as one front end over
it. The point is testability first: a GUI becomes possible, but it is
not what pays for the work.

Where the line sits today, counted rather than guessed.
`rmut-core` (14k lines) is already UI-free: maildir, mbox, IMAP,
SMTP, compose, PGP, patterns, threading, the importer, mailcap,
flowed. `rmut-tui` is 9.5k, 6.7k of it `app.rs`, whose methods split:

    really UI (modes, prompts, keys, drawing)   59 methods  2572 lines
    model, plus a status message                46 methods  1371 lines
    pure model                                  77 methods  1072 lines

So about 2.4k lines are application logic wearing a TUI coat. The
middle row is the lever: `sync`, `copy_message`, `undo_last`,
`thread_mark`, `open_mailbox_spec`, `deliver` touch the UI only
through `self.status = Some(...)`, which is a notification, not
rendering.

Why it is worth doing on its own: the e2e suite drives a pty and
scrapes the screen, which has cost real time in cell-diff holes,
resize races, and assertions that could not tell two outcomes apart
(R42, R48). Logic tested against a session returns values instead,
leaving the pty suite for what it is good at, the keymap and the
drawing.

The risk, recorded so the decision is made with open eyes: two front
ends double every round. Each feature either lands twice or the GUI
lags, and a lagging front end is worse than none. Nothing here
commits to a GUI; it makes one possible.

Each round below is shippable on its own and must leave behaviour and
the suite unchanged.

## R50: notices instead of a status field (done, 1.50)

Goal: the enabling step, and mechanical.

- [x] `notice::Notice` in rmut-core, emitted through a `NoticeSink`
      the front end installs. Every `self.status = Some(...)` (52) and
      every `error_status` call (110) now goes through `note`, `error`
      or `notify`, so an operation says what happened instead of
      writing into a screen field
- [x] The TUI installs `MessageLine`, a sink keeping the last notice,
      and draws its `text()` in its `is_error()` colour, so what the
      user sees does not change. The bell stays with the front end,
      since `set beep` can change mid-session
- [x] `Synced { deleted, updated }` is the first typed variant, for
      the one outcome a test would otherwise have to parse a sentence
      for; the rest stay `Info`/`Error` until something needs
      otherwise. `notice::Log` is the sink a test will install
- [x] No crate moves. Behaviour and the suite are unchanged: 47/47
      scenarios, no new one, because nothing new is visible

## R51: the session crate (done, 1.51)

Goal: the model half moves out.

- [x] `rmut-session` holds the open mailbox (msgs, visible, sel,
      sort, limit, threads, collapsed), the operations (marks, tagged
      and thread ops, sync, save/copy/pipe/print/bounce), the undo
      stack, the outbox, the hooks and the derived config (the
      matchers, the hook tables, `message::Display`, $quote_regexp,
      $abort_noattach_regex). The theme, the key tables and the
      colour rules stay derived in the TUI, being about a screen
- [x] `rmut-tui` keeps `Mode`, prompts, the keymap, the theme and
      `ui.rs`, and drives the session. app.rs went from 6716 lines to
      4204; the session crate is 2843
- [x] One area at a time, five commits, each with the suite green:
      the state and the marks and sync, then the operations on
      messages, then the hooks, then the mailbox switch, then compose
- [x] Where an operation ended by putting something on the screen it
      hands the front end a value instead: a failed send returns its
      draft, a cancelled one the same, `check_new_mail` takes a
      callback for the sidebar refresh, `op_targets` takes the tag
      prefix's answer. Switching mailboxes stopped rebuilding the
      whole app, which also stopped it dropping the prompt history
      and any held send
- [x] Left for R52, because they end in a question rather than a
      value: `send_draft` (the attachment reminder, the PGP and Fcc
      questions), `run_command_line` and the message-hook sync it
      drives, and the compose menu's own editing. R52 took all of
      them

## R52: asks, not prompts (done, 1.52)

Goal: the part that actually makes a second front end possible.

- [x] `Ask` and `AskKind`: the session says what it needs ("Save to
      mailbox: ", "Purge 3 deleted message(s)? (y/n): ") and the
      front end answers with the `AskKind` it came with, which can
      lead to the next question. The TUI draws them on its message
      line; a test answers straight away. The index side went first
      (limit, search, the pattern marks, save/copy, pipe, print,
      bounce, create-alias, sort, purge), then the config commands
      and the hooks that run them, then the compose flow, then the
      draft and the send
- [x] `Request`, the other way: `Quit`, `ConfigChanged`, `Command`
      (a `bind` the session cannot do), `ShowDraft`, `Editor`,
      `Shell`, `Suspend`. mutt's `!` is an ask ending in a request,
      and a front end that cannot suspend simply does not honour that
      one
- [x] `Mode` stays in the TUI: which menu is on screen is not the
      session's business, and neither is which row the cursor is on
- [x] What is left in app.rs is the front end: keys, menus, drawing,
      the pager, the attachment menu, the folder browser. 3021 lines,
      from 6716 when R50 started; the session crate is 4501 across
      four files

## R53: tests where the logic is (done, 1.53)

Goal: collect the winnings.

- [x] 35 session tests in `rmut-session/src/tests.rs`, over a
      fixture that is a maildir in a tempdir and a session with a
      `notice::Log` installed: undo (delete, pattern, tagged, a save's
      copy, and out of reach after a sync), tagged operations, thread
      and subthread ops with folding, limits and the pattern terms
      that need a whole mailbox (~h, ~i, ~x, ~=, ~z, ~m with . and
      $), sort, sync's numbers, the purge question and $delete,
      save/copy, read-only refusals, folder- and message-hooks,
      fcc-hooks, a command the session hands back, the compose flow
      (with $fast_reply and $abort_nosubject), the attachment
      reminder, and bounce. They run in 0.01s
- [x] The pty suite keeps what it is for: keys, drawing, the
      importer, the batch CLI, and the end-to-end paths through
      sendmail, IMAP and gpg
- [x] Two scenarios lost the assertions the session tests now make
      better (the pattern terms, and half of undo's steps), keeping
      their key paths. The other named ones stayed as they were:
      thread ops is a keymap test (Alt+d, Ctrl+D, Alt+t, Alt+n/p) as
      much as a logic one, and contorting it would lose that
- [x] Recorded honestly: the pty suite went from about 75s to 72s,
      because its cost is per-scenario startup and settling, not
      assertions. The winnings are precision and 0.01s feedback on
      the logic, not a faster suite

## R54: network timeouts (done, 1.54)

Goal: nothing freezes for minutes. Small, independent of the split,
and shippable whenever.

- [x] `connect_timeout` (10s by default) against each address the
      name resolves to, in place of `TcpStream::connect` waiting out
      the kernel's SYN retries. `[net] connect_timeout = 0` waits as
      long as the OS does, as mutt's does
- [x] Read and write timeouts are `[net] timeout`, 30s by default
      rather than 60, never off and never under five: IMAP IDLE ticks
      on it to notice a stop request, and now works out its own ~25
      minute window from it instead of assuming 60s ticks
- [x] A timeout says which host and what it was doing
      ("203.0.113.1:993 timed out after 2s", "imap.example.com:993
      timed out after 30s while reading"), and the io error stays in
      the chain so the retry and IDLE paths still recognise it
- [x] Both settable at runtime (`:set connect_timeout`,
      `:set net_timeout`), and `--import-muttrc` brings mutt's
      $connect_timeout over; e2e scenario_network_timeouts points at
      TEST-NET-3, which black-holes

## R55: network off the main thread (done, 1.55)

Goal: the TUI keeps drawing while the network is slow, and you can
give up. This is the round that was mis-filed as "only if a GUI is
wanted": the TUI is what pays for it today.

- [x] The connection lives on a thread of its own behind a channel:
      the session sends a `Job`, the thread runs it against the
      `Remote`, and the answer comes back as a `Done`. What the
      session needs cheaply (account, folder, cache) is `Facts`,
      beside the handle rather than down the channel
- [x] An operation that needs the network parks itself as a
      `Pending` and is carried on by `poll_network`, which the front
      end calls every time round its loop. Done for the poll tick,
      `$` sync, fetching bodies, and the sidebar's unread counts
- [x] Fetching a body needed no continuation per caller: `have_bodies`
      sends one fetch, parks the operation as `Again(...)`, and runs
      it from the top when the bodies land. Copy, pipe, print and
      bounce grew one guard each; opening a message became
      `Request::ShowMessage`
- [x] mutt's Ctrl+G: `net::Cutoff` shuts the socket from the front
      end's thread, and `Remote::retry` knows an abort from a dropped
      connection, so it does not helpfully re-run what the user gave
      up on. e2e scenario_network_abort, against a server told to
      dawdle four seconds
- [x] Progress is a notice: the message line says what is running
      from the moment it starts ("fetching the message... (Ctrl+G
      aborts)"), and the connection's own lines replace it
- [x] Still waited for the server until 2.7.0: opening a mailbox
      (a switch, and a first connect to another account), the folder
      browser's listing, a server-side `~b` search, and an append
      (saving to an IMAP folder, an Fcc, write-fcc, an edited copy).
      All of them are now a `Pending::Then`, a continuation the
      answer is handed to; see the 2.7.0 notes. The one left is the
      startup open, before the screen exists, which narrates on the
      terminal the way mutt's does
- [x] Bugfix (1.82, 2026-08-27): the answer came back on a channel
      nothing woke the loop for, and the loop slept its full 1s input
      poll on every fetch: 1013ms per IMAP body, measured, from the
      day R55 shipped. Now the poll is 30ms while a job is in flight.
      A user fetch also blocked (`settle`) behind the poll tick's
      CheckNew + Unseen; it now defers itself and runs from
      `poll_network` when the connection frees up, ahead of the
      tick's own follow-ups. The e2e harness never saw the second:
      its periodic forced redraws (SIGWINCH) woke the loop. Timing
      claims about the TUI need a plain pty read, not `expect`

## Parity, second pass (proposed, 2026-08)

R1-R55 took rmut from nothing to a mutt replacement this machine runs
all day, and the roadmap is out of rounds. What is left is not guessed:
`--import-muttrc` was pointed at a muttrc of 90 widely used settings
(the ones that turn up in every dotfiles repo) and asked what it could
not carry. Sixty lines came back as "no rmut equivalent". Sorted by
what a mutt user would actually miss:

    the reply and forward text     attribution, indent_string,
                                   forward_format, include, askcc,
                                   askbcc
    settings rmut already has      sidebar_visible/width/format,
                                   alias_file
    settings rmut satisfies        imap_idle, header_cache,
                                   message_cachedir, ssl_force_tls,
                                   crypt_use_gpgme, mailcap_path
    reading habits                 pager_stop, markers, smart_wrap,
                                   collapse_unread, uncollapse_jump
    leaving and filing habits      quit, confirmappend, move + mbox,
                                   save_name, force_name, wait_key
    threading knobs                strict_threads, duplicate_threads,
                                   hide_missing, narrow_tree

Scoring stays a non-goal, and so do the rest of the Non-goals below.
Each round is small, shippable on its own, and testable off the pty
now that R53 gave us somewhere to test.

## R56: the reply and forward text (done, 1.56)

Goal: the three strings every mutt user changes. rmut hardcoded all
of them, in compose.rs: "On {date}, {from} wrote:", the `"> "` in
`quote`, and `"[{addr}: {subject}]"`.

- [x] `compose::render_quoted`, mutt's specifiers over the message
      being answered: %a address, %n name (falling back to the
      address, as mutt's does), %f the From header as written, %s
      subject, %i message-id, %d date, %{...} strftime, and the
      padding and conditionals the index format already had
- [x] `[mail] attribution`, `indent_string` and `forward_format`,
      defaulting to mutt's
- [x] `[mail] include`: yes / no / ask-yes / ask-no. The question was
      always asked, which is mutt's ask-yes; ask-no now takes the no
      on Enter, and the other two decide without asking
- [x] `[mail] ask_cc` / `ask_bcc`: asked between To and Subject on
      every compose, as mutt's are, with the group reply's own Cc as
      the prefill. R52's asks made it about forty lines
- [x] All six settable at runtime and carried over by
      `--import-muttrc`; e2e scenario_reply_text, five session tests,
      and four in core for the specifiers

## R57: the importer stops saying "no rmut equivalent" when there is one (done, 1.57)

Goal: the importer's promise is that nothing is dropped silently and
nothing is claimed falsely. Two dozen lines broke it in both
directions.

- [x] What rmut has and the importer forgot: `sidebar_visible`,
      `sidebar_width`, and `alias_file`, which is a setting now
      ([mail] alias_file, mutt's own): rmut reads and appends to the
      file the config names, so an import of a muttrc that keeps its
      own alias file neither copies nor rewrites it, and says where
      the inline aliases belong instead
- [x] A third bucket, "rmut does these its own way", for the ones
      that are neither settings nor holes: `header_cache` and
      `message_cachedir` (rmut caches under ~/.cache/rmut),
      `imap_keepalive`, `crypt_use_gpgme` (gpg(1) directly),
      `mailcap_path` ($MAILCAPS), `implicit_autoview` (an empty
      [filters] command), `sidebar_format` and friends
- [x] `imap_idle = yes` is satisfied rather than skipped; `= no` is
      still skipped, since rmut cannot be told not to IDLE
- [x] The same muttrc of 90 settings now leaves 41 lines unclaimed,
      down from 60, and most of what is left is R58 to R60

## R58: reading habits (done, 1.58)

Goal: the pager and index options that change how it feels to read,
all of them one flag and a branch.

- [x] `[pager] pager_stop`: Space on the last page stays there
      instead of opening the next message
- [x] `[pager] markers`: rmut already drew mutt's `+` on wrapped
      continuation lines, so the setting is to turn it off. The plan
      said "not drawn by rmut at all", which was a guess and wrong;
      reading the code first is the whole point of these rounds
- [x] `[pager] smart_wrap`: off breaks at the column rather than at
      the last space before it
- [x] `[index] collapse_unread`: off leaves threads holding unread
      mail open when everything else folds. `[index]
      uncollapse_jump`: unfolding lands the cursor on the first
      unread message of the thread
- [x] All four settable at runtime, carried over by the importer
      (`yes` on the three that are already rmut's way reports as
      satisfied), two session tests, one e2e scenario, one for the
      wrap. The muttrc of 90 is down to 36 unclaimed lines

## R59: leaving and filing habits (done, 1.59)

Goal: the questions mutt asks on the way out, and where mail lands.

- [x] `[mail] quit`: yes (the default, as mutt), no, ask-yes or
      ask-no. Leaving moved into the session as `Session::leave`,
      where the quit question, mark-old-unread, the purge question
      and `Request::Quit` are one flow rather than four steps in the
      key handler
- [x] `[mail] confirmappend`: asks before adding to a mailbox that is
      already there. Off by default, where mutt asks: rmut has never
      asked, and changing that under a daily user is worse than a
      setting they can turn on
- [x] `[mail] save_name` / `force_name`: the save prompt offers
      `=<sender's local part>` when such a mailbox exists, or
      whether or not with force_name
- [ ] `move` + `mbox` were dropped on purpose. Moving read mail out
      of the spool is mutt's oldest habit and its riskiest: it
      deletes from one mailbox and writes to another, after a sync
      has cleared the undo stack. The importer says so rather than
      claiming a hole, and a folder-hook with a macro does it for
      anyone who wants it
- [x] The muttrc of 90 is down to 31 unclaimed lines; three session
      tests and e2e scenario_leaving_habits

## R60: threading knobs (done, 1.60)

Goal: the four that change what a thread is. Reading the code first
turned three of them into the importer's business and left one real
gap.

- [x] `strict_threads`: rmut threads by References and In-Reply-To
      only and never by subject, so mutt's `yes` is satisfied and
      `no` is refused. The plan said rmut groups by subject "as mutt
      does", which was a guess and wrong, like R58's markers
- [x] `duplicate_threads`: rmut gives each copy of a Message-ID its
      own line, which is mutt's `no`. `yes` says so in the third
      bucket rather than reading as a hole; `~=` is how you find them
- [x] `hide_missing`: rmut never draws a message it does not have,
      which is mutt's default; `narrow_tree`: rmut's tree is two
      columns a level already
- [x] The real gap was `sort_aux`, which only understood two
      spellings. `thread::ThreadOrder` takes mutt's vocabulary now:
      `last-` orders a thread by its newest message, `reverse-` turns
      the threads round and leaves each thread's own order alone.
      Two core tests, one session test over a fixture where the two
      orders disagree
- [x] The muttrc of 90 is down to 27 unclaimed lines, from 60 when
      the pass started

## R61: the signature and the questions around the editor (done, 1.61)

Goal: what is left of the muttrc after R60, starting with the one
setting in every dotfiles repo that rmut had no answer for at all.

- [x] `[mail] signature`: a file whose contents end every draft rmut
      starts, under the quoted original, or a command when the name
      ends in `|` (mutt's rule). Read afresh per draft, so a generated
      one can say something new; unreadable is no signature rather
      than an error, since a draft is worth more than the ornament on
      it. `sig_dashes` puts mutt's `-- ` line over it, on unless
      turned off. Batch sends (-s and friends) sign off too
- [x] `[mail] forward_quote`: the forwarded message comes in quoted
      with indent_string. The markers around it stay flush: they are
      rmut's words, not the original's
- [x] `[mail] abort_nosubject`: the empty-subject question was
      hardcoded to mutt's ask-yes; it takes all four quadoption
      values now, and ask-no is the one that makes Enter keep the
      draft
- [x] `[mail] abort_unmodified`: an editor that hands the draft back
      untouched is someone quitting it, so the draft is dropped, as
      mutt does. Only the first pass counts, which is what makes a
      re-edit from the compose menu safe. The session keeps what it
      staged and compares on the way back, so the check is testable
      off the pty like everything else
- [x] Two the importer was calling holes: `reply_to = ask-yes` (rmut
      asks whenever a Reply-To differs from From) and
      `honor_followup_to = yes` (a group reply has honored
      Mail-Followup-To since R34) are satisfied; the other values of
      both are refused, since they are rmut answering for you
- [x] All five settable at runtime, three core tests, five session
      tests, e2e scenario_signature_and_send_questions
- [x] The muttrc the parity passes are measured against lives in the
      repo now (tests/e2e/muttrc-parity.rc, 95 settings), and
      scenario_import_muttrc asserts how many lines it cannot carry:
      14, down from 21 when this round started. The count is a
      ratchet a round has to move, not a number in a plan file

## R62: the small habits (done, 1.62)

Goal: the settings that are one flag each, and the reading of the
code that says which of them rmut already had.

- [x] `[mail] mark_old`: rmut has aged unread mail to old on the way
      out since the parity round; the setting is to stop it. `[ui]
      wait_key`: the "Press Enter to continue" after a shell escape
      was unconditional; off brings the screen straight back. Both
      were doing mutt's default already, so the importer satisfies
      `yes` and carries `no`
- [x] `[mail] print_confirm` (mutt's $print): rmut has always asked
      before printing, with Enter declining, which is mutt's ask-no.
      All four values now: ask-yes moves the Enter, yes never asks,
      no refuses. The command stays `[mail] print`, as mutt's
      $print_command is a separate setting
- [x] `[ui] beep_new`: the one real gap. An arrival is a
      `Notice::NewMail` now rather than prose, which is what
      notice.rs asks of a variant: a front end that rings for mail
      should not have to read the sentence. The bell hangs off that,
      next to $beep's
- [x] `[identity] reverse_realname`: with reverse_name on, rmut took
      the address *and* the name it was addressed under, which is
      mutt's default; off keeps the configured name and moves only
      the address
- [x] `$timeout` is mutt waiting out a keypress before checking for
      mail. rmut's poll runs on its own timer, so it goes in the
      third bucket pointing at poll_seconds, not the hole list
- [x] All five settable at runtime, one core test, four session
      tests, one importer test, e2e scenario_small_habits. The
      parity fixture is down to 8 unclaimed lines from 14: the
      crypto trio, two charset options, folder_format,
      imap_check_subscribed and notmuch's default URI

## Parity, third pass (proposed, 2026-08)

The second pass measured rmut against a muttrc of 95 settings; this
one measured it against mutt 2.2.12 itself: the function tables of
every menu, the pattern table, and all 418 `set` variables in the
manual, diffed against rmut's keymaps, `pattern.rs`, the sort
vocabulary and the IMAP and TLS code. What follows is what the plan
never named: neither shipped, nor proposed, nor put under Non-goals.
309 of the 418 variables are unknown to the importer, most of them
noise (smime_*, pop_*, mixmaster, autocrypt); the rounds below are
the daily-use residue, ranked by how soon a mutt hand trips over
them. Each is small enough to ship on its own, and the parity fixture
should grow the settings a round claims, so the ratchet keeps
measuring. Daily-use findings still outrank all of them.

## R63: thread surgery and reading a thread (done, 1.63)

Goal: the index keys that act on the thread's *shape*, which rmut
could not touch at all.

- [x] `#` break-thread and `&` link-threads: `#` takes the
      In-Reply-To and References off the message under the cursor, so
      it and its replies become a thread of their own; `&` makes the
      tagged messages replies to it, each given an In-Reply-To naming
      it and untagged, as mutt's `mutt_break_thread` / `link_threads`
      do. Both rewrite the message file in place through
      `message::with_thread_headers` (the header block replaced, the
      body and line endings kept), reparse it, and are one undo step
      each, the old bytes kept in the step so `z` writes them back.
      Local maildirs only: on IMAP and mbox the real message lives
      elsewhere, so they refuse. Threading needed one fix to make a
      break stick: a reply's References still names the broken
      message's old ancestors, so `thread::link` now refuses to
      reparent a message that carries no references of its own
- [x] Ctrl+R read-thread and Alt+r read-subthread (mutt's `Esc r`),
      a new `ThreadOp::Read` over the existing thread walk; `P`
      parent-message and root-message (unbound) as motions, from the
      thread tree `index_threads` now derives from the depth-first
      layout
- [x] Alt+t already tagged the thread; tag-subthread is an action
      with no default key, as in mutt (`:bind` gives it one)
- [x] `~(PATTERN)`, `~<(PATTERN)`, `~>(PATTERN)`, `~v` and `~$`:
      the pattern engine takes a `ThreadView` of the message's
      neighbours (members, parent, children, folded) through a new
      `EnvSource`, so a thread term reads the other messages. Outside
      thread sort `~(P)` is P of the message and the other four are
      false, as mutt has it. Everywhere patterns go: limit, search,
      pattern-ops, color_index
- [x] `$reply_regexp`: `reply_subject` takes a compiled regex now,
      strips whatever it matches at the subject's start (RE:, Re[2]:,
      a locale's Aw:/Sv:) and puts one "Re: " on. Case-insensitive
      unless the regex holds an uppercase letter, as mutt compiles
      it; `[mail] reply_regexp`, imported and settable at `:`.
      `$sort_re` is the subject-threading half, which rmut does not
      do, so the importer satisfies `yes` and refuses the rest
- [x] e2e scenario_thread_surgery, five session tests, three core
      tests (the anchored-root rule, the header rewrite, the thread
      patterns), and the parity fixture grew sort_re and reply_regexp

## R64: labels and the pattern table (done, 1.64)

Goal: the rest of mutt's readable pattern table, X-Label, and the
show keys. `w` set-flag / `W` clear-flag moved to R68 with the other
small keys: rmut's `d`/`u`/`F`/`N` already set the flags a message
carries, and the mutt letter menu is a small ergonomic add, not a
gap.

- [x] X-Label, the round's spine: `env.label` from the header
      (cached, absent in pre-1.64 caches), `%y` in index_format, `~y`
      pattern, `Y` edit-label (set/change/clear on the message or the
      tagged set, rewriting the file through a generalised
      `message::with_header`, one undo step, local maildirs only like
      the thread edits), and `o y` sort by label, unlabelled last.
      Imported `sort = label` no longer skips
- [x] `~R` read, `~O` old (unread but not new), `~Q` replied, `~L`
      from-or-to, `~u` subscribed list (the scope gained the
      subscribed matchers), `~B` whole message (headers and body).
      Everywhere patterns go
- [x] `Esc l` show-limit (Alt+l) and `V` show-version, TUI-side
      notices
- [x] The terms rmut does not carry name themselves: `~g` `~G` `~V`
      `~k` (crypto, their own round), `~X` (attachment count, needs
      the `attachments` machinery), `~S` `~E` (no in-memory state),
      and `~n` `~H` (mutt's scoring, a Non-goal) all parse to a
      "~X is not supported" error rather than "unknown pattern"
- [x] Deferred honestly: `~B`/`=B` and `=h` server-side forms stay
      local for now (R30's `~b` UID SEARCH is the only server one);
      `group`/`ungroup` and the pattern group forms; `%Y`
      (label-different-from-parent). None blocks daily use
- [x] e2e scenario_labels_and_flags, three session tests (edit-label
      with sort and undo, the read-only pattern table, the refusals),
      importer sort=label

## R65: decoded save, pipe and print (done, 1.65)

Goal: mutt's decode family. rmut saved and copied raw, piped raw,
printed decoded, and none of it was a setting.

- [x] Alt+s decode-save / Alt+C decode-copy (mutt's Esc s / Esc C):
      the message as the pager shows it (weeded headers, decoded
      body) into a mailbox, one undo step, take the tag prefix. A new
      `displayed_text` builds that form; `copy_one` takes a `decode`
      flag, so save/copy and decode-save/copy are one path
- [x] `$pipe_decode` (off) and `$print_decode` (on) decide raw vs
      decoded for pipe and print; `$pipe_split` / `$print_split` run
      the command once per message; `$pipe_sep` separates the
      concatenated run (mutt's `split = no`, which R41 already was).
      `run_over` is the shared driver, all five settable at `:` and
      imported
- [x] Fixed on the way: `pipe_to` errored on a BrokenPipe when the
      command ignores stdin and exits first (grep -q, printf), which
      aborted the rest of a split run and could drop mail from a
      concatenated one under load. A BrokenPipe on the stdin write is
      no longer a failure; the exit status is the verdict
- [x] Deferred honestly, each its own reason: decrypt-save/copy
      (PGP, with the crypto patterns of R64); `$display_filter` and
      `$prompt_after`; and attachment delete-entry / undelete-entry,
      which rebuilds the MIME tree and re-encodes, a round of its
      own rather than a rider here. `$copy_decode_weed` and friends fold
      into decode-save's weeding
- [x] e2e scenario_decode_family, two session tests (decode-save's
      decoded copy and undo, pipe_split's per-message runs)

## R66: the trust store (done, 1.66)

Goal: let a mutt user with a private or self-signed server reach it,
without weakening TLS for anyone else. The IMAP folder-management
half (CREATE/DELETE/RENAME/SUBSCRIBE) and the `$tunnel` transport are
their own rounds below (R69, R70): folder mutation needs the worker
plumbing and the test server extended, and both want more care than a
rider here.

- [x] `net.rs` knew only webpki's Mozilla roots. It now builds the
      root store from those *always* (the baseline is never removed),
      plus, opt-in, the OS trust store (`[net] system_cas`, mutt's
      `$ssl_usesystemcerts`, on by default via rustls-native-certs)
      and a PEM file of extra roots (`[net] certificate_file`, mutt's
      `$certificate_file` / `$ssl_ca_certificates_file`) for a
      private CA or a self-signed server's own cert. The settings can
      only add anchors, never take the defaults away; a bad cert in a
      bundle is skipped, an empty file is an error
- [x] Installed process-wide by `net::set_trust`, beside the
      timeouts, from the config at startup and on `:set`, since the TLS
      handshake runs on connection threads that carry an account but
      not a config
- [x] Importer: `certificate_file` and `ssl_ca_certificates_file`
      carry over, `ssl_usesystemcerts = no` turns the OS store off,
      `= yes` is satisfied. `ssl_verify_host` / `ssl_verify_dates`
      are refused for `no` (rmut always verifies and has no
      accept-once), and `tunnel` / `ssl_client_cert` are skipped
      by name, pointing at R69/R70
- [x] Two net unit tests (the baseline roots are always present with
      the OS store off; a non-PEM certificate_file is an error) and
      an importer test; the parity fixture grew certificate_file and
      ssl_usesystemcerts. No e2e: a TLS server with a custom cert is
      more than the pty harness should grow for this
- [ ] Deferred to R69/R70: the interactive accept-once TOFU that mutt
      offers on an unknown cert, `$ssl_client_cert`, `$tunnel` /
      `$preconnect` / `$tunnel_is_secure` (a third transport beside
      plain and TLS on the R55 `Remote` thread), and IMAP folder
      management with `account-hook`, `$imap_passive`, NAMESPACE and
      `$folder_format`

## R67: the outgoing envelope (done, 1.67)

Goal: the three compose settings hardcoded since the start: the
Message-ID host, the User-Agent header, and where the signature
sits. The rest of the old broad R67 (compose-menu editing keys,
reply-crypto, DSN, charset) split into R71 and R72 below: they are a
different theme (interactive compose-menu and crypto), not envelope
headers, and reply-crypto belongs with R64's deferred `~g`/`~G`.

- [x] `$hostname`: `[mail] hostname` overrides the host in a
      generated Message-ID, both the interactive send and the batch
      CLI. `$use_domain` imports to the third bucket, since rmut
      takes the host from the system name (or `$hostname`) already
- [x] `$user_agent`: off by default (neomutt's default), `[mail]
      user_agent = true` adds `User-Agent: rmut/VERSION` when the
      draft has none of its own. `finalize` grew a `finalize_with`
      that both send paths call
- [x] `$sig_on_top`: `[mail] sig_on_top` puts the signature above
      the quoted original. `with_signature` became `with_signature_at`
      with an `on_top`; the interactive and batch drafts share it
- [x] All three settable at `:`, imported (with `use_domain`
      satisfied), a core test (finalize's User-Agent and the two
      signature placements), an importer test, e2e
      scenario_outgoing_envelope, and the parity fixture grew all
      three
- [ ] Split out to R71/R72: `$postpone` / `$recall` quadoptions and
      the compose-menu editing keys (edit-from, attach-message,
      rename-attachment, toggle-unlink, view-text/mailcap…); the
      reply-crypto family (`$crypt_replysign`, `$crypt_replyencrypt`,
      `$pgp_replyinline`, extract-keys/mail-key) with R64's crypto
      patterns; `$use_envelope_from`, `$dsn_notify`/`$dsn_return`,
      `$reply_self`, `$fcc_attach`/`$fcc_clear`, `$forward_edit`; and
      `$send_charset`/`$charset`/`$assumed_charset`

## R68: jumping, sorting, the sender's address (done, 1.68)

Goal: the mutt navigation keys and sort orders rmut lacked. The rest
of the old R68 grab-bag (screen knobs, the mark options, the `un*`
commands, persistent history) split into R73/R74 below.

- [x] Number entry: a run of digits in the index then Enter jumps to
      that message (mutt's count-then-jump), shown on the message
      line as it is typed; any other key ends the run, Esc cancels
- [x] `@` display-address: the selected message's full From header
      on the message line, in the index and (already) the pager
- [x] Sort keys `to` (by the first To address) and `unsorted` /
      `mailbox-order` (the on-disk file-name order, which an mbox
      user expects); the sort menu grew `o` and `u`, matching mutt's
      own letters (verified against `mutt_select_sort`:
      d/f/r/s/o/t/u/z…). `label` was already there from R64
- [x] Session test for the two sort orders and the menu keys, e2e
      scenario_navigation (number-jump, `@`, sort-to, a past-the-end
      number), importer maps `display-address`
- [ ] Split to R73/R74: `$history_file`/`$save_history` (R23's
      history dies with the session), `$simple_search` (the bare-word
      pattern, which expands at every parse site), the screen knobs
      (`$status_on_top`, `$arrow_cursor`, the terminal title
      `$ts_*`…), the mark options (`$delete_untag`, `$keep_flagged`,
      `$maildir_trash`…), the remaining keys (`%` toggle-write, `\`
      pager search-toggle, H/M/L, purge-message, next-unread-mailbox),
      and the `un*` commands (`uncolor`, `unhook`, `unmailboxes`,
      `unalias`, `reset`)
- [ ] Still owed by the importer: classify every one of mutt's 418
      variables into carried / satisfied / its-own-way /
      refused-by-name / hole, so a "no rmut equivalent" line is a
      decision, not an absence (smime_*, pop_*, mixmaster, autocrypt
      refuse under Non-goals)

## R69: IMAP folder management (done, 1.69)

Goal: the folder mutation a "real" server setup wants, split out of
R66 because it needed the worker plumbing and the test server grown.

- [x] CREATE / DELETE / RENAME / SUBSCRIBE / UNSUBSCRIBE as client
      methods on `imap::Client`, each a single tagged command whose
      NO/BAD surfaces as an error (a folder_management unit test
      scripts the five and a refused DELETE). A `Job::Manage(Manage)`
      variant carries them to the worker thread; `remote::` wraps each
      in the reconnect-once retry
- [x] The browser (`y`): `C` creates a folder (an `imap:account/name`
      spec makes a remote one, a plain path a local maildir), `d`
      deletes the selected mailbox behind a y/n confirm, `r` renames
      it, `s`/`u` subscribe and unsubscribe. `Session::{create,delete,
      rename}_folder` and `set_subscribed` route by spec: the open
      account's verb goes down the connection, a local path to the
      filesystem, and a spec for another account is refused
- [x] Deferred to a follow-up, none blocking: LSUB-backed
      subscribed-only listing (`$imap_list_subscribed` /
      `$imap_check_subscribed`), Tab toggle-mailboxes, enter-mask /
      `$mask`, `$folder_format`, `$imap_passive`, `$imap_delim_chars`,
      NAMESPACE, and `account-hook`. `$confirmcreate` too, since rmut
      creates without asking, as it has since R26
- [x] Unit test at the protocol layer, the IMAP e2e scenario grown to
      create/subscribe/unsubscribe/rename/delete against the fake
      server and assert each verb reached it; 59/59 scenarios

## R70: the tunnel and the unknown cert (post-2.0)

Goal: the two trust/transport pieces R66 deferred, both security-
sensitive enough to want their own round. Not a 2.0 blocker: the cert
piece wants a careful design, not a deadline (see "The 2.0 cut").

- [ ] `$tunnel` / `$preconnect`: run a command and speak IMAP over
      its stdin/stdout (ssh to the mail host), `$tunnel_is_secure`
      deciding whether STARTTLS is still demanded. A third transport
      beside plain and TLS on the R55 `Remote` thread
- [ ] The interactive accept-once / accept-always TOFU mutt offers on
      an unknown certificate, and `$ssl_client_cert`. This weakens
      TLS if done wrong, so it wants a careful design and a real
      test, not a rider

## R71: the compose quadoptions and the From/Reply-To keys (done, 1.70)

Goal: the two send/recall quadoptions and the compose-menu header
keys, split out of R67. The heavier compose-menu functions (an
attach-message picker, rename-attachment, toggle-unlink…) and the
envelope odds stay for R75 below: they need a mailbox picker or new
draft-assembly plumbing, not a rider.

- [x] `$postpone`: leaving a draft. `ask-yes` (the default) and
      `ask-no` ask, with the matching Enter default; `yes` postpones
      and `no` discards without asking. `ask_postpone` became `&mut`
      and does the deciding when there is no question to put
- [x] `$recall`: composing when postponed drafts wait. `no` never
      offers (always a new message), `yes` recalls the newest
      outright, the default puts the new/recall choice up. Read in
      the TUI's `start_compose`; `ask-yes`/`ask-no` both mean "ask",
      rmut's one prompt shape
- [x] Compose-menu `F` and `r` edit the From and Reply-To through the
      existing `ask_header`, which already writes any header onto the
      staged draft
- [x] Both quadoptions settable at `:`, imported (with the defaults
      satisfied), a session test over the four `$postpone` answers,
      an importer test, e2e scenario_compose_menu (recall = no goes
      straight to a new message, `F` overrides From), and the parity
      fixture grew both
- [ ] Left for R75: `A` attach-message from the open mailbox (a
      picker), rename-attachment, toggle-unlink, toggle-disposition,
      new-mime, move-up/down, write-fcc, view-text/view-mailcap,
      ispell; and the envelope odds `$use_envelope_from` /
      `$envelope_from_address`, `$dsn_notify` / `$dsn_return`,
      `$reply_self`, `$fcc_attach` / `$fcc_clear`, `$forward_edit`,
      `$mime_forward_rest`

## R72: reply crypto and charset (done, 1.71)

Goal: the crypto defaults and the charset knobs R67 deferred. The
gpg-integration key operations and inline-vs-MIME PGP split into R76
below: they need gpg fixtures and a second PGP encoding path, not a
rider.

- [x] `$crypt_replysign`, `$crypt_replyencrypt`,
      `$crypt_replysignencrypted`: a reply inherits the original's
      protection. A new `pgp::classify` reads the MIME type (and the
      inline PGP markers) *without running gpg* (the defaults must
      never decrypt to decide), and `Session::security_for` layers
      those on the `sign_by_default` / `encrypt_by_default` base for
      replies only, as mutt does. All three `[pgp]` bools, off by
      default, settable at `:` and imported
- [x] `$charset` / `$send_charset` were already handled (satisfied
      for UTF-8, skipped otherwise); `$assumed_charset` joins the
      third bucket, pointing at how mailparse decodes declared
      charsets and rmut reads undeclared 8-bit as UTF-8
- [x] Core test for `classify` (each MIME shape and inline marker), a
      session test for `security_for` over signed / encrypted / plain
      originals and the reply-only rule, an importer test; the parity
      fixture grew `crypt_replysign` / `crypt_replyencrypt`. No e2e:
      the send-through-gpg path is already the PGP scenario's job, and
      the default is pure logic
- [ ] Left for R76: `$crypt_opportunistic_encrypt` (per-recipient key
      lookup), `$pgp_replyinline` / `$pgp_autoinline` (a second,
      inline PGP encoding beside PGP/MIME), `$postpone_encrypt`, and
      the index key ops Ctrl+K extract-keys, Esc k mail-key, Esc P
      check-traditional-pgp

## R73: the terminal title and the write toggle (done, 1.72)

Goal: the terminal title and `%`, the two most-wanted of R68's
screen/key grab-bag. The rest of the keys, the layout knobs, and the
mark options split into R77 and R78 below.

- [x] `$ts_enabled` / `$ts_status_format` (and `$ts_icon_format`, the
      same slot): the terminal title, set while running from a format
      string over the status specifiers (default "rmut: %f"), only
      re-sent when it changes. `index_status`'s field function was
      pulled out to `index_status_field` so the bar and the title
      share it; the title goes out as an OSC via crossterm's SetTitle.
      Off by default, as in mutt
- [x] `%` toggle-write: flip the open mailbox's writable state for the
      session (`Session::toggle_write`); the `-R` session flag cannot
      be turned off this way, as mutt refuses too
- [x] Both settable at `:`, imported (with `ts_enabled = no`
      satisfied), an importer test, e2e scenario_title_and_write (the
      OSC escape carries the format, `%` makes a delete refuse then
      writable again), the parity fixture grew both
- [ ] Left for R77/R78: `\` pager search-toggle, H/M/L, top/middle/
      bottom-page, next-unread-mailbox, purge-message, mark-message
      hotkeys, mark-as-new, error-history, what-key, list-action; the
      layout knobs `$status_on_top`, `$status_chars`, `$arrow_cursor`,
      `$menu_scroll`/`$menu_context`/`$menu_move_off`, the `$help`
      toggle, `$sleep_time`, `$read_inc`/`$write_inc`/`$net_inc`; and
      the mark options `$delete_untag`, `$keep_flagged`, `$flag_safe`,
      `$maildir_trash`, `$uncollapse_new`, `$hide_thread_subject`,
      `$hide_limited`/`$hide_top_limited`, `$thread_received`,
      `$mail_check_recent`, `$check_new`

## R74: simple_search (done, 1.73)

Goal: the bare-word search, the most-used of R74's original grab-bag.
History persistence and the `un*` commands split into R79 below.

- [x] `$simple_search`: `[mail] simple_search` is the template a bare
      single word (no `~`) expands to, `%s` the word; default `~f %s
      | ~s %s`, which is exactly what a bare word already did, so the
      default changes nothing; `~f %s | ~s %s | ~b %s` adds the body.
      `Session::compile_search` does the expansion and the three
      interactive parse sites (search, limit, pattern-ops) route
      through it; the config color rules parse raw, as they must.
      Only a lone word with no `~` expands; a multi-word or
      `~`-carrying input is a pattern already
- [x] Settable at `:`, imported, a session test (the default finds
      the subject only, a `~b` template finds the body, a `~`-input
      is left alone), an importer test, e2e scenario_simple_search,
      the parity fixture grew it
- [ ] Left for R79: `$history_file` / `$save_history` / `$history`
      (R23's prompt history dies with the session), `$search_context`,
      `$wrap_search`, `$sort_browser`, `$sort_alias`, and the config
      teardown commands `uncolor`, `mono`/`unmono`, `unhook`,
      `unmailboxes`, `unalias`, `reset`; `$shell`, `$tmpdir`

## R75: the heavier compose-menu functions (done, 1.86)

Goal: the compose-menu work R71 left, which needs a picker or new
draft plumbing. The compose-menu keys are in the 2.0 cut; the
envelope odds moved to R89 (post-2.0).

- [x] The Attach: line grew mutt's per-part state as `@`-options
      between the type and the description: `@name="..."`
      (rename-attachment, Ctrl+O), `@inline` (toggle-disposition,
      Ctrl+D), `@unlink` (toggle-unlink, `u`; the send removes the
      file). `Attachment::of` and `send_name`; mixed_entity honours
      all three, and sends a `message/rfc822` part whole, unencoded,
      without a filename
- [x] `A` attach-message: mutt opens a mailbox to tag in; rmut takes
      the tagged messages of the open mailbox (the cursor's when none
      is tagged), inline as mutt makes them, and refuses a header-only
      IMAP cache file by name
- [x] `n` new-mime: "New file: ", "Content-Type: " (base/sub
      checked), the file made when missing, attached, and handed to
      the editor through `Request::EditFile`; the menu comes back
- [x] `K` / `J` move-up / move-down swap Attach: lines (mutt leaves
      them unbound; the menu has no key table to bind by name yet)
- [x] `w` write-fcc: `outgoing_text` is the send path's assembly
      without the send (finalize, attachments, original, security),
      delivered to a local maildir or appended to a folder of the
      open account; the draft stays
- [x] `i` ispell: `$ispell -x FILE` on the real terminal, through the
      shell-escape path
- [x] `V` view-mailcap: `mailcap::viewer_for`, terminal-wanting
      entries run on the real terminal, copiousoutput ones into the
      viewer; Esc+v view-text shows the bytes as text
- [x] Two core tests (the line grammar round trip; name, disposition
      and rfc822 in the entity), three session tests, a pty scenario
      that attaches, renames, unlinks, writes and sends. 70/70
      scenarios

## R76: the PGP odds (post-2.0)

Goal: the crypto pieces R72 deferred, each needing gpg fixtures or a
new encoding path. Not a 2.0 blocker.

- [x] `$crypt_opportunistic_encrypt` and `$postpone_encrypt`: done
      in R99 (2.17.0)
- [ ] `$pgp_replyinline` / `$pgp_autoinline` (inline PGP as an
      alternative to PGP/MIME): still open, and only if asked; inline
      PGP is the shape mail clients have been moving away from
- [x] Ctrl+K extract-keys and Esc k mail-key: done in R99. Esc P
      check-traditional-pgp is moot: rmut finds inline armor anywhere
      in a text part on its own (2.16.7)

## R77: page motion (done, 1.74)

Goal: the window-motion keys, the cleanest of R73's leftover keys.

- [x] `H` top-page and `M` middle-page move the cursor to the top /
      middle of the visible index page, from `index_offset` (the same
      scroll offset `%P` reads) plus the page height. `bottom-page`
      is an action with no default key, since `L` is list-reply, as
      in mutt; the index overrides the generic `L` there
- [x] Imported under their mutt names, e2e scenario_page_motion (over
      a 20-message mailbox on a short screen: after jumping to the
      last, `H` lands above the bottom and below the top, `M` between
      `H` and the bottom)
- [ ] Left for R80: `\` pager search-toggle, next-unread-mailbox,
      purge-message (delete past `$trash`), mark-message hotkeys,
      mark-as-new, error-history, what-key, list-action over
      List-Unsubscribe / List-Help

## R78: the layout knobs (done, 1.76)

Goal: the two visible display options, the cleanest of R73's layout
set. The rest of the layout knobs and the mark options split into R82.

- [x] `$status_on_top`: the status bar and message line move to just
      under the help bar rather than the bottom, so `draw`'s vertical
      layout reorders and re-labels its four regions. Off by default
- [x] `$arrow_cursor`: the selected index row is marked with `->`
      instead of reverse video; `draw_index` prepends the marker and
      skips the REVERSED modifier. Off by default
- [x] Both `[ui]` bools, settable at `:`, imported (with the `no`
      defaults satisfied), an importer test, e2e scenario_layout (the
      arrow and the top-placed status bar), the parity fixture grew
      both
- [ ] Left for R82: the rest of the layout knobs (`$status_chars`,
      `$menu_scroll`/`$menu_context`/`$menu_move_off`, the `$help`
      toggle, `$sleep_time`, `$read_inc`/`$write_inc`/`$net_inc`) and
      the mark/thread options (`$delete_untag`, `$keep_flagged`,
      `$flag_safe`, `$maildir_trash`, `$uncollapse_new`,
      `$hide_thread_subject`, `$hide_limited`/`$hide_top_limited`,
      `$thread_received`, `$mail_check_recent`, `$check_new`)

## R79: persistent prompt history (done, 1.75)

Goal: R23's prompt history persisted, the one piece of R79's set that
survives a restart. The `un*` commands and the remaining search knobs
split into R81 below.

- [x] `$history_file`: `[ui] history_file` names a file that R23's
      per-kind prompt history is loaded from at startup and written to
      on the way out (`bucket\tentry` lines, newest first), so
      patterns, addresses, mailboxes and the rest come back next
      session. `$save_history` caps the entries a bucket keeps in the
      file (default 100, rmut's in-memory cap); `$history` and
      `$save_history` are the "its own way" note. Unset keeps the
      in-memory-only behaviour rmut had
- [x] Importer carries `history_file`, an importer test, e2e
      scenario_history_file (a first session runs a limit search and
      quits, a second recalls it with Up), the parity fixture grew it
- [ ] Left for R81: `$search_context`, `$wrap_search`,
      `$sort_browser`, `$sort_alias`, and the config-teardown commands
      `uncolor`, `mono`/`unmono`, `unhook`, `unmailboxes`, `unalias`,
      `reset`; `$shell`, `$tmpdir`

## R80: pager search-toggle (done, 1.80)

Goal: `\` search-toggle, the cleanest of R80's leftover keys.

- [x] `\` (search-toggle) in the pager hides and restores the
      search-hit highlighting without forgetting the pattern: a
      `pager_search_off` flag the highlight is gated on, cleared when
      a fresh `/` search runs. Imported under its mutt name
- [x] e2e (the pager search scenario grown to toggle the highlight
      off and back on)
- [ ] Left for R86: next-unread-mailbox, purge-message (a per-message
      purge flag), mark-message hotkeys, mark-as-new, error-history,
      what-key, list-action over List-Unsubscribe / List-Help

## R81: $wrap_search (done, 1.77)

Goal: the search-wrap toggle, the cleanest of R81's set. `$search_context`
and the `un*` commands split into R83.

- [x] `$wrap_search`: `[mail] wrap_search = false` stops `n` at the
      last (or first) match instead of looping to the other end;
      `search_next` breaks on the wrap boundary when it is off. True
      by default, as in mutt
- [x] Settable at `:`, imported (`nowrap_search`), a session test
      (wrap on loops to the first match, off stays put and says "not
      found"), an importer test, the parity fixture grew it
- [ ] Left for R83: `$search_context`, `$sort_browser`, `$sort_alias`,
      and the config-teardown commands `uncolor`, `mono`/`unmono`,
      `unhook`, `unmailboxes`, `unalias`, `reset`; `$shell`, `$tmpdir`

## R83: $search_context (done, 1.81)

Goal: the search-context lines, the cleanest of R83's set. The `un*`
commands and the browser/alias sort split into R87.

- [x] `$search_context`: `[pager] search_context` keeps that many
      lines above a pager search hit rather than scrolling it flush to
      the top (`pager_search_step` subtracts it from the hit line).
      Default 0, as in mutt
- [x] Settable at `:`, imported, an importer test, e2e
      scenario_search_context (with 3 lines of context the hit is not
      the top line), the parity fixture grew it
- [ ] Left for R87: `$sort_browser`, `$sort_alias`, and the config-
      teardown commands `uncolor`, `mono`/`unmono`, `unhook`,
      `unmailboxes`, `unalias`, `reset`; `$shell`, `$tmpdir`

## R82: $status_chars (done, 1.78)

Goal: the configurable status marker, the cleanest of R82's set. The
mark/thread options and the remaining layout knobs split into R84.

- [x] `$status_chars`: `[ui] status_chars` sets the characters `%r`
      shows for the mailbox state: [0] unchanged, [1] changed (needs
      sync), [2] read-only. Unset keeps rmut's own (nothing / `*` /
      `%`), so the default look is unchanged; a mutt `set status_chars`
      carries over
- [x] Settable at `:`, imported, an importer test, e2e
      scenario_status_chars (the unchanged and changed markers), the
      parity fixture grew it
- [ ] Left for R84: the mark/thread options (`$delete_untag`,
      `$keep_flagged`, `$flag_safe`, `$maildir_trash`,
      `$uncollapse_new`, `$hide_thread_subject`, `$hide_limited` /
      `$hide_top_limited`, `$thread_received`, `$mail_check_recent`,
      `$check_new`) and the smaller layout knobs (`$menu_scroll` /
      `$menu_context` / `$menu_move_off`, the `$help` toggle,
      `$sleep_time`, `$read_inc` / `$write_inc` / `$net_inc`)

## R84: $hide_thread_subject (done, 1.79)

Goal: the thread-subject display option, the cleanest of R84's set.
The rest of the mark/thread options and the smaller layout knobs
split into R85.

- [x] `$hide_thread_subject`: a thread reply whose subject repeats
      its parent's (after stripping Re:/Fwd:) shows only the tree
      arrow. `Session::subject_hidden` decides it from `thread_parent`
      and `subject_key`, and `draw_index` blanks the subject when it
      returns true. `[index]` bool, off by default here (mutt has it
      on) so rmut's look is unchanged until asked
- [x] Settable at `:`, imported, an importer test, a session test
      (the root and a fresh-subject reply show, the repeating reply
      hides), the parity fixture grew it
- [ ] Left for R85: the mark/thread options that need more than a
      display branch (`$delete_untag`, `$keep_flagged`, `$flag_safe`,
      `$maildir_trash`, `$uncollapse_new`, `$hide_limited` /
      `$hide_top_limited`, `$thread_received`, `$mail_check_recent`,
      `$check_new`) and the smaller layout knobs (`$menu_scroll` /
      `$menu_context` / `$menu_move_off`, the `$help` toggle,
      `$sleep_time`, `$read_inc` / `$write_inc` / `$net_inc`)

## R85: the harder mark options and the last layout knobs (done, 1.83)

Goal: the mark/thread behaviour knobs that touch the delete/sync
paths, and the smaller layout options R84 left. The first of the 2.0
cut.

- [x] `DeleteRules` (mutt's mutt_set_flag(MUTT_DELETE), read once per
      operation): `$flag_safe` keeps a flagged message from every
      way of deleting (d, `;d`, delete-thread, delete-pattern, a
      save, an edit), `$delete_untag` (on, as in mutt) takes the tag
      off with the mark, except under delete-pattern, where mutt
      leaves it. The pty scenario that undeleted "the tagged" after
      `;d` learned to re-tag, as a mutt user has to
- [x] `$maildir_trash`: a purge writes the T flag and keeps the
      message in the index marked D; maildir only (the server purges
      IMAP, the mirror mbox). `$` reports it as an update, not a
      deletion
- [x] `$uncollapse_new` (on): a folded thread that receives a new
      message unfolds; off, it stays folded and its count grows.
      Done in the rescan, after the resort placed the arrival
- [x] `$mail_check_recent` (on): off, a watched mailbox holding new
      mail is announced whether or not it grew, once, until it
      empties (`mailbox_announced`)
- [x] `$check_new` (on): off, the open maildir is not rescanned while
      open; IMAP is unaffected, as in mutt
- [x] `$menu_scroll` / `$menu_context` / `$menu_move_off`: mutt's
      menu_check_recenter, line for line, as `ui::recenter`, with
      unit tests against the C. menu_scroll is on by default here
      (rmut always scrolled a line; mutt turns a page) so the feel is
      unchanged until asked
- [x] `$help` off drops the top line; the page size follows
- [x] Answered in the importer rather than implemented, each with
      its reason: `$keep_flagged` (no `$move`), `$hide_limited` /
      `$hide_top_limited` (rmut's tree never marks limited-out
      messages, which is the set side), `$thread_received` (no
      subject threading to date), `$sleep_time` (rmut never pauses on
      a message), `$read_inc` / `$write_inc` / `$net_inc` / `$time_inc`
      (progress shows as the connection reports it)
- [x] Settable at :, imported (both sides of each), importer tests,
      six session tests, a pty scenario for the help bar and
      menu_context, the parity fixture grew eight lines. 68/68
      scenarios

## R86: the last keys (done, 1.84)

Goal: the keys R80 left, each needing more than a binding.

- [x] `next-unread-mailbox`: the next configured mailbox after the
      open one holding new mail (a local new/ with files, an IMAP
      folder with an unseen count), wrapping; `FrontOp::OpenMailbox`.
      "No mailboxes have new mail" otherwise, as in mutt
- [x] `purge-message`: `Msg::purge`, set with the delete, cleared by
      undelete, and `trash_deleted` skips it (mutt's mx.c). Tagged
      too
- [x] `~` mark-message: "Enter macro stroke: ", then a
      `Request::Command(Macro)` binding the stroke to `/~i <id>` with
      the brackets off and the dots quoted. mutt's $mark_macro_prefix
      is not carried: rmut's macros are one key, so the stroke is the
      key
- [x] `mark-as-new` is mutt's pager name for toggle-new; the pager's
      from_name knows it, so a muttrc `bind pager` line lands
- [x] `error-history`: the session keeps the last $error_history
      (30) complaints; the function hands them to the front end,
      which shows them on the help screen's machinery. 0 disables
- [x] `what-key`: "Enter keys (^G to abort): " and every key is
      named ("Char = a, Octal = 141, Decimal = 97") until Ctrl+G
- [x] Esc+L list-action: `message::list_actions` reads the RFC 2369
      List-* headers (mutt's first-mailto rule, keeping a non-mailto
      URL so the refusal can be specific), a one-key menu of the six,
      a mailto: becomes `Request::Mailto` (the command-line path);
      the rest is refused in mutt's words. Index and pager
- [x] Five session tests, a core test for the header parse, a pty
      scenario over what-key, error-history and `~`. 69/69 scenarios

## R87: the browser sort and the un* commands (done, 1.85)

Goal: what R83 left. The last parity round of the 2.0 cut.

- [x] `$sort_browser` (`sort_browser` in the session: alpha, count /
      unread, date by the maildir's change time, unsorted, reverse-)
      over the browser and mailbox-completion candidates, which now
      dedupe in order instead of by sorting. size reads as alpha
- [x] `$sort_alias` (address, alias, unsorted-as-alias, reverse-)
      over address completion
- [x] `reset NAME`: the setting as a fresh Config has it, where
      `unset` zeroes; `reset all` refuses and says to reload
- [x] `uncolor` / `unmono`: rules by pattern or `*`, the named slots
      outright, undoing exactly what `color` put in; `mono OBJECT
      ATTR [PATTERN]` is a color line carrying bold / underline /
      reverse / standout / none in the fg slot, which the rule
      compiler reads as a modifier
- [x] `unhook TYPE|*`, `unmailboxes SPEC...|*` (a trailing slash is
      no difference; the sidebar is told), `unalias NICK...|*`
      rewrites the alias file without them
- [x] `$shell`: a bare `!` runs it interactively ($SHELL, then sh);
      `$tmpdir` sets $TMPDIR once at startup, which is what every
      temporary file asks
- [x] Settable at :, imported, importer test, four command tests,
      two alias tests, two session tests, the parity fixture grew two
      lines. 69/69 scenarios

## R88: functions where the logic is (done, 1.82)

Goal: the index functions stop being part of the terminal. mutt names
every operation and binds keys to the names, which is what makes a
keymap a configuration rather than a program; rmut had the names, but
they sat in `rmut-tui/src/keymap.rs` next to a 290-line dispatcher, so
the only way to reach `delete` was to press a key on a pty. R53 moved
the tests to where the logic is; this moves the last of the logic to
where the tests are.

- [x] `Function` (83 named index operations) with `name`, `from_name`,
      `all`, `describe` and `takes_tagged` moves from
      `rmut-tui/src/keymap.rs` into `rmut-session/src/function.rs`.
      `describe` goes too: a menu bar wants those strings as badly as
      a help screen does
- [x] `Session::run_function(function, tagged, page)` does the mail
      half and hands back an `Outcome`: `Done`, an `Ask` to put, or a
      `FrontOp`. 57 of the 83 finish inside the session
- [x] `FrontOp` is the honest list of what a session cannot do for
      itself: open a menu, repaint, hand the terminal to an editor,
      move the cursor by where it sits on screen. The session does
      what checking it can first, so `Query` only comes back when
      `$query_command` is set and `ChangeMailbox` only when the open
      mailbox is ready to be left
- [x] The TUI keeps the key tables (only it knows what a key is), the
      mode machine, and a `run_front_op` for the 26 that come back.
      `run_index_action` is 12 lines; `rmut-tui` is 602 lines lighter
      and `rmut-session` 686 heavier
- [x] Nine session tests that could not exist before, naming functions
      the way a muttrc binds them: every name round-trips and
      describes itself, delete marks and advances, `;` hands over the
      tagged set and refuses when nothing is tagged, a question comes
      back as a question, page motion uses the page it is given, a
      read-only mailbox refuses what would write
- [x] The pty suite's version assertion reads the workspace version
      instead of pinning it, so a release bump stops failing a
      scenario about labels
- [x] Left for a follow-up: the same for `PagerAction` (44 more
      functions, 326 lines), and `$recall` becoming an `Ask` instead
      of the front end's own quadoption branch. `$recall` done after
      2.27.0: `Session::start_compose(New)` decides it, asking with
      `KeyAsk::Recall` or handing the front the new
      `FrontOp::Recall` (its postponed picker), and n goes on to the
      new message's questions; the copies of the branch in both
      fronts and their `KeyKind::Recall` prompts are gone, and an
      uppercase R or N now answers as the lowercase one does, as in
      every other key question. A session test holds ask, yes and no.
      `PagerAction` done after 2.27.1: `PagerAction::function()` names
      the index function each of 27 pager actions is (the same name,
      as a muttrc binds it), and both pagers hand those to
      `run_function` on the message shown, as the index does, instead
      of a hand copy each. What stays the pager's: its motion, search
      and layout, the moves and marks `pager::apply` makes by the
      pager's rules, and copy-body, which copies the part on screen.
      Found on the way: the window's pager showed the error history
      with `$error_history` at 0 where the index says it is disabled,
      and its suspend said less than the index's; both now go the
      index's way. A front test holds the names, a window test the error history
## R89: the envelope odds (done, 2.8.0)

Goal: the send-side options split out of R75 so 2.0 does not wait on
them. Real, but nobody's first-week complaint.

- [x] `$use_envelope_from` / `$envelope_from_address`: sendmail gets
      `-f`, the address or else the From; over SMTP it replaces the
      From in MAIL FROM. `$dsn_notify` / `$dsn_return`: sendmail's
      `-N` / `-R`, and NOTIFY= / RET= to an SMTP server whose EHLO
      offers DSN (one that does not would refuse them), bounces
      included. One `smtp::Envelope` carries all three, from
      `Mail::envelope`
- [x] `$reply_self`: off (mutt's default) a reply to my own mail goes
      to its To, and a group reply copies its Cc, where rmut used to
      address it back to me. One place, `compose_base`
- [x] `$fcc_attach` (quadoption, asked only when something is
      attached) and `$fcc_clear`: `Held` carries a second text for
      the copy when either makes it differ from what was sent
- [x] `$forward_edit`: no goes from the forward to the compose menu,
      the ask forms ask "Edit forwarded message?"; autoedit with
      edit_headers still always edits, as in mutt
- [x] `$mime_forward_rest` had nothing to govern: rmut's attachment
      menu could not forward. `f` there now forwards the part under
      the cursor in both fronts, quoted when it reads as text (or an
      auto_view filter makes it so), otherwise decoded to a temp file
      attached with `@unlink`; mime_forward_rest off refuses such a
      part instead of sending an empty forward. mutt's tagging in
      that menu (several parts at once) stays out
- [x] All settable at runtime, `unset` on the two yes-by-default
      quadoptions meaning no as in mutt, and imported from a muttrc;
      session tests with a recording sendmail and e2e
      scenario_send_odds (the envelope, a signed send kept clear, a
      forward past the editor, a picture forwarded from `v`)

## R91: clickable and copyable URLs (done, 2.9.0; asked for by name, 2026-09-25)

Goal: from "Beyond mutt": links in the terminal pager open with a
click (OSC 8 hyperlinks), and a URL picker key copies one to the
clipboard (OSC 52) or opens it, so a link in a mail is not a thing
to retype. The window already clicks links; this is the terminal's
half.

- [x] Pager rows carry their links (`Row::links`, char ranges and the
      whole URL), worked out before the wrap, so a URL the pager
      broke across rows links whole from each of them; the window's
      pager reads the same, where a click on half a wrapped URL used
      to open half of it
- [x] The terminal: ratatui cells cannot hold a hyperlink, so the
      frame draws as ever and the link cells are written again over
      it inside OSC 8, through ratatui's own `Backend::draw` so each
      keeps its style, the cursor saved and restored around it. The
      rows of one URL share an OSC 8 id. A URL with a control char in
      it stays plain. `[ui] hyperlinks = false` for a terminal that
      prints the sequence
- [x] `urls` (Ctrl+B in the pager, urlview's customary key; unbound
      in the index, where Ctrl+B is page-up): the message's links,
      headers first, each once. Enter opens one with `[ui]
      url_command` (xdg-open, open on macOS; no shell, `%s` or the
      URL appended), `y` copies it: OSC 52 in the terminal, egui's
      clipboard in the window. Both fronts
- [x] Row-link unit test, a window test, e2e scenario_urls (both
      rows of a wrapped link, the full stop left out, the list, the
      OSC 52 copy, url_command, set hyperlinks=no)

## R92: markdown compose (done, 2.10.0; asked for by name, 2026-09-25)

Goal: from "Beyond mutt", opt-in: a draft written in markdown goes
out as multipart/alternative, the text/plain as typed and a
text/html generated from it, so the reader's client shows the
formatting while a plain reader loses nothing.

- [x] `[mail] markdown` (off by default) and the compose menu's `M`
      for the one draft, in both fronts. The per-draft choice is an
      `X-Rmut-Markdown` header in the draft, so it survives postpone
      and recall and shows under edit_headers; it comes off before
      the message goes anywhere, like `Attach:`
- [x] `compose::body_entity`: text/plain first (flowed if
      $text_flowed), then text/html, quoted-printable because its
      paragraphs are single lines past SMTP's 998. Attachments put
      the pair inside multipart/mixed, PGP signs or encrypts it like
      any entity; batch sends honour the setting
- [x] The html: pulldown-cmark (the html feature alone: it writes
      HTML, it does not render any, so "no HTML rendering engines"
      stands), CommonMark plus tables, strikethrough and task lists.
      Mail stays mail: raw HTML is shown as text, bare URLs become
      links by the pager's own rule (`link_spans`, moved to
      `rmut_core::links`), and the signature keeps its lines rather
      than joining a paragraph or reading its "-- " as a heading
      underline
- [x] Core tests (the renderer, the entity, QP, the header), session
      sends through a recording sendmail, e2e scenario_markdown (M, a
      signed markdown send, a postponed one recalled as markdown)

## R93: the rmut-core review (done, 2.11.0; asked for by name, 2026-09-26)

Goal: act on an outside review of rmut-core, each finding checked
against the code first. The IMAP one ("non-ASCII mailbox names break
SELECT") did not hold: LIST names come back in modified UTF-7, which
is ASCII and round-trips; only showing them decoded and typing a
non-ASCII name remain, left for another round. The cert store read
per connection and the DefaultHasher mbox ids stay as they are.

- [x] Temporary files are private: `rmut_core::scratch` creates each
      fresh (O_EXCL, so never through a planted link or into someone
      else's file) with mode 0600, under a name the clock makes hard
      to guess. The editor's draft, a mailcap `%s` part and gpg's
      detached signature all go through it; they were plain writes
      to a predictable `/tmp/rmut-*-<pid>-<n>`, the draft (the whole
      message) readable to anyone under a 022 umask
- [x] SMTP: the envelope sender, each recipient and the DSN values
      are checked before connecting; one with a CR, LF, space or
      angle bracket (an encoded word in a crafted header decodes to
      one, and mailparse keeps it in the address) would have started
      a second command
- [x] Attachment headers: a filename with a quote, a backslash or a
      non-ASCII letter goes out RFC 2231-encoded (`filename*=utf-8''`)
      instead of breaking the quoted string, and control characters
      in a filename or description become spaces instead of starting
      a header of their own
- [x] mbox: the crash backup is synced before the in-place rewrite,
      and one a failed rewrite left behind stops the next sync with
      its path, instead of being overwritten by the cut-short file
- [x] maildir scan: two stats per message where there were three
      (`unwrap_or` ran the metadata call even with `,S=` in the name),
      and a message another client moved mid-scan is skipped instead
      of failing the whole mailbox open. (2.11.0 took the header
      cache's stat too, which 2.11.1 put back: see there)
- [x] Core tests for each, e2e scenario_private_files (the draft's
      mode as the editor sees it, the RFC 2231 names on the wire)

## R94: the rmut-session review (done, 2.12.0; asked for by name, 2026-09-26)

Goal: act on an outside review of rmut-session, each finding checked
against the code and the IMAP ones reproduced on the fake server
first. Not taken: cutting the socket in `Imap::drop` (the job it
would abort is the sync `q` just sent), and two small ones left as
they are (the sort's lowercase copies, a byte budget for the undo
stack's rewritten messages).

- [x] The IMAP sync applies what it sent and no more. The keys keep
      working while it is out (R55), and a flag changed or a message
      marked deleted meanwhile was written off with it and never
      reached the server; now the job's flags and expunges ride with
      it (`Sent`), and anything else stays pending for the next sync
- [x] `c` (and the browser, the sidebar, notmuch) with changes
      pending on IMAP: the first press did nothing, silently, since
      the sync had only been sent. Now leaving goes ahead once the
      sync is queued: a switch on the same connection lands after it,
      a mailbox opened any other way waits for it before taking over,
      and a failed sync keeps the mailbox open with its error
- [x] Leaving for good: `flush_on_exit` (was `flush_outbox`) winds the
      connection down after the held mail goes. A sync `q` asked for
      behind a new-mail check, and the copies kept in the background,
      sat in the session's queue and went with it; now they go out
      and are waited for, both fronts
- [x] Messages rewritten in place (a label, the threading headers, an
      edit, their undo) go through `maildir::replace_content`: tmp/
      then a rename, so a crash leaves the old message or the new
      one; a plain write truncated first. The notmuch view's links
      are followed to the message
- [x] sendmail gets `--` before the recipients, as mutt passes it
- [x] A draft postponed from an IMAP, mbox or notmuch mailbox with no
      `[mail] postponed` went into that mirror in the cache (or the
      Drafts mirror beside an IMAP folder, which never reaches the
      server). It goes to `~/.local/share/rmut/postponed` now, and
      drafts an older rmut left in a mirror move there on first look
- [x] e2e scenario_sync_while_busy (the fake server's STORE and NOOP
      can dawdle now), scenario_postpone_from_mirror; the e2e
      sandbox gets its own XDG_DATA_HOME

## R95: the rmut-front review (done, 2.13.0; asked for by name, 2026-09-26)

Goal: act on an outside review of rmut-front, each finding checked
against the code and the pager's cost measured first. Not taken: a
kill ring and Ctrl+Y (mutt's line editor has neither; that is
"Beyond mutt"). Left for a round of its own: mutt's `colorN` names,
which want an indexed color in both fronts.

- [x] Line prompts: Ctrl+G leaves them as Esc does (mutt's abort key
      was ignored there), alt+b / alt+f / alt+d are mutt's word
      motions and kill, and any other Alt+letter no longer types the
      letter
- [x] The pager's rows are built once per layout (`RowCache`, kept
      beside the view in both fronts, keyed by the width, the toggles
      and the style) instead of twice a frame and again on every
      motion key: a 20,000-line message cost 33 ms a build, 100,000
      lines 157 ms
- [x] mutt's `bright*` colors parse, as written and as the importer
      writes them (`lightblack` / `lightwhite` were refused)
- [x] The Delete key binds and goes in macros (`delete` / `del`), and
      the importer carries `<delete>`, `<left>` and `<right>`
- [x] The pager wraps by display columns (unicode-width): CJK and
      emoji take two, so their lines no longer run past the edge
- [x] Tab completes the word before the cursor and keeps what
      follows, instead of always the last token of the line
- [x] The pager's %P is mutt's: all, end, or a percentage
- [x] The history file is replaced whole, mode 600, its buckets in a
      fixed order; a hand-edited one loads capped and deduplicated
- [x] The `~=` Message-ID tally runs only when a color rule has one
- [x] Unit tests for each; e2e scenario_prompt_keys (Ctrl+G, Alt+b,
      a bound Delete)

## R96: the rmut review (done, 2.14.0; asked for by name, 2026-09-26)

Goal: act on an outside review of the terminal front end, each
finding checked against the code first. Not taken: Shift+Tab as
previous-new (mutt's is Esc Tab, which rmut has as Alt+Tab, and the
proposed mapping would have gone to the next new message instead),
and the arrow_cursor "clipping" (the index has no `%>` fill; the arrow
takes its two columns, as in mutt).

- [x] A part opened with a mailcap viewer is written under its own
      name inside a fresh private directory
      (`rmut_core::scratch::write_named`: created new, mode 0700, the
      file 0600) and both go with the viewer, in both fronts. It was a
      plain write into `/tmp/rmut-<pid>/`, a directory anyone could
      have made first, at the default umask: an R93 miss
- [x] SIGTERM and SIGHUP leave the way q does (`rmut_front::signals`):
      the mail held for $undo_send and the exit sync still go, where
      the default action dropped them. A second signal ends it at
      once. On SIGHUP the handler puts an empty non-blocking pipe in
      stdin's place: crossterm 0.28 reads a hung-up terminal's
      end-of-file in a loop that never ends. (Waiting with poll(2)
      instead lost keys: crossterm's epoll is edge-triggered.) After
      a hangup nothing is written to the dead terminal (its restore,
      its Drop, a note), which had ended in an abort. The window
      takes both too, through its binary only (a host has its own
      handlers)
- [x] Pager search (n, N) reads the rows from `RowCache`
- [x] Y, N and R answer as y, n and r: in the session's questions (the
      sort question alone reads case) and the fronts' own
- [x] Control characters are kept out of the terminal title
- [x] A line prompt longer than the line scrolls, keeping the cursor
      and a little of what follows it in view (`editor::prompt_line`)
- [x] Core, front and session tests; the window's viewer test checks
      the path the viewer was really given; e2e
      scenario_signals_leave_cleanly (SIGTERM, then the pty closing,
      each with a message held)

## R97: the rmut-egui review (done, 2.15.0; asked for by name, 2026-09-26)

Goal: act on an outside review of the window, each finding checked
against the code and the nvim protocol against a real nvim first.
Every finding held.

- [x] Embedded nvim reads its redraw events where nvim puts them:
      `grid_cursor_goto` is [grid, row, col] (read as row = col,
      col = 0, so the cursor sat in column 0 on the wrong row),
      `default_colors_set` has no grid (the text took the background
      color, the background the special one) and neither does
      `hl_attr_define` (every highlight landed on id 0, from the cterm
      map). The unit test feeds the batches nvim 0.12 sends
- [x] An nvim that exits unclean (`:cq`, a crash) is the editor
      failing, as with any editor: the draft is kept and said so
- [x] Closing the window any way (the title bar, Alt+F4, the window
      manager, a host dropping it) runs the way out: `Boot` flushes in
      `on_exit` and in Drop, so mail held by $undo_send and the sync
      still go. The window's version of R96's SIGHUP
- [x] The parts still open in a viewer are removed on the way out
- [x] Ctrl+C in the terminal the window was started from leaves the
      way q does (`signals::install_with_interrupt`, the window's
      binary only; the terminal keeps SIGINT a key)
- [x] Saving a part opens with `create_new`, in both fronts: the
      `exists()` check read a dangling link as free and the write
      followed it
- [x] Bold moves away from its ground (`embolden`): toward white it
      washed dark text out to grey on a light canvas
- [x] The nvim painter lays out a run of cells in one look as one
      section, not one per cell
- [x] Window tests for the drop and the save; e2e
      scenario_save_part_no_follow

## R98: the workspace review (done, 2.16.0; asked for by name, 2026-09-26)

Goal: act on an outside review of the workspace (CI, release,
tooling, docs), each finding checked first. Every one held.

- [x] The release archive carries the window: `rmut-egui`, its
      desktop entry and its man page beside `rmut`. v2.15.0's asset
      held the terminal binary alone. egui dlopens the display
      libraries (ldd lists libc, libm, libgcc_s), so the runner
      needs nothing more, as CI's just check shows on the same image
- [x] `docs/rmut-egui.1`: the window's options, what it adds (the
      mouse, the menus, zoom, Preferences, viewers, how it leaves),
      the three editors, every `[gui]` key, `gui.toml` and the zoom
      file. Nothing documented `[gui]` before; rmut(1) and the README
      point to it, and the config's `editor` comment names nvim
- [x] `tests/e2e/run.py NAME...` (and `just e2e NAME...`) runs only
      the scenarios with those words in their names
- [x] The harness keeps every rmut a scenario starts and closes and
      reaps them after it, however it ended: a failed scenario's
      rmut lived on to the end of the run. `close()` waits for the
      exit (killing after 3 s) instead of reaping without waiting

## R99: the PGP odds, finished (done, 2.17.0; asked for by name, 2026-10-08)

Goal: what R76 left, plus the outgoing half of protected headers now
that rmut reads them (2.16.8).

- [x] `opportunistic_encrypt` (mutt's $crypt_opportunistic_encrypt):
      the draft's encryption follows whether gpg has a usable key for
      every To/Cc/Bcc recipient, a crypt-hook key standing in for its
      address, an address matched exactly (`<addr>`, not gpg's
      substring match). Rechecked after the editor and on every
      recipient edit, answers cached until keys are imported. A choice
      in the security menu takes over (`o` hands it back), and a draft
      that starts encrypted is left alone, as in mutt. The Security
      line says "(auto)"
- [x] Protected headers going out (`protect_subject`, mutt's
      $crypt_protected_headers_write, on by default as in
      Thunderbird): the address fields and Subject copied onto the
      plaintext's top part, its Content-Type marked
      protected-headers="v1", the Subject outside replaced by
      `subject_placeholder` ("..."). Bcc never goes inside.
      Encryption now always takes the entity path (encrypt_message's
      bytes were the same), so the one place protects every shape
- [x] Ctrl+K extract-keys: application/pgp-keys parts and armored
      key blocks in text parts, read through Session::readable so keys
      inside encrypted mail count, each block one gpg --import, the
      IMPORT_RES counts reported. Esc k mail-key: a key id or address,
      exactly one valid key or an error naming the candidates, the
      export attached as application/pgp-keys under its 0x id, the
      subject offered. Both in the index and the pager
- [x] decrypt-save / decrypt-copy, unbound as in mutt: the copy path's
      decode flag became CopyForm (raw, decoded, decrypted); decrypted
      is the opened message whole, attachments and all
- [x] Postponed drafts keep their security in mutt's X-Mutt-PGP (E, S,
      O), read back on recall, so mutt's own postponed drafts recall
      right too. `postpone_encrypt` stores the draft encrypted to the
      sign key or the From address, the headers left readable for the
      postponed list
- [x] `save_protected_subject` (mutt's $crypt_protected_headers_save):
      the revealed subject written into the header cache entry rather
      than into the message, off by default since it then sits on disk
      in clear
- [x] Tests: listing, export, import, key blocks and protect_headers
      in pgp.rs; the header cache; the importer; session tests with a
      rot13 gpg (opportunistic, the postpone round trip, a protected
      send read back); e2e scenario_pgp_keys_and_copies

## R100: the leftovers (done, 2.18.0; asked for by name, 2026-10-08)

Goal: the small pieces earlier rounds deferred, each with its reason
gone.

- [x] next-tagged / previous-tagged, unbound as mutt leaves its own
      motions of this kind: the nearest tagged message by the same
      wrap_order walk as next-new, without touching last_search. R42's
      note said a "marked" motion should mean deleted; what was asked
      for (2026-10-08) was the tagged set, and deleted stays `/~D`
- [x] `display_filter` (mutt's $display_filter): the pager's body
      through `sh -c`, stdin to stdout, applied where the pager is
      fed (open_message) and nowhere else, so print, a decoded pipe
      and decode-save stay unfiltered as in mutt. The header lines
      stay rmut's, since the pager draws them itself. A failing
      command shows the body unfiltered with an error
- [x] Subscribed-only folders (mutt's $imap_list_subscribed and the
      browser's toggle-subscribed on T): the folder job sends LSUB
      after LIST, the session keeps the set beside the listing and
      updates it on s/u, and folder_candidates filters the server's
      folders by it, INBOX and the configured mailboxes always kept.
      A server refusing LSUB leaves every folder showing, with a
      word when T is pressed
- [x] Attachment delete-entry / undelete-entry: d/u in the menu mark
      a part (a D on the row, the marks held by the session so both
      front ends share them), leaving the menu asks, and yes rewrites
      the file with mutt's own stub (message/external-body;
      access-type=x-mutt-deleted, the part's header fields kept) in
      one undo step. Local maildirs only, like edit-label, and never
      encrypted or signed mail, as in mutt. The pager shows the stub
      as mutt does: "This text/plain (notes.txt) attachment has been
      deleted"
- [x] Tests: without_parts and the stub's rendering in core; session
      tests for the motions, the filter, and the delete/undo/refusal
      cycle; e2e scenario_attach_delete and the LSUB toggle in
      scenario_imap_utf7_folders

## R101: picking files (done, 2.19.0; asked for by name, 2026-10-13)

Goal: attaching a file without typing its whole path. The attach
prompt had no completion and no browser in either front end, though
mutt's file prompts have both.

- [x] Path completion at the file prompts (compose `a` and `n`, the
      attachment menu's `s`), matched against mutt's complete.c and
      enter.c: Tab grows the path to the longest prefix its directory
      agrees on, a `/` after a lone directory, hidden names only once
      a `.` is typed; the session's new `Wants::File` marks the
      prompts, rmut_front::files holds the logic for both fronts
- [x] The file browser (mutt's browser.c with MUTT_SEL_FILE): a Tab
      that changes nothing, or Tab or `?` on the empty prompt, opens
      it where the path points or where it was last left (mutt's
      LastFileDir); `t` tags and leaving with tags attaches them all
      (MUTT_SEL_MULTI), Enter enters a directory or picks a file, `c`
      changes directory; at the one-file prompts the pick fills the
      line instead of answering it; rows clickable in the window
- [x] The window: a Draft menu on the compose menu whose "Choose
      files to attach…" opens the desktop's file chooser through the
      XDG FileChooser portal, spoken over D-Bus with zbus (already in
      the tree through accesskit) instead of rfd/ashpd and the async
      runtime they bring; the call waits on a thread, the answer
      lands between frames. Files dropped on the compose menu attach,
      directories refused. Known limit: winit 0.30 delivers drops on
      X11 only (its Wayland backend has no data-device handling), so
      under a native Wayland window, this machine's GNOME included,
      dropping does nothing until winit takes it up
- [x] Tests: rmut-front unit tests for completion and the browser;
      egui tests for the prompt, the browser and drops; the portal's
      request/response against a stand-in portal on a private
      dbus-daemon; e2e scenario_file_picker

## R102: quitting asks (done, 2.19.1; asked for by name, 2026-10-13)

Goal: a stray q no longer ends the session, and the window's close
button asks what q asks. Departs from mutt on purpose: mutt's $quit
defaults to yes (init.h, and `mutt -D` on this machine says quit=yes),
asked for as the default here anyway.

- [x] `[mail] quit` unset means "ask-yes": "Quit rmut? ([yes]/no)"
      with the default bracketed as mutt shows it; y, n, Enter or
      Esc/Ctrl+G answer, any other key (a second q) leaves the
      question up, as mutt_yesorno; "yes" keeps the old instant quit.
      The muttrc import now writes `quit = "yes"` for a muttrc that
      sets it, ask-yes being the default
- [x] The window's close button (Alt+F4, the window manager) cancels
      the close and asks; a second click waits for the answer; yes
      closes. $quit = no, which makes q do nothing, still asks there
      rather than hold a window open against its own button. SIGTERM
      and SIGHUP leave without asking, as before
- [x] Tests: the session's quit test over the default, the stray key
      and the close button; an egui test for q and the close button;
      the five e2e scenarios that quit with q answer the question

## R103: triage by an outside command (done, 2.20.0; asked for by name, 2026-10-14)

Goal: a digest of the mailbox and proposed marks from an LLM, with
rmut knowing nothing about LLMs. `[mail] triage_command` is any
program reading stdin (`claude -p`, `llm`, `ollama run`); Alt+i
(`triage`, unbound in mutt) runs it, in the background, over the
visible messages.

- [x] Input: a fixed prompt (the answer format, and that the mail is
      untrusted data), the owner's address, then one record per
      message as `=== m<N>` (From, To, Cc, Date, Subject, read state,
      List, Label, the thread's m<N>, and 30 lines / 2000 chars of the
      decoded body, quoting and signature dropped, HTML as text). At
      most `triage_limit` (100); IMAP partials fetched first through
      the same have_bodies path pipe uses
- [x] Output: plain digest lines, and `@flag|read|tag m<N> -- why`,
      `@label m<N> <word>`; any other `@` line, or a reference to no
      message sent, is listed as ignored. No delete, move or send:
      the mail can prompt-inject the model, so the actions are few,
      reversible, and reviewed
- [x] The review screen (rmut-front::triage, drawn by both fronts):
      the digest, then every proposal ticked; t unticks and moves on,
      a flips all, Enter applies, q discards; the window ticks on a
      click and has Mailbox → Triage…, greyed out while
      triage_command is unset. An answer that lands during a menu or
      prompt waits for the index
- [x] Applying: flag/read/tag as one undo step; labels through
      edit-label's writer, local maildirs only (on IMAP they are
      skipped and the note says so)
- [x] Tests: the parser and excerpt; the session round trip over a
      shell stand-in (input, review request, apply, undo, failures);
      the review model; an egui click-and-apply test;
      e2e scenario_triage_command
- [ ] Left for later: moving to folders (a chain of server jobs on
      IMAP; tag then `;s` does it meanwhile), and remembering what
      was already triaged, by Message-ID, so a rerun sends only the
      new mail

## R104: the index marks explained (done, 2.20.0; asked for by name, 2026-10-15)

Goal: the letters in an index row's second column say what they mean
somewhere a user will look. The recipient marks (`+ T C F L`) were
explained only inside the man page's `%Z` entry and two README
asides, and the status letters (`N O r D`) and `!` nowhere at all.

- [x] `?` opens with a legend of the three `%Z` characters (status,
      flag, recipient) above the keys, in both front ends, since both
      draw `Keymap::help_lines`
- [x] Docs: a table under The screen in the README, the status and
      flag characters in the man page's `%Z` entry, and the KEYS
      intro pointing at the legend
- [x] Tests: help_opens_with_the_index_marks, and scenario_config
      checks the legend on its `?` screen

## R105: replies mark what they answer (done, 2.20.1; asked for by name, 2026-10-15)

Goal: a message shows `r` once you have replied to it. rmut read the
Answered flag (the server's, or a maildir's R) and drew it, but never
set it, so only mail answered from another client ever showed `r`.

- [x] A send that goes out marks Answered on the messages its
      In-Reply-To names, found by Message-ID in the open mailbox: a
      recalled draft marks its original too, and a reply sent after a
      change of mailbox marks nothing it cannot see. A failed send
      marks nothing; a read-only mailbox is left alone. The next sync
      writes the mark (IMAP `\Answered`, maildir `R`, mbox `A`), as
      every other flag change
- [x] Docs: the marks under The screen in the README, `r` in the
      man page's `%Z` entry
- [x] Tests: a_sent_reply_marks_the_original_replied (failed send,
      then sent, then on disk after sync); scenario_reply_text syncs
      and looks for the R flag

## R106: headless export (done, 2.21.0, --no-body 2.22.0; asked for by name, 2026-10-22)

Goal: the messages a pattern finds, written out as records another
program can take further, with no TUI. The digest itself stays
outside, as in R103: `rmut --export '~b invoice ~d <30d' | claude -p
"..."` is the whole integration, and rmut knows nothing about LLMs.

- [x] `rmut --export PATTERN [-f MAILBOX] [-o FILE] [--format
      jsonl|md]`: the mailbox opens as it would for reading
      (maildir, mbox, IMAP), read-only, the pattern applies as a
      limit does (a plain `~b` answered by the server on IMAP), and
      every match goes out in the index's sort order. `all` (or `~A`)
      takes everything. `-e` applies config commands first, as in
      send mode. Nothing is written to the mailbox: no flags, no
      sync, and IMAP bodies are fetched with BODY.PEEK. A term read
      locally on IMAP (`~B`, a regex `~b`, a search the server would
      not answer) fetches every header-only body first: the
      interactive limit can miss those, an export must not
- [x] The whole folder: a huge IMAP folder's first open mirrors the
      newest 500 headers and leaves the rest to the TUI's background
      backfill, which export never runs, so `all` stopped at 500.
      Export fetches that tail itself (`Remote::fetch_headers`),
      reporting a failure rather than a short file
- [x] Bodies in batches: FetchBodies asked one message per round
      trip, ~40 ms each even on localhost, minutes for an INBOX.
      `Remote::fetch_bodies` asks 50 at a time (520 messages: 0.9 s
      against 20+), and the TUI's triage, tagged pipe and print
      fetches go through it too
- [x] One bad message does not fail the export (2.22.1): reading and
      converting a body runs guarded (an error or a panic), and the
      record goes out with an empty body and an `error` key, plus a
      warning on stderr
- [x] `--no-body` (2.22.0, asked for by name): records without body
      and attachments, and on IMAP no body fetched for them, so a
      whole folder exports from the cache at once; the pattern's own
      `~b`/`~B` still fetches what it reads. JSON leaves the two keys
      out rather than null (a null body reads as an empty message);
      Markdown stops at the header list
- [x] A record: Message-ID, mailbox, file (the cache file on IMAP)
      and UID, the Date header and its Unix time, From, To, Cc,
      Subject, status (unread/replied/flagged), List, Label, the
      attachments' names, and the body: decoded, HTML as text, the
      quoting and signature dropped as for triage, but not cut short
- [x] jsonl (the default): one JSON object per line. md: a heading
      per message, its headers, its body, for reading or for a model
      that prefers prose
- [x] Output: stdout, or `-o FILE`, which only its owner can read
      (it is mail), written beside and renamed over. The count goes to stderr; a bad pattern or a
      body the server would not hand over is an error exit, and no
      file is left half written
- [x] Encrypted mail is not decrypted: export never runs gpg, so
      nothing leaves encrypted that was not already readable
- [x] Docs: the usage text, the man page, the README (Command line,
      and a pointer from Triage)
- [x] Tests: export's JSON and Markdown; the session's
      export_writes_out_what_the_pattern_finds (records, quote and
      signature dropped, all, nothing, a bad pattern, no file
      renamed); e2e scenario_export over a maildir and over the fake
      IMAP server, which now answers UID SEARCH BODY (a server-side
      `~b`, bodies fetched with PEEK, no STORE, a `~B` finding a
      message whose body was not cached)
- [ ] Left for later: `[[digest]]` presets naming a mailbox, a
      pattern, a command and an output, run by `rmut --digest NAME`
      from a timer; a semantic limit, where the command answers
      with Message-IDs and the index narrows to them

## R107: copying to the clipboard (done, 2.23.0; asked for by name, 2026-11-27)

Goal: a message's text onto the clipboard without a pipe to `xsel`,
in both fronts, which differ only in the clipboard: OSC 52 in the
terminal, the window's own in egui. What is copied is shared
(`rmut_front::copy`).

- [x] `copy-body` (pager `y`, index unbound since `y` is mutt's
      mailbox list): the body as the pager shows it, decoded and
      HTML as text, without the `[-- ... --]` notices and the blank
      line each leaves; CRLF made LF
- [x] `y` on the attachment menu: a text part decoded in its charset,
      text/html rendered; anything else refused (s saves it)
- [x] The window: a drag over the pager text and Ctrl+C copy that
      (egui's own label selection); a right click on the text opens
      Copy body, Select page and Copy (Ctrl+C) for the selected page,
      the rows on screen rejoined into the lines they show (each row
      remembers what its wrap added and dropped); the index's row
      menu gains Copy body
- [x] Not done: Copy in the menu for a dragged selection. egui 0.36
      resets that selection to a caret on any button press over the
      text, the right one too, and keeps it private; Ctrl+C covers it
- [x] Tests: rows_text over markers and smart wrap, body_text, the
      egui y paths, the pager menu, the drag and Ctrl+C, the row
      menu; e2e scenario_copy for the OSC 52 path

## Code health (proposed, 2026-12-01)

Goal: pay down what the code guide written on 2026-12-01 found,
without changing what rmut does, except where what it does is a bug.
Rounds R108 to R115, in order; each ships on its own.

Where it stands, counted at 2.23.0. The code is careful at the
edges: 19 `unwrap()` and 18 `expect()` outside tests in 57k lines,
default clippy clean, 591 unit tests and 101 e2e scenarios. The debt
is size by accretion:

    rmut-session/src/lib.rs   6444 lines   Session: 69 fields, 32 pub
    rmut-egui/src/app.rs      4034 lines   Gui: 45 fields
    rmut-core/src/muttrc.rs   3940 lines   State::set 743, to_toml 689
    rmut/src/app.rs           3886 lines   one #[test] in the crate
    rmut-egui/src/paint.rs    1685 lines   draw 700

The two `App`s copy behaviour rather than share it, and the copies
have drifted: the window's pager Delete, Undelete, Flag and
ToggleNew lack the terminal's part-view refusal, and HalfDown is
`page / 2` in one and `(page / 2).max(1)` in the other.

Decisions, made going in:

- **Behaviour stays put.** Only R108 changes behaviour, and each of its
  items is a bug. From R109 on, a round that changes a test's
  expectation is wrong. `just check` passes after every commit.
- **No new dependencies.** Hand-written `Display`/`Error` instead of
  thiserror, `macro_rules!` instead of strum. That matches the rest of
  the tree: regex-lite, no async runtime, hand-written parsers.
- **Mechanical before semantic.** R110 splits files with no other
  change, so the type and sharing rounds after it review as small
  diffs. Do it when no other session has edits in flight in those
  files.
- **Left alone:** `match b { true => .., false => .. }` (house style,
  57 sites), the hand-written parsers, threads over async,
  `Result<_, String>` in parsers whose message is the status line,
  `Mutex::lock().unwrap()`, and clippy pedantic as a whole (1489
  warnings; only the lints named below get turned on).
- **Releases:** R108 is 2.23.1. The refactor rounds go out as patch
  releases when they land, since no behaviour changes.

## R108: the defects (done, 2.23.1)

Goal: the bugs the guide found, each with a test that fails first.

- [x] SMTP reply code: `smtp::expect` slices `line[..3]` from a
      server line; a multibyte char across byte 3 panics the sending
      thread. Use `line.get(..3)`; test on the fake server with a
      reply such as "2€0"
- [x] `~z` sizes: `n * scale` overflows (panics in debug, wraps in
      release) on `~z 20000000000G`. Use `checked_mul`, with the
      usual "~z wants a size like 100K" error
- [x] Window pager in a part view: refuse Delete, Undelete, Flag,
      ToggleNew (and check Tag) the way the terminal does, with "Not
      available in this menu."; a kittest each. HalfDown and Down
      clamps made to match the terminal. R111 then removes the copy
      this fixes
- [x] muttrc import: `quote()` escapes only `\` and `"`; a control
      character in a value writes an invalid config.toml. Quote with
      `toml::Value::String(..).to_string()`; test with a tab and ESC
- [x] Keymap overrides: `with_config` walks a `HashMap`, so when two
      actions are bound to one key, which wins changes from run to
      run. Walk the names sorted, and warn "x and y both bound to K;
      y wins"
- [x] notify-send: each notification's `Child` is dropped unreaped,
      one zombie per notice until exit. Reap it on a thread the way
      `lib.rs` already does (`thread::spawn(move || child.wait())`)
- [x] `Imap` drop: closes the job channel and joins without cutting
      the socket, so switching mailboxes mid-job blocks the UI until
      the I/O timeout. `cutoff.cut()` before the join
- [x] Password cache: `CACHE` stays locked while `password_command`
      runs. Kept as it is: the lock is what stops two threads (the
      open, the IDLE watcher, the backfill) from running
      `password_command` for one account at once, which would be two
      passphrase prompts. A wait behind another account's prompt is
      the price; a lock per account would remove it if it ever shows
- [x] BEL: `notify` writes `\x07` to stdout from the session, under
      the window too (and into a script's stdout). Now
      `NoticeSink::bell()`, silent by default, rung by the terminal's
      sink. (Not `Request::Bell`: $beep is on by default, so every
      error would queue a request, and batch mode drains none.) Found
      on the way: the terminal's sink rang on errors as well, from a
      copy of $beep taken at startup, so an error rang twice and
      `:set beep=no` never silenced it
- [x] `is_connection_error` matches the text "server closed the
      connection". Return `io::Error` with kind `UnexpectedEof` from
      `fill()` so the existing `downcast_ref` catches it
- [x] Tests: chooser.rs sets `DBUS_SESSION_BUS_ADDRESS` with
      `set_var` while other tests read the environment. Hand the
      address to the zbus builder instead, and kill the dbus-daemon
      from a guard's `Drop` so a failed assert does not leak it.
      `remote.rs`'s `with_cache_home` gets the explicit-path `_at`
      treatment for the same reason (`Remote::open_in`; the 14 IMAP
      tests no longer queue on one lock: rmut-core's suite 2.3 s ->
      0.5 s)
- [x] Left over, for R114: rmut-egui's mailcap tests still `set_var`
      `MAILCAPS` (4 sites, under their own lock, racing the tests that
      read the environment). The session finds mailcap files only
      through the environment; a config or session field for the list
      would let the tests hand it in. Done after 2.27.0 (missed when
      R114 closed): the session reads `$MAILCAPS` (or mutt's list)
      once at open into a list of its own, `mailcap::load` takes the
      list, and `Session::mailcap()` is what both fronts' viewers and
      the compose menu read; `set_mailcaps` hands a test its file and
      rebuilds the auto_view commands from it. The four window tests
      do that, their lock and their `unsafe` blocks gone, and a
      session test holds the list for viewers and auto_view alike

## R109: lints and hygiene (done, 2.24.0)

Goal: the checks that stop the next drift, and the small unsafe and
dependency cleanups.

- [x] e2e in parallel: `run.py -j N` (and `just e2e -j N`) runs the
      scenarios N at once, each in a process of its own, the CPU count
      by default, with a 300 s limit per scenario. 102 scenarios: about
      4 min one after another, 34 s at -j 8, 22 s at -j 16, all green
      on repeated runs. `just check` and CI get it as they are

- [x] `[workspace.lints]` holding the policy in one place, `[lints]
      workspace = true` in each crate; `resolver = "3"`;
      `rust-version` set to the toolchain in use. Set to 1.95
      instead, egui 0.36's own minimum, with the workspace checked on
      it; the table's first lint is `undocumented_unsafe_blocks`
- [x] The terminal's `run_pager_action` gets
      `#[deny(clippy::wildcard_enum_match_arm)]` like the window's;
      its two `_ => {}` arms become explicit (scroll actions in one
      helper returning whether it handled the action). Done as a
      local `Motion` enum: the first match maps the scroll and layout
      actions onto it, the second matches it whole
- [x] The window's two `#[allow(wildcard_enum_match_arm)]`: split the
      Undelete | Flag | ToggleNew arm into three arms over one helper
      (`rmut_front::pager::change_selected`, which the terminal's
      pager calls too)
- [x] unsafe: `libc::isatty` → `std::io::IsTerminal` (3 sites in
      main.rs); `libc::flock` → `File::lock` / `try_lock` (mbox.rs);
      `// SAFETY:` on what remains (signals.rs), and `sigaction`'s
      result checked. pgp.rs's ETXTBSY `26` became
      `ErrorKind::ExecutableFileBusy`, and rmut-core no longer depends
      on libc. 11 unsafe blocks down to 6, every one with its SAFETY
      comment (the 4 MAILCAPS ones say they are only partly sound)
- [x] `webpki-roots` 0.26 → 1.x (0.26 is a shim over 1.0)
- [x] Doc comments on the wrong item: `zoom_path`'s on `is_abort`
      (egui app.rs), a stray line heading `DeleteRules` (session
      lib.rs), `run_file_filter`'s on `enum View`; the "60 s read
      timeout" in remote.rs (now configurable, 30 s default); "behind
      an `Rc`" on the terminal's `MessageLine` (it is `Arc<Mutex>`).
      Found with them: a stray comment on the terminal's `undo_last`,
      `cancel_send`'s "None" on a bool, and 30 rustdoc warnings
      (brackets and angle brackets in prose read as links and tags);
      `just lint` now runs `cargo doc` with warnings denied
- [x] Magic numbers named once in rmut-front: poll seconds (5),
      macro depth (1000), the terminal's bars (3 / 2) shared with
      ui.rs as `content_rows`; the window's luma test (127.5 vs 140
      today: one function), `row_height`, default colors (3 files).
      Done as: `Mail::poll_interval()` in rmut-core,
      `rmut_front::key::{MAX_QUEUED_KEYS, push_front}` (the replay
      both fronts had), `ui::{help_rows, content_rows}` in the
      terminal, and in the window one `luma` with the two thresholds
      named (they differ on purpose: which pole is further, and when a
      canvas counts as light), `paint::{FG, BG}` used by the boot
      screen, Neovim and the preferences dialog, which now calls
      `boot_canvas` instead of repeating it. `row_height` left for
      R110's paint.rs split

## R110: split the big files (done, 2.24.0)

Goal: files a reader can hold, with no change but moves. Each split is
one commit, with `git diff --stat` showing only moves and `use`
lines.

- [x] rmut-session lib.rs into `impl Session` blocks in child modules,
      the way ask.rs, drafts.rs and function.rs already are:
      `network.rs` (polling, deferred, the job plumbing), `undo.rs`,
      `threads.rs` (sort, thread index, search), `sync.rs`,
      `folders.rs`, `copy.rs` (copy, pipe, bounce), `outbox.rs`,
      `postponed.rs`, `send.rs` (send, attachments), `util.rs` (the
      free helpers). lib.rs keeps the types and the open/switch
      lifecycle. Done: 6444 -> 1886 lines, the rest in network, marks,
      index, sync, folders, copy, reading, identity (not `compose`,
      which lib.rs imports from rmut-core), outbox, postponed and send,
      each `use super::*`; moved private methods became pub(crate),
      since a method is private to the module it is defined in. Checked
      as a pure move: the same lines, give or take headers and two
      signatures rustfmt re-wrapped. The free helpers stayed (their
      public paths are rmut_session::name)
- [x] rmut app.rs into `app/{pager,attach,compose,prompt,folders,
      external}.rs`, one `impl App` each. Done: 3886 -> 1249 lines,
      plus `query` (query menu, URLs, clipboard) and `commands` (the
      `:` line); `composing`, not `compose`, which app.rs imports.
      Moved private methods are pub(super), their old reach exactly.
      The empty `mod tests {}` went
- [x] rmut-egui app.rs the same way (`editor`, `compose`, `pager`,
      `prompt`, `prefs`). Done: 4034 -> 1488 lines, into attach,
      external (terminal, viewers, editors, Neovim), composing (with
      the chooser and dropped files), query, prompt, folders, pager
      and prefs; app.rs keeps the types, the keys' entry, the
      FrontOp dispatch and the frame loop. Public methods stay public
      to hosts (a method's visibility is its own, not its module's)
- [x] paint.rs's 700-line `draw` into one `draw_<mode>` per arm,
      like `draw_index` and `draw_pager` already are. Done: 700 -> 216
      lines (the bars, the sidebar, the dispatch); `draw_help`,
      `draw_nvim`, `draw_builtin_editor`, `draw_compose`, `draw_list`,
      `draw_attach`, `draw_triage`, `draw_files`, `draw_folders`, and
      the two dialogs as `draw_prefs` and `draw_about`
- [x] paint.rs's two `#[allow(too_many_arguments)]` go: a `PageGeom {
      area, text_bottom, page, scroll }` and a `TextLook { base, size,
      mono }` passed instead

## R111: one pager, two fronts (done, 2.24.0)

Goal: what both front ends do to the session lives once in rmut-front,
tested there; each front end keeps drawing and I/O. The pattern is
`copy.rs` and `triage.rs`, already shared.

- [x] Pager actions that change messages (Delete, Undelete, Flag,
      ToggleNew, Tag, and the step to the next message after them) as
      one `rmut_front::pager::apply(session, action, in_part_view) ->
      PagerEffect`; both `run_pager_action`s call it. The part-view
      refusal moved into it, and the steps (j/k, and paging past the
      end) share `pager::step`
- [x] Scroll arithmetic (Down, Up, HalfDown, HalfUp, Top, Bottom)
      as one function over `(scroll, page, max)`: `pager::scrolled`
      over a `Scroll` motion, PageDown and PageUp included
- [x] Moved whole: `editor_command(config)` (the $VISUAL/$EDITOR/vi
      lookup, 4 copies: `Mail::editor_command`), `compose_header_lines`
      and `compose_entries` (`rmut_front::compose::{header_lines,
      entries}`), `view_compose_entry_with` (`compose::view_entry`,
      returning what to show; `run_file_filter` and `View` came with
      it, the attachment menus use them too), `bind_command`
      (`keymap::bind`, now unit-tested). Left in each front:
      `file_tab_complete`, front state over the shared `files::tab`,
      and `pager_search_step`, prompt and scroll state over the shared
      `search_lines`; moving either would move the state with it
- [x] Terminal init/restore around child programs (5 pairs, each
      `ratatui::init()` stacking another panic hook) as one
      `released(terminal, f)` helper, which re-enters raw mode and the
      alternate screen itself; the three editor runs share
      `run_editor`
- [x] Unit tests for what moved, in rmut-front: the part-view refusal,
      the clamps, the editor lookup order. The terminal crate gets
      `parse_args` table tests (it already takes an iterator), with
      `-h`/`-V` returned as `Parsed::{Run, Help, Version}` instead
      of exiting inside the parser (done: `Parsed` returned, `run`
      prints, and one table test covers joined and apart values,
      send mode, `--`, mailto: and the five refusals). rmut-front
      tests `apply` (every action in a part view, delete onwards and
      out, the list's ends, read-only), `scrolled` and `bind`. The
      editor lookup order is not tested: it would mean setting
      $VISUAL under the other tests, the race R108 took out

## R112: types that say what they mean (done, 2.24.1)

Goal: states the code forbids become states the compiler forbids.

- [x] `enum Quad { Yes, No, AskYes, AskNo }` in rmut-core's config,
      `serde(rename_all = "kebab-case")` plus `FromStr` for `:set`.
      Replaces 8+ string sites in the session that disagree today
      on an unknown value (`!= "ask-no"` vs `== "ask-yes"`). Done for
      the ten quadoptions (quit, postpone, recall, print, include,
      abort_nosubject, delete, abort_noattach, fcc_attach,
      forward_edit): read through `FromStr` (any case, and "ask" as
      ask-yes), a `Slot::Quad` for `:set`/`:unset`/`:reset`/`?`, and
      every reader a full match. A bad value is refused at `:set`,
      and in the config file the file is, as for a bad boolean.
      Found on the way: `set X=no` parses as `unset X`, which put a
      quadoption back to its default (usually ask) instead of no, so
      `:set quit=no` or a folder-hook's `set delete=no` did nothing.
      `unset` on a quadoption is now no, as mutt's parse_set has it
- [x] `Account.auth` the same way (`auth_kind()` parses it at
      runtime now). Done: `Option<AuthKind>` read by serde, so a
      misspelt mechanism is refused at load instead of at the first
      connection, and `auth_kind()` can no longer fail
- [x] `Sig::Good { uid, caveat: Option<KeyState> }` instead of
      "(expired key)" / "(revoked key)" appended to the uid. Done as
      `Sig::Good { uid, key: KeyState::{Valid, Expired, Revoked} }`;
      the pager's wording is unchanged
- [x] Session: `enum Backend { Maildir, Mbox(Mbox), Imap { imap,
      idle, backfill } }` for the two `Option`s that must not both be
      `Some`; `Vec<ThreadInfo>` for the six parallel `thread_*`
      vectors; a named struct for `opened`'s 4-tuple. Done so far:
      `Decrypted` for the tuple; `Vec<ThreadInfo>` (depth, root,
      pseudo, parent, children, members) built in one place, read
      through `depth_of`/`root_of`/`parent_of`, which also ends the
      workspace's last `#[allow]`. And `Backend { Maildir, Mbox(..),
      Imap { imap, idle, backfill } }` for the four fields: the IDLE
      watcher and the backfill can only exist beside a connection now
      (a failed folder switch used to leave the watcher running with
      none). Public API: `Session::mbox` and `Session::idle` are gone;
      `is_mbox()` is what the fronts asked
- [x] `AskKind` split into line and key questions, each matched
      exhaustively; `answer`'s closing `_ => None` goes. Done as
      `LineAsk` (23 questions) on `Ask::Line` and `KeyAsk` (18) on
      `Ask::Key`; the answer carries its token,
      `Answer::Line(LineAsk, &str)` / `Answer::Key(KeyAsk, Key)`, so
      the fronts cannot cross them, and `answer` hands each to
      `answer_line` / `answer_key`, both full matches. Public API:
      `AskKind` is gone and `Session::answer` takes the `Answer`
      alone
- [x] Window: `enum Editor { Terminal(Child), Nvim(Embedded) }` in one
      `Option<(Editor, PendingEdit)>`; `about` / `prefs` / `what_key`
      as `Option<Overlay>`. Terminal: the five `pending_*` fields as
      `Option<TerminalJob>` Done
      for the editor: one `editor: Option<(Editor, PendingEdit)>`
      replaces `editing` and `nvim`, its exit polled in one match, and
      a window test now runs an external editor through a stand-in
      terminal to the compose menu. The overlays and the terminal's
      `pending_*` stay as they are: each is read in one place, and
      the precedence the if-ladders give is the behaviour wanted
- [x] Bool parameters at the worst call sites: `step_message(forward,
      skip_deleted)`, `thread_mark`, `ask_copy_decode`,
      `switch_mailbox(.., read_only)`, `body_entity(.., flowed,
      markdown)` take small enums. Done where the call sites
      read as literals: `step_message(Direction, Landing)` (Next /
      Prev, Any / Undeleted), also rmut-front's `pager::step`;
      `thread_mark` and `thread_targets` take `ThreadScope::{Thread,
      Subthread}`; save versus copy is `CopyOp::{Copy, Save}` through
      `ask_copy`, `ask_copy_decode`, `copy_message`, the `CopyTo` and
      `AppendConfirm` questions and the undo report (`CopyOp::verb`).
      Left as they are: `switch_mailbox(.., read_only)` and
      `body_entity(.., flowed, markdown)`, whose callers pass named
      values (a `LineKind` field, `$text_flowed`) rather than literals,
      so an enum would only rename them; and `tagged: bool`, which
      runs through every operation that takes the tagged set (op_targets,
      pipe, bounce, print, label, copy) and is a round of its own if
      it is worth one
- [x] `NoticeSink::latest` returns `Option<Notice>`, so the
      mutex-backed sinks can answer instead of returning `None`. More
      than a smell: every real sink answered None, so the session's
      five "has anything been said" checks were always "no": a
      failing hook's error lost its "folder-hook:" name, fetch-mail
      wrote "checked for new mail" over the arrival it had just
      announced, other mailboxes' "new mail in" did the same to the
      open one's, the $undo_send countdown overwrote an error every
      tick, and errors from mail sent on the way out were never
      collected for the exit report. Tests for the first two

## R113: one table per fact (done, 2.26.0)

Goal: adding a mutt option or an action touches one place.

- [x] `Config` derives `Serialize` (`skip_serializing_if =
      "Option::is_none"`); the importer fills a `Config` and
      `toml::to_string` writes it. `State::to_toml` (689 lines) and
      the per-section "is it empty" conditions go. Gate: the
      importer's tests and `tests/e2e/muttrc-parity.rc` produce the
      same config, compared as parsed TOML (key order may change;
      that is acceptable). Done: every field leaves itself out when
      it holds its default (`is_default`, and a named predicate for
      the defaults that are not the type's own, held by a test that
      `Config::default()` serializes to nothing); `Quad` writes
      mutt's spelling, $abort_noattach neomutt's "ask". The importer's
      `State` is a `Config` plus what waits for the end (the mailbox
      names, the account) and the comment lists; the output is
      `toml::to_string` of it, 776 lines down to 276 with the account,
      muttrc.rs 3982 to 3348. Found on the way: a muttrc line setting
      what is rmut's default anyway (`sidebar_width = 24`, a port,
      `sent_folder` "Sent", `nouse_envelope_from`) serializes to
      nothing, so those few are pinned and put back, as the e2e
      import scenario wants. The keys now come sorted, and the
      comments that sat by their keys (the format specifiers, the
      [filters] note, the password and token TODOs) are a "notes on
      the settings below" block at the top. A `pager_index_lines`
      past 65535 is skipped as not a number instead of written into
      a config that would not load. Gate held: the 81 outputs of the
      importer tests, the e2e import scenarios and the parity file,
      and 2309 generated ones (each option name `set` knows with
      twelve values, three mixed files), equal as parsed TOML before
      and after, and every one loads
- [x] One option table (mutt name → `Slot` accessor) shared by
      `:set`'s `slot()` and the importer's `State::set`. Done:
      `State::set` keeps the arms that do more than set a field (a
      "satisfied" or "its own way" note for a default, a rename such
      as ts_icon_format or envelope_from, a translated value, a pin,
      the server settings) and hands every other name to `set_plain`,
      which takes the field from `command::slot`; 45 arms went. A
      number that does not parse is still skipped as "not a number"
      rather than clamped the way `:set` does. Found on the way: the
      table already held options the importer never had an arm for,
      so `pipe_decode`, `print_decode`, `pipe_split`, `print_split`,
      `pipe_sep` and `error_history` now import instead of reading
      "no rmut equivalent" (a test holds it). The outputs of the
      2390 muttrcs item one was checked on are byte for byte the
      same. Most of `State::set` (about 740 lines) stays: the notes
      are a table of their own, one reason per option
- [x] A `macro_rules!` generating `PagerAction` and `Function` with
      `name()`, `describe()` and `all()` from one list, so a variant
      cannot be missing from `all()`. Done as
      `rmut_core::named_enum!` (rmut-core's `named` module, with a
      doctest): each variant is one line, `Variant => "name",
      "description";`, doc comments kept. The 53 pager actions and 99
      functions were carried over by script from the old tables, which
      agreed with each other in order and content; `all()` keeps that
      order, the help screen's. `PagerAction::all` is `pub` now, as
      `Function::all` was
- [x] Duplicates: `header_named` (command.rs, muttrc.rs); the
      to/cc/bcc check (3 sites in compose.rs) onto `ADDRESS_HEADERS`
      with `eq_ignore_ascii_case`; `imap::read_line` onto `Conn`'s
      line reader with one `MAX_LINE`. Done: `header_named` lives in
      command.rs and muttrc uses it; the three to/cc/bcc checks are
      `is_recipient_header` over a `RECIPIENT_HEADERS` of their own,
      not `ADDRESS_HEADERS`, which also holds From, Reply-To and the
      rest and would have made a draft with only a From count as
      addressed; `imap::read_line` reads through `Conn::read_line_bytes`
      under one `net::MAX_LINE`, and keeps its cap over the whole
      response across literals (a test holds that; it had none)
- [x] `format_push_string` turned on in `[workspace.lints]` once
      `to_toml` is gone (179 sites today, 98 of them there). Done:
      83 sites were left once `to_toml` went (compose.rs 21, the
      triage prompt 12, pgp.rs and message.rs 8 each, export.rs 7,
      the rest one to four a file), each now `write!` or `writeln!`
      into the String with `std::fmt::Write as _` in scope, `let _ =`
      over a result a String never fails; the four that were match
      arms write in the match instead. No `#[allow]`. Found on the
      way, the item below
- [x] The window's Preferences dialog writes its `[gui]` overlay by
      hand too (`save_prefs` in rmut-egui's `prefs.rs`), a small
      copy of what `to_toml` was, quoting with `{:?}`: Rust's
      escapes, not TOML's, so a control character in a path writes
      a file that does not load. `Gui` serializes now;
      `toml::to_string` of it would do. Done
      as `prefs_toml`: the dialog's own keys only (the rest of `[gui]`
      stays config.toml's, which a whole `Gui` would have shadowed),
      through a `toml::Table`, the size by its f32 digits; a window
      test loads a quote and a control character back

## R114: threads that stop, and the hot paths (done, 2.26.1)

Goal: nothing blocks the UI that Ctrl+G cannot interrupt, and the
obvious waste goes.

- [x] The triage command and the background open keep their
      `JoinHandle`; Ctrl+G reaches triage; a hung `triage_command`
      can be given up on. Triage done: the command starts on the
      calling thread in a process group of its own, the waiting thread
      looks in on it every 50ms instead of blocking (stdout and stderr
      drain on threads of their own), and `Session::abort` (what both
      fronts' Ctrl+G now calls when `abortable()`) gives up on the
      network first and else kills the triage command's whole group,
      since a killed `sh -c` alone leaves its children holding the
      pipes. rmut-session takes the workspace's `libc` for the
      group kill (already in the tree for rmut-front and rmut). A test
      ends a hung `sleep 30` at once. The background open: rather
      than a handle to join, which would only wait out the timeout,
      `Opening` keeps the connection's `Cutoff`
      (`Remote::open_cut`), and Ctrl+G cuts it, so the open fails at
      once and the thread ends with nobody to tell. A cut that lands
      before the socket is connected misses it and the open runs on
      unheard, as before. A test with a server that greets and never
      answers sees its socket closed at once (it stayed open on the
      old code)
- [x] The `imap.blocking(..)` call sites left in the session (4, plus
      export) become jobs on the worker, finishing the migration
      worker.rs describes. Moved to R116, a round of its own: the
      four sites have 17 synchronous callers between them, and the
      timing of every one of them changes
- [x] The window: `terminal_program` probes once and caches; the
      portal chooser gets a deadline, or a second request replaces a
      stuck one. Done: the probe of the
      usual terminals runs once per process (`[gui] terminal` and
      $TERMINAL are still read each time); a chooser request standing
      unanswered for 30 seconds gives way to the next one, which says
      so, and before that the next one is told the first is open. A
      window test holds both; under `cfg(test)` `pick_files` answers
      "no file chooser" rather than put a real dialog up on the
      desktop running the tests (the portal keeps its own test over
      a private bus)
- [x] TLS: the root store loaded once (`OnceLock<Arc<ClientConfig>>`,
      cleared by `set_trust`) instead of on every connection. Done as an
      `Option<Arc<ClientConfig>>` beside the trust settings under their
      one mutex (a `OnceLock` cannot be cleared): built on the first
      connection, cleared only when `set_trust` is handed settings that
      differ (the session hands them over after every `:set`), and a
      failure is not kept. The trust test now also holds the sharing,
      the rebuild and the retry. Found on the way: `MAX_LINE`, added
      in this round, had taken `Conn`'s doc comment; it is back
- [x] net.rs's timeout and trust statics, whose defaults
      `Net::default()` repeats, become one `const` source of truth,
      or an `Arc<NetSettings>` handed to each connection. Done the
      first way: `net::DEFAULT_CONNECT_SECS`, `DEFAULT_IO_SECS` and
      `DEFAULT_SYSTEM_CAS`, which the statics start from and
      `Net::default()` reads
- [x] `apply_sort` uses `sort_by_cached_key` for the lowercased keys
      (it allocates two strings per comparison now); `Vec::remove(0)`
      queues (requests, undo, outbox) become `VecDeque`; the undo
      total kept running instead of re-summed. Done: From, Subject,
      Label and To sort on a key worked out once per message
      (`sort_cached`, stable both ways, `Reverse` for a reversed
      sort); Date, Size and Unsorted still compare in place. The
      requests, the undo stack and the outbox are `VecDeque`s, and the
      stack keeps `undo_marks` as it changes. Tests for what had none:
      a reversed sort keeps ties in place (it passes on the old code
      too), and the undo stack's two bounds and its running count
- [x] Clones only there to satisfy the borrow checker:
      `imap.facts.cache.clone()` passed by reference, config lists
      cloned to loop over them, muttrc's `aliases` moved, not cloned. So far:
      the cache path goes by reference; both sidebars collect the
      mailbox counts from an iterator instead of cloning the list; the
      window's `gui_colored` copies entries, not the whole map.
      `check_other_mailboxes` keeps its clone: its loop calls
      `&mut self` methods. muttrc's `aliases` and `alias_file` move
      out of the importer's state once the TOML is written

## R115: errors as values (done, 2.25.0)

Goal: operations return what happened; the boundary decides how to
say it.

- [x] `deliver` returns `Result`; `flush_on_exit` stops reading the
      error back off the message line (`take_error`). Done: `deliver`
      returns `anyhow::Result<()>`, the failure carrying "send failed"
      as context, the draft handed back as before; its three callers
      say it (the two that report on the message line) or collect it
      (`flush_on_exit`). `take_error` stays for what `wind_down`
      leaves, whose errors come from the jobs it settles. A test holds
      the exit report of a held send that fails
- [x] `deny_readonly` split into a query and the error it reports. Done:
      `Session::writable() -> Result<(), ReadOnly>`, a `ReadOnly`
      error whose words are mutt's "Mailbox is read-only.", and
      `deny_readonly` kept as the stop-and-say wrapper the 14 callers
      use; a test holds both
- [x] `create_folder` / `rename_folder` / `delete_folder` return
      `anyhow::Result<FolderId>` and the caller words the note; one
      formatting (`{e:#}`) instead of `{e:#}` here and `{e}` there. Done
      with `anyhow::Result<String>`, the folder as named (no id type
      exists to give it), and `set_subscribed` the same way; `manage`
      and `on_account` return anyhow errors too, and the terminal
      words "created", "deleted", "renamed to", "subscribed to" and
      prints every failure with `{err:#}`. The texts are unchanged. A
      test holds the local round trip and the three refusals
- [x] rmut-core's network errors: `enum NetError { Timeout, Closed,
      Io(io::Error), .. }` with hand-written `Display` and `Error`;
      `is_timeout` and `is_connection_error` become matches. Done:
      `NetError::{Timeout(io::Error), Closed, Io(io::Error)}` at the
      root of every error the socket gives (connect, resolve, the
      timeouts' setup, read, write, the hang-up), its words the io
      error's own (no `source`, so `{:#}` does not say them twice).
      Found on the way, a bug: `is_connection_error` took any
      `io::Error` in the chain for a dead connection, so a cache file
      that failed to write in the middle of a refresh sent the account
      off to reconnect and run the refresh again. Only a `NetError`
      does that now; a test holds it

## R116: the last waits on the network (done, 2.27.0)

Goal: nothing the user does from the index or pager waits on the
IMAP connection with the screen stopped; the `imap.blocking(..)`
call sites go, finishing the migration worker.rs describes. Each
operation that needs a body it does not have starts the fetch and
resumes when it lands, as copy, pipe, print, bounce, the pager and
triage already do through `have_bodies` and `Again`.

- [x] Reply, group reply, list reply and forward from the index on
      a message whose body is not cached (`continue_setup_with`'s
      `fetch_body`). Done: the setup fetches through `have_bodies`
      with `Again::Compose` (the `ComposeBase` snapshot, the kind, the
      part) and carries on when the body lands; its first question
      goes to the front as the new `Request::Ask`, which both fronts
      hand to `open_ask`. It is the first `Again` that holds the keys
      typed meanwhile, since they answer the question coming, as they
      did when the fetch blocked. A failed fetch says "cannot fetch
      message: ..." as before. `fetch_body` set the message's %l line
      count once the body was in; the background fetches never did,
      so `Pending::Again` now carries the paths it fetched and
      `count_body_lines` does it for all of them (the pager's fetch
      included). An e2e scenario holds the fetch line, the key typed
      ahead and Ctrl+G (on the old code the screen stopped and no
      fetch line ever showed)
- [x] What reads the raw message: list-action (`ask_list_action`),
      the fronts' edit-raw and external view (`full_message_bytes`),
      `op_bytes`, and the URL list of a message not open in the pager
      (`load_view` from the index). Done: `run_function` sends
      list-action, urls, copy-body, resend and edit through
      `selected_body_here` first, which fetches with
      `Again::Function` (holding the keys typed meanwhile) and runs
      the function again when the body lands; what it hands back
      reaches the front as `Request::Ask` or the new
      `Request::Front`, which both fronts hand to `run_front_op`. An
      edit the mailbox refuses is refused before any fetch. The
      window's context-menu "copy body" goes through copy-body
      instead of reading the message itself. `op_bytes` had no caller
      and is gone. The fronts' own reads now find the body on disk;
      they still `settle()` whatever job is in flight first, which
      the last item takes up. An e2e scenario holds urls from the
      index, its fetch line and a key typed ahead for the list (on the
      old code no fetch line showed)
- [x] The folder commands (create, delete, rename, subscribe) as jobs
      whose answer the front words when it lands, instead of
      `on_account` settling and waiting. Done: they return nothing and
      end in the new `Request::Managed(FolderOp, Result<String>)`, at
      once for a local maildir and from the job's `then` for the
      server (keys held meanwhile, as for any job the user waits on);
      the folder list is dropped again when the answer lands, so a
      listing that went out before it is not kept, and
      subscribed-only follows only a subscription that went through.
      The words ("created", "deleted", "renamed to", "subscribed to",
      "unsubscribed from") are `rmut_front::files::managed_note`, for
      both fronts, so R115's split holds: the session says what
      happened, the front says it. The session test takes the
      requests; an e2e scenario with a slow CREATE holds the progress
      line and the note when it lands (on the old code the screen
      stopped and no progress line showed)
- [x] `$trash` on a purge: the UID COPY as a job, the sync going on
      once it answers (a failed copy still stops the purge). Done:
      `trash_deleted` hands the server's copy back as a job instead of
      settling and waiting, and `sync` starts it with the new
      `Pending::Trash { purge }`; its answer runs the rest of the sync
      (`sync_trashed`), or says "trash failed: ...; nothing purged"
      and drops a switch queued behind it, as a failed sync does. It
      holds the keys typed meanwhile, so nothing is marked deleted
      between the copy and the purge; Ctrl+G gives up on it and
      purges nothing; `sync_queued` and `wind_down` count it as part
      of the sync, so a purge on the way out or before a switch still
      copies and then purges. A local trash is delivered on the spot
      as before. An e2e scenario with a slow UID COPY holds the
      progress line, Ctrl+G (no EXPUNGE sent), the copy before the
      purge, and a purge on quit with the copy still out (the first
      IMAP test of $trash; on the old code no progress line showed)
- [x] Export's header and body fetches; the last `blocking` goes,
      and with it `settle()` everywhere but the way out. Done, with
      one change of mind: export is `rmut --export`, a command with no
      screen, so its fetches keep `blocking` and its `settle`; that
      wait is the command's whole job. The `settle()` calls were there
      so that a blocking job would not read another job's answer
      (27aa963), so only the ones before a `blocking` stay: `load_view`
      settled ahead of `fetch_body`, which settles itself when it has
      to fetch; `message_bytes` settled always and now goes through
      `fetch_body` (and sets the %l count as it does); `deliver`
      settled for an Fcc append that has since moved to the
      background, so a send falling due while a long job (a backfill)
      was out stopped the screen until it ended (an e2e scenario sends
      a held message with a 20 second fetch out, and fails with that
      settle put back). Left: `fetch_body`
      as the fallback for a read that finds a body missing, which no
      operation a front starts reaches now, and `wind_down` and
      `flush_on_exit` on the way out

## R117: what the second review found broken (done, 2.28.1)

Goal: the bugs a second read of the whole code (six reviewers, one
per area, after 2.27.2) turned up, each checked against the code
before it went in here. Bugs outrank rounds, so this one goes first.
Each fix starts with a test that fails on the old code. Ordered by
harm: hostile input first, then lost or wrong mail, then the screen.

Hostile input:
- [x] mailto: `to`, `cc` and `bcc` keep CR/LF after decoding (only
      the subject goes through `one_line`, mailto.rs), and list-action
      parses a received message's List-* mailto, so a crafted header
      can add a hidden Bcc to the draft. Also: `+` turns into a space
      in the address part (`jane+lists@` breaks), and `Mailto:` in
      any other case is refused
      Done: every address field (the path, `to`, `cc`, `bcc`) goes
      through `one_line` as the subject did, a CRLF folding to one
      space; addresses decode `+` as itself and only subject and body
      keep it as a space; the scheme matches in any case. Two tests
      fail on the old code
- [x] html.rs: a stray `<` with no `>` makes `tag_end` scan to the
      end each time, so `<<<<...` renders in quadratic time when the
      message is opened; quote and list depth are not capped, and the
      prefix repeats per line
      Done: a `Tags` scanner over the document gives up for good on a
      scan that ran to the end (an unclosed comment, a quote hiding
      the rest) and remembers the next `>`, so 400 KB of `<`, `<!--`
      or unclosed quotes renders in well under a second where it took
      minutes; a quote that never closes now stops protecting `>` as
      in a browser. The drawn quote prefix and list indent stop at 32
      levels (still counted, so closing tags match). Two tests fail on
      the old code
- [x] Deep MIME nesting (mailparse recurses without a limit, and so
      do `render` and friends) and a References header with thousands
      of ids (the thread walkers recurse per id) overflow the stack,
      which aborts rather than panics. `envelope` parses the whole
      message just to read headers
      Done: `message::parse` counts how deep the multipart parts nest
      in one pass over the Content-Type headers and closing boundaries
      and refuses past 64 levels, and every whole-message parse in
      message.rs and pgp.rs goes through it; `render` stops at the
      same depth, which covers a chain of embedded message/rfc822
      parts no multipart count sees; `envelope` and `list_actions`
      read only the headers. Threading walks with stacks of its own
      (`subtree_dates` once for all containers, `real_children` and
      `emit` without recursion) and follows at most the 100 nearest
      references, which is also all an envelope keeps. Tests on a 2 MB
      stack: 20,000 levels of either nesting, a 20,000-message reply
      chain and a 100,000-id References; the old code aborted at
      about 1,000 levels
- [x] gpg's status lines share stderr with its diagnostics
      (`--status-fd 2`), the SigSpoof pattern; the first verdict line
      wins when there are several signatures
      Done: gpg writes its status lines to a private scratch file of
      their own (`--status-file`, removed however the run ends), so a
      status-looking line among the diagnostics is only a diagnostic;
      of several signatures the worst speaks (bad, then unchecked,
      then good). The fake gpg scripts of the core, session and e2e
      tests write status to fd 3, which a short prelude points at the
      file. Two tests fail on the old code
- [x] Server numbers: UIDVALIDITY, UNSEEN and UID are cast from u64
      with `as` (imap.rs), and `last + 1` on UID 4294967295 overflows
      (remote.rs); SMTP `250-` continuations and IMAP untagged lines
      have no total budget
      Done: a UID wider than 32 bits makes its FETCH line unreadable
      rather than wrapping onto another message, a bad UIDVALIDITY
      fails the SELECT, UNSEEN saturates, and `uids_above` has nothing
      past UID 4294967295. An IMAP response is charged against a
      1 GiB budget (lines with 64 bytes of overhead each, literals
      included) and an SMTP reply against the 1 MiB line cap, each an
      error when exceeded. Four tests, three against the scripted
      servers, fail on the old code
- [x] `~d` offsets and format widths (`%999999999999C`) are unchecked
      arithmetic, the class `~z` was fixed for
      Done: `offset_secs` multiplies with `checked_mul` and `ago`
      subtracts with `checked_sub`, an out-of-range offset an error;
      format widths parse saturating and pad to at most `MAX_WIDTH`
      (1024). Tests fail on the old code (a debug overflow panic, and
      a 100 MB index line)
- [x] `alias::append_to` writes a newline in the expansion through,
      so a crafted From can add an alias line that overrides one
      Done: `append_to` refuses a nick that is not one word and turns
      control characters in the expansion into spaces, so what it
      writes is one line; its I/O errors name the file. A test fails
      on the old code (the crafted line took the alias over)

Mail lost or wrong:
- [x] Bounce and forward-as-attachment pass the original through
      `from_utf8_lossy` (compose.rs), so an 8bit non-UTF-8 message
      goes out with U+FFFD in place of its bytes
      Bounce done: `bounce_text` builds bytes and both senders take
      them, so a bounce goes out byte for byte (a test with a Latin-1
      8bit body fails on the old code). Forward-as-attachment and
      attach-message done after: the outgoing message is bytes end
      to end, `mixed_entity`, `sign_entity`, `secure_message`,
      `Held`, the Fcc copy, write-fcc and `rmut -a`'s batch send;
      `smtp_envelope`, `from_address` and `in_reply_to` read bytes.
      Found on the way: `sign_entity` read its entity back with
      `from_utf8(..).expect(..)`, so signing such a message would
      have panicked. A session test (the wire and the sent copy keep
      the Latin-1 byte) fails on the old code, and a core test signs
      an entity that is not UTF-8
- [x] `Again::Copy`, `Pipe`, `Bounce`, `Print`, `View` and
      `ExtractKeys` carry only `tagged`, and on replay act on whatever
      is selected when the body lands: `j` during a slow fetch saves
      (and deletes) or bounces the wrong message
      Done: those operations hold the keys typed while they wait, as
      replies and the index functions did since R116, so the selection
      they replay on is the one they started from; `Again::holds` is
      an exhaustive match now. Opening a message is the exception: it
      only reads, and the screen staying free while a body comes (to
      switch mailbox or send) is what two scenarios hold. An e2e
      scenario copies with `j` typed during a slow fetch, and the old
      code copied the next message
- [x] `purge` survives undelete-pattern, undelete-(sub)thread, undo
      and the pager's `u`, so a later plain delete skips $trash; the
      pager's `d` ignores $flag_safe and $delete_untag (it sets the
      flag itself instead of `DeleteRules::mark`). One `Deletion` on
      `Msg` and one way to delete and undelete
      Done, without the new type: `Msg::undelete` takes the deletion
      and the purge mark off together, and every undelete (the
      function, by pattern, by thread, the pager's) is it; the undo
      stack records `purge`, so undo puts a purge mark back with the
      deletion it restores; the pager deletes through
      `DeleteRules::mark`. A session test and a front test fail on
      the old code
- [x] The IMAP `retry` wrapper says everything it wraps is idempotent,
      but APPEND, COPY and CREATE/DELETE/RENAME go through it: a drop
      after the server took the command duplicates the Fcc or copy
      Done: those go through the new `Remote::once`, which proves the
      connection alive with a NOOP (retried, so a socket gone stale
      over a laptop's sleep still reconnects) and then runs the
      command once; a connection lost under it is the error. Subscribe
      and delete-and-expunge can run twice and keep the retry. Two
      tests against the scripted server fail on the old code
- [x] Cache body writes truncate then write (remote.rs), so a full
      disk leaves a cut message without the partial marker, never
      fetched again; partials go straight into `new/`
      Done: the new `maildir::write_whole` (sharing
      `replace_content`'s tmp/, sync and rename) writes every body, every
      partial and the `.uidvalidity` file of the cache, which are now
      mode 0600 too. A full disk cannot be made in a test, so the test
      holds the way (through tmp/, whole, private), not the failure
- [x] Fcc to an IMAP folder other than the default Sent is treated as
      a local path and fails, with the cause dropped and said as a
      note; `send_draft`'s fcc-hook gets an empty path; a draft whose
      file cannot be read is dropped instead of handed back; with
      $fcc_attach asking, the unreadable question is asked twice
      Done: an Fcc naming a folder of the open mailbox's account goes
      to that folder through the background APPEND (`fcc_to_server`,
      once `fcc_to_sent`), another account's folder is refused as an
      error, and a local Fcc that fails is an error with its cause;
      the fcc-hook reads the draft's own path; an unreadable draft is
      handed back; the $fcc_attach question keeps the answers given
      before it, so neither the unreadable-copy nor the attachment
      question comes round again. An e2e scenario (Fcc by fcc-hook to
      imap:slow/Archive) and two session tests fail on the old code;
      the man page says what an Fcc may name
- [x] `switched()` takes the IMAP backend before `Session::open`, so a
      failed open leaves the old session a `Maildir` over the cache;
      `become_` drops an Fcc APPEND in flight or queued when the next
      mailbox is another account or local
      Done: a mailbox that arrives while this one still has a sync, a
      $trash copy or a background copy out waits in `arriving`, keys
      held, and takes over in `arrive` once the connection is free (a
      failed sync keeps the user here, as before); a read still out is
      cut quietly, as leaving always did. This also ends the screen
      stopping for a sync still out on the way to a local mailbox,
      which `wind_down` used to wait for in place. A failed open after
      a same-account switch puts the connection back and switches it
      back to the open folder before anything else runs on it (no test:
      the new cache cannot be made to fail after the server-side
      switch succeeded). An e2e scenario leaves during a slow Fcc
      APPEND, where the old code lost the copy's note
- [x] next-unread-mailbox goes to `switch_to` without
      `ready_to_leave` in the terminal (FrontOp::OpenMailbox); check
      with a test whether pending changes are lost
      Done with the next item: `Session::leave_for` refuses while
      deleted messages are pending, however the switch was asked for;
      a session test holds it. Unsynced flag changes were not lost
      before (`become_` synced them), only the deletion check skipped
- [x] The window's mailbox switch skips `mark_old_unread` and
      `clear_message_hooks`, so mail stays new and hook settings carry
      into the next mailbox; the terminal marks old before a switch
      that may be refused. One `Session::leave_for` for both
      Done: `Session::leave_for` is the one way both fronts change
      mailbox: refused first while another mailbox is on its way or
      deletions are pending, then $mark_old, the message hooks
      cleared, the flag changes written, the switch. `ready_to_leave`
      no longer queues a second sync when asked twice. A window test
      (new mail left in new/) fails on the old code
- [x] An address picked in the query menu is lost when $recall asks
      first (both fronts fill it into the prompt only if that prompt
      is a line prompt)
      Done: `Session::start_compose_to` keeps the pick as the To: seed
      past the recall question, and the To: prompt of the new message
      takes it; both query menus call it instead of writing into
      whatever prompt came up. A window test fails on the old code
- [x] A raw edit whose temp file cannot be read stores an empty
      message (`unwrap_or_default`, both fronts)
      Done: `Session::finish_raw_edit` is the end of a raw edit for
      both fronts; a copy that cannot be read back is an error and the
      message stays. A session test holds it (the fronts' copies sat
      in their private editor plumbing, which no test reached)
- [x] The window replays queued menu clicks while an editor runs, so
      Reply from the menu bar starts a second editor and drops the
      first one's draft
      Done: `Gui::click` refuses while a program runs for the window,
      with the note a typed key gets. A window test fails on the old
      code
- [x] A panic in the terminal's loop skips `flush_on_exit`: mail held
      for $undo_send never goes
      Done: `App::run` catches the panic, runs the way out (the held
      mail, the history, the exit notes on stderr) and lets the panic
      carry on. No test: the loop cannot be made to panic without
      planting a panic for tests in the binary
- [x] SMTP recipients are deduplicated only when adjacent and
      same-case; Message-IDs made in one millisecond collide; a plain
      part with a line over 998 bytes goes out 8bit
      Done: each address gets one RCPT TO whatever its case and
      position; a Message-ID carries a count after the clock and the
      pid; a text part (in a MIME entity or declared on a plain
      message) with a line over 998 bytes goes quoted-printable. Three
      tests fail on the old code
- [x] Unit tests write header caches into the real `~/.cache` (9,176
      files, 37 MB here): `Session::open` takes no cache base; the
      cache itself is written in place with mode 0644
      Done: `Config::cache_dir` (never read from a file, only set by
      code) moves the cache base, and travels with every session the
      first opens; the header cache reads it through
      `Config::cache_base`, and the session, window and front tests
      open their maildirs with it inside their own temporary
      directories. A whole `just check` now leaves `~/.cache` as it
      found it (it had put back 5,520 files since the morning). The
      cache file is written through `scratch::save_private`, whole and
      private. A session test holds where it goes

The screen and the config:
- [x] SMTP sends and bounces still run on the UI thread with no
      Ctrl+G; the attachments menu fetches with the screen stopped (no
      `selected_body_here` guard on `Function::Attachments`)
      The attachments half done: `Function::Attachments` waits for
      its body like urls and the rest, keys held (an e2e scenario
      fails on the old code). The SMTP half done too: a send and a
      bounce go out on a thread of their own (`send_out` with a
      `Transmission` per message, prepared on the UI thread, and a
      continuation; `deliver` split into the sending and `delivered`),
      one at a time, Ctrl+G cutting the SMTP socket and handing the
      draft back; the way out still sends in place, waiting for one
      out; a mailbox switch waits for a send as for an Fcc. Two e2e
      scenarios: a slow server with the screen answering (fails on
      the old code) and Ctrl+G giving the draft back
- [x] The terminal's cursor stays hidden after Ctrl+Z, `!` and
      $wait_key (`released` does not show it)
      Done: `released` shows the cursor after giving the screen back.
      The paper-cuts scenario now checks the bytes handed over before
      the wait-key line, and failed on the old code
- [x] The attachment, query, URL and postponed lists never scroll: the
      cursor walks off the bottom
      Done: one `first_row` keeps the selection on screen in those four
      and the folder list, and the URL list's OSC 8 links follow the
      rows shown. An e2e scenario (40 links on a 12-row terminal)
      fails on the old code
- [x] `:set sidebar` in the terminal shows it empty until the next
      mailbox change
      Done: the command line refreshes the sidebar when a setting
      shows it, as the window did. An e2e scenario fails on the old
      code
- [x] `set notmuch` parses as `no` + `tmuch`; `set X=no` unsets a text
      option; `:set sort` and `sort_aux` refuse values the config and
      importer accept
      Done: `set_arguments` keeps mutt's `no` prefix apart from a value,
      and only when what follows it is the option (the importer still
      reads both as before, through `assignments`); `X=no` is a value,
      off for a flag or quadoption and the word for a text option.
      `:set sort` takes all eleven orders `parse_sort` reads, and
      `sort_aux` any of them with `last-` in front. Two core tests
      fail on the old code; a session test holds the two sort lists
      together
- [x] An unreadable config (permissions, a directory, bad UTF-8)
      starts with defaults and no warning
      Done: `config::load_from` keeps a missing file quiet and answers
      any other read error with "config ignored (path): why", as a
      broken one already did. A core test holds the three cases
      (`load_default` read the environment, so the old one had no
      test to fail)
- [x] IDLE treats keepalives (`* OK Still here`) as changes, and
      NOOP's `* OK` triggers a full `UID FETCH 1:*`
      Done: `reports_change` picks the untagged lines that say the
      mailbox changed (EXISTS, RECENT, EXPUNGE, VANISHED, FETCH, and
      BYE); IDLE ends only for one, and NOOP classifies only those.
      The NOOP test's keepalive case fails on the old code
- [x] The window: a second desktop notification with the same text
      is never sent; image textures are never released; chooser
      threads blocked on D-Bus leak on retry; nvim `grid_scroll` can
      slice with `left > right`
      Done but the chooser: notices are counted, and
      `new_mail_to_notify` notifies each new-mail notice once, however
      it reads (a window test); the pager's images and the attachment
      viewer's are let go with `forget_image` when they leave the
      screen (no test: egui's loaders do not run headless); the scroll
      moved onto `Grid::scroll`, which clips to the grid and does
      nothing for an empty region (a test). The chooser done after:
      the asking thread leaves its connection and request path in a
      `chooser::Withdraw`, and a retry past the 30 s patience sends
      the portal's Request.Close (no reply waited for) and closes
      that connection, which ends the wait for a Response. A test on
      a private bus, a portal that never answers, fails with the
      withdraw a no-op (the thread stays blocked) and passes now
- [x] OAUTHBEARER's GS2 header does not escape `,` and `=` in the
      user name
      Done: the saslname is escaped (`=3D`, `=2C`) as RFC 5801 has it;
      `Account::secret` matches every `AuthKind` by name and its error
      names the kind configured rather than "oauth". The test's new
      case fails on the old code

## The window, modernized (decided 2026-12-04)

Goal: the window stops being a terminal drawn in egui. It keeps every
key, `$index_format`, the muttrc and the session contract; what
changes is how it looks and what the mouse and eye get. The GUI
decisions above still hold: the window adds what a terminal cannot do,
and nothing it does is reachable only by mouse.

Decisions, made going in:

- **`[gui] look = "modern" | "classic"`, modern by default.** Classic
  is today's window, kept as it is, so nothing is lost for anyone
  who wants the terminal look.
- **`[gui] layout = "split" | "classic"`, split by default:** sidebar,
  index and message side by side, resizable; classic is the index
  replaced by the pager, mutt's way.
- **Fonts bundled: Inter (UI) and JetBrains Mono (index, quotes,
  code),** both SIL OFL 1.1, which allows bundling in MIT software:
  the font files ship unmodified apart from subsetting, with
  `OFL.txt` beside them and in the crate; egui's own fonts stay as
  the fallback for scripts outside the subset.
- **Icons: Phosphor (MIT), vendored as a subset font file,** not the
  egui-phosphor crate: no new dependency, no lock-step with egui
  versions, a few dozen glyphs rather than the whole set. Adding an
  icon means re-cutting the subset; the command is kept in
  `crates/rmut-egui/fonts/README`.
- **The structured index is for the default `$index_format` only:**
  real columns (unread dot, sender, drawn thread lines, subject,
  icons, relative date) built from the same envelope, flags and
  thread data. A format the user set is rendered as written, as
  today; classic renders the default as text too.
- **One `Look`:** spacing, radius, surfaces and semantic colors in one
  place, derived from `[colors]` / `[gui.colors]` so configs keep
  working; presets dark, light, and following the system theme.

## R120: the look and the chrome (done, 2.30.0)

- [x] `Look`: surfaces (canvas, raised, sunken), spacing scale, radius,
      hairline, an accent, semantic roles; dark / light / system
      presets; `[gui] look`; a contrast test (WCAG AA) per preset
      Done: `look.rs`, `[gui] look` and `appearance` (with typed
      readers in config.rs); egui's visuals and spacing are made from
      it, the sixteen terminal colors map onto its roles, and bold
      uses the bold faces rather than a lighter color. Both presets
      pass AA for every text role on canvas and raised surfaces
- [x] Fonts: Inter and JetBrains Mono subset and bundled, OFL.txt,
      egui's fonts as fallback; Phosphor subset as an icon family
      Done, but not subset: fonttools could not be installed here (the
      sandbox refused pip's bootstrap script), so the files ship as
      released, about 1.9 MB; `fonts/README` has the pyftsubset lines
      for when it can be done. Icons are drawn from the Phosphor
      family by name: egui's own icon font sits on the same private
      code points. The window installs its fonts itself (not under a
      host, which keeps its own) and uses the bold faces only once
      egui has them
- [x] The help bar as key-hint chips (keycap style, clickable), from
      the same tables
      Done: `chrome::hint_strip`, each chip one painted widget whose
      accessible name is "key: label" (so "o: Sort" is not the Sort
      menu); a click sends the key
- [x] The status bar as a slim footer: mailbox, then chips for counts,
      sort, limit, read-only, from the `$status_format` fields
      Done, for the index and the pager when `$status_format` is the
      default; a format the user set keeps its text line
- [x] Network work as a thin progress bar at the top edge with a
      Cancel (Ctrl+G) button, instead of a text line
      Done: a sweeping bar over the content, and the footer's right
      end says what is out with a spinner and a Cancel button
- [x] Notes as toasts (bottom right, fading); errors stay until a key
      Done: four seconds, then a short fade; it wakes the window only
      for the fade
- [x] Prompts as a floating command bar: label, the line editor, and
      Tab's candidates shown as a list
      Done: `Complete::candidates` gives the list; up to eight show
      above the line, the current one in the accent
- [x] Dependencies brought up to date along the way (asked for
      2026-12-04): every compatible update, then egui/eframe 0.38,
      ratatui 0.30 with crossterm 0.29, mailparse 0.19 and toml 1,
      each its own commit. ratatui's `Terminal::clear` now asks the
      terminal for its cursor and waits, which ended the program at
      Ctrl+L where nothing answers (scenario_paper_cuts caught it):
      the full repaint clears through the backend instead. Kept back:
      zbus at 5, since zbus 6 dropped the blocking API the file
      chooser is written against, and moving means an async runtime
      of rmut's own

## R121: the index and the reading view (done, 2.31.0)

- [x] The structured index for the default `$index_format`
      Done: `rows.rs` paints each row from the envelope: an unread
      dot, the sender (bold when unread), thread lines (dashed where
      the subject placed it), a folded thread's count, the subject,
      the label as a chip, flag and replied marks, and a relative
      date (`message::relative_date`, tested); the cursor in the
      accent, a tag as a bar. Only a `[[color_index]]` rule colors a
      row; the page is counted in the taller rows. A window test
      finds a row by its accessible name, sender, subject and date
- [x] The reading view: a centered column (about 72 characters), a
      header card (initials, sender, recipients folded, date, subject
      large), quote depth as left bars, attachments as chips, rounded
      inline images
      Done, close to it: the text wraps at 84 columns at most, centered
      (page motion and search use the same width); the header rows
      sit on a raised card, names in the secondary color, From and
      Subject bold; quoted runs get a bar per depth in the look's
      quote colors; part markers are chips with a paperclip; images
      have rounded corners. Not done: initials and a larger subject,
      which would break the pager's row arithmetic (its scroll,
      selection and scrollbar count equal rows); left for a reading
      view that is laid out rather than counted

## R122: layout and finding things (done, 2.32.0)

- [x] `[gui] layout = "split"`: sidebar, index, message, resizable and
      remembered; Enter opens to the right, q returns to the index
      Done: an open message shows beside the index (a resizable
      panel, egui remembering its width), the mini-index above it
      gone; the index stays full width until a message opens, so
      moving the cursor fetches nothing; a part view keeps the whole
      window. A window test clicks another row beside the message
- [x] The sidebar: special-folder icons, unread badges, account
      groups, dropping messages on a folder saves them there
      Done: `chrome::sidebar`; icons by name (inbox, sent, drafts,
      trash, archive, spam), a pill for the new count, account
      headings when there is more than one, and index rows are drag
      sources: a drop saves the message there (mutt's `s`). Tests for
      the icons and the drop
- [x] A command palette (Ctrl+K): every function by name, with its
      description and key; picking runs it
      Done on Ctrl+Shift+P rather than Ctrl+K, which is mutt's
      extract-keys; also in the Help menu. `rmut_front::palette`
      matches words against names and descriptions (a name's start
      first) and shows the keys bound; a capital under Control now
      reads Ctrl+Shift+ wherever keys are shown. Tests in both crates
- [x] Help as a searchable cheat sheet, grouped as the menus are
      Done as a cheat sheet in the key tables' own groups (index,
      pager, macros, patterns): headings, keys on keycaps, what they
      do; the palette is the search. A key line is split at the
      description it ends with, so long key lists do not run into it.
      Outside the index and pager the footer shows mutt's line as
      plain secondary text

## R123: compose and settings (done, 2.33.0)

- [x] The compose menu as a form: header rows edited in place (the
      same prompts underneath), attachments as cards, Send primary
      Done: `compose_view.rs`; a header row opens the prompt its key
      does (a click on Subject is `s`), an empty one says "add…";
      each attachment is a card with its type, size, name sent as and
      description, its inline and delete-after-sending marks as
      toggles (Ctrl+D, u); Send, Edit, Attach, Detach, Postpone and
      Cancel as buttons, each sending its key. `compose::entry_infos`
      gives the rows as data, the text table built from it as before.
      A window test clicks the Subject row
- [x] Preferences as a settings window with a sidebar and a live
      preview
      Done: `prefs_view.rs`, sections Appearance, Reading and Compose;
      the look, the palette, the layout, size and font, with a
      preview painted from the look the choices make; saved to
      gui.toml with the rest (look, layout and appearance join the
      overlay). Found on the way, a 2.30.0 regression: Apply wrote
      the built-in colors into `[gui] background` and `foreground`
      whether or not they were touched, and a canvas set there wins,
      so one Apply (and Save) replaced the modern palette with a flat
      one. The colors are now written only when "my own background
      and text" is on; a window test fails on the old code

## R124: what the modernization left out (done, 2.34.0)

- [x] The screens still drawn the classic way inside the modern look:
      the attachment menu, the postponed / query / URL lists, the
      folder and file browsers, the triage review, the About box,
      the boot screen, and the built-in editor's frame (reversed
      rows, monospace text lines)
      Done: `lists.rs` draws their rows as the index draws its own
      (an icon, a title, a detail, a mark, a right-hand column, the
      cursor in the accent, a tag as a bar) under a heading row: parts
      by type with the delete mark, query answers as name and
      address, folders with the sidebar's icons and their new counts,
      files and directories, triage proposals with a tick box and
      their action in bold. The About box and the boot screen are
      cards (the boot screen computes the look from `[gui]`, so it
      wears it before the session, and installs the bundled fonts
      itself outside a host; `Boot`'s `canvas` became `gui`), the
      built-in editor a sheet under a toolbar whose title names the
      text box for assistive tech (it had no name). Found on the way:
      the postponed, query, URL, attachment and folder lists drew their
      first screenful only, so the cursor could move off the screen;
      they scroll to it now, in both looks (a window test fails on the
      old code). Checked by rendering each screen offscreen
- [x] The structured index drops what the default format showed:
      the recipient mark (+ T C F L, "to me", "a list"), the size and
      line count; and there is no attachment mark (an envelope does
      not know until the body is fetched)
      Done: the envelope reads `attachments` from the top-level
      Content-Type (multipart/mixed, or one part that is not text),
      which an IMAP header has before the body; the header cache's
      decoder is 2, so old caches rebuild once. A mixed body inside a
      signed or encrypted one is not seen: mutt's `%X` needs the
      parts. `index::recipient_mark` and `recipient_meaning` come out
      of the row text, and a structured row paints them (an at sign,
      an arrow, a group; hovering names it), a paperclip, and the
      lines or size in a column where the row is wider than 560
      points; the row's accessible name says both. Tests in core and
      the window fail on the old code
- [x] The palette lists index functions only: not the pager's own
      actions (headers, quoted text, scrolling) nor the window's
      (Preferences, zoom, the file chooser)
      Done: `palette::matches` takes a `Scope` (index, pager, other)
      and the front end's own `Extra` entries, and hands back a
      `Pick`; over a message the pager's actions come first with
      `Keymap::pager_keys`, an index function of the same name not
      listed twice. The window adds preferences, zoom in, out and
      reset (not under a host), about, and on the compose menu, where
      Ctrl+Shift+P now opens the palette, the file chooser. Tests in
      rmut-front and the window; the window's fails on the old code
- [x] Preferences has no Keys section (the proposal had one)
      Done, as a list rather than an editor: the bindings in force
      (index, the pager's own, the window's shortcuts with the
      palette's key), keys on keycaps, narrowed by a search field
      through `palette::matches`; a line says they are the muttrc's
      `bind` and `macro` to change, since the window does not write
      the user's muttrc. A window test filters it
- [x] Progress notes ("fetching…") become toasts like any note, which
      may be noisy beside the busy bar and its footer text
      Done: `Session::progress` gives the progress line, without its
      abort hint, while nothing said since covers it (`note_progress`
      adds the hint itself now); the footer's busy corner shows it
      beside the spinner and Cancel, and no toast is made of it while
      that footer is up. Elsewhere (a status format of one's own, the
      other screens) it is still a toast. A session test holds when
      a line counts as progress
- [x] Checked only headless (kittest renders): the real window on
      Wayland and X11, the desktop's light/dark switch at runtime,
      drag-and-drop from the list to the sidebar by mouse, and the
      fonts' first frame
      Left for a person at a desktop. Since then every modern screen
      was also rendered offscreen (kittest with wgpu, from a scratch
      crate) and looked at; what that cannot show is the list above,
      plus the boot screen's fonts arriving on its first frames and
      the new lists, Keys section and palette under a real pointer
      Done on GNOME 50.1 under Wayland at 125% (2026-12-05), by the
      user at the desktop, with the binary also run there under a
      scratch cache: it found the items below (the wheel over a
      dialog, the quit question, the dividers, the window's size in
      its four turns), each fixed with a test. Not checked: X11, the
      desktop's light/dark switch while running, a drag from the list
      to the sidebar by mouse; kept in "Still open" below
- [x] In the split layout's narrow message pane, a part marker line
      that wraps ("application/zip is unsupported (use 'v' to view
      this part)") is drawn as several chips, the continuations
      starting with `+`, $markers' sign: a marker chip should wrap as
      one (found rendering the R124 screens)
      Done: the chip's first row gathers the continuation rows after it
      on the page (`join_wrapped`: each without the decoration its wrap
      added, with the space the break swallowed), its text wraps inside
      the chip, and the rows it took are skipped; a page that starts
      on a continuation drops its `+` too. The rows are counted as
      before. A window test fails on the old code
- [x] The fonts are not subset (about 1.9 MB); fonts/README has the
      commands once fonttools can be installed
      Done: fonttools installed through uv this time; Phosphor keeps
      the 50 icons look.rs names (489 KB to 13 KB), the text faces
      Latin, Greek, Cyrillic and the common punctuation and symbols
      with their layout tables, since egui 0.38 shapes text with
      harfrust (1.9 MB to 1.1 MB in all). fonts/README has the exact
      commands; a test fails when an icon look.rs names, or a
      character the window writes, is not in the bundled faces
      (checked by adding one that is not)
- [x] README says nothing of the new look; CODE-GUIDE.md has no word
      on look.rs, chrome.rs, rows.rs, compose_view.rs, prefs_view.rs
      Done: the README's "Two faces" says what the window looks like
      and that the classic look is one setting away (and counts 115
      scenarios, not 98); the code guide has "The window's two looks"
      (look.rs, the LOOK thread-local, chrome.rs, rows.rs, lists.rs,
      compose_view.rs, prefs_view.rs, names as the test interface,
      rows counted in the height drawn) and "Where the two looks fall
      short", and its crate table is counted again

- [x] The mouse wheel over Preferences (or About, or the palette)
      scrolled the message or the list under it as well (reported
      2026-12-05): `wheel_rows` asked only whether the pointer was
      inside the list's rectangle
      Done: it also asks that the topmost layer under the pointer is
      the list's own, which a dialog's backdrop or the palette is not.
      A window test fails on the old code

- [x] Preferences had Apply, Save and Close (asked 2026-12-05 whether
      that is what we want): Close dropped edits not yet applied
      without a word, Apply looked kept and was gone at the next
      start, Save did not close, and the live preview had made Apply
      pointless
      Done, as GNOME and macOS do it (option A of two put to the
      user): a change takes effect the frame it is made (`prefs_frame`
      applies when the dialog's values differ from the last applied,
      the section and filter aside), the font and terminal boxes on
      Enter or leaving them; closing (Close, Esc, the backdrop, the
      window going) saves gui.toml if anything changed and only then;
      Reset to defaults and one Close, in both looks. A test never
      writes the user's gui.toml (`prefs_file` is None under test). A
      window test fails on the old code

- [x] The quit question was easy to miss (reported 2026-12-05): the
      close button's "Quit rmut? ([yes]/no):" came up in the bottom
      command bar like any line prompt, far from the button, with no
      dimming, and no mouse could answer it; every one-key question
      was the same, the one place the modern window left a mouse user
      stuck
      Done: `Ask::Key` carries `question` beside mutt's label (built by
      `Ask::key(question, hint, what)`, so the terminal's line is the
      same string), `KeyAsk::choices()` lists each answer (key, words,
      Enter's), `QuitConfirm` and `Security` carry their default and
      opportunistic choice, and the window's own two (`KeyKind`) have
      theirs. The modern look draws a key question as a dialog over
      the dimmed window, answers as keycap buttons, Enter's in the
      accent, a click queuing the key (Shift with it for the sort
      menu's reverse), a click beside it Esc; line prompts keep the
      command bar, the classic look the message line. Tests in the
      session and the window, the window's failing on the old code
      Then, still too small (reported the same day): the dialog is a
      card of its own, 400 to 620 points wide by the text size, a
      question mark and the question in the bold face at 1.4 times
      the text, and buttons of at least eight text sizes wide, a
      yes/no's on the right; the window test holds the sizes
      And then too big (the same day): the middle of the two, 320 to
      480 points wide, the question at 1.2 times the text, buttons at
      least six and a half text sizes wide; the window test now bounds
      the sizes from both sides

- [x] The split layout's divider would not drag (reported
      2026-12-05): the index rows are drag sources (a drop on the
      sidebar saves) and reached into the divider's grab zone, which
      runs the grab radius either side of the hairline, so a grab on
      the line or just inside it started a message drag; only the
      strip outside the panel moved it, and headless tests that
      grabbed there passed. The sidebar's edge, which looks the same,
      was not resizable at all
      Done: `inset_for_divider` stops a resizable panel's contents
      short of the zone (and egui's interact radius), the panel
      keeping its width; the sidebar is resizable too, starting at
      `[sidebar] width`. Window tests find each divider as a hand
      does, where the resize arrows show, grab its inner end over the
      rows and drag; both fail on the old code

- [x] The window opened at 980x640 every time (asked 2026-12-05: can
      it remember its geometry, and check it fits the display?)
      Done: `geometry.rs`; the size it closed at (in the desktop's
      logical points, not egui's, which move with the zoom; a
      maximized window's from before it was) and whether it was
      maximized go to ~/.cache/rmut/gui-geometry when it closes, and
      the next run opens so; the first frame that knows the monitor
      shrinks a window that would not fit it to 95% of it, once.
      Position is not kept: Wayland lets no window read or set one,
      egui knows the current monitor's size but not where it sits, so
      a remembered place could be off every screen, and GNOME's
      guidelines leave placement to the window manager. eframe's own
      persistence would want ron, a new dependency. `rmut_egui::Window`
      wraps `Boot` for the binary; a host keeps its own window. Unit
      tests with made-up viewport info
      Then (asked the same day): a first run, nothing remembered,
      takes four fifths of its monitor up to 1680x1050 (the request
      before the first frame is 1280x800, no longer 980x640);
      Preferences, Appearance, has a Window row (width and height,
      Default and Fill screen), taking effect at once and remembered
      as a dragged size is, not in gui.toml; hidden under a host.
      Window tests: the binary's `Window` fits a remembered size too
      big for the monitor, and the row asks the window for its size.
      Neither test nor test build writes ~/.cache/rmut/gui-geometry.
      Position under Wayland waits on GNOME offering
      xdg-session-management (50.1 does not) and winit using it
      (0.30.13 does not; set_outer_position is a no-op there)
      Then, under Wayland, nothing was remembered at all (reported the
      same day: a size set in Preferences was gone on the next run):
      the tracker read the size from egui's `inner_rect`, which
      egui-winit fills only from `inner_position()`, an error on
      Wayland, so it was never there; nothing was saved, dragged or
      typed, and the fit never ran. The unit tests made the rect up,
      as X11 has it. `Tracker::observe` takes the frame's own size;
      the window test runs with no `inner_rect`, as Wayland has it,
      and fails on the old code
      And then a size was saved but not granted (reported the same
      day: Fill screen, quit, and the next run as small as before):
      eframe's `clamp_size_to_monitor_size` held the opening size to
      the largest monitor as winit has it before a window exists,
      physical size over the output's whole-number scale, and under
      fractional scaling that scale is rounded up: 2560x1440 at 125%
      read as 1280x720, the cap on every restored size. Found by
      running the binary on the desktop with a scratch cache and a
      trace. The builder turns the clamp off; the first-frame fit,
      by the window's real scale, does the job, now with a point's
      grace for sizes rounded through the file. Fill screen became
      Maximize, a real maximize, remembered as one; GNOME's
      auto-maximize makes a nearly full size come back maximized
      anyway. Tests: the builder opens unclamped, the fit takes a
      rounded size, Maximize maximizes; checked on the desktop
      (1700x1000 and 1638x922 back as saved, 1946x1094 maximized)
      Then: maximize, restore, quit, and the next run came back
      maximized; and numbers alone were lame (reported the same day).
      The fields had taken 1800x1200 on a 2048x1152 screen, and GNOME
      maximizes a window that opens past (or nearly at) the screen;
      the fit only looked at windows not maximized. Now the tracker
      starts from the saved size, and a window the desktop maximized
      while the saved state says it was not is un-maximized and then,
      on the first frame that says it is free (asked with the
      un-maximize, GNOME's own restore overruled it: traced on the
      desktop, 1800x1200 came back as 1823x1215), given its size,
      fitted. The size is two sliders with their numbers, capped at
      the room the fit allows, taken by the window when let go, so
      the dialog does not move under the pointer. Tests for the two
      steps, the cap and the sliders; checked on the desktop (1800x1200
      back as 1800x1094, 1946x1094 as itself, neither maximized)

## R125: from daily use (done, 2.35.0)

Goal: the paper cuts reported after 2.34.0, as they come.

- [x] A tag-prefixed function says how many messages it will take
      Done: `;` puts `Tag- (3 messages)` on the message line, and the
      prompts behind it count again: `Save 3 tagged messages to
      mailbox:`, the same for copy, decode and decrypt, pipe, bounce
      (and its confirmation), print and label. The count is the
      whole tagged set, limited-out messages included, since that is
      what the function takes (found on the way: a tag hidden by a
      limit is easy to forget, and the count is what shows it).
      Without the prefix the prompts read as before. A session test
      holds every label, failing on the old code; the tag-prefix e2e
      scenario expects both lines on the terminal

## The window, on par with Thunderbird (proposed, 2026-12-06)

Asked for by name: what a window as good as Thunderbird would take.
Five reviews (the window today, Thunderbird 128 to 154, the layers
under the screen, HTML and rich text in egui, the desktop) found
three walls in front of most of it: one `Session` per process (one
mailbox, one IMAP connection with one job in flight, unread counts
for the open account only); a pager counted in equal rows, so nothing
laid out (HTML, a header area, images at their size) fits it; and
the plan's own "HTML engine rejected" and frozen "Beyond mutt". The
terminal stays mutt; this is the window going past it, picked up a
round at a time, only as asked.

- [x] T0: the cheap gaps (R126)
- [x] T2: a quick filter bar (R127)
- [ ] T1: a layer above the session (L): one shared context (config,
      aliases, outbox, drafts, PGP cache), a manager per account
      owning its connections, IDLE on each account's inbox and STATUS
      on the rest; live unread counts on every folder of every
      account (the terminal's sidebar gains them too); move and copy
      across accounts (today "can only save to a folder of the open
      account"); a hook for rules on arrival
- [ ] T3: a pager that lays out (L): blocks of their own height in
      place of counted rows, selection and scroll rebuilt over them; a
      header area with initials, expandable recipients and the reply
      and archive buttons. The terminal's pager is untouched
- [ ] T4: HTML mail, a safe subset (M, after T3): sanitized and laid
      out by egui (paragraphs, headings, emphasis, links, lists,
      quotes, simple tables, inline colours, cid: images); remote
      content blocked behind a bar, with a per-sender allow list; the
      text conversion stays the fallback and the terminal's. Blitz
      behind a feature only if newsletters still read too plain;
      never a webview (on Wayland it cannot sit in the window)
- [ ] T5: tabs and a compose window (M to L, after T1): a folder or
      message in a tab, restored at start; compose in a viewport of
      its own; unified Inbox, Sent and Drafts
- [ ] T6: compose like a GUI (M): recipient pills with completion as
      typed; a Markdown-backed rich editor with a toolbar, sent as
      text/plain plus HTML through pulldown-cmark, still editable in
      nvim; a forgotten-attachment reminder
- [ ] T7: setup and secrets (L): a wizard (autoconfig URLs, Mozilla's
      ISPDB, DNS SRV, then guessing and probing), passwords in the
      Secret Service, OAuth by loopback redirect (Microsoft first;
      Gmail's verified client ID is policy more than code), account
      pages in Preferences
- [ ] T8: organising (M): archive by year or month on `A`, an address
      book that collects, a rule editor over patterns and actions,
      junk by the server's spam headers
- [ ] T9: a desktop app (M to L): one instance, a mailto: handed to
      the running window (focus needs the activation token eframe
      drops), print through the portal with a PDF of rmut's own, an
      app id, icon, AppStream and Flatpak; a tray and running in the
      background last, as they need a separate checker process
- Not proposed: full-text search over every folder (a persistent
  index means SQLite or tantivy); server SEARCH across folders and
  notmuch are the light stand-ins. Nor a learning junk filter,
  S/MIME, calendar or chat

## R126: the window's cheap gaps (done, 2.36.0; asked for by name, 2026-12-06)

Goal: T0 of the Thunderbird proposal, the parts worth doing whatever
comes after.

- [x] Inline images and the image view decoded PNG only: the `image`
      crate decodes the formats its features name, and egui_extras
      named png alone, so a JPEG photo showed as its marker
      Done: `image` with png, jpeg, gif and webp (all pure Rust; the
      crate's own allocation cap stays). A GIF shows its first frame.
      A window test decodes one of each, failing on jpeg with the old
      build
- [x] Screen readers got nothing: eframe was built without its
      `accesskit` feature, so the accessible names the rows and
      buttons carry reached only the tests
      Done: the feature is on; it rides on the zbus 5 the window
      already has, no async runtime. Not checked with Orca: the
      desktop here has accessibility off, and turning it on is the
      user's to do
- [x] The window as the desktop's mail handler: `rmut-egui mailto:...`
      was refused, and the desktop file named no scheme
      Done: a mailto: URL where the mailbox goes starts its draft over
      the mailbox that would open without it (or the one named), as
      the terminal does; the desktop file has `MimeType=
      x-scheme-handler/mailto;` and `%u`, and `just install-desktop`
      keeps both. Each link starts a window of its own until T9's
      single instance. Tests for the parse and for the draft at start
- [x] New-mail notices ran `notify-send`, text only
      Done: org.freedesktop.Notifications over zbus (`notify.rs`, on
      threads of its own), naming up to three arrivals by sender and
      subject, with Open (the window forward, on the first arrival)
      and Mark read (those arrivals only, one undo step); a newer
      notice replaces the last. The session keeps the arrivals of its
      last announcement (`take_arrivals`, `mark_arrivals_read`).
      Found on the way: an arrival seen while the window had focus
      was announced later, once focus moved away; it no longer is.
      Tests: the session's marking, the window's notice and buttons,
      and the D-Bus exchange against a fake daemon on a private bus.
      `notify-send` stays the fallback without a session bus

## R127: a quick filter bar (done, 2.36.0; asked for by name, 2026-12-06)

Goal: T2 of the Thunderbird proposal. Type and the list narrows, with
toggles: how most Thunderbird users search.

- [x] The filter (`rmut_front::quick`): each word must match the
      sender, a recipient or the subject (`~L` or `~s`), taken as a
      literal (regex characters escaped, quotes as hex escapes, since
      a quoted argument has none); toggles for unread `~U`, flagged
      `~F` and to me `~p`; a limit set with `l` stays under it as
      `(base) filter`. Unit tests for the pattern, the literals
      against real matching, the base, and the keys
- [x] The session sets it quietly (`set_quick_limit`): no "no messages
      match" on every keystroke, a bad pattern handed back with the
      limit kept. A session test
- [x] The bar (modern look, over the index and beside an open
      message): drawn, not an egui text field, so its keys come
      through the window's key handling as the palette's do and the
      keymap keeps the keyboard otherwise. Ctrl+Shift+K, a click,
      Mailbox → Quick filter or the palette give it the keys; Enter,
      Down, Tab, a row clicked or a menu hand them back; Esc empties
      the text, then the toggles. `l` or another mailbox ends the
      bar's filter. A count says how many are left. Narrow, the
      toggles keep their icons only. Window tests for typing, a toggle
      clicked through the accessibility tree, the limit under it and
      `l` taking over, the menu and palette, and the classic look
      without it. Found on the way: the text face has no caret glyph
      (the palette uses the monospace one), so the caret is drawn
- [x] Left for later: an attachments toggle, which needs mutt's `~X`
      (rmut keeps only whether a message has attachments, not how
      many); body text in the bar, which on IMAP is a server search
      per word and wants a debounce
      Done in R144

## R128: paste and copy at the prompts (done, 2.37.0; from daily use, 2026-12-07)

Goal: reported from daily use: pasting into To (and every other
prompt) does nothing. Nothing in either front end handled a paste.
The window drops it: egui-winit reads the clipboard on Ctrl+V and
sends `Event::Paste` with no key event, and `input::keys` reads only
text and keys (middle-click's `MiddleClickPaste`, and `Cut`, are
dropped the same way). The terminal never turns bracketed paste on,
so a paste arrives as typed keys: one line works, but a newline in it
is Enter, which answers the prompt early and runs the rest as keys
(at the compose menu, `y` sends).

- [x] One paste in `rmut-front`: the clipboard's text made into a
      line (control characters dropped, Tab a space; lines trimmed,
      blank ones dropped, and joined with ", " at an address prompt,
      a space elsewhere; capped, with a note when cut short), and
      put in at the cursor of a line prompt or the quick filter.
      Pasted text never becomes keys: with no line open, nothing
      happens
      Done: `editor::paste_line` (one line kept as it is, a trailing
      newline dropped; a comma ending a line not doubled; the cap,
      64 KiB, found by walking characters), `LineEdit::insert_str`,
      `Prompt::paste`, `text` and `take_text` (the address join where
      Tab completes addresses), `QuickFilter::paste`. Unit tests for
      each
- [x] The window takes `Event::Paste` and `Event::MiddleClickPaste`,
      in order with the keys of the frame, into the palette, the
      quick filter, a line prompt, or the embedded nvim
      (`nvim_paste`)
      Done: `input::inputs` keeps the frame's keys and clipboard
      events in one ordered list; a clipboard event waits for the
      keys before it, then goes where `handle_key` would send a key.
      `input::copied` went: the pager's Ctrl+C is now what a copy
      with no line open comes to. While a widget screen (the built-in
      editor, preferences) owns the keys, the clipboard stays egui's.
      Window tests: a paste into To (a list joined, in order with
      typing), middle click, and "dq" pasted in the index deleting
      and quitting nothing
- [x] The window pastes on Shift+Insert and Ctrl+Shift+V too, which
      egui-winit takes for paste only on Windows: it asks for the
      clipboard (`ViewportCommand::RequestPaste`)
      Done: where a line or nvim has the keyboard, and in a widget
      screen (so the built-in editor gets Shift+Insert as well);
      elsewhere the chord is a key for the keymap as before. A window
      test
- [x] Ctrl+C and Ctrl+X at the window's prompts: there is no selection
      in a prompt line, so they copy the whole line (Ctrl+X empties
      it too), in the palette and the quick filter as well. In the
      embedded nvim they reach nvim as `<C-c>` and `<C-x>`, which
      egui swallowed until now
      Done, with window tests for the prompt, the bar (its filter
      applied again after a cut) and the palette, and one against the
      real nvim: a paste, then Ctrl+C out of insert mode before `:wq`.
      Found on the way: nvim takes `<C-c>` as an interrupt too, which
      throws away keys sent with it and not yet read, as in a
      terminal; and Ctrl+V in the embedded nvim is now the paste, so
      visual block is Ctrl+Q (rmut-egui(1) says so)
- [x] The terminal turns bracketed paste on (and off around $EDITOR,
      `!`, a suspend, and at exit) and takes `Event::Paste` the same
      way as the window
      Done: on after `ratatui::init`, off and on again in `released`
      (every handoff of the terminal goes through it), off at exit
      and from a panic hook ahead of ratatui's. The e2e scenario
      `bracketed_paste` pastes two lines at To and sends both
      addresses, and a pasted `q` in the index quits nothing; it
      failed on the old code with the paste never reaching the prompt
- [x] Sometime, for discoverability only (every item already has a
      key): an Edit menu in the window. Cut, Copy and Paste, greyed out
      unless a prompt line, the quick filter or the palette has the
      keyboard (Copy also takes the pager's selected page); Paste is
      window chrome like About, asking for the clipboard
      (`RequestPaste`) so the text comes the way Ctrl+V's does. Undo,
      Find… (search) and Quick filter could move in, and Preferences
      out of Mailbox. After R129, which stops the menus typing into an
      open prompt
      Done in R144

## R129: the pointer typing into an open prompt (done, 2.37.0; found 2026-12-07)

Goal: found while weighing an Edit menu. In the window every pointer
action that runs a function does it by queueing its keys
(`Gui::click`), and the keys go wherever the keyboard is. With a line
prompt open, that is the prompt: Message › Reply at To types an `r`
into it, a key on the modern look's hint strip or a compose button
types its key, and a double click on a row is Enter, which answers
the prompt with whatever is in it. With the palette open the keys go
into its query the same way, as the palette has no backdrop and the
menu bar stays clickable. The modern look's yes/no dialog answers its
prompt through the same `click`, and must keep doing so.

- [x] While a prompt is open the menus' key items are greyed out,
      saying why on hover, and a click that queues keys (the hint
      strip, the compose buttons, a row's double click or Ctrl+click)
      is refused with a note; a click on a row does not move the
      selection under the prompt either. The yes/no dialog answers by
      a path of its own. Window tests: Reply at an open To, a double
      click at an open prompt, and the dialog still answering
      Done: `Gui::click` and `click_row` refuse under a prompt with
      "answer the prompt first (Esc cancels it)", the same words the
      greyed-out items give on hover; the menu bar's chrome
      (Preferences, About) stays on. The question dialog queues its
      answer through `Gui::answer`, and the existing dialog test still
      quits and stays by click. The window test failed on the old
      code with "janer" in To
- [x] A click that queues keys while the palette is open closes the
      palette first, as a click elsewhere closes any popup, and then
      runs. A window test: a menu item with the palette open
      Done in `click` and `click_row`; the test failed on the old code
      with the palette still open and the key in its query

## R130: addresses from the mail you send (done, 2.37.0; asked for by name, 2026-12-07)

Goal: asked for: aliases are rigid. Tab at an address prompt knows
only alias nicks, by prefix, and `query_command`; the one way to
add an alias is `a` on a message (its From) or `alias` at `:`, so
everyone written to but not aliased is typed in full every time.
This is "Auto-harvested address completion" from "Beyond mutt",
taken out by request, with one decision made going in: **the history
learns from the mail you send only**, never from incoming mail
(newsletters and spam would fill the completion). A reply sends to
the one it answers, so whoever you write back to is learned anyway.
The alias file stays mutt's and is never written by the history.

- [x] An address history, its own file in the data directory
      (`~/.local/share/rmut/addresses`, under `remote::data_base`, not
      the cache, which may be cleared): one line per address, plain
      text, tab-separated (address, name, times written to, last
      used), mode 600, replaced whole as the history file is. Bounded:
      2,000 addresses at most (the least used and oldest dropped), a
      line and a name of bounded length, control characters dropped
      from a name. The user's own addresses (`from`, identities,
      `alternates`) are never kept. A setting turns it off
      (`[mail] address_history`, on by default) and the man page says
      where the file is
      Done: `rmut_core::addresses` (`History`: parse, load read to 4
      MiB at most, record, floor, forget, ranked, matching; `fold`,
      `word_starts`, `recipients`). Ranked by the count halved for
      every 90 days since last use. `Config::data_dir` keeps the tests'
      histories in their temporary directories, as `cache_dir` does
      for the caches. Two processes sending at once may lose one
      record (each reads, adds and writes back whole); said in the
      module. Unit tests for the matching, the counting, the floor,
      the ranking, the file and its bounds
- [x] Every send records its To, Cc and Bcc, names included, as the
      draft has them, when the send goes out: a send held for undo
      (R40) and undone records nothing, a failed one nothing, and a
      bounce records its address. Session tests: a send, a reply
      (the one answered learned), a send held and undone, and a send
      to yourself
      Done in `Session::delivered` (the send's own text, Bcc still on
      it) and the bounce's continuation; a history that cannot be
      written is an error and the send stands. Found on the way: an
      encoded name holding a comma ("Novák, Petr") splits when the
      header is decoded before it is parsed, so the recipients are
      parsed by `mailparse::addrparse_header`. Session tests for a
      send (names, Bcc, yourself left out), a failed send, one held
      and taken back, a bounce, and the setting off; the reply is in
      the e2e scenario
- [x] Tab at To, Cc, Bcc and bounce matches the word against the start
      of any word of an alias's nick, a name or an address,
      case-insensitive and with accents folded ("nova" finds Novák;
      a small table, no new dependency): aliases first, then the
      history ranked by use (frequent and recent first), then
      `query_command`, duplicates of one address dropped. Unit tests
      in core for the matching and the ranking, a front test for the
      order, and an e2e scenario: a send, then a new message where
      Tab on a part of the name fills in the whole address
      Done: `alias::complete` takes the history; an alias is offered
      whole, a history or query answer only when it brings an address
      not offered yet. A name with a special character is quoted on
      the way in. The e2e scenario `address_history` sends to a name
      with an accent and replies to Jane, then Tab on "nova" and "doe"
      fills in both, and checks the file is mode 600 and holds no own
      address; it failed on the old code
- [x] In the window the suggestions show as you type at an address
      prompt, from the second letter, in the command bar's list that
      Tab fills today; the terminal keeps Tab, as mutt does. A window
      test
      Done: `prompt::suggestions` (the aliases and the history, not
      query_command, which would run a command on every key; it waits
      for Tab), worked out again only when the line or cursor moves.
      The first is in the accent, as Tab takes it first. Found on the
      way: Tab's list stayed on the bar after the line was edited
      past it; it now shows only while the line is the one Tab left
      (`Complete::is_for`). The modern look only: the classic one has
      no list to show them in. A window test: nothing from one letter,
      the person at two, Tab taking it, nothing at a pattern prompt
- [x] A start from the mail already sent: `rmut --learn-addresses`
      reads the `[mail] sent` folder's To, Cc and Bcc headers (with
      names, which the header cache does not keep: it holds bare
      addresses, so the headers are read; on IMAP one header fetch)
      and fills the history. Run twice, it counts nothing twice (a
      count from it is a floor, not an addition). An e2e scenario over
      a local Sent folder and one over the fake IMAP server
      Done: `Session::learn_addresses_here` over the open mailbox,
      reading each message's file to 256 KiB (on IMAP the header-only
      copies the open mirrored, so nothing is downloaded and nothing
      marked), one count a message, the newest date and name kept,
      then `History::floor`. The folder: `-f`, else `[mail] sent`,
      else the first IMAP account's `sent_folder`. A session test
      (counts, names, yourself left out, twice counted once, refused
      with the history off), CLI tests, and the e2e scenario
      `learn_addresses`: a local Sent folder, a second run, an IMAP
      Sent folder with no body fetched and no STORE, then Tab finding
      the IMAP-learned address

## R131: aliases when you need them (done, 2.37.0; asked for by name, 2026-12-07)

Goal: an alias made at the moment it is wanted, not only from a
message's sender with `a`. Everything here writes the same alias file
(`alias::append_to`), so mutt keeps reading it. After R130, whose
history these complete from.

- [x] From a suggestion: while Tab's candidate (or the window's list)
      shows an address, a key asks for a nick, the local part
      prefilled, and writes the alias; the prompt's line is left as it
      was. The key is picked when the round starts, one free in mutt's
      line editor and in the window. Front tests in both front ends
      Done: Alt+a (Esc a), which mutt's editor leaves unbound
      (functions.h, EditorDefaultBindings: only Esc b, c, d, f, l, u).
      The address is the one before the cursor (Tab's, or typed
      whole), else the window's first suggestion for a word half
      typed. "Alias as: " is a `LineKind::AliasAs` holding the address
      prompt (`Prompt` is `Clone` now), which `alias_answer` and
      `unpark` give back on Enter and Esc. Front tests (the line back
      both ways, the suggestion, a refusal at a word and at another
      prompt), a window test with the suggestion, and the e2e
      scenario `alias_when_needed`: Tab, Alt+a, the To line back,
      failing on the old code
- [x] create-alias with no message under it (an empty mailbox, `:`,
      the palette) asks for the address first, completing from the
      aliases and the history, then the nick. On a message it offers
      the message's addresses, not only From: From first, then To and
      Cc (the user's own left out). What mutt's create-alias does
      with the address and name it offers is checked in mutt's
      alias.c and quoted before this changes it
      Done, checked in mutt's alias.c: mutt_create_alias asks
      "Alias as: " (the local part, through check_alias_name), refuses
      a nick it holds with "You already have an alias defined with
      that name!", then "Address: " with mutt_get_address's pick (To,
      else Cc, when the From is the user; else Reply-To; else From; a
      mailing list never), then "Personal name: ", "[%s = %s] Accept?"
      and "Save to file: ". rmut asks the first two in mutt's words,
      the name riding in the address line and the file being the
      configured one; the nick prefill keeps rmut's lower case. Tab on
      an empty "Address: " lists the message's addresses (From,
      Reply-To, To, Cc after the pick; yours and the lists left out).
      With no message the address comes first, then the nick. The
      e2e `trash_and_alias` now answers "Address:" too; before, a
      taken nick was appended and overrode the old one. Session tests
      for the pick, the offer, a taken nick, a bad nick character, and
      the no-message order; a front test for Tab over the offer
- [x] A nudge, off by default (`[mail] alias_nudge`): the third
      message sent to an address with no alias ends with a note
      saying so and how to make one. A session test
      Done: the send's own note ends "3 messages to ADDRESS and no
      alias: a on a message, or Alt+a at To, makes one", once (at the
      count of three), for an address no alias expansion holds; a
      bounce never nudges. The session test sends four times with it
      off and on, an aliased address beside it
- Not taken (2026-12-07): an address book screen over aliases,
  history and `query_command` (search, compose to, alias, forget,
  edit), and `rmut --query` printing the history in
  `query_command`'s format for mutt or other tools

## R132: deleting postponed drafts (done, 2.38.0; from daily use, 2026-12-07)

Goal: asked for from daily use: the recall list (postponed drafts)
can only pick or leave, so an old draft stays forever unless it is
recalled and sent. mutt's postponed menu (postpone.c, select_msg;
functions.h, PostDefaultBindings) binds `d` delete-entry and `u`
undelete-entry, which set or clear the delete flag on the entry at
the cursor and, with $resolve, move to the next; the marked drafts
are purged when the postponed mailbox closes: leaving the menu asks
the usual $delete question (mx_close_mailbox), picking a draft
purges without asking. With one postponed draft mutt shows no menu
and recalls it, as rmut does; that stays.

- [x] `d` and `u` in the recall list, both front ends: mark and unmark
      the draft at the cursor (a D in its row, as in the index), the
      cursor moving on as mutt's $resolve does by default. The logic
      once in `rmut-front`; the help line says d:Del u:Undel
      Done: `compose::postponed_key` over the list's own keys; the
      mode keeps a `deleted` mark per draft. The window marks a draft
      with a trash icon in the modern look and mutt's D in the classic
      one
- [x] Leaving the list (q, Esc) with drafts marked purges them as
      `[mail] delete` says: asks "Purge N deleted draft(s)?" (ask, the
      default; Enter is yes), purges without asking (yes), or keeps
      them (no). Picking a draft purges the other marked ones without
      asking, as mutt does; the one picked stays until it is sent, as
      rmut keeps a recalled draft (mutt deletes it at once)
      Done: `KeyKind::PurgeDrafts`, its Purge button the default in
      the window's dialog
- [x] The session deletes only files of the postponed folder, and says
      how many went. Tests: a front unit test for the keys, a session
      test for the deletion (a path outside the folder refused), a
      window test, and an e2e scenario: two drafts, `d`, `q`, `y`, one
      left
      Done: `Session::delete_postponed`, files in the folder's cur/ or
      new/ only. The e2e scenario `recall_list_deletes` uses three
      drafts (d, d, u, q, y: two go), failing on the old code

## R133: marked drafts that look deleted (done, 2.38.1; from daily use, 2026-12-07)

Goal: reported from daily use: the drafts marked with `d` in the
recall list (R132) are not highlighted. The terminal draws them
uncolored with a D, the window's classic look the same, and its
modern look adds only a small trash icon at the end of the row; in
the index a deleted message wears the theme's deleted color (red by
default) in the terminal and the classic window, and is dimmed and
struck through in the modern one.

- [x] A marked draft looks like a deleted message in the index, in
      both front ends and both looks: the row's text and style made
      once in `rmut-front` (the D, the theme's deleted color), the
      modern list item dimmed and struck through, its trash mark kept.
      Tests: a front unit test for the row, a window unit test for the
      item's text look
      Done: `compose::postponed_row` (number, D, the theme's deleted
      color) draws the terminal's row and the classic window's, which
      now numbers its rows as the terminal does; `lists::Item` has
      `deleted`, its title and detail drawn in the secondary color
      and struck through. Both tests failed on the old code (the
      functions were missing)

## R134: learning from all of a big Sent folder (done, 2.38.2; found 2026-12-07)

Goal: found while helping set up the address history: a first open of
an IMAP folder mirrors only its newest headers (500) and leaves the
rest to a background backfill, which only the screen runs. `--export`
fetches the rest before it reads (R106); `--learn-addresses` (R130)
does not, so on a big IMAP Sent folder it learns from the newest 500
messages and says nothing of the rest.

- [x] `--learn-addresses` fetches every header first, as `--export`
      does, through one session call both use. An e2e scenario over a
      Sent folder past the 500, failing on the old code
      Done: `Session::fetch_every_header`, export's step moved out.
      `learn_addresses` now has a 520-message IMAP Sent folder; on the
      old code it learned "500 address(es) from 500 message(s)"

## Known addresses, done well (proposed, 2026-12-07)

Asked for: a better overall way of working with the addresses rmut
knows. Where it stands after R130 to R134: an alias file (mutt's),
an address history learned from sent mail, Tab and the window's
suggestions over both, Alt+a and create-alias to make an alias, and
`query_command` for an outside address book. What daily use showed:
none of it is visible until it has been set up. The history starts
empty and fills only from a command nobody knows to run, so Tab
offers only the aliases. `Q` does nothing without a `query_command`.
And there is no place to see, correct or forget what rmut knows.
Each item is picked up only as asked; the decision of R130 stands
(learned from sent mail only).

- [x] K1: starting without knowing (S), as R135. Tab at an address prompt with
      an empty history says so and how to fill it. Learning is a
      function too (`learn-addresses`: `:exec`, the palette, the
      window's Mailbox menu), run in the background as a child
      `rmut --learn-addresses`, so the open mailbox and its one
      connection are not disturbed. The first start that finds no
      history and knows a Sent folder runs it once by itself, with
      a note (`[mail] address_history = false` stops it, as it stops
      the rest)
- [x] K2: an address book on `Q` (M), as R136: with no `query_command`, `Q`
      searches what rmut knows (the aliases, then the history, by any
      word of the name or address as Tab does), and with one, adds
      its answers after them. The list (both front ends) says which
      is an alias and how often each was written to; Enter composes
      to it, `a` makes an alias of it, `d` forgets a history entry (a
      typo once sent stays otherwise) or unaliases an alias, after a
      question. This is R131's untaken address book, built on the
      query menu that exists
- [ ] K3: a typo guard at send (S): a recipient never written to
      before that is one or two letters from a known address, or a
      known local part at another domain, asks before the send:
      "jane@exmaple.com is new; did you mean jane@example.com?"
      (y sends as it is, e edits, the fix offered). Off with a setting
- [ ] K4: a group from a To line (S): Alt+a on an empty word saves the
      whole address line as one alias (`alias team a, b, c`, which the
      alias file and its expansion already take)
- [ ] K5: people in patterns (S): Tab after `~f`, `~t`, `~c`, `~C` and
      `~e` at the pattern prompts (limit, search, tag) completes known
      addresses, and an alias nick there stands for its addresses;
      the window's quick filter suggests people as the To line does.
      What mutt does with an alias in a pattern checked in its source
      first
- [ ] K6: names in the index (S): mutt's $reverse_alias, the alias's
      name shown for a From address that has one; checked in mutt's
      source when picked up
- [ ] K7: `rmut --query WORD` (S): the aliases and the history in
      `query_command`'s format, so mutt itself, an editor's address
      completion or another tool can use what rmut knows
- Elsewhere: recipient pills with completion as typed in the
  window's compose are T6 of the Thunderbird proposal
- Not proposed: learning from received mail (decided 2026-12-07; a
  reply already teaches the person answered); CardDAV or vCard sync
  (`query_command` with khard or abook covers an outside address
  book); one contact holding a person's several addresses (a contact
  model of its own; revisit after K2 if wanted)
- Order, if all are wanted: K1 and K2 first (they make the rest
  visible), then K3, then K4 to K7 as asked

## The window's help (proposed, 2026-12-07)

Asked for: a full help in the window that teaches the user the whole
mail client: what it can do, how to do it, its keys and its mouse.
Where it stands: `?` is a cheat sheet made from the live keymap (keys
on keycaps in the modern look), the Help menu has Keys, Command
palette, Version and About, the palette describes every function in
a line, the menus show each item's keys, and a greyed item says why
on hover. Everything that teaches (what a limit is, how patterns
read, what each setting does, IMAP, PGP, hooks, triage, the address
book) is in rmut.1 and rmut-egui.1, which the window never shows.
Each item is picked up only as asked; H0 comes first, as the rest
lives in it.

Decisions, proposed with it (to confirm when H0 is picked up):

- **Written to teach, not generated.** A guide is pages written for
  a reader (getting started, how to do a thing), kept as Markdown in
  the repo (`docs/guide/*.md`) and built into the binary with
  `include_str!`: no files to install, no network, no new
  dependency. The man pages stay the reference.
- **No fact written twice.** A page never spells a key: it writes
  `{key:reply}` and the help draws the key bound now, a remap
  included, as `?` does. A setting is `{set:address_history}`,
  drawn with its current value and a link to its reference. The
  reference (settings, patterns, format strings, options) is the man
  pages themselves, built in and drawn from a small roff subset, so a
  setting is documented once, where CLAUDE.md already asks for it.
- **Shared where it can be.** The pages, their parsing and the search
  live in `rmut-front`; the window only draws them. The terminal
  could show the same pages later (not proposed now).
- **Tested like code.** Every `{key:..}` names a function, every
  `{set:..}` a setting, every link a page or a heading; a page that
  does not parse fails `just test`.

- [x] H0: the help viewer (M), as R137: a screen of its own (F1, Help > Rmut
      Help, the palette's "help"): the pages on the left in a tree,
      the page on the right, Back and Forward (Alt+Left, Alt+Right,
      the mouse's side buttons), a search box over every page's text
      and headings, Esc back to where it was opened. The Markdown
      subset drawn in both looks: headings, paragraphs, lists, tables,
      code, links between pages, keycaps for `{key:..}`. One page to
      start: "About this help". A kittest: opened, searched, a link
      followed, Back
- [x] H1: the keys, live (S), as R137: `?`'s content as pages, one a screen:
      the index, the pager, the compose menu, the lists (attachments,
      drafts, the address book, links, folders, files), the prompts
      and their line editor, the window's own (the mouse: click,
      double click, Ctrl+click, Shift+click, the wheel, drag to the
      sidebar, the context menus; zoom; the palette; the quick
      filter). Made from the keymap and the window's tables, so a
      `bind` shows. `?` still opens the cheat sheet; it gains a "more
      in the help" link
- [x] H2: getting started (M), as R139, about six pages: what rmut is (mutt's
      index and pager in a window, the classic and modern looks), the
      parts of the window, a first account (the config file, IMAP and
      SMTP, a password command, `--import-muttrc` for a mutt user),
      reading (open, move, threads, flags, the pager), writing
      (compose, reply, forward, attach, send, postpone, undo send),
      finding (search, limit, the quick filter, patterns in brief)
- [x] H3: how to (L), as R139, a page a task, about twenty: tag and act on
      many; save, copy and file mail; delete, purge and the trash;
      undo; labels and flags; the address book, aliases and the
      address history; several identities and hooks; IMAP offline
      and the caches; mailing lists; HTML mail and images; PGP sign
      and encrypt; notmuch search; triage with a command; macros and
      `bind`; colors and the look; the external editor and nvim;
      attachments in and out; printing; mailto: and the command
      line (`-s`, `--export`, `--learn-addresses`)
- [x] H4: the reference, from the man pages (M), as R138: rmut.1 and
      rmut-egui.1 built in and drawn from the roff they use (`.SH`,
      `.SS`, `.TP`, `.B`, `.BR`, `.I`, `.IP`): every setting,
      pattern, format string, option and file, each `.TP` an anchor
      the guide links to. A setting's entry shows its value now.
      A test that every heading in both man pages is reached
- [x] H5: help where you are (S), as R138: F1 opens the page for the screen
      you are on (the index, the pager, compose, each list, a prompt:
      the line editor and that prompt's question); Preferences' fields
      link to their setting; a prompt asking for a pattern links to
      the patterns
- [x] H6: try it (S), as R140: a page's "Try it" button runs the function it
      teaches (through the palette's `run_pick`), so a reader goes
      from reading about the limit to the limit prompt. Greyed with
      the reason where it cannot run, as the menus are
- [x] H7: a first start and what is new (S), as R140: the first start of the
      window (nothing in gui.toml yet) offers a short welcome card
      (the window's parts, F1, the palette, where the settings are),
      shown once, dismissed for good, reopened from Help. A start on
      a new version offers "What is new in X.Y", the release notes
      `docs/PLAN.md` already keeps for users, built in; a setting
      turns both off
- [x] H8: one search (S), as R140: the palette finds help pages as it finds
      functions ("help: limit by sender"), and the help's search finds
      functions and settings, opening their page
- [x] H9: nothing left out (S), as R140: a test that fails when a `Function`,
      a pager action, a window palette entry or a setting is named in
      no page (the guide or the man pages), so a new feature cannot
      ship undocumented; CLAUDE.md's "How a change is made" says so
- Not proposed: the help in the terminal (it can come once H0's
  pages are in `rmut-front`); a help on a website; translations;
  videos or animated walkthroughs; an AI assistant inside the help
- Order, if all are wanted: H0, then H1 and H4 (both made from what
  exists, so the help is whole early), then H5, then H2 and H3 (the
  writing, the biggest part), then H6 to H9

## R149: the help for a newcomer (done, 2.48.0; asked for 2026-12-08)

Goal: the help was right and well ordered, and written for someone
who knows mutt; its first page, from the list where everyone starts,
was a table of some 80 keys.

- [x] The first page
      Done: F1 over the message list, Help > Rmut Help and "guide" in
      the palette open the welcome (they opened the index's key table
      and About this help); F1 elsewhere keeps the page about that
      screen, and `?`'s list keeps the index's keys. The F1 window
      test fails on the old code.
- [x] The welcome, for a newcomer
      Done: what rmut is in plain words, the three ways to do
      anything (menus and mouse, the palette, keys), the first five
      minutes (read, answer, write, find, tidy up, leave), where to go
      next, what it can do in plain words, and the mutt talk (index,
      pager, the two programs, the two looks) moved to "If you know
      mutt" at the end. The first-start card no longer opens on mutt.
- [x] Words rmut uses
      Done: a Getting started page explaining mailbox, account, IMAP
      and SMTP, maildir and mbox, index, pager, sidebar, prompt, the
      palette, new and unread, flag, tag, delete and purge, thread,
      search, limit, pattern, compose, draft, alias, identity,
      setting, the configuration file and key bindings; the beginner
      pages link a word's first use to it.
- [x] Setting up your mail, account first
      Done: it says up front that setup is a text file (no wizard
      yet, T7), then who you are, the mail account (IMAP and SMTP,
      with where the server names come from), passwords (with app
      passwords and OAuth2 for providers such as Gmail), and only
      then mail kept on this computer.

## R148: the Edit menu says what Undo and Find do (done, 2.47.1; asked for 2026-12-08)

- [x] Edit's Undo and Find… were on, with nothing saying what they
      do
      Done: Undo names the change it would take back (Undo delete,
      Undo flag, Undo send while a send is held: `undo_what`), since
      mutt's undo is of the marks on messages and not of typing, and
      is greyed out with nothing to undo, saying what it can undo;
      Find… is Search…, saying on hover what it searches (a pattern
      in the index, the text in the pager). A window test fails on
      the old code; the Edit menu test now expects Undo off with
      nothing done.

## R147: a selection in the lines you type (done, 2.47.0; asked for 2026-12-08)

Goal: in the window a drag over the To line showed nothing, and
Copy took the whole line: the line editor had a cursor and no
selection, as mutt's has, and the window drew it where the mouse did
not reach.

- [x] A selection in the line editor, both front ends
      Done: `LineEdit` keeps an anchor; Shift with Left, Right, Home,
      End (and mutt's Ctrl+A, Ctrl+E, Alt+b, Alt+f) selects, a move
      without Shift ends it (Left and Right at its edge), and typing,
      a paste, Backspace, Delete or Ctrl+D replace it; the kill keys
      end it and kill as before. Copy and Cut take the selection, or
      with none the whole line. The terminal shows it in reverse
      video (`prompt_line_parts`), as the classic window does; an e2e
      step selects with Shift+Left and types over it.
- [x] The window: the mouse and Ctrl+A, and the bar and the palette
      Done: one painter (`chrome::line_field`) draws a line being
      typed with its selection filled solid in the accent and the
      caret, scrolls a long line to keep the caret in view, and says
      what the mouse did: a press places the cursor, a drag selects,
      a double click picks a word. The command bar is now
      interactable for it, and Ctrl+A selects the whole line (Home
      stays the start). The quick filter's words and the palette's
      query were text you could only add to and take back from the
      end; both are `LineEdit`s now, with the cursor, the selection
      and the editor's keys. Found: egui's text selection fill was
      the accent at a third, too faint on the dark look; it is solid
      now, for the built-in editor too. A window test covers the
      keys, a drag, Copy, a double click, the bar and the palette.

## R146: the quit question under the filter bar (done, 2.46.2; found 2026-12-08)

- [x] Closing the window with the quick filter bar (or the palette)
      holding the keyboard asked "Quit rmut?", and its Quit button
      typed a y into the bar
      Done: the dialog's buttons answer by sending their key, and the
      bar and the palette took every key while they had the keyboard,
      ahead of the prompt. A question asked over them now takes the
      keys (and the clipboard) until it is answered, and the bar or
      the palette has them back after; a window test fails on the old
      code.

## R145: what the desktop check of 2.46.0 found (done, 2.46.1; found 2026-12-08)

Goal: the bugs and paper cuts from trying 2.46.0 on the desktop.

- [x] The quick filter's In body over IMAP emptied the bar and left
      a limit nothing could take off
      Done: on IMAP the body words go to the server first, and the
      limit is set only when it answers. Meanwhile the bar saw the
      limit unchanged, took that for `l` taking over and emptied
      itself; the answer then set its limit anyway, and the clear
      button, with nothing on the bar, kept it as the limit under
      the bar. The session now keeps the quick limit it is waiting
      for (`quick_waiting`), the bar counts that as its own, and any
      limit set meanwhile (the bar's next, or `l`) makes the late
      answer stale, so it is dropped. Found: the session had no way
      for another crate's test to hold an IMAP job out; rmut-session
      gains a `testing` feature (a server answered by hand), turned
      on only in the window's dev-dependencies. A window test and a
      session test fail on the old code.

## R144: the quick fixes and the window's small gaps (done, 2.46.0; asked for 2026-12-08)

Goal: what R143 found, and the small gaps the window was left with
in R127 to R129.

- [x] An optional flag's default in one place
      Done: `config::flag_defaults!` gives each of the 34 optional
      flags a const (its value unset, which `set NAME?` and `toggle`
      start from) and a method of the field's name (the value in
      force), and all 43 readers call the method; `copy` and
      `notmuch`, read as `== Some(false)`, too. Found: the $sort
      check after `:set` compared strict_threads and sort_re as
      written, so setting either to its default re-sorted; it
      compares the values in force now. Behaviour otherwise stays:
      the tests pass unchanged
- [x] R136's `alias::book` box, done there but left unticked
- [x] A row's right-click menu greyed out under a prompt (R129's
      open item)
      Done: its items, Copy body too, are off with "answer the prompt
      first (Esc cancels it)" on hover, as the menu bar's are; the
      click was refused already. The pager's own menu does not open
      under a prompt. A window test fails on the old code
- [x] mutt's `~X`, and Attachments and In body on the quick filter
      (R127's open item)
      Done: `message::attachment_count` is mutt's count_body_parts
      (parse.c) under the `attachments` rules of mutt's system
      Muttrc, taken as fixed since rmut has no `attachments` command:
      an attached part but a vCard, PGP or S/MIME piece or a deleted
      stub, an inline text/plain past the first part, no containers
      at the top, no root part, nothing inside a multipart/alternative
      ($count_alternatives unset). `~X` takes eat_range's forms (`1-`,
      `2`, `-3`, `2-5`, `>1`, `<3`); an IMAP message whose body is not
      fetched yet counts one or none from its Content-Type. The bar
      gains Attachments (`~X 1-`) and In body, which adds `~b` to each
      word and applies the words 400 ms after the typing pauses
      (`QuickBar::due`, `Gui::quick_tick`), the server search per word
      going through `set_quick_limit`'s existing wait. Tests: the
      count on five shapes, the ranges, a message file and the header
      fallback, the bar's pattern, and a window test for both toggles
      and the pause. Two muttrc import tests used `~X 3` as the
      unparseable pattern; they use `~n 3` now. rmut.1, rmut-egui.1
      and three help pages say so. Found: a word with regex
      characters (`a.b`) in the body on IMAP is read from the local
      copy, which holds only headers until the message is read, as
      any such `~b` term already is
- [x] An Edit menu in the window (R128's open item)
      Done: Edit, after Mailbox: Undo; Cut, Copy and Paste, window
      chrome that works on the line with the keyboard (`Gui::
      edit_targets`, `edit_item`: the keys' clipboard path, and
      Paste asks for the clipboard as Shift+Insert does), on under a
      prompt and off with no line to work on, Copy also taking the
      pager's page; Find…. Preferences and Quick filter stay in
      Mailbox, where they were. A window test fails on the old code

## R143: what the plan still held open (done, 2.45.1; asked for 2026-12-08)

Goal: the bugs and doc slips left open inside rounds marked done
(R136, R138, R139, R141), before any new round.

- [x] Started from the desktop with no mailbox found, the window
      opens and says why
      Done: `Boot::start` takes the lookup's result; with none found
      the window opens on the failed screen with the reason (stderr
      and the exit code 1 as before). -z and -Z, which answer through
      the exit code, still give up before any window. rmut-egui.1
      says so. A kittest
- [x] `set NAME?` and `toggle` start from an unset optional flag's
      default, not from off
      Done: `Slot::FlagOpt` carries the default its readers fall back
      to (23 of the 34 are on: wrap_search, copy, notmuch, ...), so
      `set wrap_search?` says `wrap_search` and `set invwrap_search`
      turns it off; the test fails on the old code. Found: the
      defaults now sit both in the slot table and in each reader's
      `unwrap_or`; one place for them would be a Config method per
      flag, see below
- [x] The test fixtures keep their aliases to themselves
      Done: `testing::session_with` (rmut-front) and the window's
      `open_here` point `alias_file` into their temporary directory
      when a test leaves it unset; a test in each fails on the old
      code
- [x] rmut.1's macro claim
      Done: the importer is right (a macro naming a mutt function is
      kept as a comment), the page and two code comments were wrong;
      they now give a plain-key macro, `s=archive<enter>`, as the one
      that lands under $folder
- [x] The SYNOPSIS of both man pages
      Done: `--read-only`, `-f`, `--version`, `--help` and
      `--import-muttrc`'s `-w`/`--write` in rmut.1; `--read-only`,
      `--version`, `-h` and `--help` in rmut-egui.1
- [x] An optional flag's default in one place: today the slot table
      and each reader's `unwrap_or` both hold it, and nothing checks
      that they agree
      Done in R144

## R142: stepping through the suggested addresses (done, 2.45.0; from daily use, 2026-12-08)

Goal: the matches at an address prompt could only be cycled forward,
with Tab; the window lists its suggestions like a dropdown, and the
arrows under it recalled the history instead.

- [x] Down/Up and Shift+Tab step the candidates both ways
      Done: `Complete::step` cycles either way, `rmut_front::prompt::step`
      steps the candidates a Tab put up, or starts them (as Tab does,
      Up and Shift+Tab at the last) when the window's bar is showing
      suggestions or Shift+Tab was pressed; with neither, Up/Down are
      the history's as before. The line editor names Shift+Tab
      (`Edit::CompleteBack`), the terminal maps crossterm's BackTab to
      it, and Shift+Tab no longer runs what is bound to Tab in the
      index (mutt's <BackTab> is a key of its own; the window used to
      treat it as Tab). A unit test, a kittest (Down took nothing
      before) and the compose e2e scenario (Shift+Tab did nothing)
      fail on the old code; keys-line, howto-addresses,
      start-writing and both man pages say so

## R141: what the help's writers found (done, 2.44.1; from daily use, 2026-12-07)

Goal: the two bugs R139's writers found in the window, before any
new round: it gives up where the terminal finds a mailbox, and its
menus type default keys a `bind` may have moved.

- [x] One answer to "which mailbox opens with none named", for both
      front ends: the configured ones, then $MAIL, ~/Maildir, ~/Mail
      and the spool
      Done: `rmut_front::start` (`MailEnv`, `find_default_mailbox`),
      moved whole from the terminal's main.rs with its test; the
      window's `boot::default_mailbox` calls it, as rmut-egui.1
      already promised. The window now also skips a configured
      maildir that does not exist, as the terminal does. A window
      test that fails on the old code (a ~/Maildir, nothing
      configured). Found: started from the desktop with no mail
      anywhere, the window's error goes to stderr and it exits with
      no window at all; see below
- [x] The menus run functions, not default keys
      Done: a menu item names an index function (`app::Act`: the
      function, on the tagged set for the Tagged menu, then the sort
      prompt's answer for the Sort menu); `Gui::act_keys` finds the
      key bound to it now (the pager's own key over a message, the
      index's otherwise, tag-prefix's first for Tagged) and queues
      that, so the item does what the keys do on the screen as
      before, and shows those keys; with no key left it runs the
      function by name, as the palette does. The right-click menu,
      Ctrl+click (tag) and the double click (view) go the same way.
      `KeyPattern::sequence` writes a key as a macro does, with a test
      that every default key reads back. The window's own keys (the
      palette, the quick filter) and the compose menu's, which no
      `bind` moves, stay keys. A kittest with `;` and V rebound fails
      on the old menus. rmut-egui.1 says so. Not touched: the modern
      look's hint chips and the classic help line still show and
      click the default keys (they are mutt's fixed `$help` text)
- [x] Started from the desktop with no mailbox found, the window
      writes its error to stderr and exits: no window, nothing seen.
      It should open and say what it says in the terminal
      Done in R143

## R140: try it, a welcome, one search, nothing left out (done, 2.44.0; asked for by name, 2026-12-07)

Goal: H6 to H9 of "The window's help", the last of it.

- [x] Try it (H6): `{try:NAME}` on a page is a button that leaves the
      help and runs the function (an index function, `pager/ACTION`,
      `window/ENTRY`) on the screen behind it, as its key would; off,
      with the reason on hover, where it cannot run there (a question
      waiting, a pager action with no message open). Pages gain the
      buttons where trying is harmless (search, limit, the address
      book, the palette, what-key, Preferences, ...), never on what
      deletes or sends. A front test for the syntax and the check, a
      kittest that a button runs its function
      Done: `Inline::TryIt`, drawn as a "Try it" button; the screen
      behind the help says what can run (`guide_view::can_try`), and
      `Gui::run_named` runs it as its key or palette entry would. 16
      buttons on 13 pages
- [x] What is new (H7): the release notes `docs/PLAN.md` keeps for users
      are a page of the help ("What's new", under About), read from a
      symlink in the crate as the man pages are. The first start of
      the window offers a welcome card (what rmut is, F1, the palette,
      Preferences, the help's first page); a start on a newer version
      than the last one seen offers what is new since, a few releases
      at most. The version seen is kept beside the window's size in
      the cache (`gui-seen`); a window with a size kept but no
      version seen is not a first start, so an update says what is
      new rather than welcoming. `[gui] welcome = false` turns both
      off. Front tests for the notes and the versions, kittests for
      the two cards
      Done: `guide::news` (`releases`, `page`, `intro`), a modal card
      (`guide_view::draw_intro`) whose text is `guide/welcome-card.md`;
      dismissing writes this version to `gui-seen`. The notes come in
      whole (about 390 KB of plan, read for its release sections)
- [x] One search (H8): the command palette lists the help's pages that
      match after its functions ("help: Limit and search"), Enter
      opening the page; the help's own search finds functions and
      settings already (their rows and entries are text it searches).
      A kittest
      Done: `palette::help_entries`, `Pick::Help(target)`; a palette
      entry's text is owned now (`Cow`), so `Pick` is no longer `Copy`
- [x] Nothing left out (H9): a test that fails when an index function,
      a pager action or a `set` option is named in no written page and
      no man page (the keys pages, made from the keymap, do not count),
      and a window test for the window's own palette entries. The six
      not named today (show-version, sidebar-next, sidebar-prev,
      sidebar-open, shell-escape, the pager's search-prev) are written
      into their pages. CLAUDE.md's "How a change is made" says a new
      function, action or setting is named in a page
      Done: `nothing_ships_unnamed` (rmut-front) and
      `every_window_entry_is_in_the_help` (the window);
      `rmut_core::command::set_names` reads the `set` table's own arms,
      a test holding each to a real option. Found on the way: three
      mutt aliases of `set` options (pgp_default_key, pgp_autosign,
      pgp_autoencrypt) were in no page; rmut.1 names them now
- [x] rmut-egui.1 for the buttons, the cards, `welcome` and the palette

## R139: getting started and how to (done, 2.43.0; asked for by name, 2026-12-07)

Goal: H2 and H3 of "The window's help": the pages that teach, written
for a reader, every fact taken from the man pages or the code (a
feature not there is not written about), keys and settings never
spelled out but named (`{key:..}`, `{set:..}`), so the check holds
them to what exists.

- [x] Getting started, six pages: welcome (what rmut is, the two
      looks), the parts of the window, setting up your mail (the
      config file, an IMAP and SMTP account, a password command,
      importing a muttrc), reading, writing, finding
      Done: `start-*.md`, written by four writers in parallel from one
      brief (every fact from the man pages or the code, keys and
      settings named, generic example data), then checked: every
      claim spot-checked against the code (config keys and defaults,
      the undo limits, the address files), no table row out of step
- [x] How to, twenty pages: tag and act on many; threads; save, copy
      and file; delete, purge and the trash; undo; flags and labels;
      attachments in and out; the address book, aliases and the
      history; identities and hooks; IMAP offline and new mail;
      mailing lists; HTML mail and images; PGP; notmuch; triage; keys
      and macros; colors and the look; the editor; printing; the
      command line and mailto:
      Done: `howto-*.md`, 26 written pages in all (about 2,500 lines)
- [x] Each page reviewed against its sources; the guide's check
      passes over all of them; the search finds a task by its words
      (a test with a few: "attach a file", "undo", "encrypt")
      Done: `the_search_finds_a_task`; the window's tree now scrolls to
      the open page (F1 on the index opens a page far down it). Found
      by the writers and fixed, the sources being wrong: the README
      said the desktop entry claims no mailto: handler (it does) and
      that "old mail reopens offline" (opening a folder connects; a
      message read once opens from the cache); rmut-egui.1 and the
      Preferences dialog said keys are bound "in the muttrc" (they are
      bound in `[keys.*]` or at `:`; a muttrc only through
      `--import-muttrc`); rmut-egui.1 listed four of the nine
      terminals tried and said `u` takes a notification's Mark read
      back (it is undo, `z`); rmut.1's list of what `;` reaches left
      out Y, the decode and decrypt saves and copies, and Ctrl+K.
      Found and not fixed: see below
- [x] The window, with no mailbox named and none configured, gives up
      ("no mailbox configured", `boot::default_mailbox`) where the
      terminal goes on to $MAIL, ~/Maildir, ~/Mail and the spool;
      rmut-egui.1 says it opens "the one rmut(1) would". One
      function in `rmut-front` for both, and a test
      Done in R141
- [x] The window's menus queue default keys (the Tagged menu `;d`,
      the Thread menu `<alt+v>`): a `bind` that moves `;` or Alt+v
      makes an item run something else. They should run the function
      by name, as the palette does; a kittest with a rebound key
      Done in R141
- [x] rmut.1 `[mail] folder` cites an imported
      `"<save-message>=archive<enter>"` macro landing correctly, while
      the importer says macros naming mutt functions do not translate:
      check which is true and fix the other
      Done in R143: the importer is right, the page is fixed
- [x] rmut.1's SYNOPSIS leaves out `--read-only`, `--help`,
      `--version` and `-w` of `--import-muttrc`, which main.rs takes
      Done in R143

## R138: the man pages in the help, and help where you are (done, 2.42.0; asked for by name, 2026-12-07)

Goal: H4 and H5 of "The window's help". The reference the help links
to is the man pages themselves, so a setting stays documented once;
F1 opens the page about what is on screen.

- [x] rmut.1 and rmut-egui.1 built into `rmut-front` (symlinks in the
      crate to `docs/`, which `cargo package` follows) and read by a
      roff subset of our own (`.SH`, `.SS`, `.TP`, `.PP`, `.br`,
      `.nf`/`.fi`, `.RS`/`.RE`, `.IP`, the font macros, and the escapes
      the pages use): a page a section, in the tree's Reference, each
      `.TP` an entry with an anchor the guide links to. No em dash
      drawn (`\(em` reads as a hyphen), no glyph the classic look's
      font lacks (`\(->` reads `>`). A test that every section with
      a title is a page and every page resolves
      Done: `guide::roff` (`Manual`, `pages`), `Block::Term` drawn as
      a term over its indented text; 13 pages from rmut.1 and 6 from
      rmut-egui.1 under Reference, ids `ref-SECTION` and
      `ref-window-SECTION`. A term's anchor is its first name, and a
      later one taken on the page gets `-2`. `cargo package` lists
      both man pages in rmut-front
- [x] `{set:NAME}` in a page links to the setting's entry, and says its
      value when the configuration sets one; a setting with no entry
      is a problem. The value is never guessed: an option the
      configuration leaves unset says nothing (`set NAME?` reads an
      unset yes-by-default flag as no; see Still open)
      Done: `rmut_core::command::value_set` (the value of a `set`
      option the configuration has, a plain number or flag, never an
      unset optional's guess); every name of an entry's term is a
      setting there ("sent, postponed"). Found: some options have no
      entry of their own (`wrap_search` is told only under the keys),
      so a page can link only those that do
- [x] F1 opens the page for what is on screen: each screen's keys, a
      pattern prompt the patterns, an address prompt completing, the
      `:` prompt the commands, a one-key question the questions; the
      Preferences dialog's setting names open their `[gui]` entry
      (the dialog closing, its changes kept). Front test for the
      prompt pages, kittests for F1 on a screen and on Preferences
      Done: `guide::prompt_page`, `Gui::guide_page_here`; the modern
      dialog's names are links (`prefs_view::doc_of`), the classic
      dialog a Help button. R137's kittest now expects the index's
      page on F1 over the index, as this round means
- [x] rmut-egui.1 says so

## R137: a help viewer and the keys in it (done, 2.41.0; asked for by name, 2026-12-07)

Goal: H0 and H1 of "The window's help", asked for with the rest of it
(H0 to H9, the decisions confirmed by the asking: the welcome card in,
the window only, the man pages as the settings reference). This round
is the viewer and the pages that can be made from what exists.

- [x] Pages as data in `rmut-front` (`guide`): a page is blocks
      (headings with anchors, paragraphs, lists, tables, code) of
      inlines (text, strong, emphasis, code, links, keys, settings),
      parsed from a Markdown subset of our own (no new dependency).
      `{key:FUNCTION}` (an index function, `pager/ACTION` or
      `window/ENTRY`) draws the keys bound now; `{kbd:Ctrl+A}` a fixed
      key; `[text](page#anchor)` a link. The written pages live in
      `crates/rmut-front/guide/` (inside the crate, so crates.io builds
      have them) and are built in. A check lists what does not
      resolve; a unit test holds it empty
      Done: `guide::markdown` (blocks, inlines, `{#anchor}`, a backslash
      escape), `Guide::build`, `problems`, `target`, `search` (every
      word, a title before a heading before the text, a snippet).
      Checked on the way: `cargo package` takes a symlink's content,
      so R138 can build the man pages in from `docs/` through one
- [x] The keys as pages (H1), made when the help opens: the index's and
      the pager's from the keymap (a `bind` shows), each other screen's
      from the help line the window shows on it, and written pages for
      the line editor and the window's own (the mouse, zoom, the
      palette, the quick filter, F1)
      Done: the index's and the pager's tables carry the name `bind`
      and `:exec` take, and list what has no key; nine screens from
      the window's help lines (`paint::guide_screens`), each with a
      sentence on what it is. Duplicate keys in the keymap (Ctrl+k
      twice for extract-keys) show once
- [x] The viewer (H0): F1 anywhere (a prompt kept and given back on
      leaving), Help > Rmut Help, the palette's "guide": the pages in
      a tree on the left, the page on the right, Back and Forward (Alt+
      Left and Alt+Right, Backspace, the mouse's side buttons), `/` to
      search every page's text with the hits listed, Enter or a click
      to open one, Esc back to where it was opened. Both looks. The
      keys and the search once in `rmut-front`, the drawing in the
      window. `KeyCode` gains the function keys. Front tests and a
      kittest
      Done: `Mode::Guide` holds the screen and the prompt it came over;
      `guide_view` draws both looks. `KeyCode::F(n)`: the window and
      the terminal read F1 to F12, and `bind` takes `f1` to `f12`; an
      embedded Neovim keeps its F1. Found on the way, by rendering
      it (a wgpu snapshot, kept out of the repo): the tree and the
      page laid out left to right inside the scroll areas (a click
      landed on the wrong page), a keycap at a line's end wrapped a
      letter a line, and the classic look, without the bundled faces,
      has no glyph for an arrow, the low-bar cursor or curly quotes
      (egui panics on a missing glyph); all fixed, the buttons now
      say Back and Forward
- [x] rmut-egui.1 says how to open and use it
      Done: a Help entry under THE WINDOW; rmut.1's key names gain
      f1 to f12

## R136: an address book on Q (done, 2.40.0; asked for by name, 2026-12-07)

Goal: K2 of "Known addresses, done well": a place to see, use and
correct what rmut knows about addresses. Today `Q` is mutt's query
menu and does nothing without a `query_command`; R131 left the address
book out. Checked in mutt's source: query.c's query_menu, reached from
the index, falls through from OP_GENERIC_SELECT_ENTRY (Enter) to
OP_MAIL, which composes to the entry (or the tagged ones); OP_CREATE_ALIAS
calls mutt_create_alias with the entry's address; functions.h's
QueryDefaultBindings binds `a` create-alias, `m` mail, `Q` query and
`A` query-append. mutt has no key that deletes an entry: forgetting
is rmut's, as the history is.

- [x] `rmut_core::alias::book`: what rmut knows that a word matches,
      as Tab matches it (any word of a nick, a name or an address,
      case and accents aside): the aliases, then the history most used
      first, then `query_command`'s answers, an address once; each
      entry says where it is from (the alias's nick, the history, the
      query) and how often it was written to. An empty word lists
      every alias and every history entry. Tab's `complete` becomes a
      view of it, its tests as they are. Unit tests
      Done: `alias::Known` (address, `Source`, `sent`); a group alias
      counts 0. The R130 tests pass unchanged; a new one for the
      sources, the counts, and an empty word running no query
- [x] `Q` with no `query_command` asks "Query: " as before and lists
      `book`; with one, its answers come after rmut's own (an empty
      query runs no command). Both front ends; the rows made once in
      `rmut-front`: the address, `alias NICK` for an alias, `N sent`
      for a count. "nothing found for X" when there is nothing
      Done: `rmut_front::book::Book` (`open`, `refresh`, `row`,
      `parts`) in `Mode::Query` of both front ends; the window's modern
      row has the name as its title and the address, the alias and
      the count as its detail. The function no longer refuses without
      a `query_command`: the session test that held the refusal now
      holds the question, as the change means
- [x] The list's keys, once in `rmut-front`: Enter and `m` compose to
      the entry (as now and as mutt's OP_MAIL), `a` makes an alias of
      it ("Alias as: " with the address known; an alias says it is one
      already), `d` asks "Forget ADDRESS?" for a history entry (the
      typo once sent) or "Remove alias NICK?" for an alias, Enter
      meaning no, and on `y` does it; `q` and Esc leave. The list is
      read again after an alias is made or an entry goes. The help
      line names the keys. Front tests, a session test for forgetting,
      a window test, and an e2e scenario
      Done: `book::key` and `book::answer_forget` (`KeyKind::Forget`,
      the window's buttons Forget or Remove and Cancel);
      `Session::forget_address`, `remove_alias`, `ask_alias_of`. Both
      front ends read the book again after any answered question and
      after a forget. A query's answers are kept, not asked for again,
      and `d` on one says rmut does not keep it. Tests: front (rows,
      keys, a kept answer), session, window, and the e2e scenario
      `address_book`, which failed on the old code (no list without a
      query_command). Found on the way: the front and window test
      fixtures leave `alias_file` unset, so a test that reads aliases
      without setting it reads the developer's own alias file; the
      four tests here set it (see "Still open")
- [x] The man pages say all of it
      Done: rmut.1 under `Q` and `query_command`; rmut-egui.1 names the
      address book among the lists

## R135: starting without knowing (done, 2.39.0; asked for by name, 2026-12-07)

Goal: K1 of "Known addresses, done well". The address history is
there only once `rmut --learn-addresses` has run, and nothing says so.
Tab with nothing learned should say how to fill it, learning should be
a function anyone can find, and a first start should do it by itself.
The decision of R130 stands: learned from the sent mail only.

- [x] Tab at an address prompt (To, Cc, Bcc, bounce, create-alias's
      address) finding nothing while the history is empty says so and
      how to fill it, and while a learning runs, that it is under way.
      A front test
      Done: `prompt::no_address_matches`, "no matches for X; no
      addresses learned yet (:exec learn-addresses)", short enough for
      80 columns; an empty history file counts as nothing learned, the
      history off says only "no matches". The front test failed on the
      old code
- [x] `learn-addresses`, a function (`:exec`, `bind`, the palette, the
      window's Mailbox menu): the Sent folder `--learn-addresses`
      reads (`[mail] sent`, else the first IMAP account's) opened on
      a thread of its own, read-only, and learned from as the command
      does, with a note when it starts and when it ends. Not a child
      `rmut --learn-addresses`, as proposed: the window ships without
      the terminal binary, and a thread reuses the password already
      asked for rather than running `password_command` again; the
      open mailbox and its connection stay untouched all the same. It
      outlives a change of mailbox. Session tests
      Done: `Function::LearnAddresses`, `Session::learn_in_background`
      and `poll_learning` (from `tick_outbox`, as triage), carried over
      in `take_over` as the outbox is. `Config::sent_spec` is the
      folder choice `--learn-addresses` had in main.rs. The thread's
      session opens with no IDLE connection (`open_remote` takes
      `idle`). With Sent the folder open, both sessions use one cache,
      as `--learn-addresses` beside a running rmut always did. The
      window's Mailbox menu item runs the function (no key to fire),
      off under a prompt, while learning, or with the history off.
      Session tests for a run, the refusals, and a change of mailbox
      mid-learning; a window test for the item
- [x] The first start of either front end that finds no history file,
      the history on and a Sent folder known, runs it once with a
      note. A run that fails leaves an empty history, so the next
      start does not try again, and says how to retry. A session test
      and an e2e scenario: a first start, then Tab finding a learned
      address
      Done: `Session::learn_on_first_start`, called by the terminal
      after -e and before the screen takes the keys (a password
      command may still ask), and by the window's `ready_gui`. Its
      start note gives way to a note already up (a config warning);
      its end note names `address_history = false`. The e2e runner
      now gives every scenario an empty history, so a configured Sent
      folder does not set it off; `learning_from_the_start` checks
      the Tab hint, `:exec learn-addresses`, Tab finding the person,
      and a start with no history file learning by itself; it failed
      on the old code (no hint, no function)
- [x] The man pages say all of it
      Done: rmut.1 under `address_history`, Tab at an address prompt
      and `--learn-addresses`; rmut-egui.1 for the menu item

## R119: what is left after R118 (done, 2.29.1 and 2.29.2)

Goal: the leftovers R117 and R118 named open, and anything found on
the way. No round was queued after R118; this one collects them.

- [x] The window answered Ctrl+Z (mutt's suspend) with "not in the
      GUI yet", its last such notice
      Done: it minimizes the window. The command is sent at the end of
      the frame and again while egui says the pass will be discarded,
      so a multipass frame does not drop it. The "not yet" machinery
      (`not_yet`, the said-once set) went with its last use. A window
      test (one key event, one frame) fails on the old code;
      rmut-egui(1) says what Ctrl+Z does
- [x] A review of the R118 refactor (v2.28.0 to here) against the
      code it replaced found three faults, all in what the window
      gained: a click on a directory or `..` in the folder browser
      tried to open it as a mailbox, the window's new Browse and
      Create prompts took `=x` literally, and Tab on an empty Esc c
      prompt opened a browser whose pick opened read-write
      Done: a click runs what Enter does (`folder_clicked`), the
      window expands every prompt that `takes_mailbox`, and the
      browser carries `read_only` from Esc c to what is picked
      (`Tab::FolderBrowser { read_only }`, `FolderKey::Open`). Tests
      for each fail on the old code. Also found, and kept: a folder
      command's answer no longer re-opens the terminal's browser
      once you have left it; everything moved was otherwise checked
      line by line against what it replaced
- [x] A review of rmut-core and rmut-session since 2.28.0 found one
      regression: a muttrc `ignore` (or `unignore`) with no names,
      now going through `command::apply`, imported an empty list,
      which replaced the default five-header view with every header
      Done: `edit_header_list` changes nothing without names; a test
      fails on the old code. Also found: 2.28.1's bytes-end-to-end
      work fixed an older bug in passing. `smtp_envelope` split at
      the first `\n\n`, which a MIME or signed message's head (its
      CRLF entity after an LF header) does not have, so the whole
      message was read as header: every line went out rewritten to
      LF and a body line starting `Bcc:` was dropped. `split_raw`
      finds that blank line

## R118: code health, second pass (done, 2.29.0)

Goal: what the same review found that is not a bug yet, but is where
the R117 bugs grew. R108 to R116's decisions hold: behaviour stays
put, no new dependencies, mechanical before semantic.

- [x] About 1,400 lines still copied between the two front ends: the
      prompt layer (tab completion, the file picker), the compose and
      attachment menus, the folder browser (the window has none of the
      folder commands), the config-derived state, the message-line
      sink, the pager search, mailto and resend drafts, triage. The
      copies have drifted: skip-quoted, number jump and what-key's
      codes exist only in the terminal, toggle-quoted keeps the place
      only there, help keys differ, `view_size` means (width, page) in
      one and (rows, cols) in the other. Move the state machines into
      rmut-front
      Under way: the prompt types (`LineKind`, `KeyKind`, `Prompt`,
      their history buckets) and Tab completion are
      `rmut_front::prompt`, with tests; the window takes the
      terminal's superset and has arms that do nothing for the
      folder browser's prompts it never opens. Then the file prompt
      (`prompt::file_tab`, `files::Browser::on_key`), the message line
      (`notice::MessageLine`), the config-derived state
      (`derived::Derived`), the pager's n/N (`pager::search_step`),
      the attachment menu (`attach`) and the compose menu's keys
      (`compose::on_key`). The drifts are gone, each with a window
      test failing on the old code: skip-quoted, toggle-quoted
      keeping its place, the number jump, what-key's codes and
      prompt, the help screen's i/Home/End; `view_size` is a
      `ViewSize { rows, cols }` in both. Then the postponed and query
      menus (`list::key`, `compose::postponed`), the mailto: and
      resend drafts (`Session::mailto_draft`, `resend_draft`), and
      the folder browser, `folders::Browser`, which gives the window
      the terminal's commands (c, C, d, r, s, u; a window test).
      Triage's review was already rmut-front's; what each front end
      keeps around it is the dozen lines that set its own mode
- [x] `Session` has 66 fields, 25 pub, and fronts write `read_only`,
      `title`, `msgs` and `sel` directly: sub-structs (index view,
      compose, connection) and setters
      Done: the draft and its compose flow are a `Drafting`, the
      connection's bookkeeping a `Network` (16 fields out of the top
      level); the front ends no longer write `read_only`, `title` or
      `sel` (`set_read_only_session` for -R, `as_notmuch_result`,
      `select`). The pub fields stay readable: making them private
      means an accessor at every read in five crates, for no
      behaviour, and the decisions say mechanical first. rmut-front's
      pager still changes `msgs` (its shared delete and flag rules)
- [x] `start()` drops its `Pending` when the job cannot start, and
      `have_bodies` reads a failed start as "bodies here"
      Done: a refused job's continuation hears the error as its
      answer (anything else has it said), `have_bodies` no longer
      runs the operation on the headers-only copy when the fetch
      could not start, and a refused IMAP sync no longer finishes
      locally what the server never got. A session test, the
      connection's thread gone and a pipe of a message not fetched,
      fails on the old code (the pipe went ahead) through a test-only
      `Imap::gone`
- [x] Errors as strings in the session (`Result<_, String>` in copy,
      reading, triage), `{err}` and `{err:#}` mixed; `run_hook` still
      reads its error back off the message line
      Done: copy, reading and triage return `anyhow::Result` with
      context, printed with `{err:#}`, so each line reads as before
      with the cause kept; the two anyhow errors printed with
      `{err}` (a draft that would not finalize, an undo's rewrite)
      and write-fcc's `anyhow!("{e}")` re-wrap now keep their
      causes. `CommandRun` carries the error that stopped the line,
      and `run_hook` takes it from there; it no longer clears the
      message line first, which a message-hook did on every move.
      What stays a `String`: `command::apply`'s parse errors (user
      text, no cause to keep), the worker's per-message append
      results, and rmut-front's (its own round)
- [x] muttrc `State::set` is 736 lines; the importer re-implements
      `color`, the list directives and ignore/unignore instead of
      calling `command::apply`, and has drifted from it
      Done: color, ignore/unignore, alternates, alternative_order and
      my_hdr go through `command::apply` (two drifts found, an ignore
      after an unignore leaving the header shown and an uncompiled
      body regex imported, with a test failing on the old code); the
      43 flags whose yes and no each come to one thing are a table,
      `FLAGS`, read before the match, which leaves `set` at 437 lines
      of real translations. lists/subscribe stay the importer's: `:`
      has no such command
- [x] One helper per fact: the head/body split (about 15 copies, some
      CRLF-aware and some not), shell quoting (7 copies), the mailparse
      address walk (5), MIME boundaries (3), UID set building (6), the
      `:2,` split (4, two splitting at the first and two at the last)
      Partly done: `rmut_core::shell_quote` for the eight shell
      quotings; `maildir::base_name` (the last `:2,`) for the four
      splits; `message::split_raw` (the first blank line, LF or
      CRLF) for raw messages and `compose::head_body` for drafts, in
      place of eight copies. Found on the way, each with a test that
      fails on the old code: `with_header` and `with_thread_headers`
      looked for a CRLF blank line anywhere before an LF one, so an LF
      message whose body held one (an attachment's) got its label or
      threading headers written into the body; and the mbox reader
      looked only for an LF blank line, so a `Status:` line in the
      body of a CRLF message set and was rewritten as a flag (the
      lines it writes now end as the message's do). Then
      `message::mailboxes` (groups flattened) for four address walks,
      `compose::boundary` for the three boundary loops, and
      remote.rs's `uid_set` and `uids_of` for six UID sets. What
      stays: the draft splits that do something of their own where
      there is no blank line (seven, each a `match` with its own
      `None` arm), and `short_from`, which reads a group's name
- [x] Stringly typed: `mail.forward`, `[gui] editor` and `html`, the
      sort specs (`reverse-` parsed in four places), SMTP capabilities
      Done: `config::SortSpec` reads `[reverse-][last-]key` for all six
      sort settings (the index's sort still refuses `last-`, which is
      $sort_aux's); `Mail::forward_mode`, `Pager::html_as_text` and
      `Gui::editor_mode` (a `GuiEditor` the window now uses as its
      own) read the three strings once, the window's two copies of
      the editor match gone; smtp.rs reads the EHLO reply into
      `Extensions`, and the LOGIN-only test compares mechanism names
      rather than substrings. The settings stay strings in the file,
      so a value rmut does not know still loads as the default
- [x] About 30 doc comments sit on the wrong item since the file
      splits, and module docs list less than the code does (imap.rs's
      command list, smtp.rs's AUTH)
      Done: 33 doc blocks moved back onto the items they describe
      (most onto functions that had none), four stale ones fixed (a
      gone `wrap_line`, a gone display-address, a notification
      field's old meaning, a "below" that is above), five doubled
      summaries said once, and imap.rs's and smtp.rs's module docs
      list what they do: STARTTLS, AUTHENTICATE, the folder
      commands, UID COPY/SEARCH, IDLE, STATUS; AUTH LOGIN and the
      OAuth kinds, DSN, QUIT
- [x] Dead code: the TUI_ACTIVE/PROGRESS_DIRTY progress override,
      `pager_text_lines`, `pager_line_count`, a no-op `dedup_by` in
      folders.rs, `pub use worker::*`
      Done: the terminal's `progress` keeps only its stderr line, the
      one the first open shows before the screen is up (the worker
      puts its own sink in place before its first job, so the
      bottom-row branch never ran); the two pager helpers and the
      no-op `dedup_by` are gone; `pub use worker` already named its
      five items
- [x] Exhaustiveness: the terminal's `handle_key` is an if-chain that
      ends in the folder browser's keys; `pager::apply` ends in a
      wildcard behind a hand-kept `acts_on_message` list;
      `Pending::holds` ends in `_ => false`
      Done: `handle_key` matches every `Mode`; the pager's message
      actions are a `MessageAction` of their own, which
      `PagerAction::message_action` names every action into (or out
      of), and `apply` matches it without a wildcard;
      `Pending::holds` names the sync, the poll and the counts. No
      behaviour moved (the tests stand as they were)
- [x] The window repaints with work it could cache: body regexes per
      visible row, image-marker walks, `id_counts`, the nvim grid
      Decided against, after a look: the body rules are compiled once
      (at load and at `:color`) and run over the visible rows only;
      `id_counts` hashes the Message-IDs only when a rule says `~=`;
      the marker walk runs over the rows `RowCache` already keeps;
      the nvim grid is laid out in runs of one look, not per cell.
      The window repaints on input, at the poll interval, and 30
      times a second only while the connection owes an answer. A
      cache would need a change counter the session does not keep,
      and nothing measured asks for one
- [x] Tooling: CI without `--locked` (the release build has it), no
      MSRV job, clippy floating with stable, `just publish` without a
      clean-tag guard, the release workflow not checking the tag
      against the version; run.py ignores `CARGO_TARGET_DIR`, has no
      timeout under `-j 1`, and repeats its config and sendmail setup
      by hand
      Done: CI fetches `--locked` before `just check`, pins its
      toolchain (1.100.1), and has an MSRV job, `cargo check
      --all-targets --locked` on 1.95 (it builds there today); the
      release workflow stops when the tag is not `v` and Cargo.toml's
      version; `just publish` refuses a checkout with changes or a
      HEAD that is not that tag. run.py finds the binary under
      `CARGO_TARGET_DIR`, fails a scenario stuck past 300 s under
      `-j 1` too (SIGALRM), and writes its 57 helper scripts through
      `script()`. The configs stay written out per scenario: each is
      what the scenario is about
- [x] Tests: rmut-front's `status.rs`, `index.rs` and `compose.rs`
      have none; the session's sync, outbox and Fcc paths only have
      e2e cover
      Done: eleven tests over the three (wrap, the status line's
      counts, marks and %P, the title; the index row's mark, style
      and duplicate counting; the compose menu's header lines, table,
      entry views and filters), on a fixture shared with pager.rs's
      (`testing::session`). The session's local halves are covered
      by now (the sync's counts and renames, sends through the
      recording sendmail into a Sent maildir, $fcc_attach, held sends,
      the forwarded bytes); the IMAP halves stay e2e, where the fake
      server is
- [x] docs/CODE-GUIDE.md: a dozen items fixed in the code but not
      marked done, and its tooling and testing numbers are stale
      Done: every shortcoming says fixed (and where) or open, the
      defects table and the exercises are all marked done, the test
      counts (682 tests, 115 scenarios), file sizes and the tooling
      section (pinned CI, MSRV job, publish guard, lints table) are
      today's. Still open there: `Session`'s size, the terminal's
      two unit tests, `ask::answer`'s length, the net timeouts'
      atomics and the window's CANVAS thread-local

## The 2.0 cut (decided 2026-08-27)

2.0 means: mutt parity is finished for the transports and folders this
machine uses (maildir, mbox, IMAP/SMTP over TLS). Every default key a
mutt user presses does something, an existing muttrc loads without
errors, and the crates are installable. No breaking change is pending;
the major bump marks the roadmap finishing, not an incompatibility.

Blocking, in order:

- [x] R85: the mark/thread knobs on the delete/sync path and the last
      layout knobs. These go *before* the tag because they are where
      muscle memory can lose mail (1.83)
- [x] R86: the last keys (1.84)
- [x] R87: the browser sort and the `un*` / `reset` commands (muttrc
      compatibility) (1.85)
- [x] R75: the compose-menu functions (the envelope odds moved to R89)
      (1.86)
- [x] R22 leftover: publish rmut-core, rmut-session and rmut to
      crates.io. Prepared 2026-08-27: the metadata packages clean
      (`cargo publish --dry-run -p rmut-core`), the names are free.
      Names settled the same day, after a look at czkawka
      (czkawka_core / czkawka_cli / czkawka_gui / krokiet, bare
      `czkawka` never claimed) and at crates.io's squatting rule (a
      crate that "exists only to reserve a name" may be removed): the
      binary crate is `rmut` itself, ripgrep's shape, so
      `cargo install rmut` is the real thing and no placeholder holds
      the name; a GUI would be `rmut-egui`, or a name of its own as
      krokiet is. Published the same day at 2.0.0
- [x] Docs: `docs/rmut.1` version line, a README opening that
      describes 2.0 instead of listing rounds, and this entry

**2.0.0 tagged** (2026-08-27) after R75, and published the same day.
2.0.1 went up from a checkout 14 commits behind this line, so it is
missing the 2.0 cut: yank it, and take 2.0.2 (R90) as the version
after 2.0.0.

Explicitly not blocking (2.x): R70 (tunnel, TOFU on unknown certs,
since security work is not rushed for a version number), R76 (PGP odds,
needs gpg fixtures), R89 (envelope odds), the R42 next/previous-marked
motion and the R55 remaining blocking calls (quality, not parity), and
the whole "Beyond mutt" list, which stays frozen.

## R90: threading by subject (done, 2.0.2)

Goal: the hole R60 found and named. mutt threads a message that has
no In-Reply-To and no References by its subject, and for some mail
that is the only thing there is: a notification robot mints a fresh
Message-ID every time and repeats one subject, so rmut read six
messages about one merge request as six threads while mutt, two
panes over, showed one. Found in daily use, which is what outranks
everything else here.

- [x] `core::thread::thread_with` takes a `SubjectFallback` and runs
      mutt's `pseudo_threads` after the reference pass: a thread root
      whose subject, with $reply_regexp taken off, repeats one
      already in the mailbox hangs under the message that named it.
      The rules were read off mutt 2.2.12 driven in a pty, not off
      the manual: the parent may be any message whose own subject
      differs from its parent's (mutt's subject_changed), never one
      placed this way itself, never one sent later, never one inside
      the root's own thread. What falls out is the shape mutt draws,
      the oldest message a root with a flat fan under it, and a
      subject child brings its own replies with it
- [x] `$strict_threads` turns the pass off, `$sort_re` narrows it to
      subjects that carry the reply prefix: `[index]` settings, live
      at `:` (the index re-sorts on the spot, as it does for $sort),
      and imported. R60 refused both values of both, having no pass
      to point them at; the importer now satisfies mutt's defaults
      and carries the other two
- [x] The index stars the tree where the subject, not a reference,
      decided the place (mutt's fake_thread mark):
      `ThreadedItem.pseudo` → `Session::subject_threaded` → `└*`
- [x] break-thread sticks, which in mutt it does not. `#` on a
      message the subject grouped has no headers to clear, so it
      writes `X-Rmut-Thread: broken` into the file; the pass skips
      what carries it, undo takes it off, and link-threads clears it.
      The one deliberate deviation in the round: mutt has nowhere to
      record a break, so its own subject pass hangs the message
      straight back and the manual's answer is $strict_threads. `#`
      also stops answering "already a thread of its own" when what
      holds the message is a subject group
- [x] Five core tests (the robot shape, both $sort_re answers, a
      renamed reply as the parent for its own subject, a subject
      child bringing its replies, no loops), two session tests
      (the grouping and both knobs; break-thread out of a group and
      back), an importer test, and e2e scenario_subject_threading

## 2.1.0 (released 2026-09-01)

The first release with the window: `rmut-front` (the toolkit-free
front-end pieces) and `rmut-egui` (egui over the session) join
`rmut-core`, `rmut-session` and `rmut` on crates.io, all at 2.1.0.
Since 2.0.2: G1, G2, G2p, G3 and the G2 leftovers as the sections
above tell it, and on the shared side the save path's $resolve
advance (index and pager), verified against mutt's source.

## 2.2.0 (released 2026-09-01)

The window grown up, all at 2.2.0 on crates.io: G4 (the compose flow
through a spawned terminal, the compose menu, postponed and query
screens, mailto, resend, -p), G5 (clickable URLs, the proportional
body, the new-mail notification), the window's own colors (#rrggbb
everywhere, [gui.colors], the canvas as the whole window's ground
with the widget theme following its brightness, the zebra derived
from it), the About overlay and the Preferences dialog with its
gui.toml overlay.

## 2.2.1 (released 2026-09-01)

The terminal hunt fixed hours after 2.2.0: it knew only foot,
alacritty, kitty and xterm, so a stock GNOME desktop could not
compose. It now also finds gnome-terminal (behind --wait, or its
server "finishes" mid-edit), konsole, xfce4-terminal, terminator and
x-terminal-emulator, each called its own way.

## After 2.2.1

- [x] The built-in editor, asked for 2026-09-01: `[gui] editor =
      "builtin"` (a Preferences checkbox; external stays the
      default, as the G-plan promised) routes the draft, new-mime
      files and raw-edit into an egui text box under the same file
      contract as $EDITOR - Ctrl+Enter writes and lands on the
      compose menu, Esc abandons with the draft kept, the keymap
      stands down while it is up, and raw bytes that are not clean
      UTF-8 keep the terminal so nothing is mangled

- [x] Embedded Neovim, asked for the same day: `[gui] editor =
      "nvim"` (third choice in the Preferences combo) runs the real
      `nvim --embed` over msgpack-RPC (rmpv), renders its
      ext_linegrid with the window's own monospace machinery - nvim's
      colors, cursor, the user's whole config and plugins - and
      forwards every key in nvim notation; :wq resumes the compose
      flow exactly as an editor exit does, spawn failure falls back
      to the terminal, and a test drives the real binary over RPC
      (no display needed)

## 2.3.0 (released 2026-09-01)

The editors and the first week's finds: the built-in text box and
embedded Neovim (both opt-in, $EDITOR in a terminal stays the
default), and the daily-use fixes - the compose-entry preview
resuming the send flow, egui's focus traversal stood down under the
keymap, and the tail view following new mail into sight.

## 2.4.0 (released 2026-09-01)

The G3 and G5 leftovers, and the pointer grown up. Mailcap views on
the attachment menu (mutt's m and T, Enter falling through to
mailcap then text - both front ends, verified against mutt's
source), the compose menu's V / Esc v in the window, image/* parts
inline in the pager body ([gui] inline_images), the pager scrollbar,
and mark-all-read (Alt+a, not mutt's, added on request). Pointer
manners from a day of use: the wheel moves only the part it is over,
a mini-index click opens the clicked message, Ctrl+click and
Shift+click tag (with Session::tag_span), a Tagged menu of the `;`
sweeps, the arrow cursor over rows and text selection kept out of
them. Two bugfixes: the scrollbar hiding beyond the window edge next
to over-wide rows, and `;t` now untagging them all as mutt does.

## 2.5.0 (released 2026-09-01)

The window opens before the mailbox: the session comes up on its own
thread behind a boot screen - spinner, the opening progress where
the stderr logs used to go, errors shown in the window with exit
code 1 (-z/-Z keep the blocking open, since they answer by exit
code). NoticeSink grew a Send bound for the one thread crossing, so
the message-line handles moved from Rc to Arc. And a bugfix worth
the release alone: view-mailcap honours nametemplate (matched
against mutt's rfc1524.c), so a browser handed an html part renders
it instead of sniffing an extensionless temp file into source view.

## After 2.5.0

- [x] The built-in html-to-text, asked for 2026-09-01: an html-only
      message renders readably with no lynx or mailcap at all -
      rmut's own ~400 lines in rmut-core::html, entities decoded,
      block elements breaking lines, links kept as `text <url>` (the
      window clicks them), blockquotes as `> ` so the quote colours
      and T work on html mail, style/script/head dropped, broken
      html never a panic. The default for a text/html part nothing
      else claims (auto_view still consulted first); `[pager] html =
      "raw"` restores mutt's literal view, and the window's
      Preferences HTML checkbox switches it alone ([gui] html over
      [pager] html). Replies quote the rendered text too, since
      reply text comes from the same body. Still owed if daily use
      asks: styled runs in the window (bold, headings) and cid:
      images through the inline-image machinery

## 2.6.0 (released 2026-09-04)

Html mail reads without lynx: rmut's own html-to-text in rmut-core
(entities, blocks, links as `text <url>`, blockquotes as `> `), the
default for a text/html part nothing else claims, `[pager] html =
"raw"` keeping mutt's literal view and the window's HTML checkbox
switching it alone. The attachment menu's Enter shows a text part
the way the pager would (auto_view first, html rendered), and R
views through the built-in renderer by name, both fronts. The window
ships a desktop entry (`just install-desktop`), comes up in front of
the terminal that launched it (no StartupNotify handshake it never
completed), and no longer waits on a mailcap viewer: a windowed one
runs bare, a needsterminal one in the terminal, neither holding the
keys - a browser opened on a pdf used to park the window until the
browser closed.

## 2.6.1 (released 2026-09-07)

The window's pager keys act. rmut-egui dispatches the index
generically through `Function`, so an index key works the moment the
session grows it; the pager is a hand-written match, and G2's three
refusal buckets ("composing", "piping", "saving") sat there through
two rounds that never came back to them, leaving a window willing to
delete mail and unwilling to move it. Save and copy, print and pipe,
the compose keys, edit, alias, bounce and list-action now call the
same session asks the terminal's pager calls. With them the `:`
commands the session hands the front, the key tables being the front
end's: `bind`, `macro`, `push`, and `exec` resolving pager functions
when the pager is on screen. mark-message (~) was worse than
refused: it reported the binding and made none, the keymap being a
snapshot of the key tables that only a config change rebuilds, which
a generated macro never sends; both fronts rebuild on a bind or a
macro now, the terminal included. And $pager_stop = no reaches the
window: the last page pages into the next undeleted message, a part
view returning to its attachment menu first.

## 2.6.2 (released 2026-09-07)

The last em dashes go. Three earlier sweeps took them out of the
status and error messages, the comments and the doc comments, and
the README and plan prose; twenty-five had grown back since, in
README prose, four plan sections, and three doc comments. Each is
reworded rather than substituted, the way those sweeps did it: a
colon for an appositive, a semicolon for a joined clause,
parentheses where the dash pair was already acting as one. Prose
only, no behaviour: nothing here reaches a string a user sees.

## 2.6.3 (released 2026-09-23)

Real mail, read the way mutt reads it. A corpus sweep (`cargo run
--release -p rmut-core --example corpus`) runs every message under
the IMAP cache through the envelope parser, the threader and the
index format, each inside `catch_unwind`; over the 91,046 messages of
a working account it found no panic, no parse failure and no message
lost in threading, and 32 subjects and senders shown with a raw
`=?utf-8?Q?...?=` in them, one with two U+FFFD for an "í". Both are
mail out of spec that mutt reads anyway: mailparse takes an encoded
word only with whitespace either side and converts each word on its
own, where mutt's `find_encoded_word` asks nothing of the
surroundings and `rfc2047_decode` converts adjacent words of one
charset together, so a character split across two of them joins.
`rfc2047.rs` ports those, unfolding the way `mutt_read_rfc822_line`
does, and every displayed header goes through it; the header cache
records which decoder wrote it, since its key only notices a file
that changed and none of these had.

And Esc then a key is the Alt binding. mutt spells every Alt key
`Esc x`, and its keymap waits after an Esc for the rest; rmut only
had Alt when the terminal delivered the two bytes together, so Esc,
a pause, then / was a forward search and search-reverse needed Alt
held down. The index, the pager and the compose menu now hold an Esc
for the next key in both fronts; Esc Esc is Esc's own binding, which
in the pager is back to the index.

## 2.6.4 (released 2026-09-23)

Alt in the window. rmut-egui turned a Ctrl/Alt chord into a key
through egui's key name, taken only when one character long: letters
and digits, never punctuation, which egui names in words ("Slash").
Alt+/ was dropped, and because egui-winit withholds a chord's text
only under Ctrl, the "/" still arrived as text and opened a forward
search; 2.6.3's Esc prefix was the only way to search-reverse there.
The chord's character is now egui's symbol for the key. The same
egui-winit rule sent every Alt letter twice, chord and then text
(Alt+v folding the thread, then v opening the attachment menu); the
text an Alt chord brings is dropped when it is that chord's own
character, and kept otherwise.

## 2.7.0 (released 2026-09-24)

R55's leftovers: nothing a user starts waits on the server with the
screen stopped any more. A switch to another folder of the account is
a SELECT on the connection's thread; another account, or a SELECT the
server refuses, connects on a thread of its own, the password asked
for first on the main thread since a pinentry may want the terminal.
Meanwhile the old mailbox stays on screen, the message line narrates,
the keys typed wait for the mailbox that is coming (mutt's typeahead,
macros included), and Ctrl+G gives up and leaves you where you were.
A switch that fails part way puts the connection back: the old
folder's facts return, and the next operation SELECTs it again before
running, so nothing lands in the folder the abort left selected. The
folder browser opens at once from the last LIST and fills in when the
fresh one lands (`Request::FoldersChanged`). A limit, search or
D/U/T pattern with a `~b` term asks the server first and runs again
when the answer is in. Saving or copying to a server folder is one
batch of APPENDs, the deleted marks and the undo step following the
answer; the Fcc after a send, write-fcc and an edited copy go the
same way. The window gained Ctrl+G, which it never had.

The machinery: `Pending::Then`, a boxed continuation, beside the old
named kinds; `deferred` became a queue, and `start` queues behind a
job in flight rather than overwriting it, which a `$` pressed during
the poll tick used to do, taking the tick's answer as the sync's. A
progress line no longer covers something the user was just told
("created imap:x/Archive"). And the mail still inside its $undo_send
window survives a mailbox switch: the switch built a fresh session
and dropped it, unsent.

## 2.8.0 (released 2026-09-25)

R89, the envelope odds. `$use_envelope_from` / `$envelope_from_address`
give sendmail `-f` and SMTP's MAIL FROM, `$dsn_notify` / `$dsn_return`
become `-N` / `-R` or NOTIFY= / RET= where the server offers DSN.
`$reply_self` off, mutt's default, sends a reply to my own message to
its recipients; rmut used to send it back to me. `$fcc_attach` can keep
the sent copy to its text (or ask), `$fcc_clear` keeps it out of the
signature and the encryption. `$forward_edit` takes a forward past the
editor, or asks. And `f` in the attachment menu forwards the part under
the cursor, quoted when it is text and attached when it is not, which
is what `$mime_forward_rest` decides. The plan also gained R91
(clickable and copyable URLs) and R92 (markdown compose), both asked
for by name.

Fixed on the way: the window's embedded-nvim test ran the real nvim
with the user's own config, and a LazyVim that no longer finishes
starting under nvim 0.12.5 kept its :wq from arriving; the test now
runs `nvim --clean` (`Embedded::start_with`), since what it checks is
rmut's RPC, not anyone's plugins.

## 2.9.0 (released 2026-09-25)

R91, clickable and copyable URLs. The terminal pager's URLs are OSC 8
hyperlinks, which kitty, foot, WezTerm, iTerm2, the VTE terminals and
Windows Terminal open on a click; a URL the pager wrapped links whole
from each of its rows, in the window too, where half of one used to
open half a URL. Ctrl+B in the pager lists the message's links: Enter
opens one with `[ui] url_command`, `y` copies it (OSC 52 in the
terminal, which reaches the clipboard over ssh with nothing installed,
the clipboard itself in the window). `[ui] hyperlinks = false` turns
the links off.

## 2.10.0 (released 2026-09-25)

R92, markdown compose. `M` in the compose menu, or `[mail] markdown =
true` for every draft, sends the text as multipart/alternative: the
text/plain as typed and a text/html rendered from it as markdown, so a
graphical reader sees the formatting and a plain one loses nothing.
Raw HTML in a draft stays text, a bare URL becomes a link, and the
signature keeps its lines. Attachments and PGP wrap the pair like any
body, and a postponed draft remembers the choice. The html comes from
pulldown-cmark, rmut's one new dependency for it.

## 2.11.0 (released 2026-09-26)

R93, the rmut-core review. Temporary files (the draft handed to the
editor, a part for a mailcap viewer, a signature for gpg) are created
fresh with mode 0600 instead of written to a guessable name in /tmp.
SMTP refuses an address with a line break in it rather than sending
it as two commands. Attachment names with quotes or non-ASCII letters
go out RFC 2231-encoded. An mbox sync that a crash cut short leaves a
backup the next sync points at instead of overwriting, and opening a
big maildir does a third of the stat calls it did.

## 2.11.1 (released 2026-09-26)

A fix for 2.11.0, which keyed the header cache on the `,S=` size in a
message's name to save a stat. A message rewritten in place (a label,
a thread broken or linked, an edit) keeps its name and that size, so
after a reopen the index showed the envelope from before the change,
the label gone. The key is the length on disk again. Found checking
the rmut-session review; e2e scenario_label_after_reopen.

## 2.12.0 (released 2026-09-26)

R94, the rmut-session review. On IMAP: a flag changed while a sync
was out reaches the server on the next one instead of being written
off; `c` with changes pending opens its prompt on the first press;
and quitting while a new-mail check is out still sends the sync `q`
asked for, and the background Fcc copies. A message rewritten in
place (a label, a thread operation, an edit) is replaced whole, never
left cut off by a crash. Drafts postponed from an IMAP, mbox or
notmuch mailbox go to `~/.local/share/rmut/postponed` rather than the
cache, and sendmail is told where the options end.

## 2.13.0 (released 2026-09-26)

R95, the rmut-front review. Ctrl+G leaves a line prompt, as in mutt,
and alt+b / alt+f / alt+d move and kill by words instead of typing a
letter. The pager builds a message's rows once per layout rather than
several times a keystroke, so a long patch or log pages without lag,
and it wraps CJK and emoji by the columns they take. mutt's bright
colors import and parse, Delete can be bound, Tab completes the word
at the cursor, %P reads all / end, and the history file is written
whole and private.

## 2.14.0 (released 2026-09-26)

R96, the rmut review. A part opened with a mailcap viewer now goes
into a private directory of its own instead of a guessable one in
/tmp at the default umask, in both fronts. Closing the terminal
(SIGHUP) or a SIGTERM leaves the way q does, so a message held by
undo_send still goes out; before, it died with the process. Y and N
answer questions like y and n, pager search reuses the laid-out rows,
the terminal title carries no control characters, and a long line
prompt scrolls to keep the cursor in view.

## 2.15.0 (released 2026-09-26)

R97, the rmut-egui review. The embedded nvim editor read three of its
screen events one place off, which left its cursor in the first
column, its default colors wrong and its syntax highlighting gone;
they read right now, and `:cq` counts as the editor failing. Closing
the window, by its close button, Alt+F4 or the window manager, or
Ctrl+C in its launching terminal, now sends mail held by undo_send
instead of dropping it. Bold stays readable on a light canvas, and
saving a part never writes through a link at the target name, in
both fronts.

## 2.16.0 (released 2026-09-26)

R98, the workspace review. The release archive now carries the window
too (`rmut-egui`, its desktop entry and a man page of its own), and
`rmut-egui(1)` documents the window's options and every `[gui]`
setting, which nothing did before. For work on rmut itself, the e2e
runner takes scenario names, and a failed scenario no longer leaves
its rmut running.

## 2.48.0 (released 2026-12-08)

- The window's help starts a newcomer off (R149). F1 over the message
  list, and Help > Rmut Help, open the welcome page, which now says in
  plain words what rmut does, the three ways to do anything (the
  menus, the command palette, keys) and what to try in your first five
  minutes. F1 on other screens still opens the page about that screen.
- A new help page, Words rmut uses, explains mailbox, index, pager,
  tag, limit, pattern, thread and the rest, and the getting-started
  pages link to it.
- Setting up your mail starts with your mail account, and says how
  providers such as Gmail want an app password.

## 2.47.1 (released 2026-12-08)

- The window's Edit menu says what its Undo would take back (Undo
  delete, Undo flag, Undo send) and greys it out when there is nothing
  to undo; Find is now Search…, and hovering says what it searches
  (R148).

## 2.47.0 (released 2026-12-08)

- The lines you type in have a selection (R147). Shift with the arrow
  keys, Home or End selects, and typing, a paste or Backspace replaces
  what is selected; in the terminal it shows in reverse video.
- In the window, a drag with the mouse over a prompt, the quick filter
  or the command palette selects, a double click selects a word, and
  Ctrl+A selects the whole line. Ctrl+C and Ctrl+X (and the Edit menu)
  copy and cut the selection, or the whole line with nothing selected.
- The quick filter and the command palette are full lines now: the
  cursor moves, and the line editor's keys work in them.
- The window's selections are easier to see: a solid fill in the
  accent rather than a faint wash.

## 2.46.2 (released 2026-12-08)

- The window: closing it while typing in the quick filter or the
  command palette asks "Quit rmut?" as before, and its Quit button
  (or y) now quits instead of typing a y into the filter (R146).

## 2.46.1 (released 2026-12-08)

- The window's quick filter on an IMAP mailbox: turning on In body
  with words typed no longer empties the bar and leaves the list
  limited with no way to clear it (R145). The words stay while the
  server searches, the clear button shows everything again, and a
  filter changed before the server answers is no longer overridden
  by that answer.

## 2.46.0 (released 2026-12-08)

- Patterns take mutt's `~X`, the number of attachments: `l ~X 1-`
  shows the mail that has any, `~X 2-` two or more (R144). Attachments
  are counted as mutt counts them by default, so a signature or the
  HTML copy of the text is not one.
- The window's quick filter has two more toggles: Attachments, and In
  body, which looks for the words you type in the message text too,
  once you pause typing.
- The window has an Edit menu: Undo, Cut, Copy and Paste for the line
  you are typing in, and Find.
- A message's right-click menu is greyed out while a prompt is open,
  saying why, as the menu bar is.
## 2.45.1 (released 2026-12-08)

- The window, started with no mailbox to open (say from the desktop
  menu, with no mail set up yet), now opens and says why, instead of
  exiting with nothing on screen (R143).
- `set NAME?` answers with the value in force for a setting you never
  set: `set wrap_search?` says `wrap_search`, as the search does. And
  `toggle` (or `set invNAME`) on such a setting turns it off when it is
  on by default, rather than on.
- The man pages' synopses list `--read-only`, `-f`, `--version`,
  `--help` and `--import-muttrc -w`, and rmut.1 no longer claims an
  imported mutt macro that names a function works.

## 2.45.0 (released 2026-12-08)

- The matches at an address prompt go both ways now (R142): Shift+Tab
  takes the previous one, and while Tab's matches are up, Down and Up
  step through them too. In the window, where the command bar suggests
  as you type, Down takes the first suggestion and Up the last; with no
  list up the arrows still recall what you typed before. The same works
  for mailbox names at the save and open prompts.
- Shift+Tab no longer does what Tab does in the window's index (mutt
  keeps the two apart).

## 2.44.1 (released 2026-12-07)

- The window, started with no mailbox named and none configured, now
  finds your mail where the terminal does ($MAIL, ~/Maildir, ~/Mail,
  the mail spool) instead of giving up (R141).
- The window's menus follow your key bindings: an item shows the key
  bound to its function now and runs that function, so moving `;` or
  Alt+v with `bind` no longer makes Tagged > Delete or the Thread menu
  run something else. An item whose function has no key left still
  works.

## 2.44.0 (released 2026-12-07)

- The help's pages have Try it buttons (R140): one press leaves the
  help and runs what the page teaches (a search, the limit, the
  address book, Preferences), on the screen you came from.
- The window says hello: the first start offers a short welcome, and
  after an update a card with what is new since the version you last
  ran. All the release notes are in the help under About, What's new.
  `[gui] welcome = false` turns the card off.
- The command palette finds the help's pages too: type what you want
  to do, and the pages about it are listed after the commands.

## 2.43.0 (released 2026-12-07)

- The help teaches (R139): six pages to get started (the window,
  setting up your mail, reading, writing, finding) and twenty that
  each walk through a task, from tagging and filing to the address
  book, PGP, IMAP, triage and your own keys. Every key they name is
  the key bound now.
- The help's list of pages follows the page you open.
- Corrected documentation: the window is the desktop's mailto:
  handler; keys are bound in `[keys.*]` or at `:`, not in a muttrc;
  the terminals the window looks for; a notification's Mark read is
  taken back with undo (`z`).

## 2.42.0 (released 2026-12-07)

- The help's reference is the manual itself (R138): every section of
  rmut(1) and rmut-egui(1), from the settings to the patterns, is a
  page in the help, searchable, with each setting an entry a link can
  reach. A setting named in the help says your value when your
  configuration sets one.
- F1 opens the help on what you are looking at: a screen's keys, the
  patterns at a limit or search prompt, completing at a To prompt.
  In Preferences, a setting's name opens its entry.

## 2.41.0 (released 2026-12-07)

- A help in the window (R137): F1, Help > Rmut Help, or "guide" in
  the command palette. It opens over whatever you are doing and gives
  it back on Esc, a half-answered question too. Its pages are listed
  on the left; `/` searches all of them; Alt+Left and Alt+Right (or
  the mouse's side buttons) go back and forward.
- Every screen's keys are pages of their own, the index's and the
  message's with the name `bind` and `:exec` take, and every key named
  in the help is the key bound now, yours if you changed it. More
  pages (getting started, how to, the reference) come in the next
  releases.
- The function keys F1 to F12 can be bound with `bind`.

## 2.40.0 (released 2026-12-07)

- An address book on `Q` (R136). It no longer needs a
  `query_command`: it lists your aliases and the people you have
  written to that the query matches (Enter on an empty query lists
  them all), then `query_command`'s answers when you have one. Each
  row says whether it is an alias and how many messages went to it.
- In the list, Enter or `m` writes to the entry, `a` makes an alias
  of it, and `d` forgets an address (a typo once sent stops coming
  back at Tab) or removes an alias, after asking.

## 2.39.0 (released 2026-12-07)

- Tab at To knows people from the first day (R135). The first start
  with no address history learns it from your Sent folder by itself,
  in the background, with a note when it is done
  (`address_history = false` in `[mail]` stops it, as it stops the
  rest).
- `learn-addresses`, a new function: `:exec learn-addresses`, the
  command palette, a key you `bind`, or Mailbox > Learn addresses
  from sent mail in the window. It learns as `rmut --learn-addresses`
  does, without holding up the mailbox you have open.
- Tab at an address prompt that finds nothing, with nothing learned
  yet, now says so and how to learn.

## 2.38.2 (released 2026-12-07)

- `rmut --learn-addresses` reads all of a big IMAP Sent folder (R134):
  it stopped at the newest 500 messages without saying so. Run it
  again to learn the rest; nothing is counted twice.

## 2.38.1 (released 2026-12-07)

- Drafts marked with `d` in the recall list now look like deleted
  messages in the index (R133): in the theme's deleted color (red by
  default) in the terminal and the window's classic look, dimmed and
  struck through in the modern one. The classic window's list numbers
  its rows, as the terminal's does.

## 2.38.0 (released 2026-12-07)

- The recall list deletes postponed drafts, as mutt's postponed menu
  does (R132): `d` marks the draft at the cursor (a D in its row, a
  trash mark in the window) and `u` unmarks it, both moving on.
  Leaving with `q` asks "Purge N deleted draft(s)?", Enter purging
  (`[mail] delete = "yes"` purges without asking, `"no"` keeps them);
  recalling a draft purges the other marked ones. Only files of the
  postponed folder are ever deleted.

## 2.37.0 (released 2026-12-07)

Paste, and addresses without typing them out (R128 to R131):

- Pasting works at To and every other prompt, in both front ends. A
  copied list of addresses, one a line, goes in joined with commas;
  elsewhere the lines are joined with spaces. In the terminal a
  pasted newline no longer answers the prompt, and with no prompt
  open a paste does nothing, so pasted text never runs as keys
  (rmut now turns on the terminal's bracketed paste).
- In the window, Ctrl+V, middle click, Shift+Insert and Ctrl+Shift+V
  paste, and Ctrl+C and Ctrl+X copy and cut the whole prompt line
  (also in the filter bar and the palette). The embedded Neovim gets
  pastes and Ctrl+C; its visual block is Ctrl+Q, as Ctrl+V pastes.
- In the window, a menu item or a click no longer types into an open
  prompt: the menus' items are greyed out while a prompt is open, and
  a click says to answer it first. A click elsewhere closes the
  palette.
- rmut remembers whom you write to: every message you send adds its
  To, Cc and Bcc, with names, to `~/.local/share/rmut/addresses`
  (never mail you receive, never your own addresses;
  `[mail] address_history = false` turns it off). Tab at an address
  prompt finds people by any part of their name or address, accents
  aside ("nova" finds Novák): your aliases first, then the people you
  write to most, then `query_command`. The window suggests them as
  you type.
- `rmut --learn-addresses` fills that history once from your Sent
  folder, so Tab knows people from the first day.
- Alt+a at an address prompt saves the address Tab filled in as an
  alias, then gives you the line back.
- `a` (create-alias) asks as mutt does: the nick, then the address,
  which is the recipient on a message you sent and the Reply-To
  before the From otherwise; Tab lists the message's other
  addresses. A nick you already have is refused instead of being
  overridden. With no message open it asks for the address first.
- `[mail] alias_nudge = true` mentions, on the third message to an
  address with no alias, how to make one.

## 2.36.0 (released 2026-12-06)

The window, a step toward a desktop mail client (R126, R127):

- A filter bar over the list, in the modern look: type and the list
  narrows to messages whose sender, recipients or subject hold every
  word, with toggles for unread, flagged and mail to you, and a count
  of what is left. Ctrl+Shift+K, a click, Mailbox → Quick filter or
  the palette give it the keyboard; Enter hands it back, Esc empties
  it. A limit set with `l` stays under it.
- New mail while the window is in the background is a desktop
  notification naming the new messages, with Open (the window
  forward, on the first of them) and Mark read (those messages only;
  `u` takes it back). A newer one replaces the last.
- JPEG, GIF and WebP pictures show in messages and in the image view;
  only PNG did.
- `rmut-egui mailto:...` starts that draft, and the menu entry offers
  the window as the desktop's handler for mail links
  (`xdg-mime default rmut-egui.desktop x-scheme-handler/mailto`).
- Screen readers: the window now speaks AT-SPI when the desktop has
  accessibility on.

## 2.35.0 (released 2026-12-05)

- A command after `;` (tag-prefix) says how many messages it will
  act on: the message line reads `Tag- (3 messages)`, and the prompt
  that follows counts them again (`Save 3 tagged messages to
  mailbox:`, and the same for copy, decode, decrypt, pipe, bounce,
  print and label). The count includes tagged messages a limit
  hides, since the command takes them too.

## 2.34.0 (released 2026-12-05)

The window's modernization, finished (R124), and what using it on a
desktop turned up.

- The remaining screens wear the new look: the attachment menu, the
  postponed, address and link lists, the folder and file browsers and
  the triage review are lists with icons, the About box and the
  opening screen are cards, and the built-in editor is a sheet under a
  toolbar.
- Questions are dialogs: quit, purge, print, postpone, the sort menu
  and the rest come up in the middle of the window with their answers
  as buttons (each showing its key); the keys work as before, Esc
  calls it off.
- The window remembers its size and whether it was maximized, opens
  at most of the screen the first time, and shrinks to fit a smaller
  screen. Preferences sizes it with two sliders, or maximizes it.
- Preferences takes effect as you change it and keeps it when it
  closes: no more Apply and Save. It has a Keys section listing the
  keys in force.
- The index shows who a message is for (mutt's + T C F L marks, as
  pictures), a paperclip for attachments, and the lines or size.
- The command palette (Ctrl+Shift+P) also lists a message's own
  actions and the window's (preferences, zoom, the file chooser).
- Progress ("fetching…") shows in the footer beside its spinner
  rather than as a pop-up note; the bundled fonts are smaller.
- Fixed: the divider beside the message pane would not drag; the
  sidebar's edge now drags too.
- Fixed: the wheel over a dialog scrolled the mail under it.
- Fixed: long lists (links, attachments, folders) kept their cursor
  off the screen past the first page.
- Fixed: under fractional scaling the window could not open larger
  than half the screen.

## 2.33.0 (released 2026-12-04)

The last of the window's modernization (R123).

- The compose menu is a form: click a header to change it (the same
  question its key asks), attachments are cards whose "inline" and
  "delete after sending" marks toggle with a click, and Send, Edit,
  Attach, Detach, Postpone and Cancel are buttons.
- Preferences is a settings window with Appearance, Reading and
  Compose sections, the look, colors and layout among them, and a
  preview of the colors as you choose them.
- Fixed: applying Preferences no longer fixes the window's colors
  to the old dark pair; your own background and text are a choice
  of their own, and otherwise the light, dark or system palette
  holds.

## 2.32.0 (released 2026-12-04)

The window's layout and ways to find things (R122).

- Split layout, on by default: open a message and it shows beside
  the mail list, which stays on the left (drag the divider to size
  it); q closes the message. `[gui] layout = "classic"` keeps the
  message in the list's place.
- The sidebar shows an icon for Inbox, Sent, Drafts, Trash, Archive
  and Spam, a count of new mail, and account headings when there are
  several; drag a message from the list onto a mailbox to save it
  there.
- Ctrl+Shift+P opens a command palette: every function by name, what
  it does and its key; type a few letters, Enter runs it. It is in
  the Help menu too.
- The help screen is a cheat sheet, keys drawn as keys.

## 2.31.0 (released 2026-12-04)

The window's mail list and reading view, modernized (R121).

- With the default `$index_format`, the index is a list of columns:
  an unread dot, the sender in bold while unread, thread lines that
  join replies to their parents (dashed where only the subject
  placed them), a folded thread's count, the subject, the label as
  a chip, flag and replied marks, and the date as you would say it
  (14:02 today, Tue this week, 3 Mar this year). The cursor is a
  soft accent, a tag a bar down the left edge. A `$index_format` of
  your own is drawn as before.
- A message reads in a centered column at most 84 characters wide;
  its headers sit on a card, quoted text has a colored bar for each
  depth, attachments show as chips with a paperclip, and pictures
  have rounded corners.

## 2.30.0 (released 2026-12-04)

The window gets a look of its own (R120, the first of four rounds).

- A modern look, on by default: Inter for text and JetBrains Mono for
  the index and quotes (both bundled, under the SIL Open Font
  License), Phosphor icons, rounded surfaces with room around them,
  and a palette that follows the desktop's light or dark
  (`[gui] appearance = "system" | "dark" | "light"`).
- The help line is a row of key chips you can click; the status line
  is a footer of chips (messages, new, to delete, tagged, limit,
  sort, read-only); notes appear as toasts that fade, errors stay;
  the prompt floats as a command bar with Tab's candidates listed;
  a thin bar sweeps the top while the server is busy, with a Cancel
  button in the footer.
- `[gui] look = "classic"` keeps the window as it was. A
  `$status_format` of your own keeps its text line.
- Dependencies updated: egui 0.38, ratatui 0.30, mailparse 0.19,
  toml 1 and everything compatible. In the terminal, Ctrl+L and the
  return from an editor or shell repaint without asking the
  terminal where its cursor is (ratatui 0.30 would have waited for
  an answer, and quit where none came).

## 2.29.2 (released 2026-12-04)

- `--import-muttrc`: a bare `ignore` or `unignore` line (no header
  names) no longer imports an empty list that would show every
  header; it changes nothing, as before 2.28.3.
- Noted for 2.28.1, found since: before it, a message with
  attachments or a signature sent over SMTP had its lines rewritten
  to LF and any body line beginning `Bcc:` dropped on the way out.

## 2.29.1 (released 2026-12-04)

Fixes to what 2.29.0 gave the window, and Ctrl+Z there (R119).

- In the window's folder browser a click on a directory, or on `..`,
  lists it as Enter does, instead of trying to open it as a mailbox.
- `=name` and `+name` at the window's browse and create prompts mean
  a mailbox under `$folder`, as in the terminal.
- Tab on an empty Esc c (open read-only) prompt opens the folder
  browser read-only too, in both front ends: what you pick there
  opens read-only, as asked.
- Ctrl+Z in the window minimizes it, rather than saying it is not in
  the window yet.

## 2.29.0 (released 2026-12-04)

The second code-health round (R118) is done; what the two front
ends do alike now lives once, in rmut-front.

- The window's folder browser does what the terminal's does: c lists
  a directory, C creates a mailbox, d deletes one, r renames it, s
  and u subscribe and unsubscribe, T shows only the subscribed. It
  opens on the mailbox you are in, and waits for a sync still owed
  before it shows.
- Everything else should behave as in 2.28.4: the prompts, Tab
  completion, the file browser, the attachment and compose menus,
  the pager's search and the postponed and query lists moved into
  shared code, with tests of their own.

## 2.28.4 (released 2026-12-04)

The window catches up with the terminal where the two had drifted
(R118, moving shared code into rmut-front).

- The pager's skip-quoted (`S`) works in the window, and
  toggle-quoted (`T`) keeps your place instead of jumping to the top.
- Typing a number in the window's index, then Enter, goes to that
  message, as in mutt and the terminal.
- what-key in the window asks in mutt's words and gives each key's
  octal and decimal code; Ctrl+G ends it quietly.
- The window's help screen takes `i`, Home and End.

## 2.28.3 (released 2026-12-04)

Two more fixes from the code-health round (R118).

- Ctrl+G pressed just as a send finished was taken by the send
  ("aborted: sending", though it had gone out), and the slow fetch
  it was meant for carried on. A finished send is now collected
  first, and the key stops what is still going on.
- `--import-muttrc` reads `color`, `ignore`/`unignore`, `alternates`,
  `alternative_order` and `my_hdr` the way `:` does: an `ignore`
  after an `unignore` of the same header hides it, and a colour line
  whose pattern or regex does not parse is listed as not imported,
  with the reason, rather than written into the config.

## 2.28.2 (released 2026-12-04)

Three fixes found while tidying the code (R118, under way).

- On IMAP, if the connection's thread has gone, an operation that
  needs a message's body (pipe, save, print, view) is refused with
  "the connection is gone" rather than run on the headers alone, and
  `$` no longer marks locally what the server never received.
- A label, or the threading headers that break-thread and
  link-threads write, always goes into the header block: a message
  whose body holds a blank line with Windows line endings (an
  attachment's) used to get it in the middle of its body.
- An mbox message with Windows line endings no longer has a
  `Status:` line in its body read, or rewritten, as its flags.

## 2.28.1 (released 2026-12-04)

The last two fixes of the second review (R117).

- A message forwarded as an attachment, or attached with
  attach-message, goes out exactly as it came: an 8bit message in
  Latin-1 or another charset that is not UTF-8 no longer has its
  accented letters replaced by U+FFFD, on the wire or in the sent
  copy, and signing such a message no longer crashes rmut. The same
  holds for `rmut -a` on the command line.
- The window: asking for the file chooser again after the desktop's
  portal never showed it takes the first request back, rather than
  leaving a thread waiting on it for the rest of the session.

## 2.28.0 (released 2026-12-04)

Sending no longer stops the screen, and the rest of the review's
fixes.

- A message goes out over SMTP (or to sendmail) on a thread of its
  own, and so does a bounce: the screen answers keys while a slow
  server takes it, the message line says "sending...", and Ctrl+G
  gives up on it and puts the draft back in the compose menu. One
  goes at a time; a message sent meanwhile waits its turn.
- The attachment menu on an IMAP message not yet fetched fetches it
  in the background too.
- The terminal's cursor shows again while another program has the
  terminal (Ctrl+Z, `!`, the "Press Enter" line).
- The attachment, query, URL and postponed lists scroll with the
  cursor instead of letting it walk off the bottom.
- `:set sidebar_visible` in the terminal shows the mailboxes at once.
- `:set notmuch` works (it read as "no" + "tmuch"); `set X=no` gives
  a text option the word "no" instead of unsetting it; `:set sort`
  takes every order the config does (label, to, date-received,
  mailbox-order...), and `sort_aux` any of them with `last-`.
- A config file that is there but cannot be read says so at startup
  instead of being silently ignored.
- An IMAP server's keepalives no longer count as mailbox changes, so
  an idle connection stops re-reading the folder every few minutes.
- The window notifies each arrival once even when two read alike,
  releases images it no longer shows, and an nvim resize can no
  longer crash it.
- OAUTHBEARER logins work with a user name holding `=` or `,`.

## 2.27.4 (released 2026-12-04)

Fixes for mail that could be lost or go wrong, from the same review.

- A save, copy, pipe, print or bounce that waited for a message's
  body on IMAP acted on whatever was selected when the body arrived,
  so `j` pressed meanwhile could save (and delete) the next message.
  Keys typed while it waits now wait for it.
- A bounce sends the original byte for byte; a message in Latin-1
  or another non-UTF-8 charset was damaged on the way.
- Undeleting a message marked with purge-message (by pattern, by
  thread, by undo or in the pager) now takes the purge mark off too,
  so a later delete goes through $trash again. The pager's `d`
  follows $flag_safe and $delete_untag as the index's does.
- A dropped connection no longer makes rmut file the Fcc copy twice,
  copy a message twice, or repeat a folder command.
- The IMAP cache is written whole, so a full disk cannot leave a cut
  message that is never fetched again.
- An Fcc naming another folder of the account (by hand or by
  fcc-hook) is kept there; it used to fail. The fcc-hook sees the
  draft's file, a draft that cannot be read comes back instead of
  vanishing, and no question before a send is asked twice.
- Switching mailbox while the server still has a copy or a sync to
  finish waits for it instead of losing it, without stopping the
  screen.
- Both front ends leave a mailbox the same way: the window now ages
  unread mail to old ($mark_old) and drops message-hook settings, and
  next-unread-mailbox waits for pending deletions.
- An address picked from the query menu is kept when the recall
  question comes first.
- A raw edit whose copy cannot be read back leaves the message
  alone; it used to empty it.
- The window ignores menu clicks while an editor runs (one could
  start a second editor and lose the first draft).
- A crash in the terminal still sends mail held by $undo_send.
- Each recipient gets the message once, however often and in
  whatever case the headers name them; Message-IDs no longer repeat
  within a millisecond; very long lines go out quoted-printable.
- The test suite no longer fills `~/.cache/rmut/headers`.

## 2.27.3 (released 2026-12-04)

Security fixes, from a review of the whole code: mail and links from
outside can no longer do what they should not.

- A `mailto:` link (as list-action offers from a mailing list's
  headers) could add hidden headers such as a Bcc to your draft
  through its to, cc or bcc fields; every field is one line now. A
  `+` in an address (jane+lists@example.com) stays a `+`, and
  `Mailto:` in any case is understood.
- A crafted HTML message could take minutes to open; it now renders
  in time proportional to its size, and deep nesting no longer
  multiplies its length.
- A message nesting its parts or its References thousands deep could
  crash rmut every time the mailbox was opened. Such a message now
  says it nests too deep; threading copes with any length of chain.
- gpg's status lines are read from a file of their own, so text a
  message makes gpg print can no longer pass for a good signature
  (the SigSpoof attack); with several signatures, a bad one is what
  is shown.
- Numbers from an IMAP server past 32 bits are refused instead of
  wrapping onto another message, and a server that never finishes
  its answer runs into a limit instead of filling memory (SMTP too).
- `~d` offsets and `%` widths that are too large are errors or
  capped, instead of overflowing.
- create-alias keeps each alias on one line, so a crafted sender
  cannot override another alias.

## 2.27.2 (released 2026-12-04)

In the window's pager, error-history with `$error_history` set to 0
now says "Error History is disabled." as the index does, instead of
opening an empty screen, and suspend says to minimize the window as
it does from the index. Inside: the pager's functions that the index
has too (reply, save, pipe, print, the questions and the rest) now
run through the same code from both menus and both front ends,
instead of a copy in each pager.

## 2.27.1 (released 2026-12-03)

The recall question ("(n)ew message or (r)ecall postponed?") now
takes R and N as r and n, as every other one-key question does; the
question itself is asked by the shared session now rather than by
each front end. Inside: the mailcap files are read from `$MAILCAPS`
(or mutt's usual list) once, when the mailbox opens, and the window's
tests hand theirs in instead of changing the environment under the
other tests.

## 2.27.0 (released 2026-12-03)

R116 finished, and with it the code health rounds. On an IMAP
account, nothing you start from the index or pager waits on the
server with the screen stopped any more. A reply, group reply, list
reply or forward of a message whose body is not cached yet, and
list-action, urls, copy-body, resend and edit, fetch the body with
"fetching the message... (Ctrl+G aborts)" on the message line, then
carry on; keys typed meanwhile wait for the question or screen that
comes. Creating, deleting, renaming and (un)subscribing a folder on
the server, and $trash's copy before a purge, go the same way, and
Ctrl+G gives up on them (an abandoned trash copy purges nothing). A
purge on the way out still copies to the trash and then purges.
Fixed: a message held by undo_send waited for any slow IMAP job in
flight before it went out, with the screen stopped; and the %l line
count now shows once a body has been fetched in the background.

## 2.26.1 (released 2026-12-03)

R114 finished. Fixed: Ctrl+G on a folder opening in the background
(one of another account, or one the live connection could not
switch to) only stopped waiting for it, and the connection hung on
until the server answered or the I/O timeout ran out; it is now cut
at once. The last waits on the network from the index and pager
(reply quoting, list-action, the folder commands, $trash) are the
next round, R116.

## 2.26.0 (released 2026-12-03)

R113 finished. `rmut --import-muttrc` writes its config through the
same types rmut reads it with, so what it writes always loads: the
keys of each section come in alphabetical order, and the hints that
sat next to a key (which format specifiers rmut renders, the
password advice) are gathered in a notes block at the top. It now
also carries over `pipe_decode`, `print_decode`, `pipe_split`,
`print_split`, `pipe_sep` and `error_history`, which it used to list
as having no rmut equivalent; and a `pager_index_lines` too large to
be one is skipped instead of written into a config that would not
load. Fixed: the window's Preferences dialog could save a gui.toml
that did not load, when a font or terminal path held a control
character. Inside: one option table serves `:set` and the importer,
and the network defaults are written down once.

## 2.25.0 (released 2026-12-03)

R115 and most of R113 and R114. Ctrl+G now gives up on a
`triage_command` that is taking too long: the command is ended, with
whatever it started, and triage can be run again. Fixed: a cache file
that failed to write in the middle of an IMAP refresh was taken for a
dropped connection, so the account reconnected and ran the refresh
again; now only the network's own errors do that. In the window, a
file chooser the desktop never answers no longer blocks the next
"Attach files" for good (after 30 seconds a second one replaces it),
and looking for an installed terminal for the editor happens once
instead of on every edit. Sorting by sender, subject, label or
recipient on a large mailbox works out each message's key once, and
the TLS setup (the certificate stores) is read once per session
instead of on every connection. Inside: the session's questions,
save versus copy, thread scope and message steps are types rather
than bools; the pager's and the index's function tables come from one
list each; an IMAP response line is capped across its literals as a
whole. For crates using rmut-session: `Session::deliver` and the
folder commands return their errors, `Session::writable` answers
whether the mailbox may be written, and `abort`/`abortable` cover the
triage command as well as the network.

## 2.24.1 (released 2026-12-03)

R112 finished; nothing changes in what rmut does. For crates that
drive rmut-session: a question's token is a `LineAsk` or a `KeyAsk`
now, and `Session::answer` takes an `Answer` that carries it
(`Answer::Line(LineAsk, &str)`, `Answer::Key(KeyAsk, Key)`), so a key
can no longer be handed to a line question; `AskKind` is gone. Save
versus copy is `CopyOp`, a thread operation's reach is `ThreadScope`,
and `step_message` takes a `Direction` and a `Landing` instead of two
bools.

## 2.24.0 (released 2026-12-01)

R109 to R112, the code-health rounds, and the bugs they turned up.
`:set quit=no` (and delete, include, postpone and the other
quadoptions set to no) put the option back to its default instead of
no; `unset` on a quadoption is no now, as in mutt. A misspelt
quadoption or `auth` value is refused when the config loads, as a bad
boolean always was. The message line answers again when the session
asks what was last said, so a failing hook's error names the hook,
fetch-mail no longer writes "checked for new mail" over the arrival
it found, the $undo_send countdown no longer hides an error, and
delivery errors on the way out are reported. The terminal's editor,
shell and Ctrl+Z hand the screen over without stacking a panic hook
each time. Inside: rmut needs Rust 1.95; the session, both front
ends and the window's painting are split into modules; and what both
front ends copied (pager actions, scrolling, the compose menu,
`:bind`) is shared in rmut-front, with unit tests.

## 2.23.1 (released 2026-12-01)

R108, the defects a read-through of the code found. A server reply
cut through a character no longer panics the SMTP send, and a `~z`
size past u64 is refused instead of overflowing. In the window, a
pager over one attachment part refuses d, u, F, t, j and k as the
terminal does, instead of acting on the message behind it. A muttrc
value with a control character imports as valid TOML. Two actions
remapped to one key settle the same way every run (the later name
wins, with a warning). The bell rings once, in the terminal only, and
`:set beep=no` silences it. Changing mailbox while a slow server is
still sending a message cuts the fetch short instead of freezing the
screen, and the window's new-mail notifications leave no zombie
processes. The e2e suite runs in parallel: 4 minutes down to 34 s.

## 2.23.0 (released 2026-11-27)

R107, copying to the clipboard. In the pager `y` (copy-body) copies
the message body as the pager shows it: decoded, HTML as text, wrapped
lines whole, without the `[-- ... --]` notices. In the attachment menu
`y` copies a text part, an HTML one rendered. The terminal copies
through OSC 52, so it works over ssh; in the index copy-body has no
key, since `y` there is the mailbox list. In the window a drag over
the message text and Ctrl+C copy that, a right click on the text
offers Copy body, Select page and Copy (the selected page), and the
index's right-click menu gains Copy body.

## 2.22.3 (released 2026-11-12)

A header longer than the pager is wide, such as a Cc with many
recipients, now wraps between words onto indented rows in both the
terminal and the window. Before, it ran off the right edge and the
addresses past it could not be seen at all. A URL in a wrapped header
stays a link on every row it spans.

## 2.22.2 (released 2026-11-05)

After a `$` sync the cursor stays put instead of jumping to the end of
the index. It used to jump whenever its message was purged, or had a
flag change written, which renames the file. Now it stays on the
message if that survives, otherwise it takes the next one, then the
previous one, as mutt does. A folded thread also stays folded when
its root message is renamed by the sync.

## 2.22.1 (released 2026-10-22)

Turning an HTML body into text could panic on a multibyte character
(a Czech `ě` right where an `&` entity was looked for, or in a tag
attribute), and the panic failed a whole `rmut --export`. Both spots
are fixed, and the export no longer stops at one bad message: a body
that cannot be read or converted leaves its record with an empty
body and an `error` field, and a warning on stderr names it.

## 2.22.0 (released 2026-10-22)

`rmut --export --no-body` stops each record at the headers (Message-ID,
date, From, To, Cc, Subject, status, list, label), leaving out body and
attachments. On IMAP that means nothing is downloaded, so a whole
INBOX lists at once from the cache; a `~b` or `~B` in the pattern
still fetches what it needs to match. List first, then export the
messages you want whole with `~i <id>`.

## 2.21.0 (released 2026-10-22)

R106, headless export: `rmut --export PATTERN` writes the messages a
limit pattern matches (`all` for the whole folder) without the TUI,
as JSON lines or Markdown (`--format jsonl|md`), to stdout or a file
only you can read (`-o`), for an outside program to digest:
`rmut --export '~b invoice ~d <30d' imap:work | claude -p '...'`.
Each record carries the Message-ID, mailbox, file, UID, date, From,
To, Cc, Subject, status, list, label, attachments and the decoded
body without quoting or signature. It is read-only: nothing is
marked read, nothing synced, encrypted mail stays encrypted. On IMAP
a plain `~b` is searched on the server, a `~B` fetches the uncached
bodies first so no match is missed, and a huge folder is exported
whole rather than up to the 500 headers a first open mirrors.
Message bodies now come from the server 50 per round trip instead of
one, which speeds up triage, tagged pipe and print on IMAP too.

## 2.20.2 (released 2026-10-15)

A reply to an IMAP message not yet opened quotes it. The cache holds
such a message as headers only until it is read, and the reply quoted
that file, so the draft carried the attribution line and nothing
under it; a forward quoted or attached the same empty message. Every
read of a message's body now fetches it first, as opening it always
did. scenario_imap replies to a message it never opened, and checks
the quote and the Answered flag the sync stores.

## 2.20.1 (released 2026-10-15)

R105: a reply you send marks the message it answers replied, as mutt
does. The `r` shows at once, and the next sync writes it to the folder
(the Answered flag on IMAP). Before this, rmut only showed the mark
when another client had set it.

## 2.20.0 (released 2026-10-15)

R103, triage by an outside command: Alt+i hands the visible messages
to `[mail] triage_command` (`claude -p`, `llm`, `ollama run`...) and
shows its digest and proposed flag/read/tag/label marks for review
before anything applies. R104: `?` opens with a legend of the index
marks (`N` new, `O` old, `r` replied, `D` deleted, `!` flagged, and
`+ T C F L *` for how the mail reaches you), and the README and man
page explain them too.

## 2.19.2 (released 2026-10-14)

The window's menus say what their items will do: Tag/Untag,
Flag/Unflag and Collapse/Expand (thread, all threads) follow the
message, Delete or Undelete is greyed out when it would change
nothing, the Thread items are greyed out outside thread sort with
the reason on hover, and the Sort menu ticks the sort in force.

## 2.19.1 (released 2026-10-14)

R102: q, and in the window the close button, ask "Quit rmut?
([yes]/no)" before leaving; `quit = "yes"` under [mail] keeps the
instant quit. A bugfix: threading by subject dropped every reply
whose original is not in the same folder from the index (most of a
Sent folder, since 2.0.2); they are all listed again.

## 2.19.0 (released 2026-10-13)

R101, picking files: Tab completion and mutt's file browser at the
file prompts (tag several to attach them at once), and in the window
the desktop's file chooser and drag and drop on the compose menu. A
bugfix: q on the compose menu asks its postpone question over the
menu, and a stray key no longer answers it by putting the draft back.
`just gui` runs the window from a checkout. See R101.

## 2.18.0 (released 2026-10-08)

R100, the leftovers: next-tagged / previous-tagged, display_filter, a
subscribed-only folder browser (imap_list_subscribed, T), and deleting
attachments from a message in the attachment menu. See R100.

## 2.17.0 (released 2026-10-08)

R99, the rest of mutt's PGP: opportunistic encryption, the subject
protected inside encrypted mail going out, Ctrl+K extract-keys, Esc k
mail-key, decrypt-save and decrypt-copy, postponed drafts that keep
their security (and with postpone_encrypt are stored encrypted), and
revealed subjects optionally kept in the header cache. See R99.

## 2.16.8 (released 2026-10-08)

Three follow-ups to 2.16.7. An encrypted subject: a client that
protects its headers sends "..." outside and the real subject on the
top part of the plaintext, its Content-Type marked
protected-headers="v1". The opened message now takes those fields
over the outer ones (pgp::protected_names), so the pager shows the
real subject, and the session puts it on the envelope, so the index,
~s and a reply's subject have it too. Memory only, like mutt without
$crypt_protected_headers_save: a fresh start shows "..." until the
message is opened again.

~b and ~B on encrypted mail: the session keeps the decrypted text body
of each message opened, by its maildir name without the flags (a read
mark renames the file), and the pattern oracle answers from it. A
search never runs gpg, so mail not opened this session is still
searched as ciphertext.

And IMAP folder names outside ASCII, left from R93: LIST answers in
modified UTF-7 (RFC 3501 5.1.3), which rmut showed as it came
(Odeslan&AOE- po&AWE-ta) and refused to send when typed as text. Now
names are text inside rmut and the server's spelling on the wire
(imap::encode_mailbox in mailbox_arg, decode_mailbox in parse_list).
A name spelled the mutt way in the config is decoded on the way in
(clean_mailbox, canonical_spec), and the cache directory keeps the
wire spelling, so existing caches are still found. The decoder is
strict, so text such as "Q&A-list" is never taken for an encoded name.

## 2.16.7 (released 2026-10-08)

Encrypted mail read the same everywhere, not only in the pager. The
pager decrypted, but a reply quoted the raw file (nothing for PGP/MIME,
the armor for inline PGP), and the attachment menu listed the two
PGP/MIME wrapper parts, so an attachment inside the encryption could
not be saved, viewed or forwarded. pgp::view now hands back the whole
message as it reads opened, every decrypted part spliced in where its
ciphertext stood, and the session keeps the last one (in memory) for
the attachment menu, replies, forwards and resends to read from
(Session::readable).

And three shapes that went undecrypted: PGP/MIME that Exchange rewrote
as multipart/mixed (the same two parts, an empty text part in front;
mutt's malformed_multipart_pgp_encrypted), inline armor after other
text such as a greeting, now marked off with mutt's BEGIN/END lines
when there is text around it, and inline plaintext in a charset other
than UTF-8, now read in the charset the part declares (us-ascii, a
label for the armor only, still reads as UTF-8). Searching bodies with
~b still sees the ciphertext: it does not run gpg per message.

## 2.16.6 (released 2026-10-08)

A clearer verdict on mail that cannot be decrypted. The message named
every key it was encrypted to, then the one user id gpg printed, so a
list of several ids read as if all of them were the reader's. Now each
key whose public half is in the keyring gets its own user id and
creation date, and the rest, the other recipients' keys, are counted:
"no secret key for <id> (<user id>, created <date>) or the 4 other
recipients' keys" (pgp::no_secret).

And a key typed while the terminal resizes is no longer held back.
crossterm's default event source waits edge-triggered and, when a
resize and a key arrive in the same wakeup, returns the resize and
leaves the key unread until the next one is typed. rmut now builds
crossterm with its poll(2) source (use-dev-tty), which keeps the key
reported. The e2e runner resizes the window to force full repaints,
which is why the compose scenarios timed out now and then.

## 2.16.5 (released 2026-10-08)

A fix for encrypted mail that comes through a mailing list. A list
that appends its footer wraps the PGP/MIME message in a
multipart/mixed, and only a multipart/encrypted at the top of the
message was decrypted, so the pager showed the two encrypted parts
as attachments and the footer. Now every multipart/encrypted in the
tree is decrypted and its plaintext entity put where the part stood
(pgp::view_nested), so the message renders whole: the decrypted
text, its attachments, then the footer. The reply-crypto defaults
count such a message as encrypted too (pgp::classify).

## 2.16.4 (released 2026-10-03)

A fix for how the folder browser names IMAP folders. Each row printed
its raw spec, so an account imported from a muttrc showed imap:mutt/
in front of every folder, and the terminal sidebar showed mutt/INBOX.
Now a folder reads as mutt names it under $folder, INBOX or Archive,
with the account in front only when several are configured
(remote::display_spec), in both front ends. Display only: the rows
still hold the full spec, so opening a folder works as before.

## 2.16.3 (released 2026-10-02)

Fixes for mail that is not plain ASCII, in both directions. A plain
message (no attachment, no PGP, no markdown) went out with no
MIME-Version or Content-Type unless text_flowed was on, its 8-bit
UTF-8 undeclared, and no header was ever RFC 2047-encoded, so a
subject or a display name with an accent went out raw; a reader that
does not guess UTF-8 showed both garbled. Now the text is always
declared utf-8, and every header that is not ASCII is encoded as
mutt's rfc2047_encode_envelope and encode_headers do it (rfc2047.rs
ports mutt's encoder: encoded words of at most 75 characters, never a
character split between two, display names only in an address list).
And rmut read an undeclared body as us-ascii, which mailparse decodes
as windows-1252, so its own earlier mail showed garbled; a text part
that declares no charset is now read as UTF-8, as mutt passes it
through.

## 2.16.2 (released 2026-10-01)

A fix for an encrypted message its own sender could not read. The
copy kept is encrypted to the From address too, and gpg picks the key
by address: with a keyserver in auto-key-locate it fetched an old key
for it whose secret was long gone. rmut now asks before sending when
the key for your copy has no secret in the keyring. And a message that
cannot be decrypted names the key it was encrypted to and its user id
("no secret key for 0LDKEY0000000001 (...)"), where it showed gpg's
first line, which only said which key gpg tried. e2e
scenario_pgp_unreadable_copy.

## 2.16.1 (released 2026-09-26)

A fix for a mailbox that seemed to hang on opening: its
password_command (`pass`, and gpg behind it) was waiting on a
passphrase prompt, run with no input, its stderr swallowed, and
before the first progress line, so nothing on screen said so. The
progress line now names the command while it runs; before the full
screen starts the command has the terminal, so `pass` and a terminal
pinentry can ask there; and when one fails, its last complaint is in
rmut's error. The same goes for token_command. e2e
scenario_password_command_in_the_open.

## Still open inside rounds marked done

Easy to lose under a (done, x.y) heading:

- R42: next/previous-marked became next-tagged / previous-tagged in
  R100 (the tagged set, which is what was asked for; a deleted-mark
  motion stays a `/~D` search)
- R59: `move` + `mbox` dropped on purpose; stays dropped unless asked
- R124: the window not checked under X11, with the desktop switching
  light and dark while it runs, or with a message dragged to the
  sidebar by mouse: skipped by choice, 2026-12-08, not a priority; and its position under Wayland waits on
  GNOME offering xdg-session-management and winit using it
- R126: the window's AT-SPI tree not heard through Orca (skipped by
  choice, 2026-12-08). The quick filter bar stays on screen in the
  modern look, decided the same day: no on-demand setting

## The GUI front end (proposed, 2026-08-27)

Goal: `rmut-egui`, a second front end over `rmut-session`, in a
window. Same keys, same `$index_format`, same muttrc; what it adds is
what a terminal cannot do, and nothing else.

Why now, counted. The session contract is small and has stopped
moving: `Function -> Outcome { Done | Ask | Front(FrontOp) }`, 20
`FrontOp`s, two shapes of `Ask`, notices through `NoticeSink`, IMAP
on its own thread. Since the split, `function.rs` changed in 3
commits while `lib.rs` changed in 41: features land in the session,
not in the contract. The cost is the TUI crate's shape, 6.2k lines
with eight screens in `Mode` and seven process-spawn sites, which a
second front end re-implements once and then follows.

Decisions, made going in so the rounds do not re-argue them:

- **Toolkit: egui/eframe.** `ui.rs::draw(frame, app)` is already
  immediate-mode; an eframe `update` is the same function over
  different primitives, and it stays one static binary. It is the
  biggest dependency the project has taken (winit, glow); that is
  the price, and it is paid by `rmut-egui` only. `cargo install rmut`
  does not change. Checked 2026-08-27: egui / eframe / egui_kittest
  0.36.1 (released together 2026-08-07); eframe's `glow` renderer
  for the smaller binary, `wayland` feature on by default; egui
  repaints only on input or `request_repaint*`, so idling is the
  default, not a discipline; egui_kittest drives the AccessKit tree
  (`Harness`, `get_by_label`) and renders headless with `wgpu`. The
  alternatives at that date: iced 0.14.0 (2025-12, no release since),
  slint 1.17 (a DSL and a runtime of its own), gtk4 0.11 (the C
  stack), gpui 0.2 (Zed's, young as a crate). Qt, asked about the
  same day: cxx-qt 0.10.0 (KDAB, 2026-08-24, alive; qmetaobject and
  ritual are dead) bridges QObjects only, "these projects do not
  provide Rust bindings for QWidgets APIs", so the UI would be QML
  over Rust models: a second language holding the screens and half
  the key handling, a C++ compiler + CMake + Qt dev headers to build
  (this machine has the 6.4.2 runtime only), and tests on the QML
  side. What it buys, Qt's text engine and platform look, the keymap
  interface would barely use. Also looked at: qtbridge-rust, The Qt
  Company's own bridge (github.com/qt/qtbridge-rust, crates.io
  `qtbridge` 0.2.0 of 2026-07, pushed the day it was looked at,
  LGPL-3 / commercial, "pre-release"). Nicer than cxx-qt, plain
  Cargo build with attribute macros, no CMake, but the same shape,
  "Qt Quick user interfaces with Rust backends", QML holding the
  screens, and it "requires Qt 6.10 or higher" with `qmake` on PATH
  and the private headers; Ubuntu 24.04 ships 6.4.2, so on this
  machine it means the Qt installer or a source build before the
  first window. Rejected unless native look becomes a
  requirement; if it does, qtbridge is the bridge to use. This machine: Wayland, Mesa 25.2 on Iris Xe, GL 4.6.
- **The editor stays external.** Compose hands the draft to
  `$EDITOR` inside `gui.terminal` (`$TERMINAL`, then a short list:
  foot, alacritty, kitty, xterm), `-e`, and waits, exactly as the
  TUI waits with the screen stood down. mutt's identity is the
  editor, and a built-in one would be a different program. A
  `TextEdit` compose is allowed later, opt-in, never the default.
- **HTML stays rejected.** The GUI renders the same text the pager
  renders. Images it can show; documents it cannot.
- **Doubling is bounded by a test.** `rmut-front` enumerates every
  `FrontOp` and every `AskKind`; each front end registers what it
  handles, and the unhandled set is asserted, not discovered. A new
  `FrontOp` fails the GUI's build until it is either handled or
  listed as a said-once "not in the GUI" notice.

Each round is shippable alone and leaves the TUI and its 70
scenarios unchanged.

### G1: rmut-front, the part of a front end that is not a toolkit

The prep that pays without a GUI: what the TUI does that has nothing
to do with ratatui, moved under it so both front ends share it.

- [x] `rmut-front` crate. `keymap.rs` moves in over its own
      `key` module (`KeyCode`, `KeyModifiers`, `KeyEvent`, shaped
      like crossterm's so the move was an import swap); the TUI maps
      crossterm's event to it at its one read site (`front_key`).
      `just publish` gained the crate in order. 70/70
- [x] The pure `ui.rs` functions moved: `pager_rows`,
      `wrap_line_with`, `quote_depth`, `recenter`, `humanize_size`,
      `Row` / `RowKind` (`pager`); `index_title`, the
      `$status_format` / `$pager_format` expanders and `pager_wrap`
      (`status`, over `&Session`). `Style` became the toolkit-free
      description (fg, bg, bold, underline, reverse) in `style`,
      `Theme` and the color-rule compiler moved over it, and the
      TUI's `theme.rs` is now the mapping onto ratatui
- [x] The line editor: `editor::LineEdit` (the mutt/readline keys,
      history stepping), `editor::History` (buckets, the history
      file) and `editor::Complete` (token, first match, Tab cycling),
      out of `app.rs`; the prompt's meaning (`LineKind`, what a
      submit does, which candidates) stayed in the front end
- [x] The coverage check, simpler than the registry sketched above
      once counted: `AskKind` needs none (a front end never matches
      on it; it carries the question back to `Session::answer`
      untouched, so every kind is handled by construction), and for
      `FrontOp` the dispatch is an exhaustive match under
      `#[deny(clippy::wildcard_enum_match_arm)]` - a new variant
      fails the build until the front end says what it does with it.
      The GUI's dispatch gets the same lint
- [x] `app.rs` shrank by what left (3339 to 3177 lines); nothing else in
      it changed. 71/71 scenarios, unit tests followed their code

### G2: a window that reads mail

The smallest GUI that is honestly usable: read-only, keyboard-driven,
the same keys.

- [x] `crates/rmut-egui`, workspace member, binary `rmut-egui`
      (egui 0.36: the unified `Panel` API, `App::ui`). Args are its
      own small set (`-R`, `-y`, `-z`/`-Z`, `-e`, `-f`, a mailbox,
      `-V`); `-s`/`--` are refused with a pointer at `rmut`, `-p`
      says its round - one shared `parse_args` is still owed, the
      window also remembers its zoom in the cache between runs
- [x] Index: the shared `rmut-front::index` row builder (text and
      style from one place; the TUI now draws from it too), monospace
      LayoutJob rows, thread depth, collapse, the sidebar
- [x] Pager: `pager_rows` over the same `MessageView`, quote colors,
      body color rules; `$pager_index_lines` above the message,
      `$pager_context` overlap, and the pager search (/, n, N, the
      backslash toggle, `$search_context`, highlighting) through the
      shared `search_lines`
- [x] Status bar and message line from the shared `rmut-front::status`
      expanders; notices through the same one-line `NoticeSink`
- [x] Repaint discipline: the window idles. `request_repaint_after`
      at the poll interval, 30ms while the connection owes an answer;
      `poll_network` / `check_new_mail` run between frames the way
      the TUI runs them between keys
- [x] `Ask::Line` and `Ask::Key` as a bottom line, driven by the
      shared line editor with history; Tab completion ported from the
      TUI (aliases + query_command at address prompts, folder
      candidates at mailbox ones, the empty-c browser fallthrough)
- [x] `FrontOp`s handled: Exit, OpenSelected, Help, Redraw, PageMove,
      Sidebar, ErrorHistory, OpenMailbox, ChangeMailbox, Folders,
      WhatKey, CommandPrompt, TagPrefix; macros replay through the
      same queue; `:` commands run (bind/macro from `:` still owed).
      Everything that writes or spawns is a said-once notice, and
      `read_only_session` is forced
- [x] Tests without a pty: the key logic drives `Gui::handle_keys`
      directly over a maildir fixture (motion, pager, limit, screens,
      the read-only guarantee, the said-once refusals), and
      `egui_kittest` 0.36 runs the layout headless through
      `Gui::frame`, split from the eframe shell for exactly that.
      Snapshot scenarios can come with the wgpu feature if wanted

### G2p: the pointer (still read-only)

The aim, said 2026-08-31, re-ordering the rounds: a clickable
interface - menus, context menus, the mailbox stripe - ahead of
images and typography. All of it fits inside the read-only gate, and
all of it obeys one rule: a click fires the same `Function` or
keystroke path the keyboard uses (mostly by queueing the bound keys),
so the clickable layer cannot drift from the keymap.

- [x] The menu bar: Mailbox / Message / Thread / Sort / Help, every
      item labelled with its bound key (`Button::shortcut_text`),
      firing by queueing those keys at the top of the next frame
- [x] Index rows clickable: click selects, double-click opens,
      right-click selects and is a context menu of the message
      operations, every item the keys it stands for
- [x] The mailbox stripe: the sidebar entries clickable (click
      opens), counts as today, hover highlight; the folder browser
      rows click open too
- [x] Wheel scrolling in the index, pager and help screens; key
      motion keeps mutt's recentering (it now runs only on key
      frames), the wheel moves the view without dragging the cursor
- [x] The look of a list: a translucent hover wash and a faint zebra
      stripe under the index, the selection full-strength reverse
- [x] Tests where logic allows (the menu items queue the right keys);
      the pointer itself is the user's to judge. Still owed, with the
      round judged in daily use first. Since held by window tests:
      the menus' items follow the message and the sort
      (`the_menus_follow_the_message_and_the_sort`), the row menu
      copies the body under the pointer (`the_row_menu_copies_the_body`,
      through copy-body since R116), the pager's menu selects and
      copies a page

### G3: a window that changes mail

- [x] Dropped the forced read-only (-R still means what it means, one
      test guards it); sync, delete/undelete, flags, tags, tag-prefix,
      limit, sort through the same `Function`s, the pager's write keys
      wired the TUI's way (delete advances or falls out, undo takes
      $undo_send first), Alt+c's read-only open carried through
- [ ] The postponed and query lists as selectable lists - moved to
      G4, where Enter on them can actually compose; the folder
      browser has been in since G2
- [x] Attachments: the menu (list, view, save, pipe, print) with the
      TUI's keys plus click/double-click; text and auto_view-filtered
      parts open in a part pager that knows its way back; `image/*`
      parts decode in a view of their own through egui_extras'
      loaders (the first thing the window does that the terminal
      cannot). Mailcap viewers followed (mutt's m and T, Enter
      falling through to mailcap then text like view-attach, the
      terminal given the same keys for parity), and image/* parts
      now also draw inline under their body markers ([gui]
      inline_images, on by default, a Preferences checkbox)
- [x] Coverage registry: every `AskKind` handled. Moot since R112:
      `AskKind` became `LineAsk` and `KeyAsk`, which the session
      answers in exhaustive matches, and both fronts put any `Ask` up
      whole (`open_ask` takes `Ask::Line` and `Ask::Key` as they come),
      so a new question needs nothing from a front. `FrontOp`'s
      coverage is the `deny(clippy::wildcard_enum_match_arm)` on each
      front's `run_front_op`

### G4: a window that sends mail

- [x] `[gui] terminal` and the spawn wrapper ($TERMINAL, then
      foot/alacritty/kitty/xterm), non-blocking: the child is polled
      each frame, keys wait while it runs, and its close resumes the
      flow. `$EDITOR` for compose, raw-edit and new-mime files; `!`
      and `$shell`; `print_command` and pipes as before
- [x] The compose menu screen (headers, the attachment table,
      clickable rows) with the TUI's keys; send, postpone, recall
      ($recall ask included), the postponed picker and the query
      screen (their G3 deferral repaid), mailto and resend, notmuch,
      `-p`; `$undo_send` flushes on close with trouble on stderr.
      The compose menu's mailcap/text views (V, Esc v) followed: a
      copiousoutput viewer's text in the window, an interactive one
      in the terminal, the bytes as text either way
- [x] Every `FrontOp` now acts; the said-once notice survives only
      for suspend (a window minimizes instead) and `:`-bound keys
- [x] (after the round, 2026-09-06) The pager's own keys were not
      `FrontOp`s and were left behind by both rounds: save/copy,
      print/pipe, the compose keys, alias, bounce and list-action all
      said their round in a hand-written match while the index had
      them through `Function`. Wired, with the lint's limit written
      down: an arm can refuse and still satisfy it. With them, the
      `:` commands the session hands the front (`bind`, `macro`,
      `push`, and so mark-message, which is a generated macro) and
      mutt's $pager_stop = no, paging off the end into the next
      message. The keymap is a snapshot of the key tables, so a bind
      that arrives without a `:set` behind it now rebuilds it: that
      one was the terminal's bug too, and its e2e only checked that
      nothing complained

### G5: what only a window can do

Each one small, each one behind a `[gui]` key, none changing the
TUI.

- [x] Clickable URLs in the pager: body rows carrying a URL lay out
      as segments with real links (trailing sentence punctuation left
      outside), each opening through xdg-open - spawned by hand,
      since eframe's own opener wants a webbrowser release crates.io
      no longer resolves
- [x] Typography, in two sittings. First (asked for): `[gui] size`
      and `[gui] font`, keyboard zoom, Ctrl+wheel / pinch zoom from
      `zoom_delta`. Then `[gui] proportional`: prose rows in a
      proportional face while the index, headers and indented
      (preformatted) lines keep the grid; a Preferences checkbox
      drives it
- [x] Native new-mail notification: the session's NewMail notice
      becomes a notify-send when the window is unfocused - only as
      the fallback with `$new_mail_command` unset, since the session
      fires that command itself for every front end
- [x] A scrollbar and mouse selection in the pager, mouse click to
      select in the index. The click-to-select came with G2p; the
      selection was already egui's own (labels are selectable by
      default, and Ctrl+C reaches egui as a Copy event before the
      keymap can see it - verified in egui-winit); the scrollbar is
      drawn over the pager's right edge, the thumb the visible
      share, click or drag jumping the view
- [x] The window's own colors, asked for 2026-09-01: `#rrggbb`
      accepted wherever a color is named (both front ends;
      terminals carry it as truecolor), and the window alone adds
      `[gui] background` / `foreground` for the canvas plus a
      `[gui.colors]` table laid over `[colors]`, so the window can
      wear its own palette while the terminal keeps the shared one
- [x] (shipped with G2p) Menus, since egui has them (`MenuBar`, `menu_button`,
      `SubMenu`, `Response::context_menu`): a bar of Mailbox /
      Message / Thread / Help and a right-click menu on an index row,
      every item a `Function` labelled with its bound key, so the
      menus are the help screen made clickable. The keymap stays the
      primary interface; the menus are generated from it, never a
      second list of what rmut can do
- [ ] Several windows are not several sessions; one mailbox per
      process, as with `rmut`. Revisit only if daily use asks

Order of proof: G1 lands regardless of the rest. G2 is used daily for
a week before G3 starts; if reading mail in the window is not better
than reading it in the terminal, the plan stops there, with G1 kept
and `rmut-egui` a read-only viewer that costs nothing to keep.

## Beyond mutt (frozen: only on explicit request)

Ideas that exploit what mutt structurally can't do. Unlike the
proposed rounds above, these are NOT part of normal work: never pick
one up on your own, not even as a paper cut or "while I'm in there";
each starts only when explicitly asked for by name. Ranked by
value-per-effort:

- Undo: shipped as R39 above (asked for by name, 2026-08)
- Undo send: shipped as R40 above (asked for by name, 2026-08)
- text/calendar: render meeting invites (when/where/who) in the
  pager instead of a base64 blob; maybe accept/decline replies
- Attachment reminder: shipped as R46 above (asked for by name,
  2026-08)
- Clickable/yankable URLs: shipped as R91 above (asked for by
  name, 2026-09-25)
- Inline image preview: kitty/sixel graphics for image parts in the
  pager
- Auto-harvested address completion: planned as R130 and R131 above
  (asked for by name, 2026-12-07), learned from sent mail only
- Markdown compose (opt-in): shipped as R92 above (asked for by
  name, 2026-09-25)
- Patch-series view: recognize a git series thread, show in order,
  pipe to git am
- Built-in full-text search: an incremental tantivy index making ~b
  instant without notmuch
- LLM triage by an outside command: shipped as R103 above (asked for
  by name, 2026-10-14)
- Headless export for an outside digest: shipped as R106 above
  (asked for by name, 2026-10-22)
- Unified inbox: several accounts' inboxes merged into one live
  virtual mailbox (flagship-sized; after the parity rounds)
- A GUI over the session library: planned above (G1-G5, 2026-08-27),
  with the doubling bounded by the coverage registry rather than
  accepted open-ended

Explicitly rejected even here: embedded scripting languages, HTML
rendering engines, notmuch-tag write-back, the fat that sank other
mutt successors.

## Non-goals

S/MIME, POP3, scoring: still out; revisit only if daily use proves
otherwise. MH/MMDF folders and compressed-folder hooks join them:
maildir, mbox, and IMAP cover this machine.
