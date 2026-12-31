# Backups

WP Sites HQ copies a site's files and its database to this computer, encrypted.
Nothing goes to us, and no site gets a password to your disk.

## The first backup

Open **Backups** and choose **Back up a site**.

1. **What to copy.** The app asks the site how many files and tables it has, how big
   it is, and what won't be in the backup and why. It also measures how long the site
   needs for an answer, for small files, for large ones and for the database, and says
   between which times the first backup may take. Many small files take longer than a
   few large ones of the same size. On a large site this look takes minutes. You can stop
   it, or continue without waiting: the backup itself checks that there is enough room.
   It also says what your lists leave out, and you can change them right there. See
   [Leave files out](#leave-files-out).
2. **Where.** All backups go to one folder. The app suggests one of its own; choose
   another, for example on a disk you can take away. If the folder you pick has files
   in it, the app makes a folder called "WP Sites HQ backups" inside.
3. **Recovery key.** See below. The backup already runs while you save it.

While a backup runs, the app says how far it is and, once there is enough to tell, about
how much time is left. At the end it reads back what it wrote. That is a part of its own,
and its percentage starts over.

You can close the window: a backup keeps running in the tray. (On a desktop without a tray, closing the
window quits the app. The backup then stops, and **Continue** takes it up again.) The next backup of the same
site reads only the files that changed, and the whole database, and stores only what is new. Two sites are
backed up at a time, and never while a job runs on the same site.

## Leave files out

Some files take a lot of room and are easy to get again, or you have them elsewhere. Two lists say what
stays out of backups: **File types**, by the end of a file's name such as `.mp4`, and **Folders**, as they
are seen from the WordPress folder, such as `wp-content/uploads/videos`. A folder stays out with
everything in it.

- **For all sites**, the lists are under **Settings > Backups > Leave out**. At first there is one entry, `.zip`.
- **For one site**, open it under **Backups** and choose **Give this site its own lists**. Then only those
  count for it. **Use the lists for all sites** goes back. If the site has a finished backup, **Pick a folder**
  shows the biggest folders in the newest one, each with **Leave out**.
- **Before a first backup**, the app also names the biggest folders in it, each with **Leave out**. That
  is for this site only.

A change counts from the next backup on. Backups you already have stay as they are, and one that
isn't finished goes on with the lists it began with.

**Look at `.zip` files once.** They are often old packages of plugins or exports, but a shop may sell them
as downloads, or they may be documents. If a site has some in its uploads, the app says so at its first
backup, with how many and how large, beside a switch that takes them in for that site.

What a site can't run without can't be left out: WordPress itself, all plugins or all themes at once, and
files such as `.php`, `.css` and `.js`. In a folder you leave out, those stay out too. So a backup without
`wp-content/uploads`, or without the folder of a plugin or a theme, isn't a full copy of the site. The app
says that beside the entry.

**The backup doesn't protect what you leave out.** If such a file is deleted on the site, or the site is
lost, no backup brings it back. Under **What's in it**, each backup says how much its lists left out, and
**Show the names** and **Save the names** give you every file.

Leaving files out makes backups smaller and faster. The look before a backup hardly gets shorter, because
the site still lists all of its files.

## On a schedule

Open a site under **Backups** and choose **Every day** or **Every week**, the hour, and
for a week the day. Then press **Save the schedule**. It is off until you do. Scheduled backups run one after another,
while WP Sites HQ is open or in the tray.

If this computer was off or asleep at that time, one backup is made when it is back,
however many were missed. If one fails, it is tried once more an hour later.

## How many are kept

For sites with a schedule, the app deletes old backups by itself: right after a new
complete one, never before. Under **Settings > Backups** you set how many stay. At
first that is every backup of the last 7 days, one a week for the last 4 weeks and one a
month for the last 3 months. Backups from before an update stay 7 days. Only days, weeks and
months that have a backup are counted, so a computer that was off for a month loses
nothing.

- The newest complete backup is never deleted.
- **Keep**, on a backup, means it stays until you delete it.
- A failed or incomplete backup never takes the place of a good one.
- If the app can't read the whole list of what is there, or the clocks of this computer
  and the site are more than a day apart, it deletes nothing.
- On a site without a schedule, the backups you start yourself stay until you delete them. Those from before
  an update go after 7 days there too.

When you lower the numbers, or give a schedule to a site that has old backups, the app
first says how many will go, and asks.

## Before an update

The app backs a site up before it updates it, when there is no complete backup of the
last 24 hours. This is for sites you already back up: it doesn't start the first backup
of a site by itself. Under **Settings > Backups** you can choose **Always** or **Never**,
and in the review of an update you can choose for that one time.

If the backup fails, that site's updates don't run. You can try again, or choose **Run
without a backup**.

## Restore a site

Open a site under **Backups** and choose **Restore** beside a complete backup.

1. **What to restore.** Everything, only the files, or only the database. The app asks
   the site what is new since the backup, for example 3 orders, 12 comments and 2 new
   media files, and how many older posts, pages and media files were changed. With the
   database, that will be gone. Not counted, but lost too, are changes to older orders,
   comments and users, and to settings, menus and design. An older draft that was
   changed counts as a new post. It also names who can log in to WordPress after it, see below.
   If your lists left files out of this backup, the app says how many there are, and how many of
   them aren't on the site any more and so won't come back, with their names. When there are more than
   2,000, it knows that only when the restore is done.
2. **The site's name.** Type it, so the wrong site isn't restored by a slip.
3. **The restore.** The app compares the site with the backup and sends only what is
   different. All of that waits beside the site, which goes on running. Then the site is
   switched: visitors see a maintenance page while files and tables change places. Before it
   goes, the site's object cache is cleared, so nothing from before comes back from there.
4. **Have a look.** Open the site and see if it is what you wanted. The app has loaded the
   home page and checked that Undo can be reached. Then choose:
   - **Keep it** deletes what was there before the restore. What was new or changed
     since the backup is lost for good.
   - **Undo the restore** puts back what the restore replaced, as it was right before.
     The app says what is new or changed since the restore, because that goes, and
     what else changed, because that stays: a plugin that was updated since keeps its
     new version. What was added since to a folder that the restore brought back goes with
     that folder, and isn't named. Files that were deleted since aren't noticed. Counting
     that takes a large or slow site minutes. You don't have to wait for it: the button works
     at once, also while the app is still checking the restored site.
   - If you do nothing and the site was fine, the restore is kept after 24 hours. The app
     asks the site first, and says so if it doesn't confirm it.

If the home page didn't load after the restore, or Undo couldn't be reached, nothing is
kept by itself. The restore stays open until you decide, and **Check again** looks once
more. What was there before stays on the site until then, and takes room there.

If the object cache couldn't be cleared, the app says so. Then people you removed may still get
in, and old settings may come back: clear it in the site's caching plugin, or ask your host to. If
your host or a CDN keeps copies of pages, visitors may see older ones for a while. Clear those
there too, after a restore and after undoing one.

Restoring everything also removes files that aren't in the backup, such as ones an
attacker left. `wp-config.php` on the site stays as it is, unless you ask for the one in the
backup. What a backup leaves out, such as another site in a folder below or the backups of
other plugins, stays where it is.

**What your lists left out stays too.** That goes by the lists the backup was made with, not by those of
today. A restore doesn't delete or replace a file they cover, also not one that came after the backup.
If it can't do without, it stops before anything is changed and says what is in the way. That happens when
such a file is where the backup has a folder, or in a folder where the backup has a file, when it may be in a
folder the app can't look into, and when the plugins or all of `wp-content` were moved elsewhere since. A file
that comes in the last moments, while the site is switched, isn't seen.

This has two sides:

- What an attacker put into such a folder, or into a file of such a type, is still there after the restore.
  Look at those places yourself. So is a folder the app doesn't look into, such as `node_modules` or `.git`,
  because such files may be in it.
- A folder that stays only for such files can lose a file that kept visitors out of it. The app leaves the
  usual ones where they are, such as a `.htaccess` that only denies access. If it doesn't know the file, or
  the backup has the folder without it, that file goes, and the app names the folder that may be open to
  everybody now. Save the settings of the plugin that made the folder once more, because most plugins write
  such a file again. Or move the files to a place that isn't part of the website.

### Who can sign in after it

This is about a restore of everything or of the database. Restoring only the files changes
nothing about it.

- **Everybody has to log in to WordPress again**, you too, after the restore and after undoing it.
- **Login passwords are those of the backup.** One that was changed since is the old one again.
  If somebody else may know it, change it right after the restore.
- **Administrators can come back.** Somebody you deleted since, or whose role you took away,
  is an administrator again if the backup has them as one. The app names them before you
  start. A backup made by an older plugin doesn't say who they were; the app tells you.
- **Users who are new since the backup are gone.** The app counts them, and names the
  administrators among them.
- **Application Passwords** you revoked since stay revoked, also after undoing the restore.
  Those that were made since the backup are gone, and Undo brings them back.
- **The app and your AI apps** stay connected and get nothing they didn't have before. One whose
  user isn't in the backup, or had more rights then, has to sign in again. A
  connection you ended since the backup stays ended.

### A site that is down or empty

**Restore** works here too, also for a site you removed from the app, and from the backup
folder of a lost computer, after **Use this folder here**. When the site can't be asked, the app says why and
continues with a file that you put on it. If the site works and only the sign-in is lost, sign
in again first: then it needs no file.

1. **What to restore, and the site's name**, as above.
2. **One file from you.** The app makes a restore file and saves it where you choose. Upload it
   into the site's folder with the file manager of your hosting or an FTP program. It is the folder where
   `wp-config.php` is, or was, often called `public_html`. If yours is another one, the app says
   which. The name of the file must not change. Then choose **I uploaded it**. If the
   app doesn't find the file, it says what the site answered and what to look at, and nothing
   is lost.
3. **What is there now.** The app shows the database the restore goes into, by name and
   server, what is new in it since the backup, folders outside WordPress that it writes to,
   and the administrators the backup brings. Make sure that this is your database: a site that was broken into may
   name another. If the site and the backup name different ones, you choose. If none opens,
   type the login in; your hosting shows it under Databases.
4. **The restore**, and Keep or Undo, as above.

The file is no use to anybody without this app. When the restore is finished it deletes itself, and the app
deletes the copy it saved on your computer. If nobody finishes it within a day and nothing was switched, the restore ends.

After a restore of the database this way nobody is let in as before: no user is logged in, and no
Application Password and no app's sign-in works any more.
WP Sites HQ has to sign in again too. You can keep or undo the restore without that.

If you typed in the password of a database, the app keeps it only until it is closed, and asks
again after that.

Neither works? [Restore by hand](https://github.com/joychetry/wp-sites-hq/blob/main/docs/restore-by-hand.md)
gets a site back from the backup folder and the recovery key without the app.

### A network of sites

A network is restored as a whole, from its main site: every site in it goes back to the day of
the backup. A site made since goes, one deleted since comes back. The app says how many
sites the backup has, and counts what is new on all of them.

### If it stops

The app reminds you at the top of the window until the restore is finished, also after a
restart. Until it is kept or undone, scheduled updates and backups of that site wait, and ones you start
yourself don't run. The automatic updates of WordPress itself wait too, and AI apps can't change the site.

- **Before the switch** the site is as it was. **Continue**, or **Discard** what was sent.
- **In the switch** visitors may see the maintenance page. **Continue** finishes it, **Put
  everything back** undoes it. If that stops too, **Continue** finishes it. WordPress stops
  showing the maintenance page by itself after 10 minutes, so don't leave it like this.
- If something can't work on that site, for example a full disk or a database that doesn't
  know a table's format, the app says what, removes what it sent, and the site is as it was.
- **Undo can't be reached** means that the file through which the app talks to the site
  doesn't answer after the switch. A `.htaccess` or `.user.ini` from the backup may block it,
  or a security plugin. Rename that file on the server, for example over FTP, and choose
  **Check again**.
- **The site hasn't confirmed that the restore is kept** means the app couldn't ask it. The
  restore stays open here. **Continue** asks again.

Files that PHP and the web server read on every request (`.user.ini`, `.htaccess` and what
they name) change last. PHP remembers a `.user.ini` for five minutes if the host set nothing else, so
the files the old one names stay in their place until you keep the restore. That is also true for a file
an attacker had PHP load: it is gone only after **Keep it**. For a short time a
visitor can get an error: when such a file itself loads others that have changed place
already, and when the restore is cut off right at the last of these files. **Continue** and
**Put everything back** get out of both.

### What a restore needs

- A complete backup, and a site at the address the backup is from.
- The WP Sites HQ plugin on the site, in a version that can restore. If it is older, the app
  says so. A site that is down needs none, but its server has to run PHP 8, and you need a way to
  put a file on it. The backup has to be from a plugin that notes where things are; the app says if it isn't.
- An address that begins with https.
- Free space on the site's disk for a second copy of what changes, and of the database
  twice. The app measures it first.
- Folders the server may write to, and a database user who may rename tables. The app tries both
  before anything is sent.
- For the database: no tables of another program that point into the site's, and no triggers
  on its tables. A restore would break them, so the app names them before anything is sent,
  and restores only the files.
- The files your lists left out, if you want those too: from the site itself, or from a copy you have
  elsewhere. The backup doesn't have them.
- A host that lets one new PHP file answer. Some security plugins block that; the app says so.

If the backup holds an older WP Sites HQ plugin, the site has that one again after the
restore. The app tells you to update it.

## Another folder, another computer

**Move to another folder**, in Settings, copies your backups, reads them back, switches,
and only then deletes the old ones. If it is stopped, or this computer goes off, the
old folder is still whole, or the new one is, and the app knows which.

**Open a backup folder** opens the folder of another computer with its recovery key, for
example when that computer is lost. You see its sites and backups, and nothing in it
is changed. If it has backups made with different keys, the app says which sites this
one opens. Choose **Use this folder here** to continue with it on this computer: new
backups go there, and old ones are deleted by the rules above. That needs a computer
that has no finished backups with another key.

Two computers can use the same folder, for example on a network disk. Only
one works on a site's backups at a time. The other says so, and a scheduled backup is
tried again an hour later. Each deletes only the backups it made or took over.

## When backups go wrong

Alerts tells you once when a site's backups keep failing or stopped happening, and when an
update didn't run because its backup failed. If the last good backup of a site with a schedule is more than two
days old, or two weeks for a weekly one, one alert says why: the backup folder isn't there, or
this computer was off and backups are catching up. In
**Notices** the switch is called **Backups fail or stop happening**, in **Alerts elsewhere** it is **Backups**.

## The recovery key

Your backups can be opened by this computer, and by one more thing: the recovery key,
13 groups of four letters and digits. **If this computer is lost or its keychain is
reset, only that key opens your backups.** Nobody can make it again, not even us.

Write it down or put it in a password manager you can open on another device, not only
on this computer. Whoever has it can read your backups. You find it again under
**Settings > Backups > Show the recovery key**.

## What the words mean

- **Checked**: everything in the backup was read back from the disk since it was made,
  and is as it was written. **Check** does it now. A backup that shares nothing with
  older ones is checked when it is made, and so is one with parts that weren't read back
  for 30 days.
- **Complete**: nothing is missing, and what was new in it was read back when it was made.
  What it shares with older backups was read back before that; the app says when. One you
  took over from another computer wasn't read back on this one until you choose **Check**.
- **Complete, with a note**: the site can be rebuilt from it, but something you may
  want to know about isn't in it, for example files your lists left out. Open it and choose
  **What's in it**. If the uploads or a plugin are on your lists, the site is rebuilt without those.
- **Not complete**: something every site needs is missing, a table couldn't be read,
  or parts of it can't be read back from the disk. Don't count on this one.
- **Failed**: it didn't get to the end. The reason is beside it, with the last backup that
  is still good.
- **Stopped**: what it has stays, and **Continue** goes on from there. If the
  database was begun more than 15 minutes before, it is read from the start again, so
  its tables belong together. The same happens after a crash or a power cut.

## What isn't in a backup

The app names what it left out in every backup, under **What's in it**. Usually:

- what [your lists](#leave-files-out) leave out, at first every `.zip` file;
- caches, temporary files, error logs, version history (`.git`) and `node_modules`;
- backups other plugins made;
- the sign-ins of connected apps, so a backup can't be used to sign in to your site;
- links (what they point to isn't copied), and folders outside WordPress that only a setting
  names;
- another website in a folder below, and the tables of other programs in the same database;
- files the server may not read;
- database views, triggers, procedures and events.

A restore leaves all of that as it is on the site. So a file an attacker hid in a folder that is left out,
such as a cache, stays there too.

A site that people use while it is copied changes meanwhile. A file that changed is
read again, up to three times. A table is read in parts: for one without a key, rows
that came or went can be missing or be in it twice, and the backup says so.

## Space

The app stops before the disk is full: it leaves 100 MB free. A backup that doesn't fit
fails and the ones you have stay good. The same content is kept once, so a second backup of
a site that hardly changed takes little more room. Without a schedule, only backups from before an update
are deleted by themselves, after 7 days: delete the others you don't need.

If the folder is on a disk that isn't connected, the app says so and deletes nothing.
Connect the disk and choose **Look again**.

When you remove a site from WP Sites HQ, its backups stay on this computer, unless you
choose **Delete them too**.

## What it needs

- The WP Sites HQ plugin on the site, in a version that can make backups. Basic mode
  can't.
- This computer on and online, with WP Sites HQ open or in the tray.
- AI apps can't list, start, skip, read, delete or restore backups, can't change what they leave out,
  and never see the recovery key. When you confirm an update an AI app planned, the backup before it is made as you
  set it, whatever the plan says.
