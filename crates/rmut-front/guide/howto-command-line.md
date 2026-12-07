# The command line and mailto:

Most of the time you start rmut with no arguments and it opens your
mailbox. A few options start it somewhere else, and the terminal rmut
can also send, export and learn without opening a screen at all.

## Starting the window {#window}

`rmut-egui` takes these (`rmut` takes the same ones):

| Option | What it does |
|---|---|
| `MAILBOX` or `-f MAILBOX` | Open this maildir, mbox file, or `imap:ACCOUNT/FOLDER` |
| `-R`, `--read-only` | Open the mailbox read-only: nothing is written, not even read marks |
| `-y` | Start in the folder browser |
| `-p` | Start by recalling a postponed message |
| `-e CMD` | Run a configuration command, as at the {key:enter-command} prompt; may be given more than once |
| `-z` | Exit with status 1, without starting, when the mailbox holds no messages |
| `-Z` | Exit with status 1, without starting, when it holds no new mail |
| `-V`, `--version` | Print the version |
| `-h`, `--help` | Print the usage |

For example, `rmut-egui -R imap:work/Archive` opens an IMAP folder
without changing anything, and `rmut -e 'set sort=threads'` starts with
threads sorted. `-z` and `-Z` suit a shell prompt or a cron job.

## mailto: links {#mailto}

Give a `mailto:` URL and rmut opens a draft filled in from it (to, cc,
bcc, subject, body), with the mailbox open behind it so you can
postpone the draft as usual:

```
rmut-egui 'mailto:jane@example.com?subject=Lunch'
```

This is how your desktop hands the window a mail link. The window's
menu entry offers itself for `mailto:` links; to make it the default,
run `just install-desktop`, then
`xdg-mime default rmut-egui.desktop x-scheme-handler/mailto`. Each
link starts a window of its own.

## Sending from a script {#send}

The terminal `rmut` sends without a screen. `-s` gives the subject,
the body comes from standard input, and the addresses follow `--`:

```
echo "The build is done." | rmut -s "Build" -- jane@example.com
```

`-c` and `-b` add Cc and Bcc, `-a FILE` attaches a file (repeat it for
more), and `-i FILE` reads the body from a file instead. The identity
and the way mail goes out come from your configuration. The exit
status says whether the message went out. This needs a terminal: the
window refuses these options.

## Exporting mail {#export}

`rmut --export PATTERN` writes the messages a pattern matches, for
another program to use. The pattern is a limit pattern ([patterns](ref-patterns));
`all` takes every message. Nothing is marked read.

```
rmut --export '~f jane@example.com ~d <1m' --format md -o jane.md
```

- `--format jsonl` (the default) writes one JSON object per message;
  `--format md` writes Markdown, a heading per message.
- `-o FILE` writes to a file, readable by you alone, instead of the
  screen.
- `--no-body` leaves the bodies and attachments out.
- A mailbox name at the end picks the mailbox; the count goes to
  standard error.

## Learning addresses {#learn}

`rmut --learn-addresses` fills the address history, which Tab uses to
find people at an address prompt, from the mail you have sent. Only
headers are read; run it again and nothing is counted twice. See
[addresses](howto-addresses).

## Exit status {#status}

The window exits 0 when it closes normally, and 1 when the mailbox
could not be opened or `-z` or `-Z` applied.

See also: [the options reference](ref-options),
[the window's options](ref-window-options),
[importing a muttrc](ref-muttrc-import).
