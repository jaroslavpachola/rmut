# Save, copy and file mail

Filing moves mail out of your inbox into folders of its own: an
archive, a project, receipts. rmut does it the way mutt does, with two
functions that put a copy of the message into another mailbox.

## Save or copy {#save-or-copy}

| Keys | What it does |
|---|---|
| {key:save} | Puts a copy in the folder and marks the original deleted: a move |
| {key:copy} | Puts a copy in the folder and leaves the original as it is |

After a save the cursor moves on to the next undeleted message, as
after a delete. The original goes for good when the mailbox is next
written (see [Delete, purge and the trash](howto-deleting)); until
then {key:undo} takes the save back: the deletion mark comes off and
the copy is removed (a copy in an IMAP folder stays, and the undo says
so). A read-only mailbox can be copied from, but not saved
from.

To file many messages at once, tag them and press {key:tag-prefix}
before {key:save}: one prompt, one folder, one undo step. See
[Tag messages and act on many](howto-tags).

## Choosing the folder {#choosing}

{key:save} asks `Save to mailbox:`. Type the folder and press
{kbd:Enter}.

- A local path names a maildir. One that does not exist yet is
  created.
- `imap:work/Archive` names a folder on an IMAP account. It has to be
  the account of the mailbox you have open.
- With {set:folder} set, `=Archive` or `+Archive` names a mailbox
  under it.
- {kbd:Tab} completes the configured mailboxes, the open account's
  folders and the maildirs nearby; pressed again, it cycles through
  them. {kbd:Tab} on an empty prompt opens the folder browser, where
  you pick the folder from a list.

The prompt can come filled in: {set:save} gives a fixed default, and
{set:save_name} or {set:force_name} offer a folder named after the
sender. {set:confirmappend} makes rmut ask before adding to a folder
that already exists.

## With the mouse {#mouse}

In the window's modern look, drag a message from the index onto a
mailbox in the sidebar: it is saved there, as {key:save} would save
it. The sidebar lists the mailboxes of {set:mailboxes}.

## Decoded and decrypted copies {#decode}

- {key:decode-save} and {key:decode-copy} file the message decoded:
  the headers weeded and the body decoded, the form
  {set:print_decode} sends to the printer.
- {key:decrypt-save} and {key:decrypt-copy} file it with its PGP
  encryption opened, still the whole message with its attachments.
  They have no key until you bind one.

## Where sent mail goes {#sent}

Every message you send leaves a copy in a folder, mutt's Fcc. The
compose menu shows where on its Fcc line, and {kbd:f} there changes it
for this message; an empty Fcc keeps no copy.

- On an IMAP account, the copy goes to the account's
  {set:sent_folder}, `Sent` unless you set another.
- Otherwise it goes to {set:sent} in `[mail]` (mutt's `record`).
- `copy = false` in `[mail]` keeps no sent copy unless you ask for one.
- An `[[fcc_hooks]]` entry picks the folder by a pattern over the
  draft: mail to a list into that list's folder, for example. See
  [the configuration](ref-configuration#fcc-hooks).

The compose menu's {kbd:w} writes the draft to a folder without
sending it.

In the index, mail you wrote shows "To <recipient>" where the sender
would be, as mutt does, so the Sent folder names who each message
went to rather than you. "You" is your address, your identities'
and {set:alternates}.

## Creating folders {#creating}

Open the folder browser with {key:folders}. There {kbd:C} creates a
folder: a path makes a local maildir, an `imap:account/name` spec a
folder on the server. {kbd:d} deletes the selected folder after asking,
and {kbd:r} renames it. Saving to a local path that does not exist
creates it too.

See also: [Undo](howto-undo), [IMAP accounts](howto-imap),
[the folder browser keys](keys-folders).
