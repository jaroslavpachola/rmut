# Writing mail

Writing a message in rmut has three steps, as in mutt: answer a few
questions (who to, the subject), write the text in an editor, then
check the draft on the [compose menu](start-words#compose) and send
it.

## A new message

1. Press {key:compose}. If you have [postponed drafts](start-words#draft), rmut first asks
   whether you want a new message or one of them back.
2. Answer **To**. {kbd:Tab} completes a name or an address (see
   below); separate several with commas.
3. Answer **Subject**. An empty subject asks whether to give up
   ({set:abort_nosubject}).
4. The editor opens on the draft. Write, save and leave it.
5. The compose menu shows the draft: its headers, then the text and
   any attachments. Check it and send.

{try:compose}

Cc and Bcc are not asked by default; you add them on the compose menu.
`askcc` and `askbcc` under `[mail]` add those questions after To.

> If you leave the editor the first time without changing anything,
> the draft is dropped, as in mutt ({set:abort_unmodified}).

## The editor

In the window, `[gui] editor` decides where you write:

- `external` (the default) runs your editor ({set:editor}, else
  `$VISUAL` or `$EDITOR`) in a terminal window.
- `builtin` is a text box inside the window: {kbd:Ctrl+Enter}
  finishes, {kbd:Esc} gives up.
- `nvim` embeds Neovim in the window: `:wq` goes on to the compose
  menu.

Mailbox > Preferences sets it too. See
[your editor](howto-editor).

## The compose menu

The compose menu has keys of its own, shown in its help bar. The ones
you need most:

| Keys | What they do |
|---|---|
| {kbd:y} | Send |
| {kbd:e} | Back to the editor |
| {kbd:t} {kbd:c} {kbd:b} {kbd:s} | Change To, Cc, Bcc, the Subject |
| {kbd:a} | Attach a file |
| {kbd:D} | Take the selected attachment off |
| {kbd:P} | Postpone the draft |
| {kbd:q} | Leave: asks whether to postpone or throw it away |

In the modern look the headers are a form (a click on a row asks for
that header) and the commands are buttons, among them Send, Edit
message, Attach file, Postpone and Cancel. The Draft menu's "Choose
files to attach" opens the desktop's file chooser. Every
key is on [the compose menu's keys page](keys-compose).

## Sending

{kbd:y} sends. A copy goes to {set:sent} (or, on IMAP, the account's
{set:sent_folder}). If {set:undo_send} is set to a number of seconds,
the message waits that long before it leaves, the status bar counting
down, and {key:undo} brings it back to the compose menu. Quitting rmut
does not cancel it: the message goes.

## Postponing and recalling

{kbd:P} on the compose menu puts the draft aside in {set:postponed}.
To pick it up, press {key:compose} and answer `r` (recall) to the
question; with several drafts waiting you choose one from a list.
`rmut-egui -p` starts with your drafts.

## Replying and forwarding

| Keys | What they do |
|---|---|
| {key:reply} | Reply to the sender |
| {key:group-reply} | Reply to the sender and all the other recipients |
| {key:list-reply} | Reply to the mailing list only |
| {key:forward} | Forward the message to someone else |

A reply quotes the original after asking "Include message in
reply?" ({kbd:Enter} says yes). If the message has a Reply-To, rmut
asks whether to answer there. The rest goes as for a new message. See
[mailing lists](howto-lists).

## Addresses with Tab

At the To, Cc and Bcc prompts {kbd:Tab} finds a person by the start of
any word of their name or address, among your aliases, the people you
have written to, and your {set:query_command}. {kbd:Tab} again offers
the next one, {kbd:Shift+Tab} the one before, and {kbd:Down} and
{kbd:Up} step through them. In the modern look the command bar suggests as you
type, from the second letter. {key:query} opens the address book. See
[addresses](howto-addresses) and [completing](keys-line#completing).

See also: [undo](howto-undo), [attachments](howto-attachments),
[PGP](howto-pgp), [identities](howto-identities).
