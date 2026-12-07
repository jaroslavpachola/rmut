# Change keys and write macros

rmut starts with mutt's keys. You can move a function to another key,
give a key to a function that has none, and write macros: one key that
types a whole sequence of keys for you.

## Finding names first {#names}

A binding joins a key to a function, so you need both names.

- **The function.** Every function has a name, such as `sync`,
  `reply` or `limit`. The command palette ({key:window/palette}) lists
  them all with what they do, and so do the help's keys pages
  ([the index](keys-index), [the pager](keys-pager)). A `bind` line
  takes mutt's names too (`delete-message` is understood as `delete`);
  the configuration file wants rmut's.
- **The key.** A single character (`w`, `S`, `.`), `ctrl+x`, `alt+x`,
  or a name: `enter`, `esc`, `space`, `tab`, `backspace`, `delete`,
  `up`, `down`, `left`, `right`, `pgup`, `pgdn`, `home`, `end`, and
  `f1` to `f12`. In the window F1 stays the help's key.

{try:window/palette}

Not sure what a key is called? Run `what-key` ({key:what-key}, or
type its name in the palette, or `:exec what-key`): it names every key
you press until {kbd:Ctrl+G}.

{try:what-key}

## Try a key for this session {#bind}

{key:enter-command} opens the command prompt. A `bind` line there
takes effect at once:

```
:bind index w sync
:bind pager \Cd delete
```

The menu is `index` or `pager` (or both, as `index,pager`). mutt's key
spellings work here too: `\Cd` is `ctrl+d`, `\ed` is `alt+d`.
Nothing typed at the prompt is written back to your configuration, so
it is gone when you quit: a safe way to try a key out.

## Keep a key for good {#config}

Put the binding in your configuration file, under `[keys.index]` or
`[keys.pager]`, as function = key:

```
[keys.index]
sync = "w"

[keys.pager]
toggle-new = "ctrl+n"
```

The function moves to that key. If two functions are given one key,
the one later in alphabetical order wins, with a warning.

## Macros {#macros}

A macro replays keys as if you typed them, so it can drive a prompt.
Write it as key = sequence, under `[macros.index]` or
`[macros.pager]`. The sequence is plain characters plus key names in
angle brackets: `<enter>`, `<esc>`, `<ctrl+x>`, `<alt+/>`.

```
[macros.index]
"." = "/~D<enter>"          # the next message marked for deletion
"," = "<alt+/>~D<enter>"    # and the previous one
L = "l~f jane<enter>"       # only Jane's mail
```

A macro on a key shadows the function bound to it. At the command
prompt `:macro index L "l~f jane<enter>"` does the same for the
session.

## Coming from mutt {#muttrc}

rmut does not read a muttrc as it runs. `rmut --import-muttrc`
translates one into rmut's configuration, `bind` and `macro` lines
included (a macro made of plain keys; one that names mutt functions,
like `<collapse-all>`, is kept as a comment). See
[importing a muttrc](ref-muttrc-import).

## Functions with no key {#no-key}

Some functions have no key at all, as in mutt (`bottom-page`,
`next-unread-mailbox`, `copy-body` in the index). Bind one, or run it
without a key: pick it in the command palette, or type
`:exec copy-body` at the command prompt.

## Your keys in the help {#help}

Every key this help shows is the key bound now. Once you bind `sync`
to `w`, the pages say {key:sync}, and the keys pages list your
bindings and macros. In the modern look, Preferences > Keys lists the
keys in force too, narrowed as you type.

See also: [the window's keys](keys-window),
[the KEYS reference](ref-keys),
[the command prompt](ref-enter-command),
[the command line](howto-command-line).
