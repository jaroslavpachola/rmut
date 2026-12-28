# Rules that file your mail

A rule is a pattern and what to do with the mail it matches: move it
to a mailbox, delete it, flag it, mark it read, tag it, or label it.
You write
the rules once, and run them whenever the mailbox has filled up.
Nothing changes until you have looked at what they would do and said
yes. It is rmut's own; mutt has nothing like it.

You would use rules for the mail that always goes the same way: a
newsletter into its folder, build notices marked read, anything from
your manager flagged. The quickest way to one is from a message you
have.

## Making a rule from a message {#making}

Put the cursor on a message of the kind you want filed and run
`create-rule` ({key:create-rule}). In the window, right-click the
message and pick Create rule from message..., or find it in the
Message menu.

{try:create-rule}

The window shows a dialog, filled in from the message:

1. **Match by** its mailing list, its sender, its recipient or its
   subject. A message that came through a list starts on the list,
   any other on its sender. Your choice writes the pattern.
2. **Pattern** is that choice as a pattern. You can change it; the
   line under it says how many messages here it matches, or what is
   wrong with it.
3. **Action**: move, delete, flag, mark read, tag or label. For a move,
   type a part of the mailbox's name and click the one you mean in
   the list, or go to it with {kbd:Down} and take it with
   {kbd:Enter}. For a label, type its word.
4. **Name** is made up for you; type another if you like.

