# rmut release notes

What each release brought, newest first, written for the people who
use rmut. The window's help shows the latest of these as its "What's
new" page. The roadmap, the rounds and their checklists live in
`docs/PLAN.md`; releases before 2.1.0 are told there, round by round.

## 2.54.0 (released 2026-12-28)

- A rule can tag. `action = "tag"` in `rules.toml`, or "Tag" among the
  actions when you make a rule, sets the tag that `t` sets on every
  message the rule matches. It is for mail you want to finish
  yourself: the rule picks the messages, and the tag prefix `;` then
  acts on them all with whatever key you choose. Tags last as long as
  the mailbox is open.

## 2.53.0 (released 2026-12-28)

- New: saved rules. A rule is a pattern and what to do with the mail
  it matches: move it to a mailbox, delete it, flag it, mark it read
  or label it. Rules are kept in `rules.toml` beside your
  configuration and run in the order they are listed. The help has a
  page on them ("Rules that file your mail"), and the manual a RULES
  section.
- `run-rules` (Mailbox > Run rules… in the window, `:exec run-rules`
  in the terminal, or a key you bind) runs your rules over the open
  mailbox and changes nothing by itself: it shows what each rule
  would do and to how many messages, every row ticked. Untick a rule,
  or open it and untick single messages, then apply. What you apply
  is one step for undo.
- A rule's move waits for the sync, as a deletion does: the message
  shows as deleted until `$`, when it goes to its mailbox rather than
  to the trash. On IMAP the server moves it, without downloading it
  first. Until the sync, undo and undelete take the move back.
- `create-rule` makes a rule from the message you are on. In the
  window it is on the right-click menu and in the Message menu: one
  dialog offers to match by list, sender, recipient or subject, shows
  how many messages the pattern matches as you change it, and lists
  your mailboxes to pick the one to move to. The quick filter bar has
  "Save as rule…" for the filter it holds. In the terminal the same
  is asked as prompts.
- `rules` (Mailbox > Rules… in the window) lists your rules with how
  many messages each matches here: turn one on or off, move it up or
  down, edit it, delete it or add a new one. Every change is saved at
  once.
- Every message a rule changed is written to `rules.log` in rmut's
  data directory, so you can find out later where a message went.
- Fixed: with `trash` set, a message saved to another mailbox with
  `s` was also copied to the trash when the deleted messages were
  purged, so it ended up in two places. It now goes only where you
  saved it, as in mutt.

## 2.52.3 (released 2026-12-21)

- In the index, mail you wrote now shows "To" and the recipient's name
  where the sender would be, as mutt does, so your Sent folder lists
  who each message went to rather than your own name on every row.
  With no To it names the Cc, then the Bcc. This works in the
  terminal and in both of the window's looks, with the default index
  line and with any `index_format` using `%F` or `%L`. Mail from an
  address you no longer use counts as yours once `alternates` names
  it.
- The first open of each folder after updating takes a little longer:
  rmut rebuilds its header cache once, to keep the recipients.

## 2.52.2 (released 2026-12-18)

- Copy in the window's Edit menu and in the right-click menu on a
  message now copies the text you selected with the mouse. Before,
  only Ctrl+C did: the right-click item was greyed out and lost the
  selection, and Edit's did nothing.
- Text selected with the mouse is copied as the lines of the message.
  A paragraph wrapped on the screen pastes as one line, without the
  `+` signs, and a link keeps no stray spaces around it.
- Scrolling, or opening another message, ends a selection. It used to
  move onto whatever text came in its place.

## 2.52.1 (released 2026-12-16)

- The window shows pictures again. An image attachment opened with
  `v` and the pictures shown inline in a message drew an error mark
  instead of the image.
- In the classic look, the built-in editor's text box now has a name
  that screen readers announce.

## 2.52.0 (released 2026-12-15)

- Forwarding an encrypted message as an attachment now sends it
  decrypted, so the people you forward it to can read it, as mutt
  does. Before, it went out still encrypted to its first recipients
  only: the new recipients saw your note and its headers but could
  not open it. Encrypt the forward to keep it private.
- The new `[mail] forward_decrypt` setting (mutt's, `forw_decrypt`
  too) controls this: `no` sends the message as it is, and `ask-yes`
  or `ask-no` asks "Decrypt message attachment?" when you send. A
  message attached from the compose menu follows it too.

