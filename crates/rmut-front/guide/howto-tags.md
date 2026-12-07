# Tag messages and act on many

A tag is a mark you put on messages so the next command acts on all of
them at once. You tag the messages first, then you say what to do with
the tagged set: delete them, save them to a folder, flag them, print
them. Tags live only while rmut runs; they are never written to the
mailbox.

## Tagging messages {#tagging}

- {key:tag} puts the tag on the selected message, or takes it off, and
  moves to the next message.
- {key:tag-thread} tags the whole thread the cursor sits in; pressed
  again, it untags the thread. `tag-subthread` tags the message and its
  replies; it has no key until you bind one. Both need thread sort (see
  [Threads](howto-threads)).
- {key:tag-pattern} asks for a pattern and tags every message that
  matches, within the limit in force. `~f jane` tags everything from
  Jane; `~d <1w` everything from the last week. See
  [the patterns](ref-patterns).

{try:tag-pattern}

A tagged message shows a `*` in the classic index. In the modern look
a coloured bar runs down the left edge of its row.

## With the mouse {#mouse}

| Do this | And |
|---|---|
| {kbd:Ctrl+click} a message | Its tag goes on or off |
| {kbd:Shift+click} a message | Every message from the selected one to this one is tagged |

A {kbd:Shift+click} run is one step, so {key:undo} takes the whole run
back at once.

## Acting on the tagged set {#tag-prefix}

Press {key:tag-prefix}, then the key of a function. The function runs
on every tagged message instead of the one under the cursor. While
rmut waits for that second key, the bottom line says `Tag-` and how
many messages are tagged, and the prompt that follows counts them
again (`Save 3 tagged messages to mailbox:`).

1. Tag the messages.
2. Press {key:tag-prefix}.
3. Press {key:save} and give a folder: all of them are saved there.

These functions take the tagged set:

| Function | Keys | With the tagged set |
|---|---|---|
| delete, undelete | {key:delete}, {key:undelete} | Marks each one |
| flag | {key:flag} | Toggles the flag on each |
| toggle-new | {key:toggle-new} | Toggles read and unread on each |
| tag | {key:tag} | Untags every tagged message you can see |
| save, copy | {key:save}, {key:copy} | One prompt, one undo step for all |
| decode-save, decode-copy | {key:decode-save}, {key:decode-copy} | The same, decoded |
| decrypt-save, decrypt-copy | {key:decrypt-save}, {key:decrypt-copy} | The same, decrypted |
| pipe, print | {key:pipe}, {key:print} | One run of the command over them all |
| bounce | {key:bounce} | All to the same addresses |
| edit-label | {key:edit-label} | One label for all |
| extract-keys | {key:extract-keys} | The PGP keys of each |

Pipe and print run the command once over the messages joined together,
as mutt does with `$pipe_split` unset; {set:pipe_split} and
{set:print_split} run it once per message instead. Any other function
after {key:tag-prefix} says it does not take the tagged set, rather
than acting on the one message under the cursor.

The tagged set means every tagged message in the mailbox, including
ones a limit hides. With nothing tagged, {key:tag-prefix} says
`no tagged messages` and does nothing more.

Two more places use the tags: {key:link-threads} hangs the tagged
messages under the one under the cursor, and the compose menu's
{kbd:A} attaches the tagged messages to a draft.

## Untagging {#untagging}

- {key:tag} on a tagged message takes its tag off.
- {key:tag-prefix} then {key:tag} untags every tagged message you can
  see.
- {key:untag-pattern} untags every message matching a pattern. `~A`
  matches every message.
- Deleting or saving a tagged message takes its tag off, unless
  {set:delete_untag} is turned off.

## The Tagged menu {#menu}

In the window, the Tagged menu in the menu bar does the common sweeps
by name: Delete, Undelete, Flag, Save..., Untag, and Tag matching... and
Untag matching..., which ask for a pattern. Each item is the tag
prefix followed by the key, so it does what the keyboard does.

> {key:next-tagged} and {key:previous-tagged} jump between the tagged
> messages; `~T` in a pattern matches them, so {key:limit} with `~T`
> shows only the tagged set.

See also: [Undo](howto-undo), [Save, copy and file mail](howto-filing),
[Delete, purge and the trash](howto-deleting),
[the index keys](keys-index).
