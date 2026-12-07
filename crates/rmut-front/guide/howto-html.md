# HTML mail and images

Much mail is written in HTML, often with a plain text copy beside it.
rmut shows mail as text, and turns HTML into readable text itself,
with no other program needed. The window can also draw the pictures a
message carries.

## Which part you see {#alternative}

A message sent as HTML and plain text (multipart/alternative) shows
one of the two. By default the plain text wins over the HTML, unless
a `[filters]` entry (below) renders HTML. {set:alternative_order}
decides it first: list the types you want most first, for example
`alternative_order = ["text/html", "text/plain"]` in `[pager]`.

## How HTML is shown {#rendering}

An HTML part that no filter claims goes through rmut's built-in
renderer: entities are decoded, paragraphs and other blocks break the
lines, a link keeps its target as `text <url>`, and a blockquote
becomes `>` quoting, so quoted text is tinted and {key:pager/toggle-quoted}
hides it as in plain mail. A picture inside the HTML shows as its alt
text in brackets.

- {set:html} set to `"raw"` in `[pager]` shows the HTML source
  instead, as mutt does.
- In the window, Mailbox > Preferences has an HTML box, "render
  text/html as text", which decides it for the window alone. The
  terminal keeps `[pager] html`.
- A `[filters]` entry for `text/html` (mutt's auto_view) always wins,
  for example `"text/html" = "w3m -dump -T text/html"`. An empty
  command takes the first copiousoutput entry from your mailcap.

## Pictures in the window {#images}

In the window, image parts of a message (PNG, JPEG, GIF and WebP) are
drawn in the message under their `[-- Type: image/... --]` line; a GIF
shows its first frame. {set:inline_images} (on by default) turns this
off, and so does the Images box in Preferences. The terminal shows the
marker line only.

## Opening a part in another program {#viewers}

{key:attachments} lists a message's parts. On a part:

| Key | What it does |
|---|---|
| {kbd:Enter} | View it: text in the pager, other types through mailcap |
| {kbd:m} | View it through its mailcap entry whatever its type |
| {kbd:R} | View it through the built-in HTML renderer, past any filter |
| {kbd:T} | Show its decoded bytes as text, source and all |
| {kbd:s} | Save it to a file |

In the window a mailcap viewer gets a copy in a private directory of
its own. A viewer that needs a terminal runs in the terminal emulator
{set:terminal} names; any other runs as a window of its own, and the
mail window carries on. The copy goes when the viewer exits.

## Links {#links}

In the window, click a link in a message to open it with
{set:url_command} (your desktop's opener by default). In the terminal
a link is a hyperlink that many terminals open on a click
({set:hyperlinks} turns that off).

{key:pager/urls} lists a message's links, headers first, each once:
{kbd:Enter} opens the one under the cursor, {kbd:y} copies it, and
{kbd:q} goes back. In the index the same list is `urls` ({key:urls}),
which has no key unless you bind one.

{try:urls}

See also: [attachments](howto-attachments),
[the attachment menu's keys](keys-attach), [the links list](keys-urls),
[reading mail](start-reading), [the look](howto-look).
