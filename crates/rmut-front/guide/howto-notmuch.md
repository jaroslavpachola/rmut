# Search with notmuch

notmuch is a separate program that indexes the mail files on your disk
and searches all of them at once, across every folder. rmut can hand
it a query and open what it finds as a mailbox of its own.

## What you need {#setup}

- notmuch installed, on your PATH, with its database set up over your
  mail. rmut runs `notmuch search --output=files` and nothing else; it
  does not build or change the database.
- A database kept fresh: run `notmuch new` from a delivery hook or
  cron, so mail that came in today is found too.

The key is on unless you turn it off with `notmuch = false` in
`[mail]`.

## Searching {#searching}

1. Press {key:notmuch}. It asks for a notmuch query.
2. Type a query in notmuch's own language, for example
   `from:jane@example.com` or
   `from:sam@example.com and subject:report`, and press {kbd:Enter}.
3. The hits open as a mailbox named after the query, and a note says
   how many matched.

{try:notmuch}

A query that matches nothing, or that notmuch refuses, says so and
leaves you where you were. At most 1,000 hits are shown.

> The query is notmuch's syntax, not rmut's patterns. Inside the
> results, {key:limit} and {key:search} take rmut's
> [patterns](ref-patterns) as in any mailbox.

## What works in the results {#results}

The results are a virtual, read-only mailbox: links to the real files,
which stay where they are. Nothing you do there is written to them.

| Works | Refused |
|---|---|
| Reading, threads, limit and search | Deleting |
| Reply and group reply | Flagging |
| Copy to another mailbox | Anything else that writes to a message |
| Pipe | |

Read marks are not kept either.

To change a message, open the mailbox it lives in. A draft you
postpone from the results goes to {set:postponed}, or to
`~/.local/share/rmut/postponed` when that names nothing.

## Leaving the results {#leaving}

Open another mailbox as usual: {key:change-mailbox}, the folder list
({key:folders}), or a click in the sidebar. A new search replaces the
last one's results.

See also: [finding mail](start-finding),
[the X key in the reference](ref-keys#x), [patterns](ref-patterns).
