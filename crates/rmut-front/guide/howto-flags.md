# Flags, read marks and labels

Every message carries a few marks: whether you have read it, whether
you flagged it as important, whether you replied. You can also give a
message a label of your own. This page shows how to set each one and
how to find the messages that carry it.

## Flagging {#flagging}

A flag marks a message as important, something to come back to.
{key:flag} puts the flag on the selected message or takes it off; in
a message, {key:pager/flag} does the same. With messages tagged,
{key:tag-prefix} then {key:flag} toggles the flag on each.

With {set:flag_safe} on, a flagged message cannot be marked for
deletion until you take the flag off.

## Read and unread {#read}

Opening a message marks it read. To change that by hand:

- {key:toggle-new} makes the selected message unread, or read again.
  In a message it has no key, since that key searches backwards there;
  bind `toggle-new` in the pager if you want one.
- {key:mark-all-read} marks every message in the mailbox read, as one
  undo step. In the window it is also Mailbox > Mark all read.
- {key:read-thread} marks the whole thread read, and
  {key:read-subthread} the message and its replies (thread sort only).

Unread mail that arrived since your last look is *new*. When you leave
a mailbox, new mail you did not read becomes *old*: still unread, but
no longer counted as new. {set:mark_old} turned off keeps it new.

In the window, a desktop notice of new mail has a Mark read button
that marks those messages read.

## Labels {#labels}

A label is a word or two you attach to a message: `invoice`,
`waiting`, `project-x`. rmut keeps it in the message's X-Label header,
as mutt does.

1. Select the message, or tag several.
2. Press {key:edit-label} (after {key:tag-prefix} for the tagged set).
3. Type the label and press {kbd:Enter}. An empty label clears it.

A label rewrites the message file, so it works on local maildirs only.
Each change is one undo step. To use the labels:

- `~y invoice` in a [pattern](ref-patterns) matches them, so
  {key:limit} with `~y invoice` shows only those messages.
- {key:sort} then {kbd:y} sorts by label, unlabelled last; in the
  window, Sort > Label.
- `%y` shows the label in the index format.

## The index marks {#marks}

In the classic look, and in a custom index format, `%Z` shows the
marks as letters, the first that applies of each kind:

| Mark | Means |
|---|---|
| `N` | New |
| `O` | Old: unread, seen in an earlier visit |
| `r` | Replied to |
| `D` | Marked for deletion |
| `!` | Flagged |
| `+` | Sent to you alone |
| `T` | Sent to you among others |
| `C` | You are on the Cc |
| `F` | Sent by you |
| `L` | Sent to a list you are subscribed to |
| `*` | Tagged |

The modern look, with the default index format, draws them as
pictures: a dot and bold text for unread, a flag, a reply arrow, a
paperclip when files ride along, an at sign for mail to you (hover to
see which kind), an arrow for mail from you, a group for a subscribed
list, and the label as a small chip. A tagged row has a bar down its
left edge; a row marked for deletion is greyed out and struck through.

## Finding them {#patterns}

| Pattern | Matches |
|---|---|
| `~N` | New |
| `~U` | Unread |
| `~O` | Old |
| `~R` | Read |
| `~Q` | Replied to |
| `~F` | Flagged |
| `~D` | Marked for deletion |
| `~T` | Tagged |
| `~y x` | Labelled x |
| `~p`, `~P` | Addressed to you, sent by you |

In the modern look the quick filter ({key:window/quick-filter}) has
toggles for unread and flagged mail without a pattern.

Marks are written to the mailbox when it is written ({key:sync}, or
on leaving); until then {key:undo} takes each change back.

See also: [Undo](howto-undo), [Threads](howto-threads),
[the index format](ref-format-strings).
