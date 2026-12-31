# Restore by hand

For the day when a site is gone, or this computer is, or both. Try the first way that
fits. Each one below it is more work.

1. [The app, with a site that is down](#the-app-with-a-site-that-is-down)
2. [The app on another computer](#the-app-on-another-computer)
3. [Without the app](#without-the-app)
4. [A restore that stopped, without the app](#a-restore-that-stopped-without-the-app)

At the end: [networks of sites](#networks-of-sites) and [the format of the backup
folder](#the-format-of-the-backup-folder).

## The app, with a site that is down

Open the site under **Backups** and choose **Restore**. When the site can't be asked, the
app gives you one file to put on it, and says where. You need the file manager of your
hosting or an FTP program, and nothing else. [The guide to
backups](site/src/backups.md#a-site-that-is-down-or-empty) goes through it.

Two things can stand in the way:

- **"This backup was made by an older plugin."** It doesn't say where things were on the
  server. Restore it [without the app](#without-the-app).
- **"Another restore of this site isn't finished."** A restore was begun there before,
  maybe from another computer. Finish it there. If that computer is gone, see [a restore
  that stopped](#a-restore-that-stopped-without-the-app).

## The app on another computer

You need the backup folder and the recovery key.

1. Install WP Sites HQ and open **Backups**.
2. Choose **Open a backup folder**, pick the folder, and type the recovery key.
3. Choose **Use this folder here**.
4. Open the site in the list and choose **Restore**. The app adds the site by itself. If
   the site still works, sign in to it first; then you need no file.

## Without the app

You need:

- the backup folder: the one with `wp-sites-hq-backups.json` in it;
- the recovery key;
- a computer with 64-bit PHP 8 and its extensions `sodium` and `zlib`. `php -m` lists what
  yours has. It doesn't have to be the server;
- [`scripts/unpack-backup.php`](../scripts/unpack-backup.php) from this repository;
- a login to the files and the database of your hosting.

### 1. Unpack the backup

The same on Linux, macOS and Windows:

```sh
php unpack-backup.php "WP Sites HQ backups" unpacked
```

It shows the sites and asks which one, asks for the recovery key, then shows that site's backups and asks
which one. It lists unfinished and incomplete ones too, without saying so. The
backup folder isn't changed. Every part is checked. If one is damaged, the program names it
and stops; delete what it wrote and try an older backup.

If a list in the app left files out of the backup, the program says how many and how large they
are. `--left-out` at the end of the command names each. Copy them from the server first if you
still can.

In the folder `unpacked` you find:

| | |
|---|---|
| `files/` | the WordPress folder, `wp-config.php` too |
| `config/` | only if there is one: `wp-config.php`, when it was one folder above WordPress |
| `content/`, `plugins/`, `mu-plugins/`, `uploads/` | only if there are some: folders the site had elsewhere. The program says where they were |
| `database.sql` | the database |

These are your site's passwords and its customers' data without encryption. Delete the folder
when you are done.

### 2. Load the database

Make a new, empty database at your hosting, and a user who may do everything in it. Then
load the file. On Linux or macOS:

```sh
mysql --binary-mode -h localhost -u USER -p DATABASE < unpacked/database.sql
```

In PowerShell, which has no `<`:

```powershell
cmd /c "mysql --binary-mode -h localhost -u USER -p DATABASE < unpacked\database.sql"
```

On some computers the program is called `mariadb`. Most hostings let you do this only on
the server itself, over SSH, or with phpMyAdmin: open the database there, choose **Import**
and pick `database.sql`. If it is too big for that, pack it as a zip first.

An empty database matters: the file makes its tables and stops at one that is there
already. If it stops halfway, empty the database and begin again.

### 3. Set the login of the database

Open `wp-config.php` and change these four to the new database:

```php
define( 'DB_NAME', 'DATABASE' );
define( 'DB_USER', 'USER' );
define( 'DB_PASSWORD', 'PASSWORD' );
define( 'DB_HOST', 'localhost' );
```

Leave `$table_prefix` as it is. If the site moves to another server, look for paths of the
old one in the same file, such as `WP_CONTENT_DIR`, and in `.user.ini` and `.htaccess`, such
as `auto_prepend_file`. Correct them or delete those lines.

### 4. End the sign-ins

The backup has the sessions of that day and the Application Passwords. Somebody who stole
one then could use it again. Do both:

- Get new keys from <https://api.wordpress.org/secret-key/1.1/salt/> and put them in place
  of the eight lines from `AUTH_KEY` to `NONCE_SALT` in `wp-config.php`.
- Run this in the database, with your prefix instead of `wp_` if it is another:

```sql
DELETE FROM wp_usermeta WHERE meta_key IN ('session_tokens', '_application_passwords');
```

The sign-ins of connected apps aren't in a backup: WP Sites HQ and AI apps sign in again.
Login passwords are those of the backup. Change those somebody else may know.

### 5. Upload the files

Move what is in the site's folder now to another place first. A new file among the old ones
can be the one an attacker left. Then upload what is **in** `files/` into the site's folder,
hidden files too, such as `.htaccess`. If there is a `config/`, its `wp-config.php` goes one
folder up. The other folders go where the program said they were.

If a list in the app left files out of the backup, they aren't in `files/`. Copy them back from
the place you moved the old ones to. If the site was broken into, look at each first.

### 6. Look at it

Open the home page, a post, and `/wp-admin/`. Then, in wp-admin:

- **Settings > Permalinks > Save Changes**, if posts answer with "not found".
- **Users**: is every administrator one you know?
- If the site had been broken into, use a backup from before that, and update everything.

## A restore that stopped, without the app

For when the computer that was restoring a site is gone in the middle of it. If you have the
backup folder and the recovery key, first try [the app on another
computer](#the-app-on-another-computer). It can't take over the restore. If the site is down and
wasn't switched yet, you can begin a new one there. If the site works, end the old restore first, as
below. If nothing was switched, the site removes it by itself after a day or two.

While a restore is open, updates wait and AI apps can't change the site, so it has to be
ended one way or the other.

### Where it stopped

A restore has a folder of its own on the server: `wpshq-restore-` and 32 letters and digits,
in `wp-content`. The first letter in its file `journal` says how far it is. No `journal`, or
an empty one, counts as `0`.

| `journal` begins with | What it means | What you can do |
|---|---|---|
| `0` | Nothing on the site was changed. What was sent waits in that folder, and in tables that begin with `wpshqn_` | `discard`. Or `switch`, if everything had been sent |
| `F` | On the way: some files and tables are new, some old. Visitors see the maintenance page, or errors | `switch` goes on, `undo` goes back |
| `S` | Switched. What was there before is in that folder, under names that end in `.old`, and in tables that begin with `wpshqo_` | `keep`, or `undo` |
| `R` | On the way back | `undo` |
| `U` | Everything is as it was before | `discard` |
| `K` | Being cleaned up after a `keep` | `keep` |
| `X` | Being cleaned up after a `discard` | `discard` |

Don't move those files by hand, and don't delete the folder before the end: in `F`, `S` and
`R` it holds the only copy of what was there before.

### Put a restore file there with your own secret

The restore is driven through one PHP file in the WordPress folder, and that answers only to
whoever has its secret. The one that is there has the secret of the lost computer. You can
write files on the server, so you put a second one beside it with a secret of your own.

Copy [`restore-file.php`](../crates/core/src/backup/restore-file.php) from this repository
to your computer. Find the whole path of the restore's folder on the server; the file manager
of the hosting shows it, or `pwd` over SSH. Then fill in the first two lines. On Linux or
macOS:

```sh
SITE=https://example.com
WORK=/home/you/public_html/wp-content/wpshq-restore-0123456789abcdef0123456789abcdef

SECRET=$(openssl rand -hex 32)
HASH=$(printf %s "$SECRET" | openssl dgst -sha256 | sed 's/.* //')
FILE=wpshq-restore-$(openssl rand -hex 16).php
sed -e "1,/^}\$/{/^if ( ! defined/,/^}\$/d;}" \
    -e "s|^const WPSHQ_RESTORE_SECRET  = ''|const WPSHQ_RESTORE_SECRET  = '$HASH'|" \
    -e "s|^const WPSHQ_RESTORE_EXPIRES = 0|const WPSHQ_RESTORE_EXPIRES = $(($(date +%s) + 86400))|" \
    -e "s|^const WPSHQ_RESTORE_WORK    = ''|const WPSHQ_RESTORE_WORK    = '$WORK'|" \
    restore-file.php > "$FILE"
echo "Upload this file: $FILE"
ask() { curl -sS "$SITE/$FILE" -H "X-WPSHQ-Restore: $SECRET" -d "$1"; echo; }
```

In PowerShell:

```powershell
$Site = "https://example.com"
$Work = "/home/you/public_html/wp-content/wpshq-restore-0123456789abcdef0123456789abcdef"

function Hex($Bytes) { -join ($Bytes | ForEach-Object { $_.ToString("x2") }) }
function Random-Hex($Length) {
    $Bytes = New-Object byte[] $Length
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($Bytes)
    Hex $Bytes
}
$Secret = Random-Hex 32
$Hash = Hex ([Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::ASCII.GetBytes($Secret)))
$File = "wpshq-restore-$(Random-Hex 16).php"
$Ends = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 86400
$Text = [IO.File]::ReadAllText("$PWD\restore-file.php").Replace("`r`n", "`n")
$Text = $Text -replace "(?s)\A(.*?)if \( ! defined\( 'ABSPATH' \) \) \{.*?\n\}\n", '$1'
$Text = $Text.Replace("const WPSHQ_RESTORE_SECRET  = ''", "const WPSHQ_RESTORE_SECRET  = '$Hash'")
$Text = $Text.Replace("const WPSHQ_RESTORE_EXPIRES = 0", "const WPSHQ_RESTORE_EXPIRES = $Ends")
$Text = $Text.Replace("const WPSHQ_RESTORE_WORK    = ''", "const WPSHQ_RESTORE_WORK    = '$Work'")
[IO.File]::WriteAllText("$PWD\$File", $Text)
"Upload this file: $File"
function ask($Json) { Invoke-RestMethod "$Site/$File" -Method Post -Headers @{ "X-WPSHQ-Restore" = $Secret } -Body $Json | ConvertTo-Json -Depth 9 }
```

Upload the file into the WordPress folder: the one with `wp-admin` and `wp-includes`, or
where those were. Its name must not change. `$SITE` is the address of that folder, so
`https://example.com/wordpress` if WordPress has one of its own. Stay in the same window for
what follows, because the secret is only there.

### Ask it

First, where it is. This changes nothing:

```sh
ask '{"do":"state"}'
```

`phase` is the letter of the table above. Then one of these, in the same window:

```sh
ask '{"do":"undo"}'
ask '{"do":"switch"}'
ask '{"do":"keep"}'
ask '{"do":"discard"}'
```

Each does as much as fits into one request. **Ask the same again until it answers
`"done":true`.** An answer that gets lost does no harm: ask again.

- To go back: `undo` until it is done, look at the site, then `discard` until it is done.
- To go on: `switch` until it is done, look at the site, then `keep` until it is done.
- `keep` and `discard` delete the folder, the tables and the file you uploaded. They can't
  be taken back. Delete the restore file of the lost computer yourself if it is still there.

Other answers:

| Answer | What to do |
|---|---|
| nothing, and the page is a 404 | The name or the secret isn't right, the address is http, or its day is over. Make a new file. After 20 tries with a wrong secret it deletes itself |
| `"error":"gone"` | The folder in `WORK` isn't right, or it is gone. Don't ask `keep` or `discard` now: they would say done and delete only this file. Correct the path and make a new file |
| `"error":"busy"` | It is still at the last request. Wait a moment, ask again |
| `"wait":` a number | PHP still remembers an old `.user.ini`. Ask again after so many seconds |
| `"error":"need_login"` | The restore goes into a database whose password was typed in. Send it with every request: `ask '{"do":"undo","typed":{"DB_NAME":"…","DB_USER":"…","DB_PASSWORD":"…","DB_HOST":"localhost"}}'` |
| `"error":"missing_part"` with `switch` | Not everything had been sent. Only `discard` is left |
| `"error":"switched"` with `discard` | `undo` comes first |
| `"done":false` every time after `keep` or `discard`, and the folder is gone | It couldn't delete itself. Delete it by hand |

### When even that doesn't work

If the folder of the restore is lost, there is nothing to go on with. Restore the site
[without the app](#without-the-app) into an empty folder and a new database. Tables that
begin with `wpshqn_` or `wpshqo_` belong to no program after that and can go, but only
after the site is back: the ones with `wpshqo_` are the last copy of what was there.

## Networks of sites

A network is one WordPress, so it is backed up and restored as a whole: the tables of every
site are in the same `database.sql`, and the files of every site in the same `files/`. All
of the above is the same, with these differences:

- `DOMAIN_CURRENT_SITE` and `PATH_CURRENT_SITE` in `wp-config.php` have to be the address the
  network is at. It works at the address it had and at no other.
- For sites with a domain of their own, those domains have to lead to the server too.
- Look at the home page of two or three of its sites, not only the main one.
- Sites made after the backup aren't in it.

## The format of the backup folder

So that somebody can write a program of their own. `unpack-backup.php` is one, in 400
lines.

```
wp-sites-hq-backups.json       says what the folder is
my-shop/                       one folder per site
  about.json                   format (1), app, key, site, url: not encrypted
  packs/<32 hex>.pack          pieces of content, one after another
  backups/<32 hex>.list        one backup: what is in it, and where its pieces are
```

`packs/<32 hex>.pack.part` is a pack of a backup that is still running or was stopped. A
list can point into it. Files ending in `.progress` belong to a backup that isn't done.

**The key** is 32 random bytes. The recovery key is those 256 bits and 4 more, five bits a
letter, in the alphabet `0123456789ABCDEFGHJKMNPQRSTVWXYZ`. Read `O` as 0, and `I` and `L` as
1. The last 4 bits are the first 4 of `SHA-256("wpshq recovery key" + key)`. `key` in
`about.json` is the first 16 hex digits of `SHA-256("wpshq backup key id" + key)`.

**Sealed** is every list and every piece: 24 bytes of nonce, then XChaCha20-Poly1305 (IETF)
of one byte and the content. The byte is 1 when the content is packed with raw deflate, and 0
when it isn't. The additional data is `wpshq-backup-1`, a zero byte, the kind (`list`,
`file` or `rows`), a zero byte and the name. The name of a list is its file name without
`.list`. The name of a piece is the 32 bytes of the SHA-256 of its content.

**A list** is JSON:

- `packs`: the names of the packs its pieces are in.
- A piece is `[SHA-256 as base64 without "=", number of the pack in packs, position, length
  in the pack, length of the content]`. A piece has at most 4 MB of content.
- `files`: `r` the root, `p` the path below it, `s` size, `m` time, `o` mode, `x` its pieces in
  order. A path that isn't UTF-8 is `b64:` and base64.
- `folders`: `root`, `path`, `mode`, each after what is in it.
- The roots are `wordpress`, and where they are elsewhere `config`, `content`, `plugins`,
  `mu-plugins` and `uploads`. `layout.folders` says where, seen from the WordPress folder.
- `database.session`: statements that prepare the session. Then for each of `tables`, in
  their order: `structure`, one statement without a semicolon, and `pieces`, which put
  together are one `INSERT` per line.
- `prefix`, `multisite`, `url`, `wordpress`, `php`, `started_at` and `ended_at` say what it is
  of, and `missing` what isn't in it.
- `leave_out`: the lists it was made by, `types` (ends of file names, in small letters) and
  `folders` (seen from the WordPress folder). `left`: every file they left out, `r` the root, `p`
  the path below it and `s` the size. Backups from before there were lists have neither.

A program that unpacks one has to check every path: no empty part, no `.` or `..`, nothing
outside the target. The backup of a site that was broken into has what the attacker left
in it.
