# Setting up your mail

rmut has no setup screens yet: you tell it about your mail in a small
text file, `~/.config/rmut/config.toml`, which you create and edit
with any text editor. The terminal program and this window share it.
Everything in it is optional, and a missing file means the defaults.
A file with a mistake in it is ignored, with a warning.

Most people need three things in it: who they are, their mail
account, and how rmut gets the password. Each is below, as text you
can copy and change. (The environment variable `RMUT_CONFIG` names
another file, if you want one.)

## Who you are

Your name and address go on the From line of the mail you write:

```
[identity]
name = "Jane Doe"
email = "jane@example.com"
```

See {set:name} for the details, and [several identities](howto-identities)
if you write from more than one address.

## Your mail account {#an-imap-and-smtp-account}

Most mail lives on a server, your provider's or your work's. rmut
reads it there over IMAP and sends through the provider's SMTP server
(see [words rmut uses](start-words#imap)). Your provider's help pages
name the two servers; with them, add an account in `[[accounts]]`.
Its name is yours to choose, and how you open it: `imap:work` is the
account's inbox, `imap:work/Archive` another folder.

```
[[accounts]]
name = "work"
user = "jane@example.com"
password_command = "pass show mail/work"
imap_host = "imap.example.com"
smtp_host = "smtp.example.com"

[mail]
mailboxes = ["imap:work/INBOX"]
```

{set:imap_port} is 993 with TLS unless you set it, and {set:smtp_port}
587 with STARTTLS. While a mailbox of the account is open, mail you
send goes through its SMTP server, and the sent copy goes to the
account's {set:sent_folder} (`Sent` unless you set it). An account can
carry its own From with {set:identity}. More in
[IMAP accounts](howto-imap).

## Passwords

Many providers (Gmail and Outlook among them) do not take your usual
password from a mail program: in the account's security settings you
make an *app password* for rmut, or the provider wants OAuth2 (the
second way below). There are three ways to give an account its
password:
- {set:password_command}: a command whose first line of output is the
  password, run once a session, so the password stays out of the file:
  `pass show mail/work` or `gpg -q -d ~/.config/rmut/imap.gpg`.
- {set:auth} set to `"xoauth2"` or `"oauthbearer"`, with
  {set:token_command} printing a fresh access token, for a provider
  that wants OAuth2.
- {set:password} in the file itself, the weakest choice: whoever
  reads the file reads your mail. Keep it at mode 600; rmut warns at
  startup when others can read it.

> A mailbox that seems stuck while opening is often waiting for a
> passphrase dialog that opened behind the window.

## Mail on this computer {#a-local-maildir}

If instead your mail is delivered to this machine, to a maildir, by
the system or by a program that fetches it for you, name it in
{set:mailboxes}.
The first mailbox in the list is the one that opens:

```
[mail]
mailboxes = ["~/Maildir", "~/Maildir/.lists"]
sent = "~/Maildir/.Sent"
postponed = "~/Maildir/.Drafts"
```

{set:sent} receives a copy of what you send, and {set:postponed}
keeps the drafts you put aside. Mail goes out through
{set:sendmail} (`/usr/sbin/sendmail` unless you set it). An mbox
file, such as your spool in `/var/mail`, opens the same way.

## Opening a mailbox on start

With no mailbox named, rmut opens the first of {set:mailboxes}. To
open another, name it when you start: `rmut-egui ~/Mail/lists` or
`rmut-egui imap:work/Archive`. `-y` starts in the folder browser and
`-p` with your postponed drafts; see [options](ref-window-options).

## Coming from mutt

If you have a muttrc, let rmut translate it. In a terminal:

```
rmut --import-muttrc        # prints the result, to look at first
rmut --import-muttrc -w     # writes ~/.config/rmut/config.toml
```

`-w` refuses to overwrite a configuration that is already there. Your
aliases go to a mutt-style alias file, and anything with no rmut
equivalent is kept as a comment for you to review. See
[the muttrc import](ref-muttrc-import).

## The window's own settings

The `[gui]` section of the same file belongs to the window: the look,
the layout, the font and the editor among them. What you change in
Mailbox > Preferences is kept in `~/.config/rmut/gui.toml` beside it
and wins over `[gui]`; your hand-written file is never touched.

See also: [credentials](ref-credentials), [the configuration](ref-configuration),
[the window's configuration](ref-window-configuration).
