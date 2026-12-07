# Mailing lists

A mailing list is an address that sends what it gets to everyone on
it. rmut handles list mail better once you tell it which addresses are
lists: replies go to the list, the index marks list mail, and patterns
can pick it out.

## Telling rmut about your lists {#lists}

Two settings in `[mail]` hold case-insensitive regexes over addresses
(mutt's `lists` and `subscribe`):

```
[mail]
lists      = ['announce@lists\.example\.com']
subscribed = ['dev@lists\.example\.com']
```

- {set:lists} names the lists you know of, read or not.
- {set:subscribed} names the ones you are on. A subscribed list counts
  as a known list too.

`rmut --import-muttrc` brings mutt's `lists`, `subscribe`, `unlists`
and `unsubscribe` over.

## Replying to the list {#list-reply}

{key:list-reply} replies to the list alone: the List-Post address when
the list published one, otherwise the known list address in the To or
Cc. On a message from no known list it refuses rather than mail the
author, and with no lists configured it says so.

{key:reply} still answers the author, and {key:group-reply} answers
everyone. Mail you send to a known list carries a Mail-Followup-To, so
replies land on the list. On a list you are subscribed to your own
address is left out of it, since the list's copy reaches you anyway.
A sender's own Mail-Followup-To is honored by a group reply.

## Subscribe, unsubscribe, help {#list-action}

Most lists put RFC 2369 `List-*` headers on their mail. {key:list-action}
offers them as a one-key menu:

| Key | Action | Header |
|---|---|---|
| {kbd:h} | help | List-Help |
| {kbd:p} | post | List-Post |
| {kbd:s} | subscribe | List-Subscribe |
| {kbd:u} | unsubscribe | List-Unsubscribe |
| {kbd:a} | archives | List-Archive |
| {kbd:o} | owner | List-Owner |

An action the message does not carry is shown between dashes. A
`mailto:` action opens a new message to that address, ready to send
from the compose menu. Anything else (a web link) is refused, as in
mutt; open such a link from the message's [links](howto-html#links)
instead.

## Seeing list mail in the index {#index}

- The index's mark column (mutt's `%Z`) shows `L` for mail to a
  subscribed list. In the window's modern look, it is a group icon.
- `%L` in {set:format} (the default index line uses it) shows
  "To <list>" in place of the sender for mail with a List-Id.

## Finding list mail {#patterns}

| Pattern | Matches |
|---|---|
| `~l` | Mail to a known list |
| `~u` | Mail to a subscribed list |

{key:limit} with `~l` shows only list mail; `!~l` hides it. They
combine with other patterns: `~u ~N` is new mail to the lists you are on.

See also: [searching and limiting](start-finding),
[patterns](ref-patterns), [replying](start-writing),
[threads](howto-threads).
