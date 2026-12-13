# IMAP: offline and new mail

An IMAP account keeps your mail on a server. rmut opens its folders as
`imap:ACCOUNT/FOLDER` (INBOX when the folder is left out), over TLS,
and keeps a copy on your disk so the index is fast. Setting up the
account is on [Your mail account](start-account).

## The copy on your disk {#cache}

Each folder is mirrored into a cache maildir under `~/.cache/rmut/`.
The headers come first; a message's body is fetched the first time you
read it, and then stays in the cache, so reading it again does not ask
the server. Opening a folder still needs the server.

Your changes (read marks, flags, deletions) wait until you sync with
{key:sync} or quit, which sends them to the server. In the modern look
the footer says "unsynced changes" meanwhile. A connection that has
died (a laptop's sleep, a server's timeout) is opened again by itself.

## A big folder's first open {#big-folder}

A huge folder opens with its newest 500 headers. The rest stream in
through a second connection in the background while you already work
in the index, and the message count climbs as they land.

## New mail {#new-mail}

New mail in the open folder arrives by IDLE: the server tells rmut,
and it shows up within moments. A server without IDLE is polled every
{set:poll_seconds}. {key:fetch-mail} checks now.

In the window, mail that arrives while the window is not focused goes
up as a desktop notification naming up to three of the new messages.
Click it, or its Open button, to bring the window forward on the first
of them; Mark read marks them read ({key:undo} takes that back). If
{set:new_mail_command} is set, that command runs instead. In the
modern look the sidebar shows each mailbox's count of new mail.

## While the network is busy {#busy}

The connection runs on its own thread, so the window keeps drawing and
the keys keep working while rmut talks to the server. In the modern
look a thin bar sweeps along the top while an answer is owed, and the
footer says what rmut is doing, with a Cancel (Ctrl+G) button. The
classic look says it on the message line.

{kbd:Ctrl+G} gives up on what is going on, as in mutt: the connection
goes down, the operation says it was aborted, and the next one
connects again. Keys you type while a folder opens, or while a body you
asked for (to reply, copy, pipe and the like) is fetched, wait for it
in turn.

The first time a folder opens, and after an update that changes the
header cache, rmut reads every message's headers into that cache:
seconds on a fast disk, minutes for a big folder on a spinning one.
The footer counts the messages as it goes ("reading message
headers... 12000/82000"). {kbd:Ctrl+G} gives up on the open and leaves
you in the folder you were in, and so does quitting; what was read is
kept, so the next open carries on from there.

A server that does not answer costs seconds: {set:connect_timeout}
(10 by default) bounds connecting and {set:timeout} (30) bounds
waiting for data, both in `[net]`.

## Passwords and OAuth2 {#oauth2}

{set:password_command} runs a command whose first line of output is
the password, such as `pass show mail/work`. For providers that want
OAuth2, set {set:auth} to `xoauth2` or `oauthbearer` and
{set:token_command} to a command that prints a fresh access token.
Getting and refreshing tokens is that tool's business; rmut runs it
for every connection, since tokens are short-lived.

```
[[accounts]]
name = "work"
user = "jane@example.com"
imap_host = "imap.example.com"
auth = "xoauth2"
token_command = "oauth2ms"
```

See also: [the folder browser](keys-folders),
[IMAP in the reference](ref-mailboxes),
[the account settings](ref-configuration#accounts),
[credentials](ref-credentials).
