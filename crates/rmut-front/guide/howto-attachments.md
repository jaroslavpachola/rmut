# Attachments, in and out

A message can carry files along with its text: a PDF, a picture, a
spreadsheet. This page shows how to look at the files you receive,
save them, and attach your own files to mail you write.

## The attachment menu {#menu}

{key:attachments} lists the parts of the selected message, or of the
message you are reading: each with its type, its size and its file
name. A message attached to it (a forward as attachment) shows by its
subject, its own parts listed under it, a step in: view, save or
forward one of them like any other part. In the window, a click
selects a part and a double click opens it. These keys work in the
list:

{try:attachments}

| Keys | What they do |
|---|---|
| {kbd:Enter} | View the part: text in the pager, an attached message as a message, other types through their viewer |
| {kbd:m} | View it through its mailcap viewer, whatever its type |
| {kbd:T} | Show the decoded bytes as text, source and all |
| {kbd:R} | Read it through the built-in HTML renderer |
| {kbd:s} | Save it to a file |
| {kbd:\|} | Pipe the decoded part to a shell command |
| {kbd:p} | Print it, after asking |
| {kbd:y} | Copy a text part to the clipboard |
| {kbd:f} | Forward the part |
| {kbd:d}, {kbd:u} | Mark the part for deletion, or take the mark off |
| {kbd:q} | Back to where you were |

[The attachment menu's keys](keys-attach) lists them all.

## Viewing a file {#viewing}

A text part opens in the pager, and {kbd:q} brings you back to the
list. Any other type goes to its viewer from your mailcap file
(`~/.mailcap`, or `$MAILCAPS`): a PDF reader, an image viewer. The
part is written to a private temporary file for the viewer, and the
file goes when the viewer exits. With no mailcap entry, rmut says so
and shows the part as text.

In the window, a picture opens in a view of its own, and with
{set:inline_images} on (the default) pictures are drawn in the message
itself. A viewer that needs a terminal runs in the {set:terminal}
emulator; any other runs as a window of its own while rmut carries on.

To read a type in the pager through a command of your own, name it
in the `[filters]` section, mutt's auto_view; see
[the configuration](ref-configuration#filters).

## Saving a file {#saving}

1. Open the list with {key:attachments} and select the part.
2. Press {kbd:s}. The prompt offers the part's own file name.
3. Change the path if you like ({kbd:Tab} completes it, and {kbd:Tab}
   on an empty prompt opens the file browser), then press {kbd:Enter}.

rmut never writes over a file that exists; pick another name.

## Deleting an attachment {#deleting}

To keep a message but drop a large file from it, mark the part with
{kbd:d} and leave the list. rmut asks, and yes rewrites the message
with a short note where the part was. This works on local maildirs
only, never on signed or encrypted mail, and {key:undo} takes it back.
A part inside an attached message is not deleted on its own: delete
the attached message whole.

## Attaching files {#attaching}

On the compose menu, after you have written the draft:

- {kbd:a} asks for a file. {kbd:Tab} completes the path; a {kbd:Tab}
  that changes nothing, or one on an empty prompt, opens the file
  browser. There {kbd:t} tags several files, and leaving with tags
  attaches them all.
- {kbd:A} attaches the tagged messages of the open mailbox as
  messages.
- In the window, Draft > Choose files to attach... opens the desktop's
  own file chooser, several files at once. It is also in the command
  palette ({key:window/palette}) as choose-files. From a draft's
  compose menu: {try:window/choose-files}
- In the window, files dropped on the compose menu are attached. This
  works under X11 and XWayland, not yet in a native Wayland window.

On the compose menu, select an attachment and press {kbd:D} to detach
it, {kbd:d} to give it a description, {kbd:Ctrl+T} to change its
content type, or {kbd:Ctrl+O} to send it under another name. See
[the compose menu's keys](keys-compose).

## The forgotten attachment {#forgotten}

Set {set:abort_noattach} to `ask`, and rmut asks before sending when
the text mentions an attachment ("see attached") and none is attached.
Answer no to go back to the compose menu and attach the file. `yes`
refuses such a send outright; `no`, the default, never looks.

{set:attach_keyword} is the pattern for "mentions an attachment"; by
default the words attach, attached, attaching, attachment and
attachments. Quoted lines and the signature do not count, so a reply
to someone else's "see attached" is not a false alarm.

See also: [Write a message](start-writing),
[Print messages](howto-print), [HTML mail](howto-html).
