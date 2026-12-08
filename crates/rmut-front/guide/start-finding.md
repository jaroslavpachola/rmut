# Finding mail

rmut has three ways to find mail in the open mailbox: search moves the
cursor to the next match, a [limit](start-words#limit) hides everything
that does not match, and the quick filter (modern look) narrows the
list as you type. Search and limit take
[patterns](start-words#pattern), mutt's small language for describing
messages; a plain word is a pattern too.

## Search

1. Press {key:search} and type what to look for, then {kbd:Enter}.
2. The cursor moves to the next message that matches.
3. {key:search-next} goes on to the next match, in the same direction.

{try:search}

{key:search-reverse} searches backwards. A search wraps around the end
of the mailbox with a note. Inside an open message,
{key:pager/search} looks for text in the message itself, not for
messages.

## Limit: show only what matches

{key:limit} asks for a pattern and hides every message that does not
match it. The status bar (or the footer in the modern look) shows the
limit while it is in force, and {key:show-limit} names it. To see
everything again, limit to `all`, or give an empty answer.

{try:limit}

A limit is a good way to work through a set of mail: limit to it, read
or file what is there, then limit to `all`.

## The quick filter

In the modern look a bar over the list narrows it as you type: every
word must match the sender, a recipient or the subject, taken as plain
text, not as a pattern. Its toggles keep only unread mail, flagged
mail, mail to you, or mail with attachments, and **In body** searches
the message text as well. {key:window/quick-filter} puts the cursor in it,
{kbd:Esc} empties it. See [the quick filter](keys-window#quick-filter).

{try:window/quick-filter}

## Patterns

A plain word searches the sender and the subject. For anything more,
a pattern is made of terms that start with `~`:

| Pattern | Matches |
|---|---|
| `jane` | `jane` in the sender or the subject |
| `~f jane` | From jane |
| `~s invoice` | Subject has "invoice" |
| `~b "meeting notes"` | The body has "meeting notes" |
| `~C sam@example.com` | To or Cc sam |
| `~d <1w` | Sent in the last week |
| `~d 1/6/2026-30/6/2026` | Sent in June 2026 |
| `~z >1M` | Larger than a megabyte |
| `~X 1-` | Has attachments |
| `~N` | New |
| `~U` | Unread |
| `~F` | Flagged |
| `~p` | Addressed to you |

Terms side by side must all match; `|` means or, `!` means not, and
parentheses group. For example, unread mail from jane or sam in the
last month that is not marked for deletion:

```
~U !~D (~f jane | ~f sam) ~d <1m
```

The text after `~f`, `~s` and the like is a regular expression and is
not case sensitive; quotes keep spaces in it. Every term is in
[the patterns reference](ref-patterns).

> The same patterns tag, delete or undelete a whole set at once:
> {key:tag-pattern}, {key:delete-pattern}, {key:undelete-pattern}.

## Sorting

{key:sort} asks how to sort: a letter for date, from, subject, size,
threads or label, the same letter in upper case for the reverse
order. The Sort menu does the same with a click. To choose the order
rmut starts with, set {set:sort} (and {set:sort_aux} for the order of
threads).

## notmuch

If you keep a notmuch database, {key:notmuch} sends a query to it and
opens the hits as a mailbox of their own; see [notmuch](howto-notmuch).

See also: [threads](howto-threads), [tags](howto-tags),
[the index's keys](keys-index).