## 2.51.0 (released 2026-12-15)

- The attachment list shows what an attached message carries: the
  attached message, by its subject, then its own parts under it, a
  step in. View, save, pipe, print, copy or forward any of them like
  any other part, decrypted when the attached message was encrypted.
- A part inside an attached message cannot be deleted on its own;
  delete the attached message whole.

## 2.50.0 (released 2026-12-15)

- An encrypted message attached to another, such as a sent encrypted
  mail forwarded as an attachment, is now decrypted where it stands.
  The PGP line says `attached message: decrypted`, or why it could
  not be.
- Enter on an attached message in the attachment list shows it as a
  message, its header fields over its text. Before, it went to a
  mailcap viewer, and with none it showed the message's source.

## 2.49.4 (released 2026-12-15)

- The window's copies reach other programs: Copy body, Ctrl+C on
  selected text and copying a link went to a clipboard only rmut
  could see, on Wayland and X11 alike, and pasting into rmut saw
  only what rmut itself had copied.

## 2.49.3 (released 2026-12-13)

- Purging into an IMAP trash no longer fails when every deleted
  message was marked with purge-message: rmut sent the server an
  empty move to the trash, which it refused, and nothing was purged.
- After moving messages to an IMAP trash, the purge no longer deletes
  them a second time. On a server that can move but lacks UIDPLUS,
  that second delete also purged messages another mail program had
  marked deleted.
- Ctrl+G and quitting also get through the first moments of a big
  folder's first open, while rmut is still listing its files.
- The weekly cleanup of old header caches no longer reads each cache
  whole just to see which folder it belongs to.

## 2.49.2 (released 2026-12-13)

- The first open of a big IMAP folder after 2.49.1 reads every
  message's headers once to build the new cache. rmut now reads the
  files in the order they lie on the disk, as mutt does, instead of
  seeking for each one, which matters most on a spinning disk.
- While that read runs, the footer counts the messages ("reading
  message headers... 12000/82000") instead of showing a bar with no
  end.
- Ctrl+G gives up on it and leaves you in the folder you were in, and
  quitting no longer waits for it to finish. What was read is kept, so
  the next open carries on from there instead of starting over.

## 2.49.1 (released 2026-12-13)

- Switching to a big IMAP folder no longer freezes the window: the
  folder is opened on the connection's own thread, so the window keeps
  drawing and Ctrl+G keeps working while it loads.
- Big folders open about twice as fast: the header cache is now a
  compact file of rmut's own instead of TOML (on a folder of 82,000
  messages, 0.6 s instead of 1.3 s). The first open of each folder
  after the update rebuilds its cache once, and the old cache files
  are removed.
- Running from a checkout (`just run`, `just gui`), the dependencies
  are built optimized, so big folders are no longer several times
  slower there than in a release build.

## 2.49.0 (released 2026-12-13)

- A purge on an IMAP mailbox removes only the messages you deleted,
  where the server offers UIDPLUS (most do). Until now it removed
  every message marked deleted in the folder, including ones another
  mail program had marked there.
- With a trash set, a server that offers MOVE takes purged messages
  there in one step instead of a copy followed by a purge.
- Servers that offer neither work as before, as they do in mutt.

## 2.48.2 (released 2026-12-13)

- The dependencies are brought up to date, among them a `serde` that
  had been withdrawn from crates.io, so `cargo install --locked`
  builds from releases that are still published. TLS behaves as
  before.

## 2.48.1 (released 2026-12-13)

- An account's password written in the configuration file no longer
  shows in rmut's debug output (a crash report, a log line): it
  reads `<redacted>` there.
- The release notes have a file of their own, `CHANGELOG.md`, in the
  repository and the release tarball. The window's "What's new" reads
  it, and the window's binary no longer carries the whole roadmap.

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

## 2.16.0 (released 2026-09-26)

R98, the workspace review. The release archive now carries the window
too (`rmut-egui`, its desktop entry and a man page of its own), and
`rmut-egui(1)` documents the window's options and every `[gui]`
setting, which nothing did before. For work on rmut itself, the e2e
runner takes scenario names, and a failed scenario no longer leaves
its rmut running.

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

## 2.14.0 (released 2026-09-26)

