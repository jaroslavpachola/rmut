# Delete, purge and the trash

Deleting in rmut happens in two steps, as in mutt. First you mark
messages for deletion; they stay in the list, marked, and you can
change your mind. Then the mailbox is written, and only then are the
marked messages purged: gone, or moved to the trash.

## Marking for deletion {#marking}

- {key:delete} marks the selected message and moves on to the next
  undeleted one. In a message, {key:pager/delete} does the same and
  opens the next message.
- {key:undelete} takes the mark off.
- {key:delete-thread} and {key:delete-subthread} mark a whole thread,
  or a message and its replies (thread sort only; see
  [Threads](howto-threads)).
- {key:delete-pattern} asks for a pattern and marks every message that
  matches, within the limit in force; {key:undelete-pattern} takes the
  marks off the same way. `~f sam@example.com ~d >1m` marks Sam's
  mail older than a month.
- With messages tagged, {key:tag-prefix} then {key:delete} marks them
  all.

A marked message shows a `D` in the classic index. In the modern look
its row is greyed out and struck through. {key:undo} takes back the
last marking, however many messages it touched.

With {set:flag_safe} on, a flagged message cannot be marked for
deletion, whichever way you try.

## Finding the marked ones {#finding}

Marked messages stay in the index, so you can still read one and
undelete it. {key:limit} with `~D` shows only the marked ones, and
{key:undelete-pattern} with a narrower pattern brings a set back at
once.

## When deleted mail really goes {#purge}

Nothing is removed until the mailbox is written:

- {key:sync} writes the mailbox now.
- {key:quit} writes it as you leave, after asking whether to quit
  (see {set:quit}).

Either way, when messages are marked, rmut asks first:
`Purge 3 deleted message(s)?`. {kbd:y} or {kbd:Enter} purges them,
{kbd:n} writes the other changes and keeps the messages marked, and any
other key calls it off. The {set:delete} setting decides the question
for you: `yes` purges without asking, `no` never purges.

{key:abort} leaves without writing anything: the marks are forgotten
and the messages stay. You cannot open another mailbox while messages
are marked; rmut asks you to write the mailbox or undelete them first.

Writing the mailbox ends what {key:undo} can take back.

## The trash {#trash}

Set {set:trash} to a folder, and purged messages are moved there
instead of erased:

```
[mail]
trash = "~/Mail/Trash"
```

On an IMAP mailbox the trash has to be a folder of the same account,
written as `imap:work/Trash`. Purging inside the trash itself deletes
for real. If the copy to the trash fails, nothing is purged. A server
that offers MOVE takes the messages there in one step rather than a
copy and a purge.

On IMAP, a purge removes only the messages you deleted when the server
offers UIDPLUS (most do). A server without it can only purge every
message marked deleted in the folder at once, so one another mail
program marked deleted goes too, as it does in mutt.

On a maildir, {set:maildir_trash} keeps purged messages as files with
the maildir trashed flag instead of unlinking them; they stay in the
index, marked `D`.

## Deleting past the trash {#purge-message}

{key:purge-message} marks a message for deletion like {key:delete},
but when the mailbox is written it is erased even with a trash set.
It has no key until you bind one (see
[Change keys and add macros](howto-keys)); until then, run it by name
from the command palette ({key:window/palette}).

> Saving a message to a folder with {key:save} also marks the original
> deleted: see [Save, copy and file mail](howto-filing).

See also: [Undo](howto-undo), [Tag messages and act on many](howto-tags),
[the configuration](ref-configuration#delete).
