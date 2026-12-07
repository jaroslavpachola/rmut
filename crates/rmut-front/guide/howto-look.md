# Colors and the look

The window can look like a desktop mail program or like mutt in a
terminal, light or dark, at the size you read best. This page shows
where each of those is set, and how colors work in the terminal and
the classic look.

## The quickest way: Preferences {#preferences}

Open Mailbox > Preferences (or "preferences" in the command palette,
{key:window/palette}). {try:window/preferences} In the modern look it has four sections:
Appearance, Reading, Compose and Keys. A change takes effect as you
make it. When the dialog closes, what you changed is saved in
`gui.toml` beside your configuration file, never in the file you wrote
by hand; Reset to defaults puts back the built-in settings. `gui.toml`
is read over `[gui]`, so the dialog wins over a hand-written value it
covers.

## Modern or classic {#look}

{set:look} chooses between two looks:

- **modern** (the default): the window's own look, with the Inter and
  JetBrains Mono faces, icons, key hints as chips, notes as toasts, and
  questions as dialogs.
- **classic**: the terminal drawn in a window, mutt's help line,
  status line and message line as text.

{set:layout} decides where an open message goes: `split` (the
default) shows it beside the index, with a divider you can drag;
`classic` shows it in the index's place, as the terminal does.

## Light, dark and your own colors {#colors}

{set:appearance} is the modern look's palette: `system` (the default)
follows your desktop's light or dark, or set `dark` or `light`.
{set:background} and {set:foreground} set the canvas and its text, as
color names or `#rrggbb`, and win over the palette where set. In the
dialog this is "My own background and text".

```
[gui]
look = "modern"
appearance = "dark"
```

## Size and font {#size}

- {set:size} is the text size in points (14).
- {set:font} names a `.ttf` or `.otf` file used for every face, in
  front of the bundled ones.
- Zoom scales the whole window: {key:window/zoom-in},
  {key:window/zoom-out}, and {key:window/zoom-reset} to go back, or
  {kbd:Ctrl} with the wheel. The zoom is remembered.

## Colors in the terminal and the classic look {#terminal}

These come from `[colors]`, shared with the terminal rmut:

- **Slots**: `status_fg`, `status_bg`, `deleted`, `flagged`, `header`,
  `error`, the quote colors `quoted`, `quoted1`, `quoted2` (by depth),
  and `search_fg`, `search_bg` for pager search hits.
- **`[[color_index]]`**: a rule with a `pattern` (any limit pattern)
  and `fg` and/or `bg`. The first matching rule colors the index line,
  over the slots.
- **`[[color_body]]`**: a regex `pattern` with `fg` and/or `bg`,
  applied to every match in the message text (URLs, diff lines).

```
[colors]
deleted = "red"

[[color_index]]
pattern = "~f jane@example.com"
fg = "yellow"

[[color_body]]
pattern = "https?://[^ ]+"
fg = "cyan"
```

`[gui.colors]` takes the same keys for the window alone, plus
`#rrggbb`. At the command prompt `:color index brightyellow default ~F`
adds a rule for the session, and `:uncolor index ~F` takes it away.
{set:theme} `"mono"` starts from no colors at all (the bars in reverse
video) instead of mutt's, and the slots you set still apply over it.

## What the lines say {#formats}

The index line ({set:format} under `[index]`) and the status line
({set:status_format}) are mutt-style format strings; see
[format strings](ref-format-strings).

See also: [the window](start-window),
[the window's settings](ref-window-configuration),
[the colors reference](ref-configuration#colors).
