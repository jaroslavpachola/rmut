# Addresses: the book, aliases and history

rmut remembers people in two ways. **Aliases** are short names you
choose, kept in a file in mutt's format. The **address history** is
learned: every address you send mail to is kept, so the next time a
few letters find it. The address book shows both.

## Finding a person at a prompt {#completing}

At a To, Cc, Bcc or bounce prompt, type the start of any word of a
name, a nick or an address and press {kbd:Tab}. Case and accents do
not matter: "renee" finds "Renée Martin <rm@example.com>".

1. The aliases come first, then the history (the most used and the
   most recent first), then the answers of {set:query_command} if you
   have set one.
2. {kbd:Tab} again goes on to the next match, {kbd:Shift+Tab} back to
   the previous one; {kbd:Down} and {kbd:Up} step through them too.
3. When nothing matches and nothing has been learned yet, rmut says
   so and names `learn-addresses` (see below).

In the window's modern look the prompt suggests as you type, from the
second letter: the aliases and the people you have written to, the one
{kbd:Tab} would take first in the accent color. {kbd:Down} takes the
first of them and {kbd:Up} the last, as {kbd:Tab} and {kbd:Shift+Tab}
do. `query_command` is only asked when you press one of them.

## Aliases {#aliases}

The alias file is `~/.config/rmut/aliases` (`$RMUT_ALIASES`, or
`alias_file` in `[mail]`, names another). It is mutt's format, one
alias a line, so an existing mutt alias file works as it stands:

```
alias jane Jane Doe <jane@example.com>
alias sam sam@example.com
```

Three ways to make one without editing the file:

- {key:create-alias} on a message asks "Alias as:" with the address's
  local part filled in, then "Address:" with the address: the To (else
  the Cc) of a message you sent, else its Reply-To, else its From,
  never a mailing list. A nick the file already holds is refused.
- At an address prompt, {kbd:Alt+A} makes an alias of the address
  before the cursor (the one {kbd:Tab} filled in, or one typed whole).
  In the modern look it takes the first suggestion for a word half
  typed. {kbd:Enter} or {kbd:Esc} gives the prompt back as it was.
- `:alias jane Jane Doe <jane@example.com>` at the {key:enter-command}
  prompt; `:unalias jane` takes one out of the file.

{set:sort_alias} decides the order completion offers aliases in.

## The address history {#history}

{set:address_history} is on by default. Every message you send adds
its To, Cc and Bcc when it goes out; a bounce adds the address it went
to. Mail you receive adds nothing, and neither do your own addresses.
The 2,000 most used are kept, in `~/.local/share/rmut/addresses`.

To fill it from the mail you sent before rmut:

- The first start that finds no history and knows a Sent folder does
  it once by itself.
- `learn-addresses` ({key:learn-addresses}, Mailbox > Learn addresses
  from sent mail in the window, or the command palette) reads
  {set:sent} (else the first IMAP account's Sent folder) in the
  background and says when it is done.
- `rmut --learn-addresses` does the same from the shell. Run twice, it
  counts nothing twice.

{try:learn-addresses}

With {set:alias_nudge} on, the third message you send to an address no
alias holds says so, and how to make one.

## The address book {#book}

{key:query} opens the address book. It asks what to look for; an empty
answer lists every alias and every address you have written to. Each
row says whether it is an alias, and how many messages went to it.

{try:query}

| Key | What it does |
|---|---|
| {kbd:Enter} {kbd:m} | Start a message to this person |
| {kbd:a} | Make an alias of the entry |
| {kbd:d} | Forget a history entry, or remove an alias from the file |
| {kbd:q} | Leave the book |

{kbd:d} asks first, and {kbd:Enter} there answers no. It is the way to
forget a typo you once sent mail to. You can also delete its line from
the history file.

See also: [the address book's keys](keys-book),
[completing at a prompt](keys-line#completing),
[writing mail](start-writing), the reference for
{set:address_history}.
