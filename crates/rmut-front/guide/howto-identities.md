# Identities and hooks

Who your mail is from, and settings that change with the mailbox or
the message, are written in the configuration file
(`~/.config/rmut/config.toml`). This page shows each piece with a
small example.

## Your From {#from}

`[identity]` holds the name and address every draft starts from:

```
[identity]
name = "Jane Doe"
email = "jane@example.com"
```

An IMAP account can have its own, used when you write from its
mailboxes: `identity = { name = "Jane Work", email = "jane@work.example.com" }`
in its `[[accounts]]` entry (see {set:identity}). On the compose menu
{kbd:F} changes the From of one draft by hand.

## Identities by mailbox or recipient {#identities}

`[[identities]]` rules are applied in order over `[identity]` and the
account's identity. `folder` is a glob on the open mailbox,
`recipient` a glob on any recipient of the draft; with both set, both
must match. A name or email a rule leaves out keeps the value below.

```
[[identities]]
folder = "*work*"
recipient = "*@work.example.com"
name = "Jane Work"
email = "jane@work.example.com"
```

## Replying from the address it came to {#reverse-name}

With {set:reverse_name} on, a reply's From becomes whichever of your
addresses the original was sent to. {set:reverse_realname} (on by
default) brings the name it was addressed under too; off, your
configured name stays.

## Your other addresses {#alternates}

{set:alternates} lists your other addresses as regexes. rmut then
counts them as yours everywhere it asks: the `~p` and `~P` patterns,
the index's mark for mail to you, {set:reverse_name}, and leaving
yourself out of a group reply ({set:metoo} keeps you in).

```
[mail]
alternates = ['jane@old\.example\.com']
```

## Headers on every draft {#my-hdr}

{set:my_hdr} adds header lines to every draft. One that names a header
rmut already wrote replaces it; To, Cc and Bcc gain the address
instead.

```
[mail]
my_hdr = ["Organization: Example Ltd"]
```

## Hooks {#hooks}

mutt's hooks each have a table. Folder, message and reply hooks carry
one line of what the {key:enter-command} prompt takes, in `command`.

| Hook | When it applies |
|---|---|
| `[[folder_hooks]]` | When a mailbox matching `folder` opens. It is not undone on the way out: a catch-all `folder = "*"` entry puts a setting back. |
| `[[message_hooks]]` | Only while a message matching `pattern` is selected; then everything goes back. |
| `[[reply_hooks]]` | While a reply to a message matching `pattern` is built: `set from`, `edit_headers` and `my_hdr`. |
| `[[fcc_hooks]]` | Where the sent copy of a draft matching `pattern` goes, in `mailbox`. |
| `[[crypt_hooks]]` | Which key gpg encrypts to for a recipient matching `address`. |

```
[[folder_hooks]]
folder = "*lists*"
command = "set sort=threads"

[[message_hooks]]
pattern = "~f sam@example.com"
command = "set pager_context=5"

[[reply_hooks]]
pattern = "~t jane@work.example.com"
command = "set from=jane@work.example.com"

[[fcc_hooks]]
pattern = '~t @work\.example\.com'
mailbox = "~/Maildir/.WorkSent"

[[crypt_hooks]]
address = "sam@example.com"
key = "0x0123456789ABCDEF"
```

The compose menu's Fcc line shows the fcc-hook's answer, and a Fcc you
choose there by hand still wins. Patterns are the ones
[searching](start-finding) uses.

See also: [the hooks in the reference](ref-configuration#folder-hooks-message-hooks-reply-hooks),
[conditional identities](ref-configuration#identities),
[PGP](howto-pgp).
