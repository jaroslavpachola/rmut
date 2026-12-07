# Choose your editor

rmut does not make you write mail in a form. As in mutt, a draft is
a text file, and you write it in an editor. When you leave the editor,
the draft lands on the compose menu, where you check it and send it.

The terminal rmut always uses an editor program. The window gives you
three choices.

## Which editor program {#program}

{set:editor} under `[mail]` names it. When it is not set, rmut uses
`$VISUAL`, then `$EDITOR`, then `vi`.

```
[mail]
editor = "nvim"
```

The terminal rmut runs it in its own terminal, and the window's
"external" choice below runs the same program.

## The window's three editors {#window}

`[gui]` `editor` chooses where the window writes a draft (also in
Preferences, under Compose):

| Value | What you get |
|---|---|
| `external` (the default) | Your editor program, in a terminal window of its own |
| `builtin` | A text box inside the window |
| `nvim` | Neovim embedded in the window, with your configuration |

- **external** runs the program in a terminal emulator: the one
  {set:terminal} names, else `$TERMINAL`, else the first of the usual
  ones that is installed (foot, alacritty, kitty, xterm and others).
- **builtin** edits in the window itself. {kbd:Ctrl+Enter} finishes
  and goes on to the compose menu; {kbd:Esc} abandons the edit.
- **nvim** runs `nvim --embed` (it must be on your `PATH`) and draws it
  in the message area. Leave with `:wq` to go on to the compose menu;
  `:cq`, like any editor that fails, keeps the draft and says so. F1
  inside it is Neovim's own help, and visual block mode is
  {kbd:Ctrl+Q}, because {kbd:Ctrl+V} pastes there.

```
[gui]
editor = "builtin"
```

## Shell commands {#shell}

{key:shell-escape} asks for a shell command and runs it; an empty
answer opens your shell. In the window it runs in the same terminal
emulator as an external editor ({set:terminal}), and the window waits
until that terminal closes.

## Headers in the editor {#headers}

By default rmut asks for To and Subject at prompts, and you attach
files on the compose menu. Set {set:edit_headers} to `true` and the
draft's header block (From, To, Cc, Subject, and `Attach:` lines)
comes into the editor with the body, for you to edit directly.

## If you quit without writing {#unmodified}

When the first editor pass comes back with the draft untouched, there
is no message, and rmut drops it ({set:abort_unmodified}, on by
default). A later edit from the compose menu is never dropped.

## Writing in Markdown {#markdown}

With {set:markdown} set to `true`, a draft goes out twice in one
message: as the plain text you typed, and as HTML rendered from it as
Markdown (with tables, strikethrough and task lists), for the mail
programs that show HTML. On the compose menu {kbd:M} turns it on or
off for the one draft.

## Going back to the editor {#again}

On the compose menu {kbd:e} opens the draft in the editor again, as
often as you like.

See also: [writing a message](start-writing),
[the editor's keys](keys-editor), [the compose menu's keys](keys-compose),
[the EDITING reference](ref-window-editing).
