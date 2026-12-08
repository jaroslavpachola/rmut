# Words rmut uses

rmut keeps the words of mutt, the mail program it follows. Some of them
mean something a little different from what other mail programs say.
Here is each one in plain words.

## Mail and where it is

### Mailbox {#mailbox}

A collection of messages: your inbox, your sent mail, an archive.
Other programs call it a folder; so does rmut, now and then. The
sidebar lists yours, and {key:change-mailbox} opens one.

### Account {#account}

The mail service you use (your provider, your work), with its address,
user name and password. rmut reads your mail from its IMAP server and
sends through its SMTP server. See [setting up your mail](start-account).

### IMAP and SMTP {#imap}

The two ways mail programs talk to a mail service: IMAP to read the
mail kept on the server, SMTP to send. Your provider names a server
for each.

### Maildir and mbox {#maildir}

Two ways of keeping mail in files on this computer, rather than on a
server: a maildir is a directory with a file for each message, an mbox
one file holding many. You only need them if your mail is delivered to
this machine.

## The screen

### Index {#index}

The list of messages in the open mailbox, one row each. mutt's word
for it.

### Pager {#pager}

Where a message is shown for reading. mutt's word for it.

### Sidebar {#sidebar}

The list of your mailboxes along the left side of the window.

### Prompt {#prompt}

A question rmut asks at the bottom of the window, such as who a
message goes to, answered by typing and pressing {kbd:Enter}.
{kbd:Esc} calls it off. See [prompts](keys-line).

### Command palette {#palette}

A box that lists everything rmut can do, by name: type a few letters
and press {kbd:Enter}. {key:window/palette} opens it.

## Marking messages

### New, unread and read {#new}

A new message has come in since you last looked; an unread one you
have not opened yet. Opening a message marks it read.

### Flag {#flag}

A mark you put on a message to find it again: something to come back
to. {key:flag} flags and unflags.

### Tag {#tag}

A mark that picks messages to act on together: tag a few, then
delete, move or reply to all of them at once. Tags last only while
rmut runs; they are never written to the mailbox. See [tagging](howto-tags).

### Delete and purge {#delete}

Deleting a message only marks it (a D, or struck through); it goes
when you leave the mailbox or {key:sync} it, so until then
{key:undelete} or {key:undo} brings it back. See
[deleting](howto-deleting).

## Finding and arranging

### Thread {#thread}

A conversation: a message and the replies to it, shown together as a
tree. See [threads](howto-threads).

### Search {#search}

{key:search} jumps to the next message that matches what you type.

### Limit {#limit}

Show only the messages that match, hiding the rest for now, as the
filter over the list does. {key:limit} sets one; a limit of `all`
shows everything again.

### Pattern {#pattern}

How you say which messages you mean, for a search, a limit or a tag:
a word finds it in the subject or the sender, and a `~` with a letter
asks for one thing, such as `~f jane` for mail from jane or `~N` for
new mail. See [patterns](start-finding#patterns).

## Writing

### Compose {#compose}

To write a new message. The compose menu is the screen where a written
message waits to be sent: its addresses, its subject and its
attachments, each one to change.

### Draft and postpone {#draft}

A message you have started and not sent. Postponing puts it aside to
finish later; {key:compose} then asks whether to recall it.

### Alias {#alias}

A short name for one or more addresses, such as `jane` for
jane@example.com, to type at the To line. See
[addresses](howto-addresses).

### Identity {#identity}

Who a message is from: your name and address on its From line. You can
have more than one. See [identities](howto-identities).

## Settings

### Setting {#setting}

One choice in how rmut works, such as the sort order or the look.
Settings live in the configuration file, and the window's own in
Mailbox > Preferences; `:set` changes one while rmut runs.

### Configuration file {#config}

The file where your settings, accounts and keys are written down:
`~/.config/rmut/config.toml`. See [setting up your mail](start-account).

### Key binding {#binding}

Which key runs which action. Every action has one by default, mutt's,
and `bind` in the configuration changes it. See
[your own keys](howto-keys).
