# The parts of the window

The window has the same four parts as mutt's screen: a help bar at the
top, the list of messages or a message in the middle, a status bar,
and a line for prompts and notes. Around them it adds a menu bar, a
sidebar of mailboxes and, in the modern look, a quick filter.

## The menu bar

Mailbox, Edit, Message, Tagged, Thread, Sort and Help offer the common
actions by name, each with its keys beside it. An item that cannot
apply now is greyed out, and hovering over it says why. While you
compose, a Draft menu joins them. Mailbox > Preferences sets the text
size, the font, the look, the layout and more.

## The help bar

The top line shows the main keys of the screen you are on. In the
modern look each key is a chip, and a click on it does what the key
does. {key:help} shows the full list, and {key:window/guide} opens this
help: over the list at its welcome, elsewhere on the page for what is
on screen.

## The index: your messages

The [index](start-words#index) is the list of messages in the open
[mailbox](start-words#mailbox), one row each.
Click a row to select it, double click to open it, or move with
{key:down} and {key:up} and open with {key:view}.

In the modern look, with the default index format, a row shows
the sender, the subject and the date, with marks:

| Mark | Means |
|---|---|
| A dot | Unread |
| A flag | Flagged |
| A reply arrow | You have replied |
| A paperclip | Files ride along |
| An at sign | Mail to you (hovering says how) |
| An arrow out | Mail from you |
| A group | Mail to a list you are on |

A wide row also shows how many lines the body has (its size, until
the body is fetched). The classic look shows
mutt's columns and mutt's letters (N for new, D for deleted, and so
on); {key:help} explains them above the keys.

## The message

{key:view} opens the selected message in the
[pager](start-words#pager). Where it goes
depends on {set:layout}:

- **split** (the default): the message shows beside the index, which
  stays on the left. Drag the divider between them to size them.
  {key:pager/back} closes the message.
- **classic**: the message takes the index's place, as in the
  terminal, with a few lines of the index kept above it
  ({set:index_lines}).

## The sidebar

{key:sidebar-toggle} shows or hides a list of your mailboxes on the
left, with counts of new mail. A click on one opens it, and you can
drag a message from the index onto one to save it there. Drag the
sidebar's edge to make it wider or narrower. It lists the mailboxes in
{set:mailboxes}; whether it starts shown is {set:visible} under
`[sidebar]`. From the keyboard, {key:sidebar-next} and
{key:sidebar-prev} move its highlight and {key:sidebar-open} opens the
mailbox highlighted.

## The status bar

The status bar says which mailbox is open and what it
holds. In the modern look it is a footer of chips: the mailbox, the
number of messages, how many are new, marked for deletion or tagged,
the limit in force, the sort and whether the mailbox is read-only. In
the classic look it is mutt's status line ({set:status_format}).

## Prompts, notes and questions

When rmut asks for something (a mailbox, a pattern, an address) you
answer on a line you can edit, a [prompt](start-words#prompt); see
[prompts](keys-line). In the
modern look that line floats as a command bar, with {kbd:Tab}'s
choices listed over it; in the classic look it is the bottom line.

A question with one-key answers, such as "Quit rmut?", is a small
dialog in the modern look, with a button for each answer; the keys
still work. The classic look asks on the bottom line.

Notes (such as "new mail in ...") show as toasts in a
corner in the modern look and fade; an error stays until the next key.

## The quick filter

In the modern look a bar over the index narrows the list as you type:
every word must match the sender, a recipient or the subject. Its
toggles keep only unread mail, flagged mail, or mail to you.
{key:window/quick-filter} puts the cursor in it. See
[the quick filter](keys-window#quick-filter).

See also: [the window's keys and mouse](keys-window),
[changing the look](howto-look), [THE WINDOW](ref-window-the-window)
in the manual.
