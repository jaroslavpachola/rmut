# Sign and encrypt with PGP

rmut signs, encrypts, decrypts and verifies mail through gpg. A
signature shows the mail came from the key's owner, unchanged;
encryption lets only the recipients read it. Your keys and their
passphrases stay with gpg and gpg-agent: rmut never sees a passphrase.

## What you need {#setup}

- gpg, with your own key pair and the public keys of the people you
  write to. `[pgp]` {set:command} names another gpg executable.
- {set:sign_key} picks the key you sign with; unset, gpg's default
  key signs.

## Reading signed and encrypted mail {#reading}

Nothing to do: a PGP message is decrypted and verified as you open it.
A line in the message says what happened, for example
`[-- PGP: decrypted; good signature from Jane Doe <jane@example.com> --]`.

- A reply quotes the decrypted text, and the attachment menu works on
  the parts inside the encryption.
- An encrypted message attached to another, as a forward as
  attachment carries one, is decrypted where it stands: the line says
  `attached message: decrypted`.
- Forwarding an encrypted message as an attachment sends it
  decrypted, so the people you forward it to can read it: encrypt the
  forward to keep it private. {set:forward_decrypt} set to `no` sends
  it as it is, readable only by those it was first encrypted to.
- A subject the sender encrypted shows in place of the "..." outside
  once the message is opened. {set:save_protected_subject} keeps it
  in the header cache so the index shows it after a restart; it then
  sits on disk in clear, so it is off by default.
- A message that cannot be decrypted names the keys it was encrypted
  to.
- `~b` and `~B` search the decrypted body of messages opened this
  session. `decrypt-save` and `decrypt-copy` ({key:decrypt-save},
  {key:decrypt-copy}) file a message with its encryption opened.

## Signing or encrypting a message {#sending}

1. Write the message as usual. It lands on the compose menu, whose
   Security line says what will happen.
2. Press {kbd:p} there. It asks: {kbd:e} encrypt, {kbd:s} sign,
   {kbd:b} both, {kbd:c} clear (neither).
3. Send with {kbd:y}.

An encrypted message goes to your own key too, so your sent copy
stays readable. When gpg has no key for a recipient, sending stops and
says which address.

## By default {#defaults}

| Setting | What it does |
|---|---|
| {set:sign_by_default}, {set:encrypt_by_default} | New drafts start signed, or encrypted |
| {set:reply_sign} | A reply to signed mail is signed |
| {set:reply_encrypt} | A reply to encrypted mail is encrypted |
| {set:reply_sign_encrypted} | A reply to encrypted mail is signed too |
| {set:opportunistic_encrypt} | Encrypt whenever gpg has a key for every recipient |
| {set:protect_subject} | The subject travels inside the encryption (on by default) |
| {set:postpone_encrypt} | A postponed encrypted draft is stored encrypted |

With {set:opportunistic_encrypt} on, the compose menu shows "(auto)",
and the {kbd:p} menu gains {kbd:o} to hand the choice back to it.
{set:protect_subject} replaces the subject outside with
{set:subject_placeholder} ("..." when unset).

## A different key for one person {#crypt-hooks}

A crypt hook tells gpg which key to encrypt to for a recipient:

```
[[crypt_hooks]]
address = 'sam@example\.com'
key = "0x0123456789ABCDEF"
```

## Sharing keys {#keys}

- {key:extract-keys} imports the public keys a message carries (key
  attachments, armored blocks in its text) into gpg.
- {key:mail-key} asks for a key id or an address and starts a message
  with that public key attached.

See also: [the compose menu's keys](keys-compose),
[identities and hooks](howto-identities), [the PGP settings](ref-configuration#pgp).
