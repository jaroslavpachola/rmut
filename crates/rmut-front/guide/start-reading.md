# Reading mail

Reading in rmut goes back and forth between two screens: the index,
the list of messages in a mailbox, and the pager, which shows one
message. This page walks through both.

## Moving in the list

| Keys | What they do |
|---|---|
| {key:down} {key:up} | The next or the previous message |
| {key:page-down} {key:page-up} | A page down or up |
| {key:first} {key:last} | The first or the last message |
| {key:next-new} | The next new or unread message, wrapping around |
| {key:previous-new} | The previous new or unread message |

A click selects a row and the wheel scrolls the list. To jump to a
message by its number, type the number and press {kbd:Enter}.

## Opening a message

{key:view}, or a double click, opens the selected message. In the
window's split layout it shows beside the list; in the classic layout
it takes the list's place (see [the parts of the window](start-window)).

Inside the message:

| Keys | What they do |
|---|---|
| {key:pager/page-down} {key:pager/page-up} | A page down or up |
| {key:pager/down} {key:pager/up} | A line down or up |
| {key:pager/half-down} {key:pager/half-up} | Half a page |
| {key:pager/top} {key:pager/bottom} | The top or the bottom |
| {key:pager/next-undeleted} | The next message, skipping deleted ones |
| {key:pager/previous-undeleted} | The previous one, skipping deleted ones |
| {key:pager/back} | Back to the list |

Paging down past the end of a message opens the next one, so you can
read a whole mailbox with one key. Set {set:pager_stop} if you would
rather stop at the end.

## New and unread mail

Unread mail is marked in the list: a dot in the modern look, `N` (new)
or `O` (old, still unread) in the classic one. The footer or the
status bar counts the new mail. Opening a
message marks it read. {key:toggle-new} marks the selected message
unread again, and {key:mark-all-read} marks the whole mailbox read
(one {key:undo} takes it back).

When you leave a mailbox, unread mail you did not open stops counting
as new: it is marked old (`O`), as mutt does ({set:mark_old}).

## Headers and quoted text

A message shows a few headers (Date, From, To, Cc, Subject) unless you
set others. {key:pager/headers} shows them all, and again hides them.
Choose which show with {set:ignore}.

Quoted lines are tinted by how deep they are quoted.
{key:pager/toggle-quoted} hides the quoted text and shows it again,
and {key:pager/skip-quoted} jumps past the quote below. To find words
in the message, use {key:pager/search}, then {key:pager/search-next}
for the next match and {key:pager/search-prev} for the one before.

## Attachments and links

Each attachment is announced in the message with a
`[-- Attachment #N --]` line. {key:pager/attachments} lists the parts
of the message, to view, save or open them; see
[attachments](howto-attachments). HTML mail is shown as text; see
[HTML mail](howto-html).

A click on a link opens it in your browser. {key:pager/urls} lists all
the links of the message, to open or copy one.

## New mail

rmut checks the open mailbox now and then by itself (every
{set:poll_seconds} seconds; an IMAP server can also tell it at once).
{key:fetch-mail} checks now. When mail arrives while the window is not
in front, the desktop shows a notification naming the new messages,
unless {set:new_mail_command} is set to run a command of your own
instead.

{try:fetch-mail}

## Changing mailbox

- {key:change-mailbox} asks for a mailbox. {kbd:Tab} completes its
  name; {kbd:Tab} on an empty line opens the folder browser.
- {key:folders} opens the folder browser: your mailboxes, and on IMAP
  the account's folders. {kbd:Enter} opens the one under the cursor.
- In the sidebar ({key:sidebar-toggle}) a click opens a mailbox.
- {key:change-mailbox-readonly} opens one read-only, where nothing is
  changed.

{try:folders}

{key:sync} writes the changes you made (deletions, flags, read marks)
to the mailbox, and {key:quit} writes them as it leaves rmut;
{key:abort} leaves without writing them.

See also: [the index's keys](keys-index), [the pager's keys](keys-pager),
[the folder browser's keys](keys-folders), [threads](howto-threads),
[words rmut uses](start-words).