{kbd:Enter} in a field (or Save) saves the rule, {kbd:Esc} leaves
without it, {kbd:Tab} goes to the next control. Saving moves no mail:
the rule goes after your other rules, and run-rules applies it. To
change it later, see [the list of your rules](#list).

A rule may be for another mailbox than the open one. When it cannot
run here, the dialog says so and saves it all the same.

The terminal asks for the same things one at a time: a key for what
to match by, the pattern, a key for the action, the mailbox
({kbd:Tab} completes it) or the label, and the name. {kbd:Esc} or
{kbd:Ctrl+G} at any of them saves nothing. A pattern of your own
starts from the limit, when there is one.

## Making a rule from the quick filter {#from-filter}

In the window's modern look, type in the quick filter
({key:window/quick-filter}) until the list shows the mail you mean,
then click Save as rule... on the bar. The same dialog opens with
what the bar holds as its pattern. The command palette has it as
save-filter-as-rule: {try:window/save-filter-as-rule}

A limit you had set with {key:limit} before is not part of the rule,
only what the bar holds is.

## Your rules in one place {#list}

`rules` ({key:rules}) lists the rules you have saved, in the order they
run. In the window, Mailbox > Rules... does the same. It has no key
until you bind one.

{try:rules}

Each row has a tick when the rule is on, its name, what it does, its
pattern, and how many messages here it matches (inside the limit, when
there is one). A rule whose pattern is wrong says so in place of the
count, and one that cannot run in the open mailbox says why.

| Key | What it does |
|---|---|
| {kbd:t} | Turn the rule off, or on again. A rule that is off is kept and not run |
| {kbd:K}, {kbd:J} | Move the rule up or down |
| {kbd:e} or {kbd:Enter} | Change it, in the same dialog (or prompts) it was made with |
| {kbd:n} | Make a new one, from the selected message when there is one |
| {kbd:d} | Delete it, after a question |
| {kbd:r} | Leave the list and run the rules |
| {kbd:q} | Back to the index |
| {kbd:j}, {kbd:k}, {kbd:Space}, {kbd:-}, {kbd:Home}, {kbd:End} | Move and page |

The order matters: the first rule that moves or deletes a message is
the last one it meets, so the rules that only mark go above it.

Every change is written to the rules file at once; there is nothing to
save. In the window a click selects a rule and a double click changes
it, and in the modern look the keys along the top can be clicked. In
the terminal, changing a rule asks for the same things as making one,
filled in: {kbd:Enter} at each keeps what it was.

The counts are made when the list opens. A pattern that looks in the
message's text or headers has to read every message for it, so on a big
mailbox such a rule makes the list slow to come up.

If the rules file was written by hand and rmut cannot understand all of
it, the list says what is wrong at the top and changes nothing, so that
nothing you wrote is lost. Put it right in an editor and go on.

## Writing the rules by hand {#writing}

You need not: the list and the dialog do all of it. This is for when
you would rather use an editor.

The rules live in a file of their own, `rules.toml`, beside your
configuration (`~/.config/rmut/rules.toml`). Each rule is a table:

```
[[rules]]
name = "News"
pattern = "~f news@example\\.com"
action = "move"
to = "=News"

[[rules]]
name = "Build notices"
pattern = '~s "^\[ci\]"'
action = "read"

[[rules]]
name = "From Jane"
pattern = "~f jane@example\\.com"
action = "flag"
```

They run in the order of the file, which is the order of
[the list](#list). rmut writes this file whole when you make or change
a rule in it, so comments are not kept; the first time, your own text is put beside it as
`rules.toml.bak`.

| Key | What it is |
|---|---|
| `name` | What the review calls the rule |
| `pattern` | A pattern, as you type it at {key:limit} |
| `action` | `move`, `delete`, `flag`, `read`, `tag` or `label` |
| `to` | For a move: the mailbox (`=name`, a path, or `imap:account/folder`) |
| `label` | For a label: one word |
| `on` | `false` keeps a rule without running it ({kbd:t} in the list) |

The pattern is the same language the index's limit speaks, so the way
to try a rule out is {key:limit} with its pattern: what you see is
what the rule would take. The strings in a pattern are regular
expressions, which is why the dot in an address is written `\\.`
there. A string that is not a regular expression is refused in a
rule, rather than looked for as plain text.

## Running them {#running}

1. Narrow the index first if you like: only the messages inside the
   limit are looked at.
2. Run `run-rules` ({key:run-rules}). In the window, Mailbox > Run
   rules... does the same. It has no key until you bind one.
3. The review comes up. When no rule finds anything to do, the
   message line says so instead.

{try:run-rules}

## The review {#review}

The review has a row for each rule that found something to do, with
what it would do and to how many messages. Every row starts ticked.

| Key | What it does |
|---|---|
| {kbd:t} | Untick (or tick) the row under the cursor and move on |
| {kbd:v} | Show or hide a rule's messages, each with a tick of its own |
| {kbd:a} | Flip every tick |
| {kbd:Enter} | Apply what is ticked |
| {kbd:q} | Discard everything; nothing changes |
| {kbd:j}, {kbd:k}, {kbd:Space}, {kbd:-} | Move and page |

In the window a click ticks or unticks a row, and a double click on a
rule shows its messages.

A rule that cannot run, because its pattern is wrong or its mailbox
is one this mailbox cannot move to, is listed at the top with the
reason. The other rules still run.

## What happens to the mail {#applying}

- **Marks add up.** A message two rules match is marked by both.
- **A tag is for you to finish.** A `tag` rule tags its messages, as
  {key:tag} does, and leaves the rest to you: {key:tag-prefix}
  then a key acts on them all. Tags last as long as the mailbox is
  open.
- **A move or a deletion is the last rule a message meets.** Put the
  rules that mark before the rules that file: {kbd:K} and {kbd:J} in
  [the list](#list) move them.
- **Nothing leaves at once.** A deleted message gets the deleted
  mark, and a moved one gets it too, with its mailbox remembered. It
  goes when you sync with {key:sync}: a moved message to its
  mailbox, not to the trash.
- **Undo takes it all back.** What you applied is one step for
  {key:undo}, until the sync. {key:undelete} takes a single message
  out of its move.
- **A rule proposes only what would change something**, so running
  the rules twice does nothing the second time.

A local mailbox moves to a local mailbox, and an IMAP mailbox to a
folder of its own account, where the server does the moving. A label
is written in local maildirs only.

## What the rules did {#log}

Every message a rule changed is written to `rules.log` in rmut's data
directory (`~/.local/share/rmut/rules.log`): when, the rule, what it
did, the sender, the subject and the Message-ID. Look there when you
wonder where a message went.

See also: [the review's keys](keys-rules),
[the list's keys](keys-rule-list),
[the RULES reference](ref-rules), [patterns](ref-patterns),
[undo](howto-undo), [deleting](howto-deleting).
