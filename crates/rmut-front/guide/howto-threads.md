# Threads

A thread is a message and all the replies to it, and the replies to
those. Sorted by thread, the index shows each conversation together,
the replies indented under the message they answer, so you can read a
discussion in order, fold away the ones you are done with, and act on
a whole conversation with one key.

## Turning on thread sort {#sort}

Press {key:sort}, then {kbd:t}. In the window, Sort > Threads does the
same. To start in thread sort every time, set {set:sort} to `threads`
in `[index]`:

{try:sort}

```
[index]
sort = "threads"
sort_aux = "reverse-last-date-received"
```

{set:sort_aux} decides which thread comes first; the line above puts
the thread with the newest message on top. Everything else on this
page needs thread sort, and says so when it is not on. In the window
the Thread menu's items are greyed out until it is.

## How rmut finds threads {#grouping}

A reply names the message it answers in its In-Reply-To and References
headers, and that is what places it. Mail sent without those headers
(a notification robot, a list that strips them) is grouped by a
subject starting with "Re:" instead, and its tree line ends in a star
in the classic look, or a dashed line in the modern look.
{set:strict_threads} turns the subject grouping off, and {set:sort_re}
decides whether only "Re:" subjects are grouped that way.

## Folding {#folding}

- {key:fold-thread} folds the thread under the cursor to one line, or
  opens it again.
- {key:fold-all} folds every thread; when any thread is folded, it
  opens them all instead.

In the modern look a folded thread shows how many messages it hides,
as `+3`; in the classic look `%M` in the index format shows the same
count. A thread holding unread mail folds with the rest; turn
{set:collapse_unread} off to keep such threads open. With
{set:uncollapse_jump} on, opening a thread puts the cursor on its
first unread message, and {set:uncollapse_new} (on by default) opens a
folded thread when new mail arrives in it.

## Moving around {#moving}

| Keys | Go to |
|---|---|
| {key:next-thread} | The next thread |
| {key:previous-thread} | The previous thread |
| {key:parent-message} | The message this one replies to |
| {key:root-message} | The first message of the thread |

## Acting on a whole thread {#acting}

| Keys | What it does |
|---|---|
| {key:read-thread} | Marks the whole thread read |
| {key:read-subthread} | Marks this message and its replies read |
| {key:delete-thread} | Marks the whole thread for deletion |
| {key:delete-subthread} | Marks this message and its replies |
| {key:undelete-thread} | Takes the deletion marks off the thread |
| {key:undelete-subthread} | The same for this message and its replies |
| {key:tag-thread} | Tags the thread; again, untags it |
| {key:tag-subthread} | Tags this message and its replies |

Each is one undo step, however many messages hang off it, so
{key:undo} takes it back.

## Mending threads {#mending}

Sometimes a reply starts a new subject, or a message lands in the
wrong thread.

- {key:break-thread} cuts the message under the cursor loose: it and
  its replies become a thread of their own.
- {key:link-threads} makes the tagged messages replies to the one
  under the cursor. Tag the strays with {key:tag}, move to the message
  they belong under, then press {key:link-threads}.

Both rewrite the message file, work on local maildirs only (they
refuse on IMAP and mbox), and are one undo step each.

## Thread patterns {#patterns}

These terms in a [pattern](ref-patterns) look at the thread around a
message:

| Term | Matches a message when |
|---|---|
| `~(P)` | some message in its thread matches P |
| `~<(P)` | its parent matches P |
| `~>(P)` | one of its replies matches P |
| `~v` | it heads a folded thread |
| `~$` | it has no parent and no replies |

{key:limit} with `~(~f jane)` shows every thread Jane wrote in.

See also: [Tag messages and act on many](howto-tags),
[Flags, read marks and labels](howto-flags),
[the index keys](keys-index).
