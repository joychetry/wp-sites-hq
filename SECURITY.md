# Security

WP Sites HQ holds the keys to every WordPress site you connect, so security
reports come first.

## Reporting a problem

Please don't open a public issue. Use GitHub's private reporting instead:
**Security > Report a vulnerability** on
[the repository](https://github.com/joychetry/wp-sites-hq/security/advisories/new).
Say what you found, how to reproduce it, and what an attacker could do with it.

You'll get an answer within 7 days. Once a fix is released, the advisory is
published with credit to you, unless you'd rather stay anonymous.

Problems in the Classic Monks plugin (the connector on each site) go to the
same place; we pass them on.

## Supported versions

Only the newest release gets security fixes. The app updates itself (Settings >
Updates for WP Sites HQ), so staying current is one click.

## How WP Sites HQ protects your sites

- **Alerts elsewhere.** Alerts go only to your own mail server, to an address that
  begins with hooks.slack.com/services or discord.com/api/webhooks, or through your own
  bot at api.telegram.org. Redirects aren't followed. A mail password is sent only over an encrypted connection with a valid
  certificate (a mail tool on this computer may be plain), and only to the server and
  user name it was typed for. AI apps and scripts can't read or use any of it. Names
  from your sites can't add mail headers, mention anyone or become links to follow. A Telegram
  chat is found only by a code used once: other people who write to the bot are never offered.
- **Secrets.** Every site sign-in, mail password, webhook address and Telegram bot token is
  encrypted (XChaCha20-Poly1305) in the local database. The key lives in the system keychain. A record that won't decrypt
  asks you to sign in to that site again.
- **Backups.** Everything in a backup is encrypted and authenticated (XChaCha20-Poly1305)
  with a key of its own, which is kept in the local database encrypted like a site's
  sign-in. Every piece is tied to what it is and to its content, so one that was changed,
  swapped or cut short is found when it is read. Only the window can start, list, check,
  schedule, keep, move or delete backups or show the recovery key. An AI app's plan can't start,
  skip or change the backup before an update. The key is in no log and no export. File
  names from a site are never used as paths on your computer. A plugin's names for
  links or folders elsewhere aren't followed. A backup folder of another computer is
  untrusted: names and sizes are bounded, links aren't followed, and nothing in it is changed until you use
  it on this computer.
- **Restores.** Only the window can start, continue, undo or keep one, and it asks for the
  site's name first. The plugin puts one PHP file with a random name on the site, which
  works without WordPress. It answers only to a 256-bit secret made for that one restore.
  The site has only the secret's hash; the app keeps the secret encrypted like a sign-in
  and sends it to the site's own address over https and nowhere else. To anything else the
  file is a page that doesn't exist, and after 20 wrong tries it closes. It writes only
  into a folder and tables of its own until the switch, never follows links, and runs no
  code or SQL from outside other than the rows of the backup. It and all it made are gone
  when the restore is kept, undone or discarded. By itself that happens after 24 hours, but
  only if nothing was switched, or if the app found the site well afterwards. Otherwise the
  file, which still answers only to the secret, and the old copy stay until a person decides.
  The address and the secret are in no log, no export and nothing an AI app can ask for.
- **Sign-ins after a restore.** Everybody is signed out. Login passwords and roles are those of
  the backup, and the window names the administrators who come back or go before it starts.
  Revoked Application Passwords stay revoked. Connections of apps keep the rights they have
  today, not those of the day of the backup.
- **The window is the only operator.** The app window holds the operator role.
  The `wpshq` command and `wpshq mcp` (AI apps) talk to the core over a local
  socket (a 0700 folder on macOS and Linux, an owner-only named pipe on Windows)
  and are always agents: they can read, change one site only where you turned on
  agent access and the site approves the change, and propose plans for many
  sites that run only after you confirm them in the window. An agent's plan
  expires after 7 days. Tools that other plugins add run with the agents' own
  sign-in, never the app's, also when they only read.
- **TLS.** Certificates are checked against your operating system's trust store.
- **On each site.** Classic Monks uses OAuth 2.1 with PKCE, short-lived tokens
  and refresh-token rotation, logs every change, and can require approval for
  risky ones.
- **Updates** are signed. The app checks the signature against the public key
  built into it before installing anything.

## Known limits

- The Linux Secret Service has no per-app access control: any program running
  as you can read the master key while your keyring is unlocked. The same is
  true of every Linux app that uses it.
- Whoever has the recovery key and the backup folder can read every backup in it. There
  is no way to change the key yet.
- A backup folder shows each site's name and address, how big its backups are and when they were
  made. Someone who can write there can delete them or put an older one back.
- A backup of a site that was already broken into brings the attacker's files back. Look at
  Security after a restore, and choose an older backup.
- During a restore, on servers that don't read `.htaccess`, only the random name of the
  folder keeps visitors away from what was sent and from the old copy. The site shows that
  name nowhere, and no file waits there under a name that servers run as PHP.
- What an old `.user.ini` has PHP load stays in its place until a restore is kept, because PHP
  remembers that setting for some minutes. If an attacker put it there, it runs until then.
- Opening another computer's folder and using it here gives this computer that folder's key. The key of the
  lost computer can't be changed.
- The installers are not code-signed yet (see [the install guide](https://github.com/joychetry/wp-sites-hq/blob/main/docs/install.md)).
  Download them only from the GitHub releases page.
- The Windows named-pipe owner check is written but not yet tested on Windows.
- Dependabot alert 1 (GHSA-wrw7-89jp-8q8g, glib before 0.20: unsound
  `VariantStrIter` iterators) stays open. glib 0.18 comes in through Tauri's
  Linux stack (gtk 0.18, webkit2gtk 2.0, wry, tao, muda, tray-icon), and Tauri
  2.12.5, the newest Tauri 2, requires `gtk ^0.18`, which requires `glib ^0.18`;
  `cargo update -p glib --precise 0.20.0` fails on that. It is Linux only (the
  macOS and Windows builds don't contain glib), and neither our code nor
  Tauri's crates call `VariantStrIter` (grep over `crates/` and the Tauri, wry,
  tao, gtk and webkit2gtk sources). It moves when Tauri moves off gtk 0.18.
