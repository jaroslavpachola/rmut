# Welcome to rmut

rmut is a mail program that works the way mutt does: a list of
messages (the index), a message open for reading (the pager), and a
key for everything. It comes as two programs over one library:
`rmut`, which runs in a terminal, and `rmut-egui`, this window. Both
read the same configuration file, open the same mailboxes and take
the same keys, so you can move between them as you like.

## What it can do

- Read mail from local maildirs and mbox files, and from IMAP servers
  over TLS with a local cache. A large folder is usable while the rest
  of its headers arrive in the background.
- Send through `sendmail` or an SMTP server, with drafts you can
  postpone and pick up later, and an optional delay that lets you take
  a sent message back ({set:undo_send}).
- Group a conversation into threads, fold them and act on a whole
  thread at once.
- Find mail with mutt's patterns: by sender, subject, date, size,
  body, flags and more, to search, to narrow the list, or to tag.
- Sign, encrypt, decrypt and check PGP mail through gpg.
- Search a notmuch database and open the hits as a mailbox.
- Hand the messages on screen to a command of your choice for a
  digest and proposed marks (triage), which you review before
  anything changes.
- Remember the people you write to, so {kbd:Tab} at the To prompt
  finds them, next to your aliases and an address book.
- Undo: most changes to marks, flags, tags and saves are one
  {key:undo} away.

## Two looks

The window has two looks, chosen with {set:look} or in Preferences.

- **Modern**, the default: its own fonts and icons, key hints as
  chips, a footer of counts, prompts in a floating command bar, and
  one-key questions as small dialogs. It also has the quick filter
  over the list.
- **Classic**: the terminal drawn in a window, with mutt's help line,
  status line and message line as text.

Everything in this help works in both, except where a page says a
thing is in one look only.

## Three ways to do anything

1. **Keys.** Every action has a name, and most have a key, mutt's by
   default. The help bar along the top shows the main keys of the
   screen you are on, and {key:help} lists them all.
2. **Menus and the mouse.** The menu bar offers the common actions by
   name, a right click on a message offers what applies to it, and a
   double click opens a message. See
   [the window's keys and mouse](keys-window).
3. **The command palette.** {key:window/palette} lists every action by
   name with what it does and its keys. Type a few letters and press
   {kbd:Enter}. It is the quickest way to find something whose key you
   do not know.

{try:window/palette}

> If you have used mutt, you already know the keys. If you have not,
> start with the menus and the palette: they show each action's key
> beside it, and you will pick the keys up as you go.

## Where to go next

- [The parts of the window](start-window): what you see on screen.
- [Setting up your mail](start-account): the configuration file, a
  local maildir, an IMAP and SMTP account.
- [Reading mail](start-reading): moving around, opening and reading.
- [Writing mail](start-writing): new messages, replies, forwards.
- [Finding mail](start-finding): search, limit, patterns and sorting.

The How to pages each take one task, such as
[tagging](howto-tags), [threads](howto-threads),
[filing mail](howto-filing) or [your own keys](howto-keys). The keys
pages list the keys of every screen as they are bound now, and the
reference pages are the two manuals, [rmut](ref-description) and
[rmut-egui](ref-window-description).