R96, the rmut review. A part opened with a mailcap viewer now goes
into a private directory of its own instead of a guessable one in
/tmp at the default umask, in both fronts. Closing the terminal
(SIGHUP) or a SIGTERM leaves the way q does, so a message held by
undo_send still goes out; before, it died with the process. Y and N
answer questions like y and n, pager search reuses the laid-out rows,
the terminal title carries no control characters, and a long line
prompt scrolls to keep the cursor in view.

## 2.13.0 (released 2026-09-26)

R95, the rmut-front review. Ctrl+G leaves a line prompt, as in mutt,
and alt+b / alt+f / alt+d move and kill by words instead of typing a
letter. The pager builds a message's rows once per layout rather than
several times a keystroke, so a long patch or log pages without lag,
and it wraps CJK and emoji by the columns they take. mutt's bright
colors import and parse, Delete can be bound, Tab completes the word
at the cursor, %P reads all / end, and the history file is written
whole and private.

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

## 2.11.1 (released 2026-09-26)

A fix for 2.11.0, which keyed the header cache on the `,S=` size in a
message's name to save a stat. A message rewritten in place (a label,
a thread broken or linked, an edit) keeps its name and that size, so
after a reopen the index showed the envelope from before the change,
the label gone. The key is the length on disk again. Found checking
the rmut-session review; e2e scenario_label_after_reopen.

## 2.11.0 (released 2026-09-26)

R93, the rmut-core review. Temporary files (the draft handed to the
editor, a part for a mailcap viewer, a signature for gpg) are created
fresh with mode 0600 instead of written to a guessable name in /tmp.
SMTP refuses an address with a line break in it rather than sending
it as two commands. Attachment names with quotes or non-ASCII letters
go out RFC 2231-encoded. An mbox sync that a crash cut short leaves a
backup the next sync points at instead of overwriting, and opening a
big maildir does a third of the stat calls it did.

## 2.10.0 (released 2026-09-25)

R92, markdown compose. `M` in the compose menu, or `[mail] markdown =
true` for every draft, sends the text as multipart/alternative: the
text/plain as typed and a text/html rendered from it as markdown, so a
graphical reader sees the formatting and a plain one loses nothing.
Raw HTML in a draft stays text, a bare URL becomes a link, and the
signature keeps its lines. Attachments and PGP wrap the pair like any
body, and a postponed draft remembers the choice. The html comes from
pulldown-cmark, rmut's one new dependency for it.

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

## 2.6.2 (released 2026-09-07)

The last em dashes go. Three earlier sweeps took them out of the
status and error messages, the comments and the doc comments, and
the README and plan prose; twenty-five had grown back since, in
README prose, four plan sections, and three doc comments. Each is
reworded rather than substituted, the way those sweeps did it: a
colon for an appositive, a semicolon for a joined clause,
parentheses where the dash pair was already acting as one. Prose
only, no behaviour: nothing here reaches a string a user sees.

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

## 2.3.0 (released 2026-09-01)

The editors and the first week's finds: the built-in text box and
embedded Neovim (both opt-in, $EDITOR in a terminal stays the
default), and the daily-use fixes - the compose-entry preview
resuming the send flow, egui's focus traversal stood down under the
keymap, and the tail view following new mail into sight.

## 2.2.1 (released 2026-09-01)

The terminal hunt fixed hours after 2.2.0: it knew only foot,
alacritty, kitty and xterm, so a stock GNOME desktop could not
compose. It now also finds gnome-terminal (behind --wait, or its
server "finishes" mid-edit), konsole, xfce4-terminal, terminator and
x-terminal-emulator, each called its own way.

## 2.2.0 (released 2026-09-01)

The window grown up, all at 2.2.0 on crates.io: G4 (the compose flow
through a spawned terminal, the compose menu, postponed and query
screens, mailto, resend, -p), G5 (clickable URLs, the proportional
body, the new-mail notification), the window's own colors (#rrggbb
everywhere, [gui.colors], the canvas as the whole window's ground
with the widget theme following its brightness, the zebra derived
from it), the About overlay and the Preferences dialog with its
gui.toml overlay.

## 2.1.0 (released 2026-09-01)

The first release with the window: `rmut-front` (the toolkit-free
front-end pieces) and `rmut-egui` (egui over the session) join
`rmut-core`, `rmut-session` and `rmut` on crates.io, all at 2.1.0.
Since 2.0.2: G1, G2, G2p, G3 and the G2 leftovers as the sections
above tell it, and on the shared side the save path's $resolve
advance (index and pager), verified against mutt's source.
