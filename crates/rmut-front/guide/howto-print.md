# Print

rmut prints as mutt does: it hands the message, as text, to a print
command, and that command does the printing. By default the command
is `lpr`, which sends it to your default printer.

## Printing a message {#message}

1. Select the message in the index, or open it.
2. Press {key:print} (in a message, {key:pager/print}).
3. rmut asks "Print message?". Answer {kbd:y} to print. In the modern
   look the question is a dialog; the classic look asks on the message
   line.

A note says "printed via lpr" (or your command) when it went.

## Printing several {#tagged}

Tag the messages ({key:tag}), then press {key:tag-prefix} and
{key:print}. rmut asks "Print 3 tagged messages?" and, when you say
yes, sends them all to one run of the command, one after the other.
Set {set:print_split} to `true` to run the command once for each
message instead (off by default).

## Printing a part {#part}

To print one part of a message (an attachment that is text, say),
open the attachment list ({key:attachments}), move to the part, and
press {kbd:p}. rmut asks "Print this part?" (always, whatever the
setting below says) and sends the part, decoded, to the same command.

## What is printed {#what}

With {set:print_decode} on (the default, as in mutt), the message is
printed as you read it: the brief headers and the decoded body.
Turned off, the raw message goes, every header and the MIME encoding
included. A display filter you set for reading is not applied when
printing.

## Choosing the command {#command}

{set:print} under `[mail]` names the command. The text reaches it on
its standard input, and it runs through the shell, so a pipeline
works.

```
[mail]
print = "lpr -P office"
print_split = true
```

## The question before printing {#confirm}

{set:print_confirm} decides whether {key:print} asks first:

| Value | What happens |
|---|---|
| `ask-no` (the default) | Asks, and {kbd:Enter} means no |
| `ask-yes` | Asks, and {kbd:Enter} means yes |
| `yes` | Prints without asking |
| `no` | Refuses to print at all |

> At the command prompt the names are mutt's: `:set print=ask-yes` is
> the question, and `:set print_command="lpr -P office"` the command.
> In the configuration file they are `print_confirm` and `print`.

See also: [tags](howto-tags), [attachments](howto-attachments),
[the configuration reference](ref-configuration#mail).
