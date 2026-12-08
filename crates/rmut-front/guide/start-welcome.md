# Welcome to rmut

rmut is a mail program. This window shows the mail in one mailbox as a
list, one message to a row, and the message you pick beside it. From
here you read, answer, write, file and find your mail.

If you are new to it, this page is the place to start. It takes five
minutes.

## Three ways to do anything

Everything rmut does can be done in any of three ways. Use whichever
suits you; they all do the same thing.

1. **The menus and the mouse.** The menu bar along the top offers the
   common actions by name. A right click on a message offers what you
   can do with it, and a double click opens it.
2. **The command palette.** {key:window/palette} opens a box where you
   type a few letters of what you want ("reply", "delete", "sort") and
   press {kbd:Enter}. It lists every action rmut has, so it is the way
   to find one whose place you do not know. {try:window/palette}
3. **Keys.** Every action has a key, shown beside it in the menus and
   the palette. You do not need to learn them first: you will pick up
   the ones you use most as you go.

## Your first five minutes

- **Read.** Click a message to pick it, double click (or
  {key:view}) to open it. {key:down} and {key:up} go to the next and
  the previous one.
- **Answer.** {key:reply} replies to the sender, {key:group-reply} to
  everyone on the message.
- **Write.** {key:compose} starts a new message. rmut asks who it goes
  to and what it is about, then opens the text for you to write.
- **Find.** Type in the filter box over the list to keep only the
  messages with those words; {key:search} searches.
- **Tidy up.** {key:delete} marks a message for deletion, and
  {key:save} moves it to another mailbox. Changed your mind?
  {key:undo} takes it back.
- **Leave.** {key:quit} quits, and asks first.

Some words here have a meaning of their own, such as *tag*, *limit* or
*thread*. [Words rmut uses](start-words) explains them.

## Where to go next

- [The parts of the window](start-window): what you see on screen.
- [Setting up your mail](start-account): connect rmut to your mail
  account.
- [Reading mail](start-reading), [writing mail](start-writing) and
  [finding mail](start-finding): the everyday work, step by step.
- [Words rmut uses](start-words): what the words in this help mean.

The **How to** pages each take one task, such as
[filing mail](howto-filing), [threads](howto-threads) or
[undoing a change](howto-undo). The **Keys and mouse** pages list the
keys of every screen, and the **Reference** pages are the full manuals.
{key:window/guide} opens this help at any time, and {kbd:/} here searches it;
[About this help](about-help) says more.

## What rmut can do

- Read mail from a mail server (IMAP) or from mail kept on this
  computer, and send it through your provider's server.
- Put a conversation together as one thread, and act on the whole of
  it at once.
- Keep drafts to finish later, and, if you turn it on
  ({set:undo_send}), hold a sent message for a few seconds so you can
  take it back.
- Find mail by sender, subject, date, size, words in it and more.
- Remember the people you write to, so a few letters at the To line
  find them.
- Sign and encrypt mail with PGP, and check mail signed with it.

## If you know mutt

rmut works as mutt does: the index, the pager, mutt's keys, patterns
and much of the muttrc. It comes as two programs over one library,
`rmut` in a terminal and `rmut-egui`, this window; both read the same
configuration and take the same keys. The window has two looks, chosen
in Preferences or with {set:look}: **modern**, the default, with its
own fonts, icons and floating prompts, and **classic**, the terminal
drawn in a window. [Coming from mutt](start-account#coming-from-mutt)
translates your muttrc.
