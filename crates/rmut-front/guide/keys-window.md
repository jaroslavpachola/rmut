# The window's own keys and mouse

Everything rmut does has a key, as in mutt. The window adds the mouse,
menus and a few keys of its own. This page lists them; the keys of each
screen have pages of their own: [the index](keys-index),
[the pager](keys-pager).

## The mouse {#mouse}

| Do this | And |
|---|---|
| Click a message | It is selected |
| Double click a message | It opens |
| {kbd:Ctrl+click} a message | Its tag goes on or off, as {key:tag} does |
| {kbd:Shift+click} a message | Tags every message from the selected one to this one |
| Right click a message | A menu of what applies to it |
| Drag a message onto a mailbox in the sidebar | It is saved there, as {key:save} would |
| Click a link in a message | It opens in your browser |
| Drag over the text of a message | Selects it; {kbd:Ctrl+C}, or Copy in the Edit or right-click menu, copies it |
| Right click the text of a message | Copy (the selection), Copy body, Select page |
| The wheel | Scrolls the list or the message |
| Drag the sidebar's edge | Makes it wider or narrower |
| The middle button at a prompt | Pastes the selection |

## Menus {#menus}

The menu bar (Mailbox, Edit, Message, Tagged, Thread, Sort, Help)
offers the common functions by name, each with its keys beside it.
Edit's Cut, Copy and Paste work on the line you are typing in, as
{kbd:Ctrl+X}, {kbd:Ctrl+C} and {kbd:Ctrl+V} do; Copy also takes the
text selected in a message. Its Undo takes back the
last change to your messages and says which (Undo delete, Undo flag),
as mutt's undo does ([Undo](howto-undo)); its Search… finds the next
message matching a pattern, or words in an open message. An item that
cannot apply now is greyed out, and hovering over it says why. While a
question is open at the bottom, the items that would type a key are
greyed out: answer the question first, or cancel it with {kbd:Esc}.

## The window's keys {#keys}

| Keys | What they do |
|---|---|
| {key:window/guide} | This help |
| {key:window/palette} | The command palette: every function by name |
| {key:window/quick-filter} | The quick filter over the index |
| {key:window/zoom-in} | Larger |
| {key:window/zoom-out} | Smaller |
| {key:window/zoom-reset} | Back to the usual size |
| {kbd:Ctrl+C} | Copy the selected text, or a prompt's line |
| {kbd:Ctrl+V} | Paste at a prompt, in the quick filter or the palette |

{kbd:Ctrl} with the wheel, and a trackpad pinch, zoom as well. The zoom
is remembered.

## The command palette {#palette}

{key:window/palette} lists everything rmut can do, by name, with what
it does and its keys. Type a few letters to narrow it, {kbd:Up} and
{kbd:Down} to choose, {kbd:Enter} to run it as its key would,
{kbd:Esc} to close it. It is the quickest way to find a function whose
key you do not know.

## The quick filter {#quick-filter}

In the modern look a bar over the index narrows the list as you type:
every word must match the sender, a recipient or the subject. Its
toggles keep only unread mail, flagged mail, mail to you, or mail with
attachments; **In body** looks for the words in the message text too,
once you pause typing.
{key:window/quick-filter} or a click gives it the keyboard; {kbd:Enter},
{kbd:Down} or {kbd:Tab} hand the keys back to the list with the filter
kept; {kbd:Esc} empties the text, and a second {kbd:Esc} the toggles.
**Save as rule...** makes a [rule](howto-rules#from-filter) of what the
bar holds.
