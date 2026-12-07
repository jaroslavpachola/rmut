# Undo

{key:undo} takes back what you last did to your mail: a delete, a
flag, a tag, a save. Each press goes one step further back. Undo is
rmut's own; mutt has nothing like it.

## What a step is {#steps}

One step is one action, however many messages it touched. Deleting a
whole thread, tagging by pattern, saving twenty tagged messages: each
is one step, and one {key:undo} puts every message back as it stood.

These actions can be undone:

| Action | Undo puts back |
|---|---|
| {key:delete}, {key:undelete}, {key:purge-message} | The deletion marks |
| {key:flag} | The flags |
| {key:toggle-new}, {key:mark-all-read}, {key:read-thread} | Read and unread |
| {key:tag}, {key:tag-thread}, a {kbd:Shift+click} run | The tags |
| {key:delete-pattern}, {key:tag-pattern} and the other pattern sweeps | Each message the sweep touched |
| {key:save}, {key:copy} and the decode and decrypt forms | The marks, and the copy is removed again |
| {key:edit-label} | The old label |
| {key:break-thread}, {key:link-threads} | The old headers, written back |
| Deleting attachments in the attachment menu | The message as it was |
| Applying the proposals of [triage](howto-triage) | Flags, read marks and tags |

The same keys in a message ({key:pager/delete}, {key:pager/flag},
{key:pager/tag}) are steps too, and {key:pager/undo} takes them back
from the message. In the window, a desktop notice's Mark read is one
step as well.

When a step is undone the bottom line says what it was and how many
messages it put back, for example `undone: delete (3 message(s))`.

## Taking back a send {#send}

Set {set:undo_send} to a number of seconds, and a message you send
waits that long before it leaves the machine:

```
[mail]
undo_send = 10
```

The status line counts down. Press {key:undo} before it runs out and
the send is cancelled: the message comes back to its compose menu as
it was. A held message is always the first thing {key:undo} takes
back, before any mark. When the time runs out the message goes, and
it also goes if you quit or close the window: leaving is not
cancelling.

## How far back {#how-far}

rmut keeps the last 32 steps. Older ones drop off the end, and so do
old steps once the steps held add up to a very large number of
messages.

Writing the mailbox ends what can be undone. {key:sync} and quitting
write the changes to disk, and the whole list of steps is dropped then.
Opening another mailbox writes the one you leave, so it drops the list
too.

## What undo cannot take back {#cannot}

- Anything written already: after {key:sync}, a purged message is gone
  (or in the trash; see [Delete, purge and the trash](howto-deleting)).
- A message that has left: sent mail once {set:undo_send} has run out,
  a {key:bounce}, a {key:pipe} or a {key:print}.
- A copy saved into an IMAP folder. Undo puts the marks back, but the
  copy on the server stays, and the bottom line says so.
- Opening a message, which marks it read. Use {key:toggle-new} to make
  it unread again.
- A raw edit with {key:edit}, which replaces the message.
- Changes to folders: creating, renaming or deleting one in the folder
  browser.

With nothing left, {key:undo} says `nothing to undo`.

See also: [Tag messages and act on many](howto-tags),
[Flags, read marks and labels](howto-flags),
[Save, copy and file mail](howto-filing).
