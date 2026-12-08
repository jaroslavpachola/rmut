# Prompts and the line editor

When rmut asks for something (a folder to save to, a search pattern,
who a message goes to) it asks at the bottom of the window, on a line
you can edit as in a shell.

## Editing the line {#editing}

| Keys | What they do |
|---|---|
| {kbd:Left} {kbd:Right} | Move by a character |
| {kbd:Home} {kbd:Ctrl+A} | To the start ({kbd:Ctrl+A} selects all in the window) |
| {kbd:End} {kbd:Ctrl+E} | To the end |
| {kbd:Alt+B} {kbd:Alt+F} | Back and on by a word |
| {kbd:Backspace} | Delete before the cursor |
| {kbd:Delete} {kbd:Ctrl+D} | Delete at the cursor |
| {kbd:Ctrl+U} | Delete to the start |
| {kbd:Ctrl+K} | Delete to the end |
| {kbd:Ctrl+W} | Delete the word before the cursor |
| {kbd:Alt+D} | Delete to the end of the word |
| {kbd:Shift+Left} {kbd:Shift+Right} {kbd:Shift+Home} {kbd:Shift+End} | Select; typing, a paste or {kbd:Backspace} replaces the selection |
| {kbd:Up} {kbd:Down} | What you answered before, newest first; over a list of matches, the previous or next one |
| {kbd:Tab} | Complete an address, a mailbox or a file |
| {kbd:Shift+Tab} | The previous match |
| {kbd:Enter} | Answer |
| {kbd:Esc} {kbd:Ctrl+G} | Cancel |

## Completing {#completing}

At a prompt for addresses (To, Cc, Bcc, bounce) {kbd:Tab} finds a
person by the start of any word of their name or address, among your
aliases, the people you have written to, and your `query_command`.
{kbd:Tab} again goes to the next match, {kbd:Shift+Tab} to the
previous one, and while the matches are up {kbd:Down} and {kbd:Up} step
through them too. In the window's modern look, where the command bar
suggests as you type, {kbd:Down} takes the first suggestion and
{kbd:Up} the last. {kbd:Alt+A} there makes an alias of the address
before the cursor.

At a prompt for a mailbox, {kbd:Tab} completes the folder's name, and
on an empty line opens the folder browser. At a prompt for a file,
{kbd:?} on an empty line opens the file browser.

## Pasting {#pasting}

{kbd:Ctrl+V}, {kbd:Shift+Insert} and the middle button paste at the
cursor, always as one line: a list of addresses becomes one list, comma
separated. Pasted text never runs as keys.

## Selecting and copying {#selecting}

In the window, a drag with the mouse over the line selects, a double
click selects a word, and {kbd:Ctrl+A} selects the whole line ({kbd:Home}
is the start of it there). {kbd:Ctrl+C} copies the selection and
{kbd:Ctrl+X} cuts it; with nothing selected they take the whole line.
The quick filter and the command palette are lines of the same kind.

## Questions with one key {#questions}

Some questions take one key, like "Quit rmut? (y/n)". In the modern
look they open as a small dialog with a button for each answer and its
key; the keys work as well. {kbd:Esc} or a click beside the dialog
calls it off.
