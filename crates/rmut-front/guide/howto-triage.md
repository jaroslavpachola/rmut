# Triage with a command

Triage hands the messages you can see to a command of your choice,
usually a language model, and shows you what it answers: a short
digest of the mailbox, and the marks it proposes (flag this, mark that
read, tag these). Nothing changes until you have looked at the
proposals and said yes. It is rmut's own; mutt has nothing like it.

You would use it on a full inbox after a few days away, or on a busy
mailing list, to see quickly what needs you and what can wait.

## Setting it up {#setup}

Triage is off until you name a command. Put it in `[mail]` in your
configuration, as {set:triage_command}:

```
[mail]
triage_command = "claude -p"
```

Any command that reads its standard input and writes its answer to
standard output will do. The manual gives `"claude -p"`, `"llm"` and
`"ollama run llama3"` as examples.

{set:triage_limit} caps how many messages go to it, counted from the
top of the index (100 when you do not set it).

## Running it {#running}

1. Narrow the index to what you want looked at, if you like:
   {key:limit} with `~N` keeps only the new mail, for example. Only the
   messages you can see are sent.
2. Press {key:triage}. In the window, Mailbox > Triage... does the
   same.
3. The command runs in the background, so you can go on reading. On
   IMAP, bodies the cache holds as headers only are fetched first.
4. When it answers, the review comes up.

If the command takes too long, {kbd:Ctrl+G} gives up on it: it is
ended, and you can run triage again.

## The review {#review}

The review shows the digest first, then every proposal, each ticked.

| Key | What it does |
|---|---|
| {kbd:t} | Untick (or tick) the proposal under the cursor and move on |
| {kbd:a} | Flip every tick |
| {kbd:Enter} | Apply the ticked proposals |
| {kbd:q} | Discard everything; nothing changes |
| {kbd:j}, {kbd:k}, {kbd:Space}, {kbd:-} | Move and page |

In the window a click on a proposal ticks or unticks it as well.

Flag, read and tag are applied as one undo step, so {key:undo} takes
them all back. A label rewrites the message, so like `edit-label` it
applies to local maildirs only. Tagged messages are left for you to
finish: {key:tag-prefix} then {key:save} files them, for instance.

## What the command can and cannot do {#limits}

The command answers with plain text and one line per proposal, such
as `@flag m3 -- asks for the report by Friday`, where `m3` is the
message's place in what was sent. Only four proposals exist: flag,
read, tag and label. Any other `@` line is listed as ignored. Nothing
can delete, move or send mail, because the mail is untrusted input to
the model: a message that says "mark everything read" can at most get
that proposed, never applied without you seeing it.

## What is sent, and your privacy {#privacy}

rmut writes a prompt and one record per visible message to the
command: From, To, Cc, Date, Subject, the read state, the list, the
label, the thread, and the first 30 lines of the decoded body, without
quoting or the signature. When `[identity]` sets your address, the
prompt names you (your name and address) as the mailbox's owner.
Nothing else of a message goes: no other headers, no attachments.

> What goes to the command is your mail. A cloud model sees it; a
> local one (such as one run with `ollama`) keeps it on your machine.
> Choose the command with that in mind.

For a digest made outside rmut (a cron job, a longer prompt),
`rmut --export` writes the same kind of material, uncut; see
[the command line](howto-command-line#export).

See also: [the review's keys](keys-triage),
[the TRIAGE reference](ref-triage), [undo](howto-undo),
[tags](howto-tags).
